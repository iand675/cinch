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
  real-abi-layouts = Proof.search "decide"

  main :: Int
  main = 0
"#;
    build_and_run_leak_checked("native-abi-layouts", good, 0);

    // Negative 1: wrong SizeOf must be statically rejected.
    let bad_size = r#"
module Main where
  import Net.Tls.Ktls

  proof wrong-ktls-size :: SizeOf Tls12CryptoInfoAesGcm128 == 32
  wrong-ktls-size = Proof.search "decide"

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
  wrong-aeron-offset = Proof.search "decide"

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
  unknown-aeron-field = Proof.search "decide"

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
    for module in [
        "Net.Aeron.Protocol",
        "Net.Quic.Varint",
        "Net.Http.V2.Frame",
        "Net.Http.WebSocket.Frame",
        "Net.Tls.Fast",
    ] {
        let rc = cinch::prim_verify::cli_verify_codegen(&[format!("--module={module}")]);
        assert_eq!(
            rc, 0,
            "cinch verify-codegen --module={module} must prove SemGraph(Core) ⊑ SemGraph(LLVM) with 0 disproved"
        );
    }
}
