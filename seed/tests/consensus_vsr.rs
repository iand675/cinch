//! Integration tests for Wave 6 `Consensus.Vsr` (`Consensus.Vsr.Protocol`,
//! `Consensus.Vsr.Replica`, and Formal Model M12 `VsrMachine` in
//! `Consensus.Vsr.Spec`):
//!
//!   1. Stdlib manifest registration (`seed/prelude/.cinchpkg`), canonical
//!      documentation, exact 64-byte `VsrHeader` POD ABI layout, `#[no-alloc]`
//!      hot-path interface verification, and `#[profile("jpl")]` cleanliness
//!      check on `Consensus.Vsr.Protocol` / core replica helpers.
//!   2. Exhaustive compile-time formal verification of **M12 `VsrMachine`** and
//!      `AbstractReplicatedLog` under `CINCH_MODEL_FAIL_ON_CAPPED=1` via both
//!      `common::drive_with_profile_opts` and `cinch model inspect --json`
//!      (`capped: false`, `0 violations`, `< 5s`).
//!   3. VSR protocol unit & view-change torture suite: 3-node & 5-node normal
//!      replication, `RequestPrepare` gap repair, primary isolation triggering
//!      full view change (`StartViewChange` -> `DoViewChange` -> `StartView`),
//!      uncommitted suffix truncation/override by higher-`normal_view` log,
//!      LRAT-verified CRC32C tamper rejection, and `Store.Wal.Engine` crash
//!      recovery + cluster rejoin.
//!   4. **10,000,000-Tick Deterministic Chaos Simulation (10,000 seeds x 1,000
//!      ticks)** over 3-replica VSR clusters with asymmetric network partitions,
//!      15% packet drop, 15% packet reorder, random primary crashes, and
//!      periodic healing -> asserts 0 Agreement violations, 0 Prefix Stability
//!      violations, 0 View Monotonicity violations, 100% liveness commit
//!      recovery after heal, and `CINCH_RC_DEBUG=1 CINCH_LEAK_CHECK=1`
//!      (`leaked=0`).
//!   5. Steady-state 50,000 `Prepare` / `PrepareOk` / `Commit` replication
//!      cycles asserting `allocs == 0`, `atomic_rc == 0`, and `leaked=0`.
//!
//! Routed through `common::drive_with_profile` / `common::drive_with_profile_opts` /
//! `common::check_interfaces` / `common::build_executable` so the exact same
//! suite runs against both the Rust seed and the Stage 3 self-hosted compiler.

mod common;

use cinch::check::StageMode;
use cinch::core::TargetProfile;
use cinch::driver::{DriverOptions, Mode, Package};
use cinch::lsp::{parse_json, Json};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

const VSR_PROTOCOL: &str = include_str!("../prelude/Consensus/Vsr/Protocol.cinch");
const VSR_REPLICA: &str = include_str!("../prelude/Consensus/Vsr/Replica.cinch");
const VSR_SPEC: &str = include_str!("../prelude/Consensus/Vsr/Spec.cinch");
const STDLIB_PKG: &str = include_str!("../prelude/.cinchpkg");

fn fresh_dir(tag: &str) -> PathBuf {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "cinch-consensus-vsr-{tag}-{}-{n}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn build_and_run_leak_checked(tag: &str, src: &str, expected_code: i32) -> (String, String) {
    let dir = fresh_dir(tag);
    std::fs::write(dir.join("Main.cinch"), src).expect("write Main.cinch");
    let exe = common::build_executable(&dir, "Main.cinch", &format!("consensus-vsr-{tag}"))
        .unwrap_or_else(|e| panic!("{tag}: build failed:\n{e}"));

    let out = Command::new(&exe)
        .env("CINCH_RC_DEBUG", "1")
        .env("CINCH_LEAK_CHECK", "1")
        .env("CINCH_HEAP_LIMIT", "1024M")
        .output()
        .expect("run built binary");
    let stdout = String::from_utf8_lossy(&out.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&out.stderr).into_owned();
    let _ = std::fs::remove_dir_all(&dir);

    assert_eq!(
        out.status.code(),
        Some(expected_code),
        "{tag}: expected exit {expected_code}, got {:?}\nstdout:\n{stdout}\nstderr:\n{stderr}",
        out.status.code()
    );
    assert!(
        stderr.contains("cinch-leak: live=0 immortal=0 leaked=0"),
        "{tag}: expected clean leak report (`leaked=0`), got stderr:\n{stderr}"
    );
    (stdout, stderr)
}

// =========================================================================
// 1. Manifest Registration, 64B ABI, Docs, #[no-alloc], & #[profile("jpl")]
// =========================================================================

#[test]
fn consensus_vsr_manifest_abi_no_alloc_and_jpl_cleanliness() {
    let pkg = Package::parse(STDLIB_PKG).expect("parse seed/prelude/.cinchpkg");
    for (name, rel_path) in [
        ("Consensus.Vsr.Protocol", "Consensus/Vsr/Protocol.cinch"),
        ("Consensus.Vsr.Replica", "Consensus/Vsr/Replica.cinch"),
        ("Consensus.Vsr.Spec", "Consensus/Vsr/Spec.cinch"),
    ] {
        let entry = pkg
            .modules
            .iter()
            .find(|m| m.name == name)
            .unwrap_or_else(|| panic!("{name} missing from seed/prelude/.cinchpkg modules"));
        assert_eq!(entry.path, rel_path);
        assert!(
            pkg.order.iter().any(|m| m == name),
            "{name} missing from seed/prelude/.cinchpkg order"
        );
    }

    let pos = |name: &str| {
        pkg.order
            .iter()
            .position(|m| m == name)
            .unwrap_or_else(|| panic!("{name} missing from order"))
    };
    assert!(pos("Engine.Simd.Crc32c") < pos("Consensus.Vsr.Protocol"));
    assert!(pos("Consensus.Vsr.Protocol") < pos("Consensus.Vsr.Replica"));
    assert!(pos("Store.Wal.Engine") < pos("Consensus.Vsr.Replica"));

    common::assert_documented("Consensus.Vsr.Protocol", VSR_PROTOCOL);
    common::assert_documented("Consensus.Vsr.Replica", VSR_REPLICA);
    common::assert_documented("Consensus.Vsr.Spec", VSR_SPEC);

    // 1. Check exact 64B VsrHeader ABI layout & #[no-alloc] facts via interfaces.
    let dir = common::project(
        "consensus-vsr-abi-no-alloc",
        &[
            ("Consensus.Vsr.Protocol.cinch", VSR_PROTOCOL),
            ("Consensus.Vsr.Replica.cinch", VSR_REPLICA),
            (
                "Main.cinch",
                r#"
module Main where
  import Data.Machine
  import Consensus.Vsr.Protocol
  import Consensus.Vsr.Replica

  #[no-alloc]
  probe-protocol :: I64 -> I64 ->{MVar} U32
  probe-protocol wire pl =
    let q = vsr-quorum-size 5 in
    let p = vsr-primary-for-view 7 5 in
    let pc = vsr-popcount-u32 0x15 in
    let hdr = vsr-header-make vsr-kind-prepare 42 p 7 1 0 7 16 0 in
    let n = vsr-encode-msg-raw wire 256 hdr pl 16 in
    let st = vsr-validate-msg-raw wire n in
    let dec = vsr-decode-msg-raw wire n in
    wrapping-add-u32 (wrapping-add-u32 q pc) (wrapping-add-u32 st (if vsr-header-is-valid dec then n else 0))

  #[no-alloc]
  probe-replica :: VsrReplica -> I64 -> U32 -> U64 ->{MVar} U32
  probe-replica rep buf len tick =
    let _op = vsr-replica-on-client-op rep buf len in
    let _tk = vsr-replica-on-tick rep tick in
    let out = vsr-replica-poll-outbox rep buf 256 in
    let _rx = vsr-replica-on-msg rep buf out.out-len tick in
    out.out-len

  main :: Int
  main =
    if eq-u32 (vsr-quorum-size 3) 2
      && eq-u32 (vsr-quorum-size 5) 3
      && eq-u32 (vsr-primary-for-view 5 3) 2
      && eq-u32 (vsr-popcount-u32 0x00FF0F05) 14
    then 0 else 1
"#,
            ),
        ],
    );

    let ifaces = common::check_interfaces(&dir, "Main.cinch")
        .expect("Consensus.Vsr.{Protocol,Replica} must pass interface & #[no-alloc] checks");

    let iface_of = |name: &str| {
        ifaces
            .iter()
            .find(|i| i.module == name)
            .unwrap_or_else(|| panic!("missing interface for {name}"))
    };
    fn layout_of<'a>(
        iface: &'a cinch::interface::Iface,
        name: &str,
    ) -> &'a cinch::interface::AbiLayout {
        iface
            .layouts
            .iter()
            .find(|l| l.name == name)
            .unwrap_or_else(|| panic!("missing layout for {name} in {}", iface.module))
    }
    let assert_no_alloc = |iface: &cinch::interface::Iface, fn_name: &str| {
        let entry = iface
            .assertions
            .iter()
            .find(|a| a.name == fn_name)
            .unwrap_or_else(|| panic!("missing assertion for {}.{}", iface.module, fn_name));
        assert!(
            entry.facts.iter().any(|f| f == "no-alloc"),
            "expected no-alloc fact on {}.{}, got {:?}",
            iface.module,
            fn_name,
            entry.facts
        );
    };

    let proto = iface_of("Consensus.Vsr.Protocol");
    let repl = iface_of("Consensus.Vsr.Replica");
    let main_i = iface_of("Main");

    // Exact 64-byte VsrHeader ABI layout
    assert_eq!(layout_of(proto, "VsrHeader").size, 64);

    for f in [
        "vsr-quorum-size",
        "vsr-f-size",
        "vsr-primary-for-view",
        "vsr-popcount-u32",
        "vsr-replica-bit",
        "vsr-header-make",
        "vsr-header-is-valid",
        "vsr-compute-crc-raw",
        "vsr-encode-msg-raw",
        "vsr-validate-msg-raw",
        "vsr-decode-msg-raw",
    ] {
        assert_no_alloc(proto, f);
    }

    for f in [
        "vsr-replica-reset",
        "vsr-replica-on-client-op",
        "vsr-replica-on-msg",
        "vsr-replica-on-tick",
        "vsr-replica-poll-outbox",
        "vsr-replica-view",
        "vsr-replica-commit-num",
        "vsr-replica-op-num",
    ] {
        assert_no_alloc(repl, f);
    }

    assert_no_alloc(main_i, "probe-protocol");
    assert_no_alloc(main_i, "probe-replica");
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);

    // 2. #[profile("jpl")] cleanliness check: a JPL-profiled module importing
    //    Consensus.Vsr.Protocol and Consensus.Vsr.Replica passes all 10 JPL rules
    //    (0 alloc, bounded recursion, complexity <= 10, lines <= 60, assert-min=2,
    //    no-raw-ptr, no-macros, deny-warnings).
    let jpl_dir = fresh_dir("jpl-profile");
    let jpl_src = r#"
