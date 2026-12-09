//! End-to-end implementation-attached formal verification integration tests for Cinch networking:
//! 1. Native compiler `SizeOf T`, `AlignOf T`, and `OffsetOf T field` ABI layout proofs
//!    against real `#[repr(C)]`/`#[repr(value)]`/`#[repr(align(128))]` structs in `Engine.Ring.Spsc`,
//!    `Net.Tls.Ktls`, `Net.Tls.Fast`, `Net.Aeron.Protocol`, `Net.Quic.Varint`,
//!    `Net.Http.V2.Frame`, and `Net.Http.WebSocket.Frame` — plus tamper-sensitivity negative tests.
//! 2. Function-unfolding LRAT `KernelCert` `rewrite ... justify verify` proofs attached directly
//!    to real scalar implementations (and negative test proving a mutated implementation is
//!    disproved by the SAT solver and refused at compile time).
//! 3. Integrated rigid-index GADT handles (`Net.Tls.Fast.TlsTypedChannel` and
//!    `Effect.Net.TypedSocket`) with positive leak-checked execution (`leaked=0`) and static
//!    compile-time refutation of wrong-phase / use-after-close access.
//! 4. Real-module LLVM translation validation (`cinch verify-codegen --module=<Module>`) proving
//!    `SemGraph(Core) ⊑ SemGraph(LLVM)` directly on `Net.Aeron.Protocol`, `Net.Quic.Varint`,
//!    `Net.Http.V2.Frame`, `Net.Http.WebSocket.Frame`, and `Net.Tls.Fast`.
//!
//! Routed through `common::drive_with_profile_opts` so tests 1–3 run identically against both
//! the Rust seed and the Stage 3 self-hosted compiler.

mod common;
#[path = "net_formal_proofs/crypto.rs"]
mod crypto;
#[path = "net_formal_proofs/bytes.rs"]
mod bytes;
#[path = "net_formal_proofs/wire.rs"]
mod wire;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-net-formal-proofs-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn check_project(tag: &str, src: &str) -> Result<(), String> {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let opts = DriverOptions::default();
    let res = common::drive_with_profile_opts(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
        &opts,
    )
    .map(|_| ());
    let _ = std::fs::remove_dir_all(&dir);
    res
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = dir.join(format!("net-proofs-{tag}"));
    let opts = DriverOptions::default();
    let build_res = common::drive_with_profile_opts(
        Mode::Build,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        Some(exe.clone()),
        &TargetProfile::native(),
        &opts,
    );
    if let Err(e) = build_res {
        let _ = std::fs::remove_dir_all(&dir);
        panic!("{tag}: build failed:\n{e}");
    }
    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .output()
        .expect("run compiled binary");
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        out.status.code(),
        Some(expected_code),
        "{tag}: unexpected exit code {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status.code()
    );
    assert!(
        stderr.contains("leaked=0"),
        "{tag}: expected leaked=0 under CINCH_LEAK_CHECK=1\nstderr:\n{stderr}"
    );
}

#[test]
fn native_sizeof_alignof_offsetof_verified_and_tamper_sensitive() {
    let good = r#"
module Main where
  import Engine.Ring.Spsc
  import Net.Tls.Ktls
  import Net.Tls.Fast
  import Net.Aeron.Protocol
  import Net.Quic.Varint
  import Net.Http.V2.Frame
  import Net.Http.WebSocket.Frame

  #[repr(C)]
  record LocalWireHeader where
    magic :: U16
    flags :: U8
    len :: U32
    seq :: U64

  proof real-abi-layouts ::
    SizeOf U8 == 1
    && SizeOf U32 == 4
    && SizeOf U64 == 8
    && SizeOf (FixedArray 16 U8) == 16
    && SizeOf LocalWireHeader == 16
    && AlignOf LocalWireHeader == 8
    && OffsetOf LocalWireHeader magic == 0
    && OffsetOf LocalWireHeader flags == 2
    && OffsetOf LocalWireHeader len == 4
    && OffsetOf LocalWireHeader seq == 8
    && SizeOf Tls12CryptoInfoAesGcm128 == 40
    && AlignOf Tls12CryptoInfoAesGcm128 == 4
    && OffsetOf Tls12CryptoInfoAesGcm128 tls128-iv-w0 == 4
    && OffsetOf Tls12CryptoInfoAesGcm128 tls128-key-w0 == 12
    && SizeOf SpscRingHeader == 384
    && AlignOf SpscRingHeader == 128
    && OffsetOf SpscRingHeader head + 128 <= OffsetOf SpscRingHeader tail
    && OffsetOf SpscRingHeader tail + 128 <= OffsetOf SpscRingHeader ring-mask
    && SizeOf AeronDataHeader == 32
    && OffsetOf AeronDataHeader data-stream-id == 16
    && SizeOf VarintDecoded == 16
    && SizeOf H2FrameHeader == 12
    && SizeOf TlsFastRecord == 16
  real-abi-layouts = by decide

  main :: Int
  main = 0
"#;
    build_and_run_leak_checked("native-abi-layouts", good, 0);

    // Negative 1: wrong SizeOf must be statically rejected.
    let bad_size = r#"
module Main where
  import Net.Tls.Ktls

  proof wrong-ktls-size :: SizeOf Tls12CryptoInfoAesGcm128 == 32
  wrong-ktls-size = by decide

  main :: Int
  main = 0
"#;
    let err = check_project("bad-sizeof", bad_size)
        .expect_err("wrong SizeOf must be statically rejected");
    assert!(
        !err.contains("unknown name"),
        "expected proof/layout failure, not import error; got: {err}"
    );

    // Negative 2: wrong OffsetOf must be statically rejected.
    let bad_offset = r#"
module Main where
  import Net.Aeron.Protocol

  proof wrong-aeron-offset :: OffsetOf AeronDataHeader data-stream-id == 12
  wrong-aeron-offset = by decide

  main :: Int
  main = 0
"#;
    let err = check_project("bad-offsetof", bad_offset)
        .expect_err("wrong OffsetOf must be statically rejected");
    assert!(
        !err.contains("unknown name"),
        "expected proof/layout failure, not import error; got: {err}"
    );

    // Negative 3: nonexistent field in OffsetOf must be statically rejected.
    let bad_field = r#"
module Main where
  import Net.Aeron.Protocol

  proof unknown-aeron-field :: OffsetOf AeronDataHeader nonexistent-field == 0
  unknown-aeron-field = by decide

  main :: Int
  main = 0
"#;
    check_project("bad-offsetof-field", bad_field)
        .expect_err("OffsetOf on nonexistent field must be statically rejected");
}

