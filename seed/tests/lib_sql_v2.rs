//! End-to-end verification, RC leak check, documentation check, and negative
//! mutation tests for the SQL v2 foundation (`data/sql/kernel`, `data/sql/dialect`,
//! and `effect/sql/backend`).

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::Mode;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

fn fresh_dir(tag: &str) -> PathBuf {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let n = SEQ.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cinch_sql_v2_{}_{}_{}",
        tag,
        std::process::id(),
        n
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create sql v2 temp project");
    dir
}

fn run_with_timeout(exe: &Path, rc_debug: bool) -> Output {
    let mut cmd = Command::new(exe);
    cmd.env("CINCH_HEAP_LIMIT", "512M")
        .env("CINCH_LEAK_CHECK", "1")
        .env_remove("CINCH_ALLOC_STATS")
        .env("CINCH_THREADS", "2");
    if rc_debug {
        cmd.env("CINCH_RC_DEBUG", "1");
    }
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn sql v2 test binary");
    let start = Instant::now();
    while child.try_wait().expect("poll sql v2 test binary").is_none() {
        if start.elapsed() > Duration::from_secs(30) {
            let _ = child.kill();
            panic!("sql v2 test timed out: {:?}", child.wait_with_output());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    child.wait_with_output().expect("collect sql v2 test output")
}

fn parse_leaked(out: &Output) -> u64 {
    let err = String::from_utf8_lossy(&out.stderr);
    let line = err
        .lines()
        .find(|l| l.starts_with("cinch-leak:"))
        .unwrap_or_else(|| panic!("no cinch-leak line in stderr: {err}"));
    line.split_whitespace()
        .find_map(|w| w.strip_prefix("leaked="))
        .and_then(|v| v.parse().ok())
        .unwrap_or_else(|| panic!("no leaked= field in {line}"))
}

fn run_v2_suite(tag: &str, main_src: &str, rc_debug: bool) {
    std::env::set_var("CINCH_MODEL_FAIL_ON_CAPPED", "1");
    let prelude = Path::new(env!("CARGO_MANIFEST_DIR")).join("prelude");
    std::env::set_var("CINCH_BASE", &prelude);

    let dir = fresh_dir(tag);
    std::fs::write(dir.join("main.cinch"), main_src).expect("write main.cinch");
    let exe = dir.join(if rc_debug { "sql_v2_dbg" } else { "sql_v2" });
    let profile = TargetProfile {
        reclaim: true,
        rc_debug,
        ..TargetProfile::native()
    };
    common::drive_with_profile(
        Mode::Build,
        StageMode::Refresh,
        &dir,
        "main.cinch",
        Some(exe.clone()),
        &profile,
    )
    .unwrap_or_else(|e| panic!("{tag}: build failed: {e}"));

    let out = run_with_timeout(&exe, rc_debug);
    let code = out.status.code();
    assert_eq!(
        code,
        Some(200),
        "{tag} (rc_debug={rc_debug}): expected exit 200, got {code:?}\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    let leaked = parse_leaked(&out);
    assert_eq!(
        leaked,
        0,
        "{tag} (rc_debug={rc_debug}): leaked {leaked} blocks\nstderr: {}",
        String::from_utf8_lossy(&out.stderr),
    );
    common::cleanup(&dir);
}

fn assert_headerless_documented(name: &str, source: &str) {
    assert!(
        source.trim_start().starts_with("-- |"),
        "{name}: missing leading `-- |` module documentation block"
    );
    let parsed = cinch::cinchdoc::parse_source(source, Some(name), name, None, false).unwrap();
    assert!(parsed.diagnostics.is_empty(), "{name}: {:?}", parsed.diagnostics);
    let raw_lines: Vec<&str> = source.lines().collect();
    for declaration in &parsed.declarations {
        let src_line = raw_lines.get(declaration.line.saturating_sub(1)).copied().unwrap_or("");
        if src_line.starts_with(' ') || src_line.starts_with('\t') {
            continue;
        }
        let doc = declaration
            .doc
            .as_ref()
            .unwrap_or_else(|| panic!("{name}: {} has no documentation", declaration.id));
        assert!(!doc.legacy, "{name}: {} uses legacy documentation", declaration.id);
    }
}

#[test]
fn sql_v2_modules_have_canonical_documentation() {
    assert_headerless_documented("data/sql", include_str!("../prelude/data/sql.cinch"));
    assert_headerless_documented(
        "data/sql/kernel",
        include_str!("../prelude/data/sql/kernel.cinch"),
    );
    assert_headerless_documented(
        "data/sql/dialect",
        include_str!("../prelude/data/sql/dialect.cinch"),
    );
    assert_headerless_documented("effect/sql", include_str!("../prelude/effect/sql.cinch"));
    assert_headerless_documented(
        "effect/sql/backend",
        include_str!("../prelude/effect/sql/backend.cinch"),
    );
}

#[test]
fn sql_v2_kernel_dialect_and_backend_e2e_leak_free() {
    run_v2_suite("v2_e2e", SQL_V2_E2E_MAIN, false);
    run_v2_suite("v2_e2e_dbg", SQL_V2_E2E_MAIN, true);
}

#[test]
fn sql_v2_negative_mutation_rejects_broken_aborted_tx_and_dirty_checkin_guards() {
    std::env::set_var("CINCH_MODEL_FAIL_ON_CAPPED", "1");
    let prelude = Path::new(env!("CARGO_MANIFEST_DIR")).join("prelude");
    std::env::set_var("CINCH_BASE", &prelude);

    let orig = include_str!("../prelude/data/sql/kernel.cinch");

    // Non-vacuity baseline: unmutated kernel.cinch must check cleanly under CINCH_MODEL_FAIL_ON_CAPPED=1.
    let dir0 = fresh_dir("unmutated_kernel");
    std::fs::write(dir0.join("main.cinch"), orig).expect("write unmutated kernel");
    let res0 = common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir0,
        "main.cinch",
        None,
        &TargetProfile::native(),
    );
    common::cleanup(&dir0);
    assert!(
        res0.is_ok(),
        "unmutated data/sql/kernel.cinch must pass verification: {res0:?}"
    );

    // Mutation 1: allow Commit (9) inside Aborted phase (2) instead of rejecting.
    let mut_aborted_commit = orig.replace(
        "    2 -> case evt of\n      10 -> pod-accept 0 0 0",
        "    2 -> case evt of\n      9 -> pod-accept 0 0 0\n      10 -> pod-accept 0 0 0",
    );
    assert_ne!(
        orig, mut_aborted_commit,
        "mutation 1 pattern must match data/sql/kernel.cinch"
    );
    let dir1 = fresh_dir("mut_aborted_commit");
    std::fs::write(dir1.join("main.cinch"), &mut_aborted_commit).expect("write mut1");
    let res1 = common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir1,
        "main.cinch",
        None,
        &TargetProfile::native(),
    );
    common::cleanup(&dir1);
    let err1 = res1.expect_err("mutating pod-step to allow Commit in Aborted phase must fail");
    assert!(
        err1.contains("bv_decide") || err1.contains("disproved") || err1.contains("falsified"),
        "expected bv_decide counterexample on Aborted Commit mutation, got: {err1}"
    );

    // Mutation 2: return KeepClean (0) when session-dirty != 0 on idle connection.
    let mut_dirty_keep = orig.replace(
        "  else\n    if ne-u8 session-dirty 0 then 2 else 0",
        "  else\n    0",
    );
    assert_ne!(
        orig, mut_dirty_keep,
        "mutation 2 pattern must match data/sql/kernel.cinch"
    );
    let dir2 = fresh_dir("mut_dirty_keep");
    std::fs::write(dir2.join("main.cinch"), &mut_dirty_keep).expect("write mut2");
    let res2 = common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &dir2,
        "main.cinch",
        None,
        &TargetProfile::native(),
    );
    common::cleanup(&dir2);
    let err2 = res2.expect_err("mutating pod-checkin-action to skip reset on dirty session must fail");
    assert!(
        err2.contains("bv_decide") || err2.contains("disproved") || err2.contains("falsified"),
        "expected bv_decide counterexample on dirty session checkin mutation, got: {err2}"
    );
}