#[profile("jpl")]
module Main where
  import Data.Machine
  import Data.Nat
  import Consensus.Vsr.Protocol
  import Consensus.Vsr.Replica

  vsr-jpl-quorum-check :: Nat -> U32 -> U64 -> U32
  vsr-jpl-quorum-check n-nat mask view =
    case decide (n-nat < 33) of
      Yes _ -> case decide (0 < n-nat) of
        Yes _ ->
          let n32 = wrapping-i64-to-u32 (nat-to-i64 n-nat) in
          let q = vsr-quorum-size n32 in
          let p = vsr-primary-for-view view n32 in
          let votes = vsr-popcount-u32 mask in
          if ge-u32 votes q then p else n32
        No _ -> 0
      No _ -> 0

  vsr-jpl-step-replica :: VsrReplica -> I64 -> U32 -> U64 -> Nat ->{MVar} U32
  vsr-jpl-step-replica rep buf len tick guard-n =
    case decide (guard-n < 100) of
      Yes _ -> case decide (0 < guard-n) of
        Yes _ ->
          let _op = vsr-replica-on-client-op rep buf len in
          let _tk = vsr-replica-on-tick rep tick in
          let out = vsr-replica-poll-outbox rep buf 256 in
          vsr-replica-on-msg rep buf out.out-len tick
        No _ -> vsr-step-ignored
      No _ -> vsr-step-ignored

  main :: Int
  main =
    let n = (3 :: Nat) in
    case decide (n < 33) of
      Yes _ -> case decide (0 < n) of
        Yes _ ->
          let p = vsr-jpl-quorum-check n 0x3 4 in
          if eq-u32 p 1 then 0 else 1
        No _ -> 2
      No _ -> 3
"#;
    std::fs::write(jpl_dir.join("Main.cinch"), jpl_src).expect("write JPL Main.cinch");
    common::drive_with_profile(
        Mode::Check,
        StageMode::Refresh,
        &jpl_dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
    )
    .expect("Consensus.Vsr.{Protocol,Replica} must compose cleanly under #[profile(\"jpl\")]");
    let manifest =
        std::fs::read_to_string(jpl_dir.join("build/Main.manifest.json")).expect("read JPL manifest");
    assert!(
        manifest.contains("\"attribute\":\"jpl alloc=none\""),
        "expected JPL safety assertions in manifest:\n{manifest}"
    );
    assert!(
        manifest.contains("\"attribute\":\"jpl complexity<=10\""),
        "expected JPL complexity assertion in manifest:\n{manifest}"
    );
    assert!(
        manifest.contains("\"attribute\":\"jpl no-raw-ptr\""),
        "expected JPL no-raw-ptr assertion in manifest:\n{manifest}"
    );
    let _ = std::fs::remove_dir_all(&jpl_dir);
}

// =========================================================================
// 2. Formal Model M12 `VsrMachine` + `AbstractReplicatedLog` (< 5s, uncapped)
// =========================================================================

#[test]
fn vsr_machine_m12_formal_model_verifies_uncapped_with_zero_violations() {
    let main_src = r#"
module Main where
  import Consensus.Vsr.Spec

  main :: Int
  main =
    if vsr-invariants vsr-init then 0 else 1
"#;

    let dir = common::project(
        "vsr-machine-m12-check",
        &[
            ("Consensus.Vsr.Spec.cinch", VSR_SPEC),
            ("Main.cinch", main_src),
        ],
    );

    // 1. Strict uncapped check via driver (works identically on Rust seed & Stage 3).
    let mut strict_opts = DriverOptions::default();
    strict_opts.model_fail_on_capped = true;
    common::drive_with_profile_opts(
        Mode::Check,
        StageMode::Refresh,
        &dir,
        "Main.cinch",
        None,
        &TargetProfile::native(),
        &strict_opts,
    )
    .expect("M12 VsrMachine strict uncapped check via driver");

    let manifest = std::fs::read_to_string(dir.join("build/Main.manifest.json"))
        .expect("read build/Main.manifest.json");
    for expected in [
        "\"contract\":\"vsrSafety\"",
        "\"contract\":\"prefixStability\"",
        "\"contract\":\"viewMonotonic\"",
        "\"contract\":\"quorumNormalStable\"",
        "\"contract\":\"viewChangeConverges\"",
        "\"contract\":\"proposedOpCommits\"",
        "refines VsrMachine AbstractReplicatedLog",
        "0 violations",
    ] {
        assert!(
            manifest.contains(expected),
            "expected {expected} in manifest:\n{manifest}"
        );
    }
    assert!(
        !manifest.contains("CAPPED"),
        "M12 VsrMachine must not be capped:\n{manifest}"
    );

    // 2. CLI `cinch model inspect --json` under `CINCH_MODEL_FAIL_ON_CAPPED=1` (< 5s).
    let bin = env!("CARGO_BIN_EXE_cinch");
    let spec_path = dir.join("Consensus.Vsr.Spec.cinch");
    let spec_str = spec_path.to_string_lossy().to_string();

    let t0 = Instant::now();
    let inspect_out = Command::new(bin)
        .args([
            "model",
            "inspect",
            &spec_str,
            "VsrMachine",
            "--json",
            "--model-fail-on-capped",
        ])
        .env("CINCH_MODEL_FAIL_ON_CAPPED", "1")
        .output()
        .expect("run cinch model inspect VsrMachine --json");
    let elapsed = t0.elapsed();
    assert!(
        inspect_out.status.success(),
        "cinch model inspect VsrMachine failed:\nstderr:\n{}",
        String::from_utf8_lossy(&inspect_out.stderr)
    );

    let json_text = String::from_utf8(inspect_out.stdout).expect("UTF-8 inspect JSON");
    let parsed = parse_json(&json_text).expect("parse VsrMachine inspect JSON");
    let report = match parsed.as_arr() {
        Some(arr) => arr
            .iter()
            .find(|m| m.get("name").and_then(Json::as_str) == Some("VsrMachine"))
            .unwrap_or_else(|| panic!("VsrMachine missing from inspect JSON: {json_text}")),
        None => &parsed,
    };
    assert_eq!(
        report.get("capped"),
        Some(&Json::Bool(false)),
        "VsrMachine must be uncapped: {json_text}"
    );
    let state_count = report
        .get("state_count")
        .and_then(Json::as_num)
        .expect("state_count number") as usize;
    let edge_count = report
        .get("edge_count")
        .and_then(Json::as_num)
        .expect("edge_count number") as usize;
    let diameter = report
        .get("diameter")
        .and_then(Json::as_num)
        .expect("diameter number") as usize;
    eprintln!(
        "M12 VsrMachine verified in {:.3}s: state_count={state_count}, edge_count={edge_count}, diameter={diameter}, capped=false",
        elapsed.as_secs_f64()
    );
    let budget_secs = if cfg!(debug_assertions) { 10.0 } else { 5.0 };
    assert!(
        elapsed.as_secs_f64() < budget_secs,
        "M12 VsrMachine verification exceeded {budget_secs}s budget: {:.3}s",
        elapsed.as_secs_f64()
    );
    assert!(
        state_count >= 50 && state_count < 65536,
        "unexpected VsrMachine state_count={state_count}: {json_text}"
    );
    let contracts = report
        .get("contracts")
        .and_then(Json::as_arr)
        .expect("contracts array");
    assert!(contracts.len() >= 6, "expected >= 6 contracts: {json_text}");
    for c in contracts {
        assert_eq!(
            c.get("passed"),
            Some(&Json::Bool(true)),
            "contract failed: {c:?}"
        );
    }
    let refinements = report
        .get("refinements")
        .and_then(Json::as_arr)
        .expect("refinements array");
    assert_eq!(refinements.len(), 1, "expected 1 refinement: {json_text}");
    assert_eq!(
        refinements[0].get("passed"),
        Some(&Json::Bool(true)),
        "refinement failed: {json_text}"
    );

    common::cleanup(&dir);
}