#[test]
fn function_unfolding_lrat_rewrites_prove_and_refute_implementations() {
    // Positive: importing all 5 real LRAT-verified networking modules + proving a local
    // function-unfolding rewrite directly against the real function body.
    let good = r#"
module Main where
  import Data.Machine
  import Net.Aeron.Protocol
  import Net.Quic.Varint
  import Net.Http.V2.Frame
  import Net.Http.WebSocket.Frame
  import Net.Tls.Fast

  my-align32 :: U32 -> U32
  my-align32 n = bit-and-u32 (wrapping-add-u32 n 31) 4294967264

  rewrite my-align32-idempotent forall (x :: U32). where
    match my-align32 (my-align32 x)
    replace my-align32 x
    justify verify

  rewrite my-align32-low-bits-zero forall (x :: U32). where
    match bit-and-u32 (my-align32 x) 31
    replace 0
    justify verify

  main :: Int
  main =
    if eq-u32 (my-align32 33) 64 && eq-u32 (aeron-align32 33) 64
       && eq-u32 (quic-varint-len 64) 2
       && eq-u32 (bit-and-u32 2147483651 h2-stream-id-mask) 3
    then 0
    else 1
"#;
    build_and_run_leak_checked("lrat-fn-unfolding", good, 0);

    // Negative: mutate the implementation (+30 instead of +31, or mask 4294967265) so the
    // low 5 bits are NOT always zero — the LRAT SAT solver MUST disprove it and refuse compilation!
    let broken_impl = r#"
module Main where
  import Data.Machine

  broken-align32 :: U32 -> U32
  broken-align32 n = bit-and-u32 (wrapping-add-u32 n 31) 4294967265

  rewrite broken-align32-low-bits-zero forall (x :: U32). where
    match bit-and-u32 (broken-align32 x) 31
    replace 0
    justify verify

  main :: Int
  main = 0
"#;
    let err = check_project("broken-lrat-impl", broken_impl)
        .expect_err("mutated implementation violating LRAT rewrite law must be disproved and rejected");
    assert!(
        err.contains("disproved") || err.contains("rewrite") || err.contains("verify"),
        "expected LRAT rewrite disproof error, got: {err}"
    );
}

#[test]
fn phase_indexed_tls_channel_and_typed_socket_refute_wrong_phase() {
    let good = r#"
module Main where
  import Net.Tls.Fast
  import Effect.Net

  main :: Unit ->{IO, MVar} Int
  main _ =
    let tls-ch = TlsChanClosed in
    let p1 = tls-typed-phase tls-ch in
    let p2 = tls-typed-phase (tls-typed-close tls-ch) in
    let sock-cl = TypedSocketClosed in
    let sp = net-typed-phase sock-cl in
    if p1 == 2 && p2 == 2 && sp == 0 then 0 else 1
"#;
    build_and_run_leak_checked("phase-indexed-handles", good, 0);

    // Negative 1: passing TlsChanClosed (phase 2) to tls-typed-conn (requires phase 1)
    let bad_tls_conn = r#"
module Main where
  import Net.Tls.Fast

  bad = tls-typed-conn TlsChanClosed
  main :: Int
  main = 0
"#;
    let err = check_project("bad-tls-conn", bad_tls_conn)
        .expect_err("passing TlsChanClosed (phase 2) to tls-typed-conn (phase 1) must be statically rejected");
    assert!(
        !err.contains("unknown name"),
        "rejection must be a GADT phase type error, not an import error; got: {err}"
    );

    // Negative 2: passing TlsChanClosed (phase 2) to tls-typed-seal-in-place (requires phase 1)
    let bad_tls_seal = r#"
module Main where
  import Net.Tls.Fast

  bad :: TlsTypedChannel 2 -> Int
  bad ch =
    let _ = tls-typed-seal-in-place ch 0 0 0 0 23 in
    0

  main :: Int
  main = 0
"#;
    let err = check_project("bad-tls-seal", bad_tls_seal)
        .expect_err("passing TlsTypedChannel 2 to tls-typed-seal-in-place (phase 1) must be statically rejected");
    assert!(
        !err.contains("unknown name"),
        "rejection must be a GADT phase type error, not an import error; got: {err}"
    );

    // Negative 3: passing TypedSocketClosed (phase 0) to net-typed-read (requires phase 2)
    let bad_sock_read = r#"
module Main where
  import Effect.Net

  bad :: forall r. using (io :: Io r) => Unit ->{IO r} Int
  bad _ =
    let _ = net-typed-read TypedSocketClosed 64 in
    0

  main :: Int
  main = 0
"#;
    let err = check_project("bad-sock-read", bad_sock_read)
        .expect_err("passing TypedSocketClosed (phase 0) to net-typed-read (phase 2) must be statically rejected");
    assert!(
        !err.contains("unknown name"),
        "rejection must be a GADT phase type error, not an import error; got: {err}"
    );

    // Negative 4: passing TypedSocketClosed (phase 0) to net-typed-accept (requires phase 1)
    let bad_sock_accept = r#"
module Main where
  import Effect.Net

  bad :: forall r. using (io :: Io r) => Unit ->{IO r} Int
  bad _ =
    let _ = net-typed-accept TypedSocketClosed in
    0

  main :: Int
  main = 0
"#;
    let err = check_project("bad-sock-accept", bad_sock_accept)
        .expect_err("passing TypedSocketClosed (phase 0) to net-typed-accept (phase 1) must be statically rejected");
    assert!(
        !err.contains("unknown name"),
        "rejection must be a GADT phase type error, not an import error; got: {err}"
    );
}