const SQL_V2_E2E_MAIN: &str = r#"-- | End-to-end test binary for data/sql/kernel, data/sql/dialect, and effect/sql/backend.
import algebra/semigroup ((<>))
import category/applicative ((<*>), pure)
import category/functor ((<$>))
import category/monad ((>>=))
import data/bool
import data/bytes
import data/bytes-builder (bb-new, bb-push-u32-be, bb-push-bytes, bb-finish)
import data/int
import data/list
import data/machine
import data/nat
import data/option hiding (or-else)
import data/result (Result, Ok, Err, is-ok, is-err)
import data/sql/dialect
import data/sql/kernel as kernel
import data/string
import effect/sql/backend
import effect/stm
import relation/eq (Eq, (==), (/=))
import relation/ord ((<), (<=), (>), (>=))
import text/show (show)

export main

-- | Test dialect marker implementing core and PostgreSQL-like capabilities.
data MockPg
  | MockPg

-- | SqlDialect instance for MockPg.
instance SqlDialect MockPg
  dialect-name _ = "postgres"
  dialect-placeholder-style _ = DollarIndexed
  dialect-quote-style _ = DoubleQuoteIdent

-- | MockPg supports RETURNING clauses.
instance SupportsReturning MockPg
  supports-returning-tag _ = True