// =========================================================================
// 3. VSR Protocol Unit & View-Change Torture Suite (3-node, 5-node, Repair,
//    Isolation VC, Suffix Truncation, CRC32C Tamper, & WAL Crash Recovery)
// =========================================================================

#[test]
fn consensus_vsr_unit_view_change_torture_tamper_and_wal_recovery() {
    let src = r#"
module Main where
  import Data.Bool
  import Data.Machine
  import Data.Option
  import Data.Result
  import Engine.Sim
  import Engine.Sim.Faults
  import Engine.Types
  import Prim.Atomic
  import Store.Wal.Engine
  import Store.Wal.Format
  import Consensus.Vsr.Protocol
  import Consensus.Vsr.Replica

  -- Fill 16-byte deterministic command payload keyed by tag
  fill-cmd :: I64 -> U64 ->{MVar} Unit
  fill-cmd dst tag =
    let _0 = raw-store-u64 dst (bit-xor-u64 tag 0x565352434D443031) in
    raw-store-u64 (wrapping-add-i64 dst 8) (wrapping-mul-u64 (wrapping-add-u64 tag 1) 0x9E3779B97F4A7C15)

  -- Deliver all outbox messages of `src` to replicas in a 3-node cluster, skipping `isolated` (3 = none)
  pump-one3 :: VsrReplica -> VsrReplica -> VsrReplica -> VsrReplica -> U32 -> I64 -> U64 -> U32 ->{MVar} U32
  pump-one3 src r0 r1 r2 isolated wire now lim =
    if eq-u32 lim 0 then 0
    else
      let m = vsr-replica-poll-outbox src wire 8192 in
      if eq-u8 m.out-ok 0 then 0
      else
        let src-id = vsr-replica-id src in
        let blocked = eq-u32 src-id isolated || eq-u32 m.out-dest isolated in
        let _d = (
          if blocked then vsr-step-ignored
          else if eq-u32 m.out-dest 0 then vsr-replica-on-msg r0 wire m.out-len now
          else if eq-u32 m.out-dest 1 then vsr-replica-on-msg r1 wire m.out-len now
          else vsr-replica-on-msg r2 wire m.out-len now) in
        wrapping-add-u32 1 (pump-one3 src r0 r1 r2 isolated wire now (wrapping-sub-u32 lim 1))

  drain3 :: VsrReplica -> VsrReplica -> VsrReplica -> U32 -> I64 -> U64 -> U32 ->{MVar} Unit
  drain3 r0 r1 r2 isolated wire now rounds =
    if eq-u32 rounds 0 then ()
    else
      let n0 = pump-one3 r0 r0 r1 r2 isolated wire now 32 in
      let n1 = pump-one3 r1 r0 r1 r2 isolated wire now 32 in
      let n2 = pump-one3 r2 r0 r1 r2 isolated wire now 32 in
      if eq-u32 (wrapping-add-u32 (wrapping-add-u32 n0 n1) n2) 0 then ()
      else drain3 r0 r1 r2 isolated wire now (wrapping-sub-u32 rounds 1)

  -- Deliver all outbox messages in a 5-node cluster, skipping `iso0` and `iso1` (5 = none)
  pump-one5 :: VsrReplica -> VsrReplica -> VsrReplica -> VsrReplica -> VsrReplica -> VsrReplica -> U32 -> U32 -> I64 -> U64 -> U32 ->{MVar} U32
  pump-one5 src r0 r1 r2 r3 r4 iso0 iso1 wire now lim =
    if eq-u32 lim 0 then 0
    else
      let m = vsr-replica-poll-outbox src wire 8192 in
      if eq-u8 m.out-ok 0 then 0
      else
        let sid = vsr-replica-id src in
        let blocked = eq-u32 sid iso0 || eq-u32 sid iso1 || eq-u32 m.out-dest iso0 || eq-u32 m.out-dest iso1 in
        let _d = (
          if blocked then vsr-step-ignored
          else if eq-u32 m.out-dest 0 then vsr-replica-on-msg r0 wire m.out-len now
          else if eq-u32 m.out-dest 1 then vsr-replica-on-msg r1 wire m.out-len now
          else if eq-u32 m.out-dest 2 then vsr-replica-on-msg r2 wire m.out-len now
          else if eq-u32 m.out-dest 3 then vsr-replica-on-msg r3 wire m.out-len now
          else vsr-replica-on-msg r4 wire m.out-len now) in
        wrapping-add-u32 1 (pump-one5 src r0 r1 r2 r3 r4 iso0 iso1 wire now (wrapping-sub-u32 lim 1))

  drain5 :: VsrReplica -> VsrReplica -> VsrReplica -> VsrReplica -> VsrReplica -> U32 -> U32 -> I64 -> U64 -> U32 ->{MVar} Unit
  drain5 r0 r1 r2 r3 r4 iso0 iso1 wire now rounds =
    if eq-u32 rounds 0 then ()
    else
      let n0 = pump-one5 r0 r0 r1 r2 r3 r4 iso0 iso1 wire now 32 in
      let n1 = pump-one5 r1 r0 r1 r2 r3 r4 iso0 iso1 wire now 32 in
      let n2 = pump-one5 r2 r0 r1 r2 r3 r4 iso0 iso1 wire now 32 in
      let n3 = pump-one5 r3 r0 r1 r2 r3 r4 iso0 iso1 wire now 32 in
      let n4 = pump-one5 r4 r0 r1 r2 r3 r4 iso0 iso1 wire now 32 in
      if eq-u32 (wrapping-add-u32 (wrapping-add-u32 (wrapping-add-u32 n0 n1) (wrapping-add-u32 n2 n3)) n4) 0 then ()
      else drain5 r0 r1 r2 r3 r4 iso0 iso1 wire now (wrapping-sub-u32 rounds 1)

  -- 1. Wire CRC32C tamper, bad magic, bad version, bad kind, and truncation rejection
  test-wire-tamper :: I64 -> I64 ->{MVar} Int
  test-wire-tamper wire cmd =
    let _f = fill-cmd cmd 101 in
    let h0 = vsr-header-make vsr-kind-prepare 77 0 3 12 10 3 16 0xCAFE in
    let wlen = vsr-encode-msg-raw wire 8192 h0 cmd 16 in
    if ne-u32 wlen 80 then 10
    else if ne-u32 (vsr-validate-msg-raw wire wlen) vsr-decode-ok then 11
    else
      let dec = vsr-decode-msg-raw wire wlen in
      if not (vsr-header-is-valid dec) || ne-u64 dec.vsr-view 3 || ne-u64 dec.vsr-op 12 || ne-u64 dec.vsr-commit 10 then 12
      else
        -- Flip 1 bit in payload (+70) -> bad CRC
        let b70 = raw-load-u8 (wrapping-add-i64 wire 70) in
        let _t1 = raw-store-u8 (wrapping-add-i64 wire 70) (bit-xor-u8 b70 0x08) in
        let r-pl = vsr-validate-msg-raw wire wlen in
        let d-pl = vsr-decode-msg-raw wire wlen in
        let _u1 = raw-store-u8 (wrapping-add-i64 wire 70) b70 in
        -- Flip 1 bit in header view (+16) -> bad CRC
        let b16 = raw-load-u8 (wrapping-add-i64 wire 16) in
        let _t2 = raw-store-u8 (wrapping-add-i64 wire 16) (bit-xor-u8 b16 0x01) in
        let r-hd = vsr-validate-msg-raw wire wlen in
        let _u2 = raw-store-u8 (wrapping-add-i64 wire 16) b16 in
        -- Bad magic (+0)
        let m0 = raw-load-u32 wire in
        let _t3 = raw-store-u32 wire 0xDEADBEEF in
        let r-mg = vsr-validate-msg-raw wire wlen in
        let _u3 = raw-store-u32 wire m0 in
        -- Bad version (+4)
        let v4 = raw-load-u8 (wrapping-add-i64 wire 4) in
        let _t4 = raw-store-u8 (wrapping-add-i64 wire 4) 99 in
        let r-vr = vsr-validate-msg-raw wire wlen in
        let _u4 = raw-store-u8 (wrapping-add-i64 wire 4) v4 in
        -- Bad kind (+5)
        let k5 = raw-load-u8 (wrapping-add-i64 wire 5) in
        let _t5 = raw-store-u8 (wrapping-add-i64 wire 5) 42 in
        let r-kd = vsr-validate-msg-raw wire wlen in
        let _u5 = raw-store-u8 (wrapping-add-i64 wire 5) k5 in
        -- Truncated
        let r-tr = vsr-validate-msg-raw wire 60 in
        if ne-u32 r-pl vsr-decode-bad-crc || vsr-header-is-valid d-pl then 13
        else if ne-u32 r-hd vsr-decode-bad-crc then 14
        else if ne-u32 r-mg vsr-decode-bad-magic then 15
        else if ne-u32 r-vr vsr-decode-bad-version then 16
        else if ne-u32 r-kd vsr-decode-bad-kind then 17
        else if ne-u32 r-tr vsr-decode-truncated then 18
        else 0

  -- 2. 3-node normal replication, gap repair (RequestPrepare), primary isolation
  --    view change, and uncommitted suffix truncation/override by higher normal_view!
  test-three-node-torture :: I64 -> I64 ->{IO, MVar} Int
  test-three-node-torture wire cmd =
    let r0 = vsr-replica-new 0 3 7 64 in
    let r1 = vsr-replica-new 1 3 7 64 in
    let r2 = vsr-replica-new 2 3 7 64 in
    let _to0 = vsr-replica-set-timeouts r0 4 10 10 in
    let _to1 = vsr-replica-set-timeouts r1 4 10 10 in
    let _to2 = vsr-replica-set-timeouts r2 4 10 10 in

    -- A. Normal commit of op 1 across all 3 replicas
    let _c1 = fill-cmd cmd 1001 in
    let op1 = vsr-replica-on-client-op r0 cmd 16 in
    let _d1 = drain3 r0 r1 r2 3 wire 1 16 in
    let h1 = vsr-replica-log-entry-hash r0 1 in

    -- B. Gap repair test: propose op 2 & op 3, DROP Prepare(op=2) to r2, deliver Prepare(op=3) to r2!
    let _c2 = fill-cmd cmd 1002 in
    let op2 = vsr-replica-on-client-op r0 cmd 16 in
    -- Pop r0's two Prepare(2) messages: deliver to r1, DROP to r2!
    let m-a = vsr-replica-poll-outbox r0 wire 8192 in
    let _da = if eq-u32 m-a.out-dest 1 then vsr-replica-on-msg r1 wire m-a.out-len 2 else vsr-step-ignored in
    let m-b = vsr-replica-poll-outbox r0 wire 8192 in
    let _db = if eq-u32 m-b.out-dest 1 then vsr-replica-on-msg r1 wire m-b.out-len 2 else vsr-step-ignored in
    -- Now propose op 3 and drain normally -> r2 gets Prepare(3) with op_num=1 -> emits RequestPrepare(2) -> repairs op 2 -> commits 1..3!
    let _c3 = fill-cmd cmd 1003 in
    let op3 = vsr-replica-on-client-op r0 cmd 16 in
    let _d2 = drain3 r0 r1 r2 3 wire 3 32 in
    -- Feed one heartbeat tick on r0 so r2 also receives op 3 after repairing op 2
    let _tk = vsr-replica-on-tick r0 8 in
    let _d3 = drain3 r0 r1 r2 3 wire 8 32 in
    let ok-gap = (eq-u64 op1 1 && eq-u64 op2 2 && eq-u64 op3 3
      && eq-u64 (vsr-replica-commit-num r0) 3
      && eq-u64 (vsr-replica-commit-num r1) 3
      && eq-u64 (vsr-replica-commit-num r2) 3
      && gt-u64 (vsr-replica-repair-reqs r2) 0
      && eq-u64 (vsr-replica-log-entry-hash r2 1) h1
      && eq-u64 (vsr-replica-log-entry-hash r2 2) (vsr-replica-log-entry-hash r0 2)
      && eq-u64 (vsr-replica-log-entry-hash r2 3) (vsr-replica-log-entry-hash r0 3)) in

    -- C. Uncommitted suffix truncation & override by higher normal_view!
    -- Isolate r0 (old primary) BEFORE proposing stale op 4 ("STALE_V0") on r0!
    let _cs = fill-cmd cmd 99999 in
    let stale-op = vsr-replica-on-client-op r0 cmd 16 in
    let stale-hash = vsr-replica-log-entry-hash r0 4 in
    -- Drain with r0 isolated (r0's Prepare(4) is dropped; r1 & r2 never see it!)
    let _d4 = drain3 r0 r1 r2 0 wire 10 16 in
    -- Advance ticks on r1 & r2 past election_timeout (10) -> View Change to view 1 (r1 becomes primary!)
    let _t1 = vsr-replica-on-tick r1 25 in
    let _t2 = vsr-replica-on-tick r2 25 in
    let _d5 = drain3 r0 r1 r2 0 wire 25 32 in
    -- Now r1 is Normal primary in view 1 (normal_view=1, op_num=3, commit_num=3).
    -- Propose & commit authoritative op 4 ("AUTH_V1") on {r1, r2}!
    let _ca = fill-cmd cmd 44444 in
    let auth-op = vsr-replica-on-client-op r1 cmd 16 in
    let auth-hash = vsr-replica-log-entry-hash r1 4 in
    let _d6 = drain3 r0 r1 r2 0 wire 26 32 in
    -- Now HEAL r0! Send heartbeat tick on r1 -> r0 sees Commit(v=1) -> requests Recovery -> receives StartView(v=1) -> TRUNCATES stale-hash and installs auth-hash!
    let _th = vsr-replica-on-tick r1 32 in
    let _d7 = drain3 r0 r1 r2 3 wire 32 32 in
    -- Also feed a CRC-tampered message to r0 and confirm bad-crc-count increments!
    let hbad = vsr-header-make vsr-kind-ping 7 1 1 0 0 1 0 0 in
    let blen = vsr-encode-msg-raw wire 8192 hbad 0 0 in
    let orig = raw-load-u8 (wrapping-add-i64 wire 20) in
    let _fl = raw-store-u8 (wrapping-add-i64 wire 20) (bit-xor-u8 orig 0x40) in
    let bad-res = vsr-replica-on-msg r0 wire blen 33 in

    let ok-vc = (eq-u64 stale-op 4 && eq-u64 auth-op 4 && ne-u64 stale-hash auth-hash
      && eq-u64 (vsr-replica-view r0) 1 && eq-u64 (vsr-replica-view r1) 1 && eq-u64 (vsr-replica-view r2) 1
      && eq-u8 (vsr-replica-status r0) vsr-status-normal
      && eq-u64 (vsr-replica-commit-num r0) 4 && eq-u64 (vsr-replica-commit-num r1) 4 && eq-u64 (vsr-replica-commit-num r2) 4
      && eq-u64 (vsr-replica-log-entry-hash r0 4) auth-hash
      && eq-u64 (vsr-replica-log-entry-hash r2 4) auth-hash
      && eq-u32 bad-res vsr-step-bad-msg && eq-u64 (vsr-replica-bad-crc-count r0) 1) in

    let _x0 = vsr-replica-destroy r0 in
    let _x1 = vsr-replica-destroy r1 in
    let _x2 = vsr-replica-destroy r2 in
    if not ok-gap then 20
    else if not ok-vc then 21
    else 0

  -- 3. 5-node cluster (quorum = 3, f = 2): commit with 2 nodes isolated, then double view change!
  test-five-node-cluster :: I64 -> I64 ->{IO, MVar} Int
  test-five-node-cluster wire cmd =
    let r0 = vsr-replica-new 0 5 9 64 in
    let r1 = vsr-replica-new 1 5 9 64 in
    let r2 = vsr-replica-new 2 5 9 64 in
    let r3 = vsr-replica-new 3 5 9 64 in
    let r4 = vsr-replica-new 4 5 9 64 in
    let _s0 = vsr-replica-set-timeouts r0 3 10 10 in
    let _s1 = vsr-replica-set-timeouts r1 3 10 10 in
    let _s2 = vsr-replica-set-timeouts r2 3 10 10 in
    let _s3 = vsr-replica-set-timeouts r3 3 10 10 in
    let _s4 = vsr-replica-set-timeouts r4 3 10 10 in

    -- Propose 2 ops with nodes 3 & 4 isolated (quorum {0,1,2} = 3 succeeds!)
    let _c1 = fill-cmd cmd 501 in
    let _o1 = vsr-replica-on-client-op r0 cmd 16 in
    let _c2 = fill-cmd cmd 502 in
    let _o2 = vsr-replica-on-client-op r0 cmd 16 in
    let _d1 = drain5 r0 r1 r2 r3 r4 3 4 wire 1 32 in
    let h1 = vsr-replica-log-entry-hash r0 1 in
    let h2 = vsr-replica-log-entry-hash r0 2 in
    let ok-q3 = (eq-u64 (vsr-replica-commit-num r0) 2
      && eq-u64 (vsr-replica-commit-num r1) 2
      && eq-u64 (vsr-replica-commit-num r2) 2
      && eq-u64 (vsr-replica-commit-num r3) 0) in

    -- Now isolate BOTH view-0 primary (r0) AND view-1 primary (r1), and heal r3 & r4!
    -- Quorum {r2, r3, r4} must escalate view 0 -> view 1 (r1 dead) -> view 2 (r2 primary!)
    -- preserving h1 and h2 from r2!
    let _t1 = vsr-replica-on-tick r2 20 in
    let _t2 = vsr-replica-on-tick r3 20 in
    let _t3 = vsr-replica-on-tick r4 20 in
    let _d2 = drain5 r0 r1 r2 r3 r4 0 1 wire 20 32 in
    -- Escalate past vc_timeout (10) because r1 is down -> view 2 (r2 is primary!)
    let _t4 = vsr-replica-on-tick r2 35 in
    let _t5 = vsr-replica-on-tick r3 35 in
    let _t6 = vsr-replica-on-tick r4 35 in
    let _d3 = drain5 r0 r1 r2 r3 r4 0 1 wire 35 48 in
    -- Propose op 3 on new primary r2 in view 2!
    let _c3 = fill-cmd cmd 503 in
    let o3 = vsr-replica-on-client-op r2 cmd 16 in
    let _d4 = drain5 r0 r1 r2 r3 r4 0 1 wire 36 48 in
    let ok-five-vc = (eq-u64 o3 3
      && eq-u64 (vsr-replica-view r2) 2 && eq-u64 (vsr-replica-view r3) 2 && eq-u64 (vsr-replica-view r4) 2
      && eq-u64 (vsr-replica-commit-num r2) 3 && eq-u64 (vsr-replica-commit-num r3) 3 && eq-u64 (vsr-replica-commit-num r4) 3
      && eq-u64 (vsr-replica-log-entry-hash r4 1) h1
      && eq-u64 (vsr-replica-log-entry-hash r4 2) h2
      && eq-u64 (vsr-replica-log-entry-hash r4 3) (vsr-replica-log-entry-hash r2 3)) in

    let _x0 = vsr-replica-destroy r0 in
    let _x1 = vsr-replica-destroy r1 in
    let _x2 = vsr-replica-destroy r2 in
    let _x3 = vsr-replica-destroy r3 in
    let _x4 = vsr-replica-destroy r4 in
    if not ok-q3 then 30
    else if not ok-five-vc then 31
    else 0

  -- 4. Durable Store.Wal.Engine persistence, torn-tail power-loss crash, WAL recovery, & cluster rejoin
  test-wal-crash-recovery :: forall (r :: Region). I64 -> I64 ->{IO, IO r, MVar, Mut r} Int
  test-wal-crash-recovery wire cmd =
    let w = sim-world-new 0x56535257414C01 faults-clean in
    let fd = sim-disk-open w 512 64 in
    let ops = wal-sim-disk-ops w 512 64 in
    case wal-engine-new fd 32768 8192 1 of
      None -> 40
      Some wal ->
        let e0 = wal-init-segment ops wal in
        if not (io-error-is-ok e0) then
          let _ = wal-engine-destroy wal in 41
        else
          let r0 = vsr-replica-new 0 3 11 64 in
          let r1 = vsr-replica-new 1 3 11 64 in
          let r2 = vsr-replica-new 2 3 11 64 in
          -- Commit ops 1 & 2 across cluster and persist both to r2's WAL
          let _c1 = fill-cmd cmd 8001 in
          let _o1 = vsr-replica-on-client-op r0 cmd 16 in
          let _c2 = fill-cmd cmd 8002 in
          let _o2 = vsr-replica-on-client-op r0 cmd 16 in
          let _d1 = drain3 r0 r1 r2 3 wire 1 32 in
          let p1 = vsr-replica-persist-op ops wal r2 1 in
          let p2 = vsr-replica-persist-op ops wal r2 2 in
          let h1 = vsr-replica-log-entry-hash r2 1 in
          let h2 = vsr-replica-log-entry-hash r2 2 in
          -- Crash r2! Wipe its RAM state and power-loss crash its virtual disk
          let _cr-disk = sim-disk-crash-power-loss! w fd in
          let _cr-ram = vsr-replica-crash-and-reset r2 in
          -- While r2 is down, {r0, r1} commit op 3!
          let _c3 = fill-cmd cmd 8003 in
          let _o3 = vsr-replica-on-client-op r0 cmd 16 in
          let _d2 = drain3 r0 r1 r2 2 wire 5 32 in
          let h3 = vsr-replica-log-entry-hash r0 3 in
          -- Recover r2 from WAL -> restores ops 1 & 2 byte-exact!
          let rec-res = vsr-replica-recover-from-wal ops wal fd r2 in
          let wal-ok = (case (p1, p2, rec-res) of
            (Ok l1, Ok l2, Ok rep) ->
              eq-u64 l1 1 && eq-u64 l2 2 && eq-u64 rep.rec-durable-lsn 2
                && eq-u64 (vsr-replica-op-num r2) 2
                && eq-u64 (vsr-replica-log-entry-hash r2 1) h1
                && eq-u64 (vsr-replica-log-entry-hash r2 2) h2
            _ -> False) in
          -- Now r2 enters Recovering and rejoins live cluster -> learns op 3 via StartView!
          let _er = vsr-replica-enter-recovering r2 10 in
          let _d3 = drain3 r0 r1 r2 3 wire 10 32 in
          let rejoin-ok = (eq-u8 (vsr-replica-status r2) vsr-status-normal
            && eq-u64 (vsr-replica-commit-num r2) 3
            && eq-u64 (vsr-replica-log-entry-hash r2 3) h3) in
          let _x0 = vsr-replica-destroy r0 in
          let _x1 = vsr-replica-destroy r1 in
          let _x2 = vsr-replica-destroy r2 in
          let _xw = wal-engine-destroy wal in
          if not wal-ok then 42
          else if not rejoin-ok then 43
          else 0

  main :: forall (r :: Region). Unit ->{IO, IO r, MVar, Mut r} Int
  main _ =
    let dma = engine-dma-alloc 16384 4096 in
    if eq-u64 dma 0 then 99
    else
      let wire = wrapping-u64-to-i64 dma in
      let cmd = wrapping-add-i64 wire 8192 in
      let rc1 = test-wire-tamper wire cmd in
      let rc2 = if rc1 == 0 then test-three-node-torture wire cmd else rc1 in
      let rc3 = if rc2 == 0 then test-five-node-cluster wire cmd else rc2 in
      let rc4 = if rc3 == 0 then test-wal-crash-recovery wire cmd else rc3 in
      let _f = engine-dma-free dma 16384 in
      rc4
"#;
    build_and_run_leak_checked("unit-torture-wal", src, 0);
}

// =========================================================================
// 4. 10,000,000-Tick Deterministic Chaos Simulation (10,000 seeds x 1,000 ticks)
// =========================================================================

#[test]
fn consensus_vsr_10m_tick_deterministic_chaos_simulation() {
    let src = r#"
module Main where
  import Data.Bool
  import Data.Bytes
  import Data.Machine
  import Data.Nat
  import Data.String
  import Effect.Io
  import Text.Show
  import Engine.Sim.Faults
  import Engine.Types
  import Prim.Atomic
  import Consensus.Vsr.Protocol
  import Consensus.Vsr.Replica

  -- Flat DMA in-flight network packet ring (64 slots x 8192 bytes = 512 KiB):
  --   +0  : active     :: U32  (0 = free, 1 = in-flight)
  --   +4  : src        :: U32
  --   +8  : dst        :: U32
  --   +12 : len        :: U32
  --   +16 : deliver-tk :: U64
  --   +24 : wire-bytes :: [U8; 8168]

  #[inline(always)]
  #[no-alloc]
  net-slot-addr :: I64 -> U32 -> I64
  net-slot-addr base idx = wrapping-add-i64 base (wrapping-shl-i64 (u32-to-i64 idx) 13)

  #[no-alloc]
  net-clear :: I64 -> U32 ->{MVar} Unit
  net-clear base i =
    if ge-u32 i 64 then ()
    else
      let _ = raw-store-u32 (net-slot-addr base i) 0 in
      net-clear base (wrapping-add-u32 i 1)

  #[no-alloc]
  net-find-free :: I64 -> U32 ->{MVar} U32
  net-find-free base i =
    if ge-u32 i 64 then 64
    else if eq-u32 (raw-load-u32 (net-slot-addr base i)) 0 then i
    else net-find-free base (wrapping-add-u32 i 1)

  #[no-alloc]
  net-enqueue :: I64 -> U32 -> U32 -> I64 -> U32 -> U64 ->{MVar} Unit
  net-enqueue base src dst wire len deliver-tk =
    if gt-u32 len 8168 then ()
    else
      let idx = net-find-free base 0 in
      if ge-u32 idx 64 then ()
      else
        let s = net-slot-addr base idx in
        let _0 = raw-store-u32 s 1 in
        let _1 = raw-store-u32 (wrapping-add-i64 s 4) src in
        let _2 = raw-store-u32 (wrapping-add-i64 s 8) dst in
        let _3 = raw-store-u32 (wrapping-add-i64 s 12) len in
        let _4 = raw-store-u64 (wrapping-add-i64 s 16) deliver-tk in
        vsr-copy-dma (wrapping-add-i64 s 24) wire len

  -- Fast deterministic xorshift64* PRNG (zero-alloc)
  #[inline(always)]
  #[no-alloc]
  rng-next :: U64 -> U64
  rng-next s0 =
    let s1 = bit-xor-u64 s0 (wrapping-shr-u64 s0 12) in
    let s2 = bit-xor-u64 s1 (wrapping-shl-u64 s1 25) in
    let s3 = bit-xor-u64 s2 (wrapping-shr-u64 s2 27) in
    wrapping-mul-u64 s3 0x2545F4914F6CDD1D

  -- Asymmetric partition link check for 3x3 bitmask (bit src*3 + dst)
  #[inline(always)]
  #[no-alloc]
  link-blocked :: U32 -> U32 -> U32 -> Bool
  link-blocked pmask src dst =
    let sh = wrapping-add-u32 (wrapping-mul-u32 src 3) dst in
    ne-u32 (bit-and-u32 pmask (wrapping-shl-u32 1 sh)) 0

  -- Internal #[no-alloc] boolean combinators
  #[inline(always)]
  #[no-alloc]
  na-and :: Bool -> Bool -> Bool
  na-and a b = if a then b else eq-u32 0 1

  #[inline(always)]
  #[no-alloc]
  na-or :: Bool -> Bool -> Bool
  na-or a b = if a then eq-u32 0 0 else b

  -- Drain replica outbox into chaos network (applying partition, 15% drop, 15% reorder)
  #[no-alloc]
  drain-outbox-chaos
    :: VsrReplica -> I64 -> I64 -> U32 -> U32 -> U32 -> U64 -> U64 -> U32 ->{MVar} U64
  drain-outbox-chaos rep net-base wire pmask crashed chaos-on tick rng lim =
    if eq-u32 lim 0 then rng
    else
      let m = vsr-replica-poll-outbox rep wire 8168 in
      if eq-u8 m.out-ok 0 then rng
      else
        let src = vsr-replica-id rep in
        let dst = m.out-dest in
        if eq-u32 src crashed then drain-outbox-chaos rep net-base wire pmask crashed chaos-on tick rng (wrapping-sub-u32 lim 1)
        else if na-and (ne-u32 chaos-on 0) (link-blocked pmask src dst) then
          drain-outbox-chaos rep net-base wire pmask crashed chaos-on tick rng (wrapping-sub-u32 lim 1)
        else
          let r1 = rng-next rng in
          let roll = wrapping-u64-to-u32 (rem-u64 r1 100) in
          -- 15% packet drop when chaos active
          if na-and (ne-u32 chaos-on 0) (lt-u32 roll 15) then
            drain-outbox-chaos rep net-base wire pmask crashed chaos-on tick r1 (wrapping-sub-u32 lim 1)
          else
            -- 15% packet reorder (delay 2..6 ticks vs normal 1 tick)
            let delay = (
              if na-and (ne-u32 chaos-on 0) (lt-u32 roll 30) then
                wrapping-add-u64 2 (rem-u64 (wrapping-shr-u64 r1 16) 5)
              else 1) in
            let _enq = net-enqueue net-base src dst wire m.out-len (wrapping-add-u64 tick delay) in
            drain-outbox-chaos rep net-base wire pmask crashed chaos-on tick r1 (wrapping-sub-u32 lim 1)

  -- Deliver all due in-flight packets at `tick`
  #[no-alloc]
  deliver-due :: I64 -> VsrReplica -> VsrReplica -> VsrReplica -> U32 -> U32 -> U64 -> U32 ->{MVar} Unit
  deliver-due net-base r0 r1 r2 pmask crashed tick i =
    if ge-u32 i 64 then ()
    else
      let s = net-slot-addr net-base i in
      let act = raw-load-u32 s in
      let _step = (
        if eq-u32 act 1 then
          let dtk = raw-load-u64 (wrapping-add-i64 s 16) in
          if le-u64 dtk tick then
            let _clr = raw-store-u32 s 0 in
            let src = raw-load-u32 (wrapping-add-i64 s 4) in
            let dst = raw-load-u32 (wrapping-add-i64 s 8) in
            let len = raw-load-u32 (wrapping-add-i64 s 12) in
            let wptr = wrapping-add-i64 s 24 in
            if eq-u32 dst crashed then ()
            else if link-blocked pmask src dst then ()
            else if eq-u32 dst 0 then let _ = vsr-replica-on-msg r0 wptr len tick in ()
            else if eq-u32 dst 1 then let _ = vsr-replica-on-msg r1 wptr len tick in ()
            else let _ = vsr-replica-on-msg r2 wptr len tick in ()
          else ()
        else ()) in
      deliver-due net-base r0 r1 r2 pmask crashed tick (wrapping-add-u32 i 1)

  -- Check Agreement & Prefix Stability against per-seed committed-hash table `hist-base` (256 x U64)
  #[no-alloc]
  check-rep-commits :: VsrReplica -> I64 -> U64 -> U64 ->{MVar} U32
  check-rep-commits rep hist-base op limit =
    if gt-u64 op limit then 0
    else if gt-u64 op 255 then 0
    else
      let h = vsr-replica-log-entry-hash rep op in
      if eq-u64 h 0 then 11
      else
        let hslot = wrapping-add-i64 hist-base (wrapping-shl-i64 (wrapping-u64-to-i64 op) 3) in
        let prev = raw-load-u64 hslot in
        if eq-u64 prev 0 then
          let _s = raw-store-u64 hslot h in
          check-rep-commits rep hist-base (wrapping-add-u64 op 1) limit
        else if ne-u64 prev h then 12
        else check-rep-commits rep hist-base (wrapping-add-u64 op 1) limit

  -- Run 1,000 ticks for one deterministic seed!
  --   * Ticks 1..750 : Full chaos (asymmetric partitions, 15% drop, 15% reorder, primary crashes & periodic heals, continuous client proposals)
  --   * Ticks 751..1000: Heal window (0% drop, all links healed, all 3 replicas up -> verify 100% liveness commit recovery!)
  #[no-alloc]
  run-seed-ticks
    :: VsrReplica -> VsrReplica -> VsrReplica -> I64 -> I64 -> I64
    -> U64 -> U64 -> U64 -> U64 -> U64 -> U64 -> U64 -> U64 -> U64
    -> U32 -> U32 -> U64 -> U64 ->{MVar} U32
  run-seed-ticks r0 r1 r2 net-base hist-base scratch seed tick rng pv0 pv1 pv2 pc0 pc1 pc2 pmask crashed next-tag heal-op =
    if gt-u64 tick 1000 then
      -- End-of-seed liveness check: all 3 replicas must agree on view & commit >= heal-op!
      let c0 = vsr-replica-commit-num r0 in
      let c1 = vsr-replica-commit-num r1 in
      let c2 = vsr-replica-commit-num r2 in
      let ok-q = na-and (ge-u64 c0 heal-op) (na-and (ge-u64 c1 heal-op) (ge-u64 c2 heal-op)) in
      if eq-u64 heal-op 0 then 30
      else if ok-q then 0
      else 31
    else
      let in-chaos = le-u64 tick 750 in
      let chaos-flag = if in-chaos then (1 :: U32) else (0 :: U32) in
      let r1-rng = rng-next rng in
      -- Update fault regime every 40 ticks during chaos; heal cleanly at tick 751
      let next-pmask = (
        if eq-u64 tick 751 then 0
        else if na-and in-chaos (eq-u64 (rem-u64 tick 40) 0) then
          let mode = rem-u64 r1-rng 5 in
          if eq-u64 mode 0 then 0 -- Periodic full heal!
          else if eq-u64 mode 1 then 0x066 -- Isolate node 0 asymmetrically/bidirectionally
          else if eq-u64 mode 2 then 0x0AA -- Isolate node 1
          else if eq-u64 mode 3 then 0x150 -- Isolate node 2
          else wrapping-u64-to-u32 (bit-and-u64 (wrapping-shr-u64 r1-rng 8) 0x1FF) -- Random asymmetric links
        else pmask) in
      let next-crashed = (
        if eq-u64 tick 751 then 3
        else if na-and in-chaos (eq-u64 (rem-u64 tick 80) 20) then
          -- Crash current view's primary (or none): always leaves quorum of 2 up!
          let v0 = vsr-replica-view r0 in
          let p = vsr-primary-for-view v0 3 in
          if eq-u64 (rem-u64 (wrapping-shr-u64 r1-rng 4) 3) 0 then 3 else p
        else if na-and in-chaos (eq-u64 (rem-u64 tick 80) 60) then 3
        else crashed) in
      -- 1. Deliver due in-flight network packets
      let _del = deliver-due net-base r0 r1 r2 next-pmask next-crashed tick 0 in
      -- 2. Advance replica timers (on all non-crashed replicas)
      let _tk0 = if ne-u32 next-crashed 0 then vsr-replica-on-tick r0 tick else vsr-step-ok in
      let _tk1 = if ne-u32 next-crashed 1 then vsr-replica-on-tick r1 tick else vsr-step-ok in
      let _tk2 = if ne-u32 next-crashed 2 then vsr-replica-on-tick r2 tick else vsr-step-ok in
      -- 3. Propose client ops periodically during chaos (up to 160 ops) and once after heal (ticks 840..940)
      let want-prop = (
        na-or
          (na-and in-chaos (na-and (eq-u64 (rem-u64 tick 25) 5) (lt-u64 next-tag 160)))
          (na-and (ge-u64 tick 840) (eq-u64 heal-op 0))) in
      let prop-op = (
        if want-prop then
          let _wp = raw-store-u64 (wrapping-add-i64 scratch 8192) (bit-xor-u64 (wrapping-shl-u64 seed 16) next-tag) in
          let paddr = wrapping-add-i64 scratch 8192 in
          let a0 = if na-and (ne-u32 next-crashed 0) (lt-u64 (vsr-replica-op-num r0) 180) then vsr-replica-on-client-op r0 paddr 8 else 0 in
          if gt-u64 a0 0 then a0
          else
            let a1 = if na-and (ne-u32 next-crashed 1) (lt-u64 (vsr-replica-op-num r1) 180) then vsr-replica-on-client-op r1 paddr 8 else 0 in
            if gt-u64 a1 0 then a1
            else if na-and (ne-u32 next-crashed 2) (lt-u64 (vsr-replica-op-num r2) 180) then vsr-replica-on-client-op r2 paddr 8
            else 0
        else 0) in
      let next-tag2 = if gt-u64 prop-op 0 then wrapping-add-u64 next-tag 1 else next-tag in
      let next-heal-op = if na-and (eq-u64 heal-op 0) (na-and (ge-u64 tick 840) (gt-u64 prop-op 0)) then prop-op else heal-op in
      -- 4. Drain all replica outboxes into the chaos network
      let r2-rng = drain-outbox-chaos r0 net-base scratch next-pmask next-crashed chaos-flag tick r1-rng 32 in
      let r3-rng = drain-outbox-chaos r1 net-base scratch next-pmask next-crashed chaos-flag tick r2-rng 32 in
      let r4-rng = drain-outbox-chaos r2 net-base scratch next-pmask next-crashed chaos-flag tick r3-rng 32 in
      -- 5. Verify EVERY invariant on EVERY tick!
      --    (a) View Monotonicity: view never decreases on any replica
      let v0 = vsr-replica-view r0 in
      let v1 = vsr-replica-view r1 in
      let v2 = vsr-replica-view r2 in
      if na-or (lt-u64 v0 pv0) (na-or (lt-u64 v1 pv1) (lt-u64 v2 pv2)) then 20
      else
        -- (b) Commit Prefix Monotonicity & commit <= op_num
        let c0 = vsr-replica-commit-num r0 in
        let c1 = vsr-replica-commit-num r1 in
        let c2 = vsr-replica-commit-num r2 in
        if na-or (lt-u64 c0 pc0) (na-or (lt-u64 c1 pc1) (lt-u64 c2 pc2)) then 21
        else if na-or (gt-u64 c0 (vsr-replica-op-num r0)) (na-or (gt-u64 c1 (vsr-replica-op-num r1)) (gt-u64 c2 (vsr-replica-op-num r2))) then 22
        else
          -- (c) Agreement & Prefix Stability on newly committed entries!
          let e0 = if gt-u64 c0 pc0 then check-rep-commits r0 hist-base (wrapping-add-u64 pc0 1) c0 else 0 in
          let e1 = if na-and (eq-u32 e0 0) (gt-u64 c1 pc1) then check-rep-commits r1 hist-base (wrapping-add-u64 pc1 1) c1 else e0 in
          let e2 = if na-and (eq-u32 e1 0) (gt-u64 c2 pc2) then check-rep-commits r2 hist-base (wrapping-add-u64 pc2 1) c2 else e1 in
          if ne-u32 e2 0 then e2
          else run-seed-ticks r0 r1 r2 net-base hist-base scratch seed (wrapping-add-u64 tick 1) r4-rng v0 v1 v2 c0 c1 c2 next-pmask next-crashed next-tag2 next-heal-op

  #[no-alloc]
  run-all-seeds :: VsrReplica -> VsrReplica -> VsrReplica -> I64 -> I64 -> I64 -> U64 -> U64 -> U64 -> U64 ->{MVar} U64
  run-all-seeds r0 r1 r2 net-base hist-base scratch seed limit total-commits total-vcs =
    if gt-u64 seed limit then
      -- Pack `(total-commits << 32) | (total-vcs & 0xFFFFFFFF)` (0xFFFFFFFFFFFFFFFF on error)
      bit-or-u64 (wrapping-shl-u64 total-commits 32) (bit-and-u64 total-vcs 0xFFFFFFFF)
    else
      let _r0 = vsr-replica-reset r0 in
      let _r1 = vsr-replica-reset r1 in
      let _r2 = vsr-replica-reset r2 in
      let _nc = net-clear net-base 0 in
      let _hc = vsr-zero-dma hist-base 2048 in
      let rng0 = sim-mix-u64 (bit-xor-u64 seed 0x56535231304D544B) in
      let rc = run-seed-ticks r0 r1 r2 net-base hist-base scratch seed 1 rng0 0 0 0 0 0 0 0 3 1 0 in
      if ne-u32 rc 0 then wrapping-add-u64 0xFFFF000000000000 (u32-to-u64 rc)
      else
        let cm = vsr-replica-commit-num r0 in
        let vcs = wrapping-add-u64 (vsr-replica-vc-count r0) (wrapping-add-u64 (vsr-replica-vc-count r1) (vsr-replica-vc-count r2)) in
        run-all-seeds r0 r1 r2 net-base hist-base scratch (wrapping-add-u64 seed 1) limit (wrapping-add-u64 total-commits cm) (wrapping-add-u64 total-vcs vcs)

  main :: forall (r :: Region). Unit ->{IO, IO r, MVar} Int
  main _ =
    -- 512 KiB net ring + 2 KiB committed history + 16 KiB scratch = 540 KiB
    let dma = engine-dma-alloc 540672 4096 in
    if eq-u64 dma 0 then 99
    else
      let net-base = wrapping-u64-to-i64 dma in
      let hist-base = wrapping-add-i64 net-base 524288 in
      let scratch = wrapping-add-i64 hist-base 2048 in
      let r0 = vsr-replica-new 0 3 1 256 in
      let r1 = vsr-replica-new 1 3 1 256 in
      let r2 = vsr-replica-new 2 3 1 256 in
      let _t0 = vsr-replica-set-timeouts r0 5 18 14 in
      let _t1 = vsr-replica-set-timeouts r1 5 18 14 in
      let _t2 = vsr-replica-set-timeouts r2 5 18 14 in
      let packed = run-all-seeds r0 r1 r2 net-base hist-base scratch 1 10000 0 0 in
      let _x0 = vsr-replica-destroy r0 in
      let _x1 = vsr-replica-destroy r1 in
      let _x2 = vsr-replica-destroy r2 in
      let _fd = engine-dma-free dma 540672 in
      if ge-u64 packed 0xFFFF000000000000 then
        int-from-i64 (wrapping-u64-to-i64 (bit-and-u64 packed 0xFFFF))
      else
        let commits = wrapping-shr-u64 packed 32 in
        let vcs = bit-and-u64 packed 0xFFFFFFFF in
        let line = string-concat "VSR_10M_CHAOS_OK commits=" (string-concat (show (u32-to-nat (wrapping-u64-to-u32 commits))) (string-concat " view_changes=" (string-concat (show (u32-to-nat (wrapping-u64-to-u32 vcs))) "\n"))) in
        let _p = (with (io = newIO ()) in ioWrite (string-to-bytes line)) in
        if gt-u64 commits 10000 && gt-u64 vcs 1000 then 0 else 98
"#;

    let t0 = Instant::now();
    let (stdout, _stderr) = build_and_run_leak_checked("chaos-10m-ticks", src, 0);
    let elapsed = t0.elapsed();
    eprintln!(
        "10,000,000-tick VSR chaos simulation completed in {:.2}s: {}",
        elapsed.as_secs_f64(),
        stdout.trim()
    );
    assert!(
        stdout.contains("VSR_10M_CHAOS_OK"),
        "expected VSR_10M_CHAOS_OK in stdout, got:\n{stdout}"
    );
}

// =========================================================================
// 5. Steady-State 50,000 Prepare/PrepareOk/Commit Zero-Alloc Hot Loop
// =========================================================================

#[test]
fn consensus_vsr_50000_cycle_zero_alloc_hot_loop() {
    let src = r#"
module Main where
  import Data.Bool
  import Data.Machine
  import Engine.Types
  import Prim.Atomic
  import Consensus.Vsr.Protocol
  import Consensus.Vsr.Replica

  -- One full 3-node Prepare -> PrepareOk -> Commit replication cycle (`#[no-alloc]`)!
  #[no-alloc]
  drain-hot-one :: VsrReplica -> VsrReplica -> VsrReplica -> VsrReplica -> I64 -> U64 -> U32 ->{MVar} Unit
  drain-hot-one src r0 r1 r2 wire tick lim =
    if eq-u32 lim 0 then ()
    else
      let m = vsr-replica-poll-outbox src wire 256 in
      if eq-u8 m.out-ok 0 then ()
      else
        let _d = (
          if eq-u32 m.out-dest 0 then vsr-replica-on-msg r0 wire m.out-len tick
          else if eq-u32 m.out-dest 1 then vsr-replica-on-msg r1 wire m.out-len tick
          else vsr-replica-on-msg r2 wire m.out-len tick) in
        drain-hot-one src r0 r1 r2 wire tick (wrapping-sub-u32 lim 1)

  #[no-alloc]
  hot-cycle-loop :: VsrReplica -> VsrReplica -> VsrReplica -> I64 -> I64 -> U32 -> U32 ->{MVar} U32
  hot-cycle-loop r0 r1 r2 wire cmd i total =
    if ge-u32 i total then i
    else
      let tick = u32-to-u64 (wrapping-add-u32 i 1) in
      let _w = raw-store-u64 cmd tick in
      let op = vsr-replica-on-client-op r0 cmd 8 in
      -- 1. Primary sends Prepare to r1 & r2 -> r1 & r2 emit PrepareOk
      let _p0 = drain-hot-one r0 r0 r1 r2 wire tick 4 in
      -- 2. r1 & r2 send PrepareOk to r0 -> r0 reaches quorum and emits Commit
      let _p1 = drain-hot-one r1 r0 r1 r2 wire tick 4 in
      let _p2 = drain-hot-one r2 r0 r1 r2 wire tick 4 in
      -- 3. Primary sends Commit to r1 & r2
      let _p3 = drain-hot-one r0 r0 r1 r2 wire tick 4 in
      if ne-u64 (vsr-replica-commit-num r0) op then 0
      else if ne-u64 (vsr-replica-commit-num r1) op then 0
      else if ne-u64 (vsr-replica-commit-num r2) op then 0
      else hot-cycle-loop r0 r1 r2 wire cmd (wrapping-add-u32 i 1) total

  main :: forall (r :: Region). Unit ->{IO, IO r, MVar} Int
  main _ =
    let dma = engine-dma-alloc 4096 4096 in
    if eq-u64 dma 0 then 99
    else
      let wire = wrapping-u64-to-i64 dma in
      let cmd = wrapping-add-i64 wire 1024 in
      let r0 = vsr-replica-new 0 3 7 64 in
      let r1 = vsr-replica-new 1 3 7 64 in
      let r2 = vsr-replica-new 2 3 7 64 in
      -- Warm up 1 cycle, then reset per-thread alloc & atomic RC telemetry counters!
      let _wu = hot-cycle-loop r0 r1 r2 wire cmd 0 1 in
      let _rst = engine-thread-counters-reset () in
      let done = hot-cycle-loop r0 r1 r2 wire cmd 0 50000 in
      let allocs = engine-thread-alloc-count () in
      let atomic-rc = engine-thread-atomic-rc-count () in
      let c0 = vsr-replica-commit-num r0 in
      let c1 = vsr-replica-commit-num r1 in
      let c2 = vsr-replica-commit-num r2 in
      let _x0 = vsr-replica-destroy r0 in
      let _x1 = vsr-replica-destroy r1 in
      let _x2 = vsr-replica-destroy r2 in
      let _fd = engine-dma-free dma 4096 in
      if ne-u32 done 50000 then 1
      else if ne-u64 allocs 0 then 2
      else if ne-u64 atomic-rc 0 then 3
      else if ne-u64 c0 50001 || ne-u64 c1 50001 || ne-u64 c2 50001 then 4
      else 0
"#;
    build_and_run_leak_checked("50000-cycle-zero-alloc", src, 0);
}