#[test]
fn verify_codegen_proves_real_networking_prelude_modules() {
    // Debug builds need a larger stack for recursive semantic graph bit-blasting on
    // large crypto modules (e.g. `Net.Tls.Fast`).
    let handle = std::thread::Builder::new()
        .name("verify-codegen-net-prelude".into())
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
            let selected = common::external_frontend::configured()
                .expect("selected compiler configuration");
            for (module, required) in [
                ("Crypto.Tls.Kernel", &["tls-kernel-step-record"][..]),
                ("Net.Aeron.Protocol", &["aeron-data-header-make"][..]),
                ("Net.Quic.Varint", &["varint-decoded-ok", "quic-varint-len"][..]),
                ("Net.Http.V2.Frame", &["h2-frame-write-header-dma"][..]),
                ("Net.Http.WebSocket.Frame", &["ws-opcode-to-u8"][..]),
                ("Net.Tls.Fast", &["tls-fast-conn-store-kernel-state", "tls-fast-record-seal-in-place"][..]),
            ] {
                let mut command = match &selected {
                    Some(frontend) => {
                        let mut command = Command::new(&frontend.compiler);
                        command.arg("--interfaces").arg(&frontend.interfaces);
                        command.arg("verify-codegen");
                        command.arg(PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                            .join("prelude").join(module.replace('.', "/")).with_extension("cinch"));
                        command
                    }
                    None => {
                        let mut command = Command::new(env!("CARGO_BIN_EXE_cinch"));
                        command.arg("verify-codegen");
                        command
                    }
                };
                command.arg(format!("--module={module}"));
                let out = command.output().expect("invoke selected verify-codegen");
                let text = format!("{}\n{}", String::from_utf8_lossy(&out.stdout),
                    String::from_utf8_lossy(&out.stderr));
                assert!(out.status.success(), "{module}: selected verify-codegen failed:\n{text}");
                for required in required {
                    assert!(text.lines().any(|line| line.contains("[VERIFIED]")
                        && line.contains(&format!("{module}.{required} "))),
                        "{module}: required implementation {required} was not verified:\n{text}");
                }
                assert!(!text.contains("[DISPROVED]"), "{module}: disproved codegen:\n{text}");
            }
        })
        .expect("spawn verify-codegen thread");
    handle.join().expect("verify-codegen thread panicked");
}