-- | MockPg supports ON CONFLICT upserts.
instance SupportsOnConflict MockPg
  supports-on-conflict-tag _ = True

-- | MockPg supports binary COPY streaming.
instance SupportsCopyBinary MockPg
  supports-copy-binary-tag _ = True

-- | Big-endian 4-byte I32 test codec for MockPg (`int4` OID 23).
instance SqlCodec MockPg I32
  codec-type-ident _ _ = StaticType 23 "int4"
  codec-wire-format _ _ = BinaryFormat
  codec-encode _ n bb = bb-push-u32-be bb (wrapping-i32-to-u32 n)
  codec-decode _ col cell =
    if cell.type-code /= 23 then Err (TypeCodeMismatch col "int4" cell.type-code)
    else if cell.view.len /= 4 then Err (MalformedPayload col "expected 4 bytes")
    else
      case (byte-view-u8 cell.view 0, byte-view-u8 cell.view 1, byte-view-u8 cell.view 2, byte-view-u8 cell.view 3) of
        (Some b0, Some b1, Some b2, Some b3) ->
          let
            w = bit-or-u32
              (bit-or-u32 (wrapping-shl-u32 (u8-to-u32 b0) 24) (wrapping-shl-u32 (u8-to-u32 b1) 16))
              (bit-or-u32 (wrapping-shl-u32 (u8-to-u32 b2) 8) (u8-to-u32 b3))
          in Ok (wrapping-u32-to-i32 w)
        _ -> Err (MalformedPayload col "out-of-range view slice")

-- | UTF-8 String test codec for MockPg (`text` OID 25).
instance SqlCodec MockPg String
  codec-type-ident _ _ = StaticType 25 "text"
  codec-wire-format _ _ = BinaryFormat
  codec-encode _ s bb = bb-push-bytes bb (string-to-bytes s)
  codec-decode _ col cell =
    if cell.type-code /= 25 then Err (TypeCodeMismatch col "text" cell.type-code)
    else
      let slice = byte-view-to-bytes cell.view in
      case string-from-bytes slice of
        Some s -> Ok s
        None -> Err (MalformedPayload col "invalid UTF-8")

