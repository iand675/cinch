//! NIST P-384 (secp384r1) ECDH and ECDSA-SHA384 verified against Go 1.24 (`crypto/ecdh`,
//! `crypto/ecdsa`, `crypto/elliptic`) and an independent Python RFC 6979 reference:
//! key derivation, uncompressed/compressed SEC 1 encoding & decompression, ECDH shared
//! secret agreement, deterministic RFC 6979 and hedged ECDSA signing (raw 96-byte & DER),
//! verification of Go 1.24 DER signatures, tamper and malformed-input rejection, canonical
//! documentation, and ARM64/Wasm32/PowerPC64 big-endian lowering.
mod common;

/// Compile and run one batch of fixture rows; exit status 200 means every row passed.
fn run_batch(rows: &[String]) {
    let dir = common::project("p384", &[
        ("Crypto.Ecdsa.cinch", include_str!("../prelude/crypto/ecdsa.cinch")),
        ("Crypto.P256.cinch", include_str!("../prelude/crypto/p256.cinch")),
        ("Crypto.P384.cinch", include_str!("../prelude/crypto/p384.cinch")),
        ("Crypto.Hmac.cinch", include_str!("../prelude/crypto/hmac.cinch")),
        ("Crypto.ConstantTime.cinch", include_str!("../prelude/crypto/constant-time.cinch")),
        ("Text.Digest.cinch", include_str!("../prelude/text/digest.cinch")),
        ("Text.Sha512.cinch", include_str!("../prelude/text/sha512.cinch")),
        ("Data.Bytes.Build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("Data.Bytes.Word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("Text.Hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("Text.Binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("Main.cinch", &format!("{HELPERS}\n  -- | Every row in this batch.\n  main :: Int\n  main = first [{}] 0\n", rows.join(",\n    "))),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing row index in the batch; 200 means every row passed");
    common::cleanup(&dir);
}

/// P-384 keys, compressed/uncompressed encodings, ECDH, RFC 6979 signing, Go 1.24 DER verify, and error paths.
#[test]
fn p384_keys_ecdh_and_ecdsa_match_go_and_rfc6979() {
    let d1 = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f202122232425262728292a2b2c2d2e2f";
    let pub1 = "04e62a3a94e407b16bff82947b56a30380269da64a130371cb641501d9b90b226a93d2e8c059b26530f025bd8d83d55613cc96e994d700581e2d9785cb2974e5e0a0937e71f09c7b51178b40cadb28e1444e387b9c2b967add040b087157c39836";
    let comp1 = "02e62a3a94e407b16bff82947b56a30380269da64a130371cb641501d9b90b226a93d2e8c059b26530f025bd8d83d55613";
    let d2 = "fedcba98765432100123456789abcdef00112233445566778899aabbccddeeff11223344556677889900aabbccddeeff";
    let pub2 = "04c278de9fad9b9bd3f700e26faa29af354b781ad3707b1938c8367191b0e20685be3715b688941dcdf01d6215bfe9df4fe4c52f10e6491cf4db014828b2a73336956e0a9195a445540b648907443e92c570dd9f066f82ba8c512447a2b00b0cde";
    let comp2 = "02c278de9fad9b9bd3f700e26faa29af354b781ad3707b1938c8367191b0e20685be3715b688941dcdf01d6215bfe9df4f";
    let ss = "64b794d83655a0080e191c55c0ff1ce40ee61f47d21789a16fce2550c2f025980f5090268aa9760593c326a129c38e6c";
    let digest = "7cded111d82e5ab1f3f45dbdac827090606d6e183971503fd03cca45380914ef04180b980909907be78174aed18c4bcb";
    let go_der = "3065023077eeaf130b55234f157caa23570b4a19782b8f94bd1632285091a19f68d11fa6b0355f74062aac606817e20426b67427023100f69fcb99fab16e42141844b9743688e6077730c285f64dbf4197ed7bab88ffd56810b77de73dcb0cab676e99b6aae384";
    let rfc6979_rs = "ef5a1b878fb68753d5cb4c49ffcd9c3d016932d7e5c235421557c5c511f40dee07ad64391a231730fdff43507ced20487f4f72e28e47fe3899e1e283a57fd6af0f0aef6a9637e761fea956e541124a8235a2a801c884d3c0b921bdbdbd0e73f2";
    let rows = vec![
        format!("check-key \"{d1}\" \"{pub1}\" \"{comp1}\""),
        format!("check-key \"{d2}\" \"{pub2}\" \"{comp2}\""),
        format!("check-ecdh \"{d1}\" \"{pub2}\" \"{ss}\""),
        format!("check-ecdh \"{d2}\" \"{pub1}\" \"{ss}\""),
        format!("check-ecdsa \"{d1}\" \"{pub1}\" \"{digest}\" \"{rfc6979_rs}\" \"{go_der}\""),
        "check-errors ()".to_string(),
    ];
    run_batch(&rows);
}

/// The P-384 limb kernels lower cleanly for 64-bit ARM, WebAssembly, and big-endian PowerPC64.
#[test]
fn p384_kernels_compile_for_arm_wasm_and_big_endian_targets() {
    let directory = tempfile::tempdir().unwrap();
    for (triple, arch, endian) in [
        ("aarch64-unknown-linux-gnu", "aarch64", "little"),
        ("wasm32-unknown-unknown", "wasm32", "little"),
        ("powerpc64-unknown-linux-gnu", "powerpc64", "big"),
    ] {
        let profile = cinch::driver::target_profile(&cinch::driver::DriverOptions { target: Some(triple.into()), ..Default::default() })
            .unwrap_or_else(|_| {
                let mut profile = cinch::core::TargetProfile::native();
                profile.triple = triple.into();
                profile.arch = arch.into();
                profile.endian = endian.into();
                profile
            });
        let project = directory.path().join(arch);
        std::fs::create_dir_all(&project).unwrap();
        for (name, text) in [
            ("Crypto.Ecdsa", include_str!("../prelude/crypto/ecdsa.cinch")),
            ("Crypto.P256", include_str!("../prelude/crypto/p256.cinch")),
            ("Crypto.P384", include_str!("../prelude/crypto/p384.cinch")),
            ("Crypto.Hmac", include_str!("../prelude/crypto/hmac.cinch")),
            ("Crypto.ConstantTime", include_str!("../prelude/crypto/constant-time.cinch")),
            ("Text.Digest", include_str!("../prelude/text/digest.cinch")),
            ("Text.Sha512", include_str!("../prelude/text/sha512.cinch")),
            ("Data.Bytes.Build", include_str!("../prelude/data/bytes/build.cinch")),
            ("Data.Bytes.Word", include_str!("../prelude/data/bytes/word.cinch")),
        ] {
            std::fs::write(project.join(format!("{name}.cinch")), text).unwrap();
        }
        std::fs::write(
            project.join("Main.cinch"),
            "module Main where\n  import Crypto.P384\n  import Crypto.Ecdsa\n  -- | Reach the P-384 kernels.\n  main :: Int\n  main = let skb = bytes-new 48 in let w = bytes-set skb 47 7 in case p384-private-key skb of\n    Ok k -> (case ecdsa-p384-sign k (bytes-new 48) of Ok s -> (if ecdsa-p384-verify (p384-public-key-of k) (bytes-new 48) s then 0 else 3); Err e -> 1)\n    Err e -> 2\n",
        )
        .unwrap();
        let ir_path = project.join("program.ll");
        let entry = project.join("Main.cinch");
        let ir = std::thread::Builder::new()
            .stack_size(256 * 1024 * 1024)
            .spawn(move || {
                cinch::driver::driver_with_profile_opts(
                    cinch::driver::Mode::EmitIr,
                    cinch::check::StageMode::Refresh,
                    &entry,
                    Some(&ir_path),
                    &profile,
                    &cinch::driver::DriverOptions::default(),
                )
                .map(|_| std::fs::read_to_string(&ir_path).unwrap())
            })
            .unwrap()
            .join()
            .unwrap()
            .unwrap();
        assert!(ir.contains("mul i128"));
        let output = std::process::Command::new(std::env::var("CINCH_CLANG").unwrap_or_else(|_| "clang".into()))
            .args(["-target", triple, "-O2", "-c", "-x", "ir"])
            .arg(project.join("program.ll"))
            .arg("-o")
            .arg(project.join("program.o"))
            .output()
            .unwrap();
        assert!(output.status.success(), "{triple}: {}", String::from_utf8_lossy(&output.stderr));
    }
}

/// Every public and private declaration in Crypto.P384 has canonical documentation.
#[test]
fn p384_declarations_have_canonical_documentation() {
    common::assert_documented("Crypto.P384", include_str!("../prelude/crypto/p384.cinch"));
    common::assert_documented("Crypto.Ecdsa", include_str!("../prelude/crypto/ecdsa.cinch"));
}

/// Checked consumer helpers.
const HELPERS: &str = r#"-- | Reference P-384 consumers.
module Main where
  import Crypto.P384
  import Crypto.Ecdsa
  import Data.Bytes
  import Data.Bytes.Build
  import Data.List
  import Data.Nat
  import Data.Result
  import Data.String
  import Text.Hex

  -- | Decode bytes from hex.
  b :: String -> Bytes
  b text = case hex-decode text of Ok v -> v; Err e -> bytes-new 0

  -- | Flip the low bit of byte idx in a fresh copy of src.
  flip-byte :: Bytes -> Nat -> Bytes
  flip-byte src idx =
    let n = bytes-len src in
    let out = bytes-new n in
    let copied = bytes-copy-range out src 0 0 n in
    if idx < n then
      let cur = bytes-get out idx in
      let next = if cur < 128 then cur + 128 else cur - 128 in
      if next < 256 then let w = bytes-set out idx next in out else out
    else out

  -- | Check key derivation, uncompressed & compressed encoding, and compressed decompression roundtrip.
  check-key :: String -> String -> String -> Bool
  check-key d-hex pub-hex comp-hex =
    case p384-private-key (b d-hex) of
      Err e -> False
      Ok sk ->
        let pk = p384-public-key-of sk in
        let pub-ok = hex-encode (p384-public-key-bytes pk) == pub-hex in
        let comp-ok = hex-encode (p384-public-key-compressed pk) == comp-hex in
        let round-uncomp = case p384-public-key (b pub-hex) of Ok pk2 -> p384-public-key-bytes pk2 == p384-public-key-bytes pk; Err e -> False in
        let round-comp = case p384-public-key (b comp-hex) of Ok pk3 -> p384-public-key-bytes pk3 == p384-public-key-bytes pk; Err e -> False in
        pub-ok && comp-ok && round-uncomp && round-comp

  -- | Check P-384 ECDH agreement.
  check-ecdh :: String -> String -> String -> Bool
  check-ecdh d-hex peer-hex ss-hex =
    case p384-private-key (b d-hex) of
      Err e -> False
      Ok sk -> case p384-public-key (b peer-hex) of
        Err e -> False
        Ok peer -> case p384-ecdh sk peer of
          Err e -> False
          Ok ss -> hex-encode ss == ss-hex

  -- | Check deterministic RFC 6979 signing, hedged signing, DER roundtrip, Go 1.24 DER verification, and tamper rejection.
  check-ecdsa :: String -> String -> String -> String -> String -> Bool
  check-ecdsa d-hex pub-hex dig-hex rfc6979-hex go-der-hex =
    case (p384-private-key (b d-hex), p384-public-key (b pub-hex)) of
      (Ok sk, Ok pk) ->
        let dig = b dig-hex in
        let det-ok = (case ecdsa-p384-sign sk dig of
          Err e -> False
          Ok rs -> hex-encode rs == rfc6979-hex && ecdsa-p384-verify pk dig rs && not (ecdsa-p384-verify pk (flip-byte dig 0) rs) && not (ecdsa-p384-verify pk dig (flip-byte rs 0))) in
        let der-ok = (case ecdsa-p384-sign-der sk dig of
          Err e -> False
          Ok der -> ecdsa-p384-verify-der pk dig der && not (ecdsa-p384-verify-der pk (flip-byte dig 47) der)) in
        let hedged-ok = (case ecdsa-p384-sign-der-hedged sk dig (b "0102030405060708") of
          Err e -> False
          Ok hder -> ecdsa-p384-verify-der pk dig hder) in
        let go-ok = ecdsa-p384-verify-der pk dig (b go-der-hex) && not (ecdsa-p384-verify-der pk (flip-byte dig 10) (b go-der-hex)) in
        det-ok && der-ok && hedged-ok && go-ok
      other -> False

  -- | Check rejection of zero/overflow keys, off-curve points, and malformed inputs.
  check-errors :: Unit -> Bool
  check-errors unit =
    let zero-sk = (case p384-private-key (bytes-new 48) of Err P384InvalidPrivateKey -> True; other -> False) in
    let short-sk = (case p384-private-key (bytes-new 47) of Err P384InvalidPrivateKey -> True; other -> False) in
    let max-sk = (case p384-private-key (bytes-repeat 48 (bytes-from-u8s [255])) of Err P384InvalidPrivateKey -> True; other -> False) in
    let bad-pt = (let buf = bytes-new 97 in let w = bytes-set buf 0 4 in case p384-public-key buf of Err P384InvalidPublicKey -> True; other -> False) in
    let pt-add-ok = (case p384-scalar (let buf = bytes-new 48 in let w = bytes-set buf 47 3 in buf) of
      Err e -> False
      Ok s3 ->
        let g = p384-base-mult (case p384-scalar (let buf = bytes-new 48 in let w = bytes-set buf 47 1 in buf) of Ok s1 -> s1; Err e -> s3) in
        let g2 = p384-point-add g g in
        let g3 = p384-point-add g2 g in
        let g3b = p384-base-mult s3 in
        case (p384-point-x-scalar g3, p384-point-x-scalar g3b) of
          (Some x1, Some x2) -> p384-scalar-bytes x1 == p384-scalar-bytes x2
          other -> False) in
    zero-sk && short-sk && max-sk && bad-pt && pt-add-ok

  -- | Index of the first False entry, or 200 if every entry is True.
  first :: List Bool -> Int -> Int
  first rows i = case rows of
    Nil -> 200
    Cons ok rest -> if ok then first rest (i + 1) else i
"#;