#[test]
fn verify_codegen_catches_pod_and_dma_llvm_tampering() {
    let handle = std::thread::Builder::new()
        .name("verify-codegen-pod-dma".into())
        .stack_size(64 * 1024 * 1024)
        .spawn(|| {
    use cinch::prim_verify::translate_val::validate_program_codegen_for_word_bits;

    let src = r#"
module Main where
  import Data.Machine
  import Prim.Atomic

  #[repr(C, value)]
  record Pair12 where
    first :: U32
    tag :: U8
    pad0 :: U8
    pad1 :: U16
    second :: U32

  #[repr(C, value)]
  record Big32 where
    w0 :: U64
    w1 :: U64
    w2 :: U64
    w3 :: U64

  #[inline(never)]
  get-second :: Pair12 -> U32
  get-second p = p.second

  #[inline(never)]
  make-big :: U64 -> U64 -> U64 -> U64 -> Big32
  make-big a b c d = Big32 a b c d

  #[inline(never)]
  write-two :: I64 -> U32 -> U32 ->{MVar} Unit
  write-two base a b =
    let _ = raw-store-u32 base a in
    raw-store-u32 (wrapping-add-i64 base 4) b

  #[inline(never)]
  read-after-write :: I64 -> U32 ->{MVar} U8
  read-after-write base value =
    let _ = raw-store-u32 base value in
    raw-load-u8 (wrapping-add-i64 base 1)

  #[inline(never)]
  alias-roundtrip :: I64 -> I64 -> U8 -> U8 ->{MVar} U8
  alias-roundtrip p q a b =
    let _ = raw-store-u8 p a in
    let _ = raw-store-u8 q b in
    raw-load-u8 p

  #[inline(never)]
  branch-store :: Bool -> I64 -> U32 -> U32 ->{MVar} Unit
  branch-store choose base a b =
    if choose then raw-store-u32 base a else raw-store-u32 base b

  #[inline(never)]
  pod-snapshot :: Big32 -> I64 -> U64 ->{MVar} U64
  pod-snapshot p base value =
    let saved = p.w0 in
    let _ = raw-store-u64 base value in
    saved

  main :: Int
  main =
    let p = Pair12 10 1 0 0 42 in
    let b = make-big 1 2 3 4 in
    if eq-u32 (get-second p) 42 && eq-u64 b.w3 4 then 0 else 1
"#;
    let dir = fresh_dir("tv-tamper");
    let entry = dir.join("Main.cinch");
    std::fs::write(&entry, src).expect("write Main.cinch");
    let selected = common::external_frontend::configured()
        .expect("selected compiler configuration");
    if selected.is_some() {
        // Object emission roots every concrete fixture definition, including the
        // effectful DMA kernels; it must not include a process entry.
        let (library, _) = src.split_once("  main :: Int").expect("fixture process entry");
        std::fs::write(&entry, library).expect("write selected library fixture");
    }
    let program = selected.is_none().then(|| {
        cinch::driver::check_project_for_codegen_verify(&entry, &TargetProfile::native())
            .expect("check_project_for_codegen_verify must succeed")
    });
    let ir = if selected.is_some() {
        let output = dir.join("selected.o");
        common::drive_with_profile_opts(
            Mode::EmitObject, StageMode::Refresh, &dir, "Main.cinch",
            Some(output.clone()), &TargetProfile::native(), &DriverOptions::default(),
        ).expect("selected compiler must emit the fixture's real LLVM");
        std::fs::read_to_string(output.with_extension("ll")).expect("read selected LLVM")
    } else {
        cinch::codegen::emit(program.as_ref().unwrap()).expect("codegen::emit must succeed")
    };
    let verify = |tag: &str, llvm: &str| -> Vec<(String, String)> {
        if let Some(frontend) = &selected {
            let path = dir.join(format!("{tag}.ll"));
            std::fs::write(&path, llvm).expect("write LLVM override");
            let args = vec![
                "--interfaces".to_owned(), frontend.interfaces.display().to_string(),
                "verify-codegen".to_owned(), entry.display().to_string(),
                "--module=Main".to_owned(), format!("--llvm={}", path.display()),
            ];
            let out = Command::new(&frontend.compiler).args(&args).output()
                .expect("invoke selected translation validator");
            let text = format!("{}\n{}", String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr));
            if let Some(receipts) = std::env::var_os("CINCH_TEST_INVOCATIONS") {
                std::fs::create_dir_all(&receipts).expect("create invocation receipts");
                use cinch::lsp::Json;
                let source = std::fs::read_to_string(&entry).expect("read verification source");
                let receipt = Json::obj(vec![
                    ("invocation", Json::obj(vec![
                        ("compiler", Json::Str(frontend.compiler.display().to_string())),
                        ("interfaces", Json::Str(frontend.interfaces.display().to_string())),
                        ("entry", Json::Str(entry.display().to_string())),
                        ("mode", Json::Str("VerifyCodegen".into())),
                        ("arguments", Json::Arr(args.iter().cloned().map(Json::Str).collect())),
                        ("inputs", Json::Arr(vec![
                            Json::obj(vec![("path", Json::Str("Main.cinch".into())),
                                ("hash", Json::Str(cinch::interface::content_hash(&source)))]),
                            Json::obj(vec![("path", Json::Str(path.display().to_string())),
                                ("hash", Json::Str(cinch::interface::content_hash(llvm)))])
                        ])),
                    ])),
                    ("test", Json::Str("verify_codegen_catches_pod_and_dma_llvm_tampering".into())),
                    ("compiler_exit_code", out.status.code().map(|code| Json::Num(f64::from(code))).unwrap_or(Json::Null)),
                ]);
                std::fs::write(PathBuf::from(receipts).join(format!(
                    "tv-{}-{tag}.json", std::process::id()
                )), receipt.to_text()).expect("write invocation receipt");
            }
            let reports: Vec<_> = text.lines().filter_map(|line| {
                let line = line.trim();
                let (status, rest) = line.strip_prefix('[')?.split_once("] ")?;
                let name = rest.split_whitespace().next()?;
                Some((name.to_owned(), status.to_ascii_lowercase()))
            }).collect();
            assert!(!reports.is_empty(), "selected validator returned no reports:\n{text}");
            assert_eq!(out.status.success(), !reports.iter().any(|(_, s)| s == "disproved"),
                "selected validator exit/report mismatch:\n{text}");
            reports
        } else {
            validate_program_codegen_for_word_bits(program.as_ref().unwrap(), llvm, "Main.", 64)
                .into_iter().map(|report| {
                    if report.status != "verified" {
                        eprintln!("{tag}: {} [{}]: {}", report.fn_name, report.status, report.details);
                    }
                    (report.fn_name, report.status)
                }).collect()
        }
    };
    let clean = verify("clean", &ir);
    for fname in ["Main.get-second", "Main.make-big", "Main.write-two",
        "Main.read-after-write", "Main.alias-roundtrip", "Main.branch-store", "Main.pod-snapshot"] {
        assert!(clean.iter().any(|(name, status)| name == fname && status == "verified"),
            "clean LLVM for {fname} must be kernel-verified: {clean:#?}");
    }

    let function_range = |name: &str| {
        let seed = format!("@\"Main.{name}\"(");
        let stage3 = format!("@\"cinch.typed.m.Main.{name}\"(");
        let start = ir.match_indices("define ").find_map(|(offset, _)| {
            let header = ir[offset..].lines().next().unwrap();
            (header.contains(&seed) || header.contains(&stage3)).then_some(offset)
        }).expect("target definition in selected IR");
        let end = start + ir[start..].find("\n}").expect("target function end");
        start..end
    };
    // 2. Tamper POD SmallPair field offset (read offset 0 instead of offset 8) -> MUST DISPROVE!
    let gs_range = function_range("get-second");
    let (gs_start, gs_end) = (gs_range.start, gs_range.end);
    let gs_slice = &ir[gs_start..gs_end];
    assert!(
        gs_slice.contains("i64 8"),
        "expected offset 8 GEP in Main.get-second:\n{gs_slice}"
    );
    let mut bad_pod_ir = ir.clone();
    bad_pod_ir.replace_range(gs_start..gs_end, &gs_slice.replacen("i64 8", "i64 0", 1));
    let pod_reports = verify("bad-pod", &bad_pod_ir);
    assert!(pod_reports.iter().any(|(name, status)| name == "Main.get-second" && status == "disproved"),
        "tampering POD field offset must be DISPROVED: {pod_reports:#?}");

    // 3. Tamper sret POD constructor stored value (store %p2 into slot w3 instead of %p3) -> MUST DISPROVE!
    let mb_range = function_range("make-big");
    let (mb_start, mb_end) = (mb_range.start, mb_range.end);
    let mb_slice = &ir[mb_start..mb_end];
    let (last, previous) = if mb_slice.contains("store i64 %p3,") {
        ("%p3", "%p2")
    } else if mb_slice.contains("store i64 %arg3,") {
        ("%arg3", "%arg2")
    } else {
        panic!("expected constructor's last parameter store in selected IR:\n{mb_slice}")
    };
    let from = format!("store i64 {last},");
    let to = format!("store i64 {previous},");
    let mut bad_sret_ir = ir.clone();
    bad_sret_ir.replace_range(mb_start..mb_end, &mb_slice.replacen(&from, &to, 1));
    let sret_reports = verify("bad-sret", &bad_sret_ir);
    assert!(sret_reports.iter().any(|(name, status)| name == "Main.make-big" && status == "disproved"),
        "tampering sret POD stored value must be DISPROVED: {sret_reports:#?}");

    // 4. Tamper DMA store offset (write at base+8 instead of base+4) -> MUST DISPROVE!
    let wt_range = function_range("write-two");
    let (wt_start, wt_end) = (wt_range.start, wt_range.end);
    let wt_slice = &ir[wt_start..wt_end];
    assert!(
        wt_slice.contains(", i64 4)"),
        "expected offset 4 in Main.write-two:\n{wt_slice}"
    );
    let mut bad_dma_ir = ir.clone();
    bad_dma_ir.replace_range(wt_start..wt_end, &wt_slice.replacen(", i64 4)", ", i64 8)", 1));
    let dma_reports = verify("bad-dma", &bad_dma_ir);
    assert!(dma_reports.iter().any(|(name, status)| name == "Main.write-two" && status == "disproved"),
        "tampering DMA raw-store offset must be DISPROVED: {dma_reports:#?}");
    let range = function_range("read-after-write");
    let body = &ir[range.clone()];
    assert!(body.contains(", i64 1)"), "expected byte-one load address:\n{body}");
    let mut bad_endian = ir.clone();
    bad_endian.replace_range(range, &body.replacen(", i64 1)", ", i64 2)", 1));
    let reports = verify("bad-read-after-write", &bad_endian);
    assert!(reports.iter().any(|(name, status)| name == "Main.read-after-write" && status == "disproved"),
        "mutated byte offset/read-after-write must be DISPROVED: {reports:#?}");
    let range = function_range("branch-store");
    let body = &ir[range.clone()];
    let branch = body.lines().find(|line| line.trim_start().starts_with("br i1 "))
        .expect("conditional store branch in selected IR");
    let parts: Vec<_> = branch.split(',').collect();
    assert_eq!(parts.len(), 3, "conditional branch shape");
    let swapped = format!("{},{},{}", parts[0], parts[2], parts[1]);
    let mut bad_branch = ir.clone();
    bad_branch.replace_range(range, &body.replacen(branch, &swapped, 1));
    let reports = verify("bad-branch-reachability", &bad_branch);
    assert!(reports.iter().any(|(name, status)| name == "Main.branch-store" && status == "disproved"),
        "mutated DMA branch reachability must be DISPROVED: {reports:#?}");
    // Re-reading instead of returning the snapshot is wrong when POD and DMA alias.
    let range = function_range("pod-snapshot");
    let mut lines: Vec<String> = ir[range.clone()].lines().map(str::to_owned).collect();
    let first_param = lines[0].split_once('(').unwrap().1.split(',').next().unwrap();
    assert!(first_param.trim_start().starts_with("ptr "), "Big32 must use the indirect ABI");
    let pod = first_param.split_whitespace().last().unwrap().to_owned();
    let returned = lines.iter().rposition(|line| line.trim_start().starts_with("ret i64 "))
        .expect("snapshot scalar return");
    lines[returned] = "ret i64 %tv.alias.after".to_string();
    lines.insert(returned, format!("%tv.alias.after = load i64, ptr {pod}, align 1"));
    let mut bad_alias = ir.clone();
    bad_alias.replace_range(range, &lines.join("\n"));
    let reports = verify("bad-indirect-pod-alias", &bad_alias);
    assert!(reports.iter().any(|(name, status)| name == "Main.pod-snapshot" && status == "disproved"),
        "POD/DMA aliasing must reject the post-store re-read: {reports:#?}");
    std::fs::remove_dir_all(&dir).expect("remove TV fixture");
        })
        .expect("spawn POD/DMA verification thread");
    handle.join().expect("POD/DMA verification thread panicked");
}