-- | Decoded domain row for RowDecoder tests.
data UserRow = {
  id: I32,
  name: String,
  nick: Option String,
}

-- | Structural equality for UserRow.
instance Eq UserRow
  (==) a b =
    let
      nick-eq = case (a.nick, b.nick) of
        (None, None) -> True
        (Some x, Some y) -> x == y
        _ -> False
    in a.id == b.id && a.name == b.name && nick-eq
  (/=) a b = not (a == b)

-- | Mock connection tracking transaction phase, session dirtiness, and command log.
data MockConn = {
  phase: TVar kernel/TxPhase,
  dirty: TVar Bool,
  broken: TVar Bool,
  closed-stmts: TVar U64,
  rollbacks: TVar U64,
  resets: TVar U64,
  commits: TVar U64,
  savepoints: TVar U64,
}

-- | Shared mock server telemetry counters.
data MockCounters = {
  opened: TVar U64,
  closed: TVar U64,
  rollbacks: TVar U64,
  resets: TVar U64,
  commits: TVar U64,
  savepoints: TVar U64,
  closed-stmts: TVar U64,
}

-- | Allocate fresh mock counters.
new-counters: [STM] MockCounters
new-counters = MockCounters {
  opened = tvar-new-io 0,
  closed = tvar-new-io 0,
  rollbacks = tvar-new-io 0,
  resets = tvar-new-io 0,
  commits = tvar-new-io 0,
  savepoints = tvar-new-io 0,
  closed-stmts = tvar-new-io 0,
}

-- | Increment a U64 TVar counter by 1.
bump-tvar: TVar U64 -> [STM] Unit
bump-tvar tv = atomically (tvar-modify tv (\n -> wrapping-add-u64 n 1))

-- | Build BackendOps wired to MockCounters.
mock-ops: forall (r: Region). MockCounters -> BackendOps MockPg r MockConn Unit String String U64 String Unit U64
mock-ops ctrs = BackendOps {
  dialect = MockPg,
  connect = \_ ->
    let
      _ = bump-tvar ctrs.opened
      conn = MockConn {
        phase = tvar-new-io kernel/Idle,
        dirty = tvar-new-io False,
        broken = tvar-new-io False,
        closed-stmts = ctrs.closed-stmts,
        rollbacks = ctrs.rollbacks,
        resets = ctrs.resets,
        commits = ctrs.commits,
        savepoints = ctrs.savepoints,
      }
    in Ok (conn, 1),
  ping = \c ->
    if tvar-read-io c.broken then Err (BadConn "broken") else Ok (),
  close-conn = \_ ->
    let _ = bump-tvar ctrs.closed in Ok (),
  close-prepared = \c _ ->
    let _ = bump-tvar c.closed-stmts in Ok (),
  begin-tx = \c _ ->
    let _ = atomically (tvar-write c.phase kernel/Active) in Ok (),
  commit-tx = \c ->
    if tvar-read-io c.phase == kernel/Aborted then Err TxAborted
    else
      let
        _ = atomically (tvar-write c.phase kernel/Idle)
        _ = bump-tvar c.commits
      in Ok (),
  rollback-tx = \c ->
    let
      _ = atomically (tvar-write c.phase kernel/Idle)
      _ = bump-tvar c.rollbacks
    in Ok (),
  savepoint = \c _ ->
    let _ = bump-tvar c.savepoints in Ok (),
  rollback-to = \c _ ->
    let
      _ = atomically (tvar-write c.phase kernel/Active)
      _ = bump-tvar c.rollbacks
    in Ok (),
  release-savepoint = \_ _ -> Ok (),
  reset-session = \c ->
    let
      _ = atomically (tvar-write c.dirty False)
      _ = bump-tvar c.resets
    in Ok (),
  cancel-query = \_ -> Ok (),
  conn-is-broken = \c -> tvar-read-io c.broken,
  conn-tx-phase = \c -> tvar-read-io c.phase,
  conn-session-dirty = \c -> tvar-read-io c.dirty,
}

