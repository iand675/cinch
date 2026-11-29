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
    for module in [
        "Crypto.Tls.Kernel",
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

#[test]
fn tls_kernel_and_crypto_bv_decide_proofs_are_mutation_sensitive() {
    // Positive: import all verified modules (which executes every `by bv_decide` proof and
    // TLA+ model check on the shared `Crypto.Tls.Kernel`) and run leak-checked execution.
    let good = r#"
module Main where
  import Crypto.Tls.Kernel
  import Crypto.Tls
  import Net.Tls.Fast
  import Net.Tls.Fast.Spec
  import Net.Http.V2.Frame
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
}