#[test]
fn tls_kernel_and_crypto_bv_decide_proofs_are_mutation_sensitive() {
    // Positive: import all verified modules (which executes every `by bv_decide` proof and
    // TLA+ model check on the shared `Crypto.Tls.Kernel`) and run leak-checked execution.
    let good = r#"
module Main where
  import Crypto.Tls.Kernel
  import Crypto.Tls
  import Crypto.ChaCha20Poly1305
  import Net.Tls.Fast
  import Net.Tls.Fast.Spec
  import Net.Quic.Varint
  import Net.Http.V2.Frame
  import Net.Http.WebSocket.Frame
  import Net.Aeron.Protocol
  import Data.Machine

  main :: Int
  main =
    let st0 = tls-record-state-established 0 0 in
    let st1 = tls-kernel-step-record st0 tls-evt-seal in
    let st2 = tls-kernel-step-record st1 tls-evt-tx-key-update in
    let st3 = tls-kernel-step-record st2 tls-evt-close in
    let st4 = tls-kernel-step-record st3 tls-evt-seal in
    let hdr = h2-frame-header-make 1234 1 5 42 in
    let hdr2 = h2-frame-header-unpack-u128 (h2-frame-header-pack-u128 hdr) in
    let sm = aeron-sm-header-make 1 2 3 64 4096 9876543210 in
    if eq-u8 (tls-rs-last-ok st1) 1
       && eq-u64 (tls-rs-tx-seq st1) 1
       && eq-u32 (tls-rs-tx-epoch st2) 1
       && eq-u64 (tls-rs-tx-seq st2) 0
       && eq-u8 (tls-rs-phase st3) tls-rec-phase-closed
       && eq-u8 (tls-rs-last-ok st4) 0
       && h2-frame-header-eq hdr hdr2
       && eq-i64 (aeron-sm-receiver-id sm) 9876543210
    then 0
    else 1
"#;
    build_and_run_leak_checked("tls-kernel-and-codecs", good, 0);

    // Negative 1: mutating the TLS record kernel to allow tx-seq wrap at 2^64-1 MUST fail `by bv_decide`.
    let bad_seq_wrap = r#"
module Main where
  import Crypto.Tls.Kernel
  import Data.Machine

  mutated-step :: TlsRecordState -> TlsRecordState
  mutated-step st =
    if eq-u8 st.rs-phase tls-rec-phase-established then
      TlsRecordState tls-rec-phase-established 1 0 st.rs-tx-epoch st.rs-rx-epoch 0 (wrapping-add-u64 st.rs-tx-seq 1) st.rs-rx-seq
    else
      TlsRecordState st.rs-phase 0 0 st.rs-tx-epoch st.rs-rx-epoch 0 st.rs-tx-seq st.rs-rx-seq

  proof mutated-never-wraps ::
    (st :: TlsRecordState) ->
    (h :: Eq (tls-rs-tx-seq st) tls-kernel-max-seq) ->
    Eq (tls-rs-last-ok (mutated-step st)) 0
  proof mutated-never-wraps st h = by bv_decide

  main :: Int
  main = 0
"#;
    let err = check_project("bad-tls-seq-wrap", bad_seq_wrap)
        .expect_err("mutating TLS seq-wrap guard must be disproved by bv_decide");
    assert!(
        err.contains("bv_decide") || err.contains("disproved") || err.contains("counterexample") || err.contains("could not discharge"),
        "expected bv_decide disproof error, got: {err}"
    );

    // Negative 2: mutating the TLS handshake kernel to allow auth bypass (SH -> Established) MUST fail `by bv_decide`.
    let bad_auth_bypass = r#"
module Main where
  import Crypto.Tls.Kernel
  import Data.Machine

  mutated-client-hs :: U8 -> U8 -> U8
  mutated-client-hs phase mtype =
    if eq-u8 phase tls-cli-wait-sh then
      if eq-u8 mtype 2 then tls-cli-established else tls-cli-alert
    else tls-kernel-step-client-hs phase mtype

  proof mutated-requires-finished ::
    (phase :: U8) -> (mtype :: U8) ->
    (h1 :: Eq (ne-u8 phase tls-cli-established) True) ->
    (h2 :: Eq (mutated-client-hs phase mtype) tls-cli-established) ->
    Eq phase tls-cli-wait-fin && Eq mtype 20
  proof mutated-requires-finished phase mtype h1 h2 = by bv_decide

  main :: Int
  main = 0
"#;
    let err = check_project("bad-tls-auth-bypass", bad_auth_bypass)
        .expect_err("mutating TLS handshake to bypass Finished must be disproved by bv_decide");
    assert!(
        err.contains("bv_decide") || err.contains("disproved") || err.contains("counterexample") || err.contains("could not discharge"),
        "expected bv_decide disproof error, got: {err}"
    );

    // Negative 3: mutating AES MixColumns column rotation (`rotr 24` -> `rotr 16`) MUST break M^2 = P.
    let bad_aes_mix = r#"
module Main where
  import Data.Machine
  import Data.Wide

  good-xtime :: U128 -> U128
  good-xtime v =
    let doubled = simd-u8x16-add v v in
    let high = simd-u8x16-cmpgt v (simd-u8x16-splat 127) in
    bit-xor-u128 doubled (bit-and-u128 high (simd-u8x16-splat 27))

  good-prep :: U128 -> U128
  good-prep v =
    let r2 = simd-u32x4-rotr v 16 in
    bit-xor-u128 v (good-xtime (good-xtime (bit-xor-u128 v r2)))

  bad-mix-columns :: U128 -> U128
  bad-mix-columns v =
    let r1 = simd-u32x4-rotr v 8 in
    let r2 = simd-u32x4-rotr v 16 in
    let r3 = simd-u32x4-rotr v 16 in
    bit-xor-u128 (bit-xor-u128 (good-xtime (bit-xor-u128 v r1)) r1) (bit-xor-u128 r2 r3)

  proof bad-mix-square ::
    (v :: U128) ->
    Eq (bad-mix-columns (bad-mix-columns v)) (good-prep v)
  proof bad-mix-square v = by bv_decide

  main :: Int
  main = 0
"#;
    let err = check_project("bad-aes-mix", bad_aes_mix)
        .expect_err("mutating AES MixColumns rotation must break M^2 = P under bv_decide");
    assert!(
        err.contains("bv_decide") || err.contains("disproved") || err.contains("counterexample") || err.contains("could not discharge"),
        "expected bv_decide disproof error, got: {err}"
    );

    // Negative 4: mutating HTTP/2 frame header bit shift MUST break the wire roundtrip under bv_decide.
    let bad_h2_codec = r#"
module Main where
  import Net.Http.V2.Frame
  import Data.Machine
  import Data.Wide

  bad-pack :: H2FrameHeader -> U128
  bad-pack hdr =
    bit-xor-u128 (h2-frame-header-pack-u128 hdr) 1

  proof bad-h2-roundtrip ::
    (len :: U32) -> (ftype :: U8) -> (flags :: U8) -> (sid :: U32) ->
    Eq
      (h2-frame-header-eq
        (h2-frame-header-unpack-u128 (bad-pack (h2-frame-header-make len ftype flags sid)))
        (h2-frame-header-make len ftype flags sid))
      True
  proof bad-h2-roundtrip len ftype flags sid = by bv_decide

  main :: Int
  main = 0
"#;
    let err = check_project("bad-h2-codec", bad_h2_codec)
        .expect_err("mutating HTTP/2 wire header encoder must be disproved by bv_decide");
    assert!(
        err.contains("bv_decide") || err.contains("disproved") || err.contains("counterexample") || err.contains("could not discharge"),
        "expected bv_decide disproof error, got: {err}"
    );

    // Negative 5: mutating Poly1305 clamp mask (missing top-bit clear) MUST fail bv_decide.
    let bad_poly_clamp = r#"
module Main where
  import Data.Machine
  import Data.Wide

  bad-clamp-r0 :: U128 -> U64
  bad-clamp-r0 rk = bit-and-u64 (wrapping-u128-to-u64 rk) 0x1ffffffc0fffffff

  proof bad-poly-top :: (rk :: U128) -> Eq (bit-and-u64 (bad-clamp-r0 rk) 0xf0000000f0000000) 0
  proof bad-poly-top rk = by bv_decide

  main :: Int
  main = 0
"#;
    let err = check_project("bad-poly-clamp", bad_poly_clamp)
        .expect_err("mutating Poly1305 clamp mask must be disproved by bv_decide");
    assert!(
        err.contains("bv_decide") || err.contains("disproved") || err.contains("counterexample"),
        "expected bv_decide disproof error, got: {err}"
    );

    // Negative 6: mutating QUIC varint 4B prefix tag (`0x40000000` instead of `0x80000000`) MUST fail bv_decide.
    let bad_quic_varint = r#"
module Main where
  import Data.Machine

  bad-pack4b :: U64 -> U32
  bad-pack4b v = swap-bytes-u32 (bit-or-u32 1073741824 (wrapping-u64-to-u32 v))

  prefix-width :: U8 -> U32
  prefix-width first =
    let prefix = wrapping-shr-u8 first 6 in
    if eq-u8 prefix 0 then 1
    else if eq-u8 prefix 1 then 2
    else if eq-u8 prefix 2 then 4
    else 8

  proof bad-quic-tag :: (v :: U64) -> (h :: Eq (lt-u64 v 1073741824) True) -> Eq (prefix-width (wrapping-u32-to-u8 (bad-pack4b v))) 4
  proof bad-quic-tag v h = by bv_decide

  main :: Int
  main = 0
"#;
    let err = check_project("bad-quic-varint", bad_quic_varint)
        .expect_err("mutating QUIC varint 4B tag must be disproved by bv_decide");
    assert!(
        err.contains("bv_decide") || err.contains("disproved") || err.contains("counterexample"),
        "expected bv_decide disproof error, got: {err}"
    );

    // Negative 7: mutating WebSocket header pack shift (6 instead of 7) MUST fail bv_decide.
    let bad_ws_hdr = r#"
module Main where
  import Data.Machine

  bad-ws-pack-b0 :: U8 -> U8 -> U8
  bad-ws-pack-b0 fin opcode =
    bit-or-u8 (wrapping-shl-u8 (bit-and-u8 fin 1) 6) (bit-and-u8 opcode 15)

  proof bad-ws-fin :: (fin :: U8) -> (op :: U8) -> (h1 :: Eq (le-u8 fin 1) True) -> (h2 :: Eq (lt-u8 op 16) True) -> Eq (wrapping-shr-u8 (bad-ws-pack-b0 fin op) 7) fin
  proof bad-ws-fin fin op h1 h2 = by bv_decide

  main :: Int
  main = 0
"#;
    let err = check_project("bad-ws-hdr", bad_ws_hdr)
        .expect_err("mutating WebSocket header FIN shift must be disproved by bv_decide");
    assert!(
        err.contains("bv_decide") || err.contains("disproved") || err.contains("counterexample"),
        "expected bv_decide disproof error, got: {err}"
    );

    // Negative 8: mutating HKDF label framing shift (4 instead of 8, overlapping fields) MUST break injectivity.
    let bad_hkdf_hdr = r#"
module Main where
  import Data.Machine

  bad-hkdf-header :: U16 -> U8 -> U8 -> U32
  bad-hkdf-header out-len label-len ctx-len =
    bit-or-u32
      (wrapping-shl-u32 (u16-to-u32 out-len) 16)
      (bit-or-u32 (wrapping-shl-u32 (u8-to-u32 label-len) 4) (u8-to-u32 ctx-len))

  proof bad-hkdf-inj ::
    (l1 :: U16) -> (n1 :: U8) -> (c1 :: U8) ->
    (l2 :: U16) -> (n2 :: U8) -> (c2 :: U8) ->
    (h :: Eq (bad-hkdf-header l1 n1 c1) (bad-hkdf-header l2 n2 c2)) ->
    Eq l1 l2 && Eq n1 n2 && Eq c1 c2
  proof bad-hkdf-inj l1 n1 c1 l2 n2 c2 h = by bv_decide

  main :: Int
  main = 0
"#;
    let err = check_project("bad-hkdf-hdr", bad_hkdf_hdr)
        .expect_err("mutating HKDF label framing shift must break injectivity under bv_decide");
    assert!(
        err.contains("bv_decide") || err.contains("disproved") || err.contains("counterexample"),
        "expected bv_decide disproof error, got: {err}"
    );
}