-- | Pure kernel transitions & hygiene verdicts check.
check-kernel: Bool
check-kernel =
  let
    s0 = kernel/tx-init
    -- Idle -> BeginRw -> Savepoint -> StmtFail (Aborted) -> Commit rejected -> RollbackTo -> ReleaseSavepoint -> Commit -> Idle
    flow-ok = case kernel/step-tx s0 kernel/BeginRw of
      None -> False
      Some s1 -> case kernel/step-tx s1 kernel/Savepoint of
        None -> False
        Some s2 -> case kernel/step-tx s2 kernel/StmtFail of
          None -> False
          Some s3 ->
            s3.phase == kernel/Aborted
            && (case kernel/step-tx s3 kernel/Commit of { None -> True; Some _ -> False })
            && (case kernel/step-tx s3 kernel/QueryRo of { None -> True; Some _ -> False })
            && (case kernel/step-tx s3 kernel/RollbackTo of
              None -> False
              Some s4 ->
                s4.phase == kernel/Active && s4.sp-depth == 1
                && (case kernel/step-tx s4 kernel/ReleaseSavepoint of
                  None -> False
                  Some s5 -> case kernel/step-tx s5 kernel/Commit of
                    None -> False
                    Some s6 -> s6 == kernel/tx-init))
    -- Read-only rejects QueryRw
    ro-ok = case kernel/step-tx s0 kernel/BeginRo of
      None -> False
      Some sr -> case kernel/step-tx sr kernel/QueryRw of
        None -> True
        Some _ -> False
    -- XA 2PC lifecycle
    xa-ok = case kernel/step-tx s0 kernel/XaStart of
      None -> False
      Some x1 -> case kernel/step-tx x1 kernel/XaEnd of
        None -> False
        Some x2 -> case kernel/step-tx x2 kernel/XaPrepare of
          None -> False
          Some x3 -> case kernel/step-tx x3 kernel/XaCommit of
            None -> False
            Some x4 -> x4 == kernel/tx-init
    -- Checkin verdicts
    c-clean = kernel/decide-checkin (kernel/CheckinInput {
      pool-closed = False, conn-broken = False, tx-phase = kernel/Idle,
      session-dirty = False, idle-count = 0, max-idle = 2
    }) == kernel/KeepClean
    c-rb = kernel/decide-checkin (kernel/CheckinInput {
      pool-closed = False, conn-broken = False, tx-phase = kernel/Aborted,
      session-dirty = False, idle-count = 0, max-idle = 2
    }) == kernel/RollbackThenKeep
    c-rst = kernel/decide-checkin (kernel/CheckinInput {
      pool-closed = False, conn-broken = False, tx-phase = kernel/Idle,
      session-dirty = True, idle-count = 0, max-idle = 2
    }) == kernel/ResetThenKeep
    c-both = kernel/decide-checkin (kernel/CheckinInput {
      pool-closed = False, conn-broken = False, tx-phase = kernel/Active,
      session-dirty = True, idle-count = 0, max-idle = 2
    }) == kernel/RollbackAndReset
    c-cap = kernel/decide-checkin (kernel/CheckinInput {
      pool-closed = False, conn-broken = False, tx-phase = kernel/Idle,
      session-dirty = False, idle-count = 2, max-idle = 2
    }) == kernel/CloseConn
  in flow-ok && ro-ok && xa-ok && c-clean && c-rb && c-rst && c-both && c-cap

-- | Pure dialect quoting, placeholders, TypeIdent, and typed SQL combinators check.
check-dialect: Bool
check-dialect =
  let
    q1 = quote-ident DoubleQuoteIdent "user\"name" == "\"user\"\"name\""
    q2 = quote-ident BacktickQuoteIdent "col`1" == "`col``1`"
    p1 = format-placeholder DollarIndexed 3 == "$3"
    p2 = format-placeholder QuestionPositional 1 == "?"
    p3 = format-placeholder ColonNamed 2 == ":p2"
    t1 = ExtensionType "vector" "vector" == ExtensionType "vector" "vector"
    t2 = DomainType "public" "email" 25 /= DomainType "public" "slug" 25
    -- Typed expression + aggregate + window + table-fn combinators with 3-valued Nullity
    col-a: Expr MockPg Unit NotNull Int
    col-a = Expr { node = ColNode "u" "age" }
    col-b: Expr MockPg Unit Null Int
    col-b = Expr { node = ColNode "u" "bonus" }
    -- JoinNull NotNull Null = Null!
    sum-e: Expr MockPg Unit Null Int
    sum-e = strict-infix "+" 60 col-a col-b
    -- coalesce2 refines Null -> NotNull!
    coal-e: Expr MockPg Unit NotNull Int
    coal-e = coalesce2 col-b col-a
    pred-e: Expr MockPg Unit NotNull Bool
    pred-e = strict-infix "=" 40 col-a coal-e
    agg-e: Agg MockPg Unit Null Int
    agg-e = filter-where pred-e (agg1 "sum" sum-e)
    win-e: Expr MockPg Unit NotNull I64
    win-e = over-window (partition-by [expr-node col-a, agg-node agg-e] empty-window) count-star
    tcall: TableFn MockPg Unit Int
    tcall = table-fn2 "generate_series" col-a coal-e
    _ = expr-node win-e
  in q1 && q2 && p1 && p2 && p3 && t1 && t2
     && supports-returning-tag MockPg
     && supports-on-conflict-tag MockPg
     && supports-copy-binary-tag MockPg
     && tcall.fn-name == "generate_series"

-- | Zero-copy ByteView, RowDecoder Applicative/Monad, and LRU StmtCache check.
check-decoder-and-cache: Bool
check-decoder-and-cache =
  let
    -- Encode binary wire packet [0,0,0,42, 'a','d','a'] and slice zero-copy cells!
    packet = bb-finish (codec-encode MockPg "ada" (codec-encode MockPg (42: I32) (bb-new ())))
    c0 = data-cell (byte-view-slice packet 0 4) 23 -1 BinaryFormat
    c1 = data-cell (byte-view-slice packet 4 3) 25 -1 BinaryFormat
    c2 = null-cell 25 -1 BinaryFormat
    row = WireRow {
      width = 3,
      cell-at = \idx ->
        if idx == 0 then Some c0
        else if idx == 1 then Some c1
        else if idx == 2 then Some c2
        else None,
    }
    mk-user: I32 -> String -> Option String -> UserRow
    mk-user i n nk = UserRow { id = i, name = n, nick = nk }
    user-dec: RowDecoder MockPg UserRow
    user-dec = mk-user <$> decode-col 0 <*> decode-col 1 <*> decode-nullable-col 2
    dec-ok = case run-decoder user-dec MockPg row of
      Ok u -> u == UserRow { id = 42, name = "ada", nick = None }
      Err _ -> False
    -- Monadic tag-dependent decoder
    monad-dec: RowDecoder MockPg String
    monad-dec = decode-col 0 >>= (\n -> if (n: I32) == 42 then decode-col 1 else pure "other")
    monad-ok = case run-decoder monad-dec MockPg row of
      Ok s -> s == "ada"
      Err _ -> False
    -- UnexpectedNull & ColumnOutOfBounds error diagnostics
    null-err-ok = case run-decoder (decode-col 2: RowDecoder MockPg String) MockPg row of
      Err (UnexpectedNull 2) -> show (UnexpectedNull 2) == "sql decode: unexpected NULL at column 2"
      _ -> False
    oob-err-ok = case run-decoder (decode-col 9: RowDecoder MockPg I32) MockPg row of
      Err (ColumnOutOfBounds 9 3) -> True
      _ -> False
    -- Bounded LRU StmtCache (capacity 2)
    c-init = new-cache 2 1
    (c-a, ev1) = insert-stmt "q1" "s1" c-init
    (c-b, ev2) = insert-stmt "q2" "s2" c-a
    -- Touch q1 so q2 becomes LRU victim!
    (_, c-touched) = lookup-stmt "q1" c-b
    (c-c, ev3) = insert-stmt "q3" "s3" c-touched
    (hit1, _) = lookup-stmt "q1" c-c
    (hit2, _) = lookup-stmt "q2" c-c
    (hit3, _) = lookup-stmt "q3" c-c
    lru-ok =
      is-none ev1 && is-none ev2
      && (case ev3 of { Some s -> s == "s2"; None -> False })
      && is-some hit1
      && is-none hit2
      && is-some hit3
  in dec-ok && monad-ok && null-err-ok && oob-err-ok && lru-ok