// Extract the declarations under test from the shipped implementation rather
// than maintaining a second, potentially drifting crypto/codec model here.
fn implementation_declaration(source: &str, name: &str) -> String {
    let lines: Vec<_> = source.lines().collect();
    let signature = format!("  {name} ::");
    let proof = format!("  proof {name} ::");
    let record = format!("  record {name} where");
    let declaration = lines.iter().position(|line| {
        line.starts_with(&signature) || line.starts_with(&proof) || *line == record
    }).unwrap_or_else(|| panic!("missing live declaration {name}"));
    // Layout attributes belong to the live declaration, not to a test model.
    let mut start = declaration;
    while start > 0 && (lines[start - 1].starts_with("  #[") || lines[start - 1].starts_with("  --")) {
        start -= 1;
    }
    let equation = format!("  {name} ");
    let proof_equation = format!("  proof {name} ");
    let end = (declaration + 1..lines.len()).find(|&index| {
        let line = lines[index];
        line.starts_with("  ")
            && line.as_bytes().get(2).is_some_and(|byte| !byte.is_ascii_whitespace())
            && !line.starts_with("  --")
            && !line.starts_with(&equation)
            && !line.starts_with(&proof_equation)
    }).unwrap_or(lines.len());
    format!("{}\n", lines[start..end].join("\n"))
}