-- | Verified STM Pool, nested Savepoint recovery of Aborted 'E' tx, dirty checkin hygiene, and schema-epoch drain.
#[diverges]
check-pool-and-tx: forall (r: Region). [IO r, STM] Bool
check-pool-and-tx =
  let
    ctrs = new-counters
    pool = open-pool (mock-ops ctrs) () 2 1 4
    -- 1. Dirty session & uncommitted tx on raw with-conn triggers RollbackAndReset on checkin!
    r1 = with-conn pool (\slot ->
      let
        _ = atomically (tvar-write slot.conn.phase kernel/Active)
        _ = atomically (tvar-write slot.conn.dirty True)
        _ = atomically (tvar-modify slot.stmt-cache (\sc ->
          let (sc2, _) = insert-stmt "sql_1" "prep_1" sc in sc2))
      in Ok (10: Int))
    hygiene-ok = is-ok r1
      && tvar-read-io ctrs.rollbacks == 1
      && tvar-read-io ctrs.resets == 1
      && (pool-stats pool).idle-count == 1
    -- 2. Bump schema-epoch: next checkout drains stale cached statement prep_1!
    new-ep = bump-schema-epoch pool
    r2 = with-conn pool (\_ -> Ok (20: Int))
    epoch-ok = new-ep == 2 && is-ok r2 && tvar-read-io ctrs.closed-stmts == 1
    -- 3. with-tx + nested with-savepoint: inner savepoint fails (poisoning 'E'), recovers via ROLLBACK TO SAVEPOINT, outer tx COMMITS!
    r3 = with-tx pool () False (\txh ->
      let
        inner-res: Result (BackendError String) Int
        inner-res = with-savepoint txh (\inner ->
          let _ = atomically (tvar-write (tx-conn inner).phase kernel/Aborted) in
          Err (ServerError "23505 unique_violation"))
      in if is-err inner-res then Ok (99: Int) else Err (ProtocolError "expected inner failure"))
    sp-recover-ok =
      (case r3 of { Ok v -> v == 99; Err _ -> False })
      && tvar-read-io ctrs.savepoints == 1
      && tvar-read-io ctrs.commits == 1
    -- 4. Close pool cleanly drains all idle connections
    _ = close-pool pool
    st-end = pool-stats pool
    closed-ok = st-end.open-count == 0 && st-end.idle-count == 0
      && tvar-read-io ctrs.opened == tvar-read-io ctrs.closed
  in hygiene-ok && epoch-ok && sp-recover-ok && closed-ok

-- | Entry point returning exit status 200 when every check passes.
#[diverges]
main: [IO r, STM] Int
main =
  if not check-kernel then 1
  else if not check-dialect then 2
  else if not check-decoder-and-cache then 3
  else if not check-pool-and-tx then 4
  else 200
"#;