#[test]
fn live_crypto_and_wire_proof_declarations_reject_implementation_mutations() {
    let tls = include_str!("../prelude/net/tls/fast.cinch");
    let poly = include_str!("../prelude/crypto/chacha20-poly1305.cinch");
    let quic = include_str!("../prelude/net/quic/varint.cinch");
    let ws = include_str!("../prelude/net/http/web-socket/frame.cinch");
    let hkdf = include_str!("../prelude/crypto/tls.cinch");
    let cases: &[(&str, &str, &[&str], &str, &str)] = &[
        ("nonce", tls, &["tls-fast-nonce-xor-seq", "tls-fast-nonce-injective"],
            "bit-xor-u64 iv-hi (swap-bytes-u64 seq)", "bit-xor-u64 iv-hi 0"),
        ("chacha", tls, &["ChaChaQR", "chacha-half-qr1", "chacha-inv-half-qr1", "chacha-half-qr1-inv"],
            "(bit-xor-u32 s.qr-b c1) 12", "(bit-xor-u32 s.qr-b c1) 11"),
        ("poly1305", poly, &["clamp-r0", "clamp-r1", "poly-s1", "poly1305-clamp-invariants"],
            "1152921487695413247", "0xffffffffffffffff"),
        ("quic", quic, &["quic-varint-prefix-width", "quic-varint-pack4b", "quic-varint-unpack4b", "quic-varint-roundtrip4b"],
            "0x80000000", "0x40000000"),
        ("websocket", ws, &["ws-pack-b0", "ws-pack-b1", "ws-unpack-fin", "ws-unpack-rsv", "ws-unpack-opcode", "ws-unpack-masked", "ws-unpack-len7", "ws-header-bytes-roundtrip"],
            "(bit-and-u8 fin 1) 7", "(bit-and-u8 fin 1) 6"),
        ("hkdf", hkdf, &["tls-hkdf-label-header-u32", "tls-hkdf-label-header-injective"],
            "(u8-to-u32 label-len) 8", "(u8-to-u32 label-len) 4"),
    ];
    for &(tag, source, names, from, to) in cases {
        let mut fixture = String::from("module Main where\n  import Data.Machine\n  import Data.Wide\n");
        for name in names {
            fixture.push_str(&implementation_declaration(source, name));
        }
        fixture.push_str("  main :: Int\n  main = 0\n");
        check_project(&format!("live-{tag}"), &fixture)
            .unwrap_or_else(|error| panic!("live {tag} proof must pass before mutation:\n{error}"));
        assert_eq!(fixture.matches(from).count(), 1, "{tag}: exact mutation site");
        let mutated = fixture.replacen(from, to, 1);
        let error = check_project(&format!("live-{tag}-mutated"), &mutated)
            .expect_err("mutating the live implementation must invalidate its attached proof");
        assert!(
            error.contains("disproved") || error.contains("counterexample"),
            "{tag}: expected an actual proof disproof, not a parse/type/import error:\n{error}"
        );
    }
}
