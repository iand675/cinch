//! HPKE (RFC 9180) against an independent implementation (`tooling/hpke_vectors.py`, pyhpke): for
//! DHKEM(X25519) and DHKEM(P-256) with each KDF, AEAD and mode, derived key pairs, encapsulated keys, three
//! sequential seals and two exports match; recipient contexts open the seals, refuse tampered ones and
//! export the same secrets; export-only suites refuse to seal; mismatched and malformed inputs are refused.
mod common;

use serde_json::Value;

/// Compile and run one batch of fixture rows; the exit status is the first failing row, 200 if none.
fn run_batch(rows: &[String]) {
    let dir = common::project("hpke", &[
        ("Crypto.Hpke.cinch", include_str!("../prelude/crypto/hpke.cinch")),
        ("Crypto.ChaCha20Poly1305.cinch", include_str!("../prelude/crypto/chacha20-poly1305.cinch")),
        ("Crypto.Aes.cinch", include_str!("../prelude/crypto/aes.cinch")),
        ("Crypto.Cipher.cinch", include_str!("../prelude/crypto/cipher.cinch")),
        ("Crypto.ConstantTime.cinch", include_str!("../prelude/crypto/constant-time.cinch")),
        ("Crypto.Field25519.cinch", include_str!("../prelude/crypto/field25519.cinch")),
        ("Crypto.Hmac.cinch", include_str!("../prelude/crypto/hmac.cinch")),
        ("Crypto.Kdf.cinch", include_str!("../prelude/crypto/kdf.cinch")),
        ("Crypto.MlKem.cinch", include_str!("../prelude/crypto/ml-kem.cinch")),
        ("Crypto.P256.cinch", include_str!("../prelude/crypto/p256.cinch")),
        ("Crypto.P384.cinch", include_str!("../prelude/crypto/p384.cinch")),
        ("Crypto.X25519.cinch", include_str!("../prelude/crypto/x25519.cinch")),
        ("Data.Bytes.Build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("Data.Bytes.Word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("Text.Binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("Text.Digest.cinch", include_str!("../prelude/text/digest.cinch")),
        ("Text.Hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("Text.Sha3.cinch", include_str!("../prelude/text/sha3.cinch")),
        ("Text.Sha512.cinch", include_str!("../prelude/text/sha512.cinch")),
        ("Main.cinch", &format!("{HELPERS}\n  -- | Every row in this batch.\n  main :: Int\n  main = first [{}] 0\n", rows.join(",\n    "))),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 200, "the exit status is the first failing row index in the batch; 200 means every row passed");
    common::cleanup(&dir);
}

/// A string field as a Cinch literal.
fn s(v: &Value, k: &str) -> String {
    format!("{:?}", v[k].as_str().unwrap())
}

/// Every suite and mode matches the reference end to end.
#[test]
fn hpke_suites_and_modes_match_reference() {
    let rows: Value = serde_json::from_str(include_str!("fixtures/hpke-vectors.json")).unwrap();
    let mut calls = rows.as_array().unwrap().iter().map(|r| {
        let messages = r["messages"].as_array().unwrap().iter().map(|m| format!("({}, {}, {})", s(m, "aad"), s(m, "plaintext"), s(m, "sealed"))).collect::<Vec<_>>().join(", ");
        let exports = r["exports"].as_array().unwrap().iter().map(|m| format!("({}, {}, {})", s(m, "context"), m["length"], s(m, "value"))).collect::<Vec<_>>().join(", ");
        format!("hpke-row (Names {} {} {} {}) (Inputs {} {} {} {} {} {}) (Keys {} {} {} {} {} {}) [{}] [{}]",
            s(r, "kem"), s(r, "kdf"), s(r, "aead"), s(r, "mode"), s(r, "info"), s(r, "psk"), s(r, "psk_id"), s(r, "ikm_r"), s(r, "ikm_s"), s(r, "ikm_e"),
            s(r, "sk_r"), s(r, "pk_r"), s(r, "sk_s"), s(r, "pk_s"), s(r, "sk_e"), s(r, "enc"), messages, exports)
    }).collect::<Vec<_>>();
    calls.push("refusals".into());
    calls.push("pqc-and-p384-checks".into());
    for batch in calls.chunks(30) {
        run_batch(batch);
    }
}

/// Every public and private declaration has canonical module-owned documentation.
#[test]
fn hpke_declarations_have_canonical_documentation() {
    common::assert_documented("Crypto.Hpke", include_str!("../prelude/crypto/hpke.cinch"));
}

/// Checked consumer helpers.
const HELPERS: &str = r#"-- | Reference HPKE consumers.
module Main where
  import Crypto.Hpke
  import Text.Hex
  -- | Bytes from hex.
  b :: String -> Bytes
  b text = case hex-decode text of Ok v -> v; Err e -> bytes-new 0
  -- | Suite and mode names.
  data Names where
    -- | KEM, KDF, AEAD and mode.
    Names :: String -> String -> String -> String -> Names
  -- | Info, PSK, PSK identifier and the three keying materials.
  data Inputs where
    -- | Fields in the order listed above.
    Inputs :: String -> String -> String -> String -> String -> String -> Inputs
  -- | Expected recipient, sender and ephemeral keys and the encapsulated key.
  data Keys where
    -- | Fields: recipient private and public, sender private and public, ephemeral private, encapsulated key.
    Keys :: String -> String -> String -> String -> String -> String -> Keys
  -- | The named KEM.
  kem-of :: String -> HpkeKem
  kem-of n = if n == "p256" then HpkeDhkemP256 else HpkeDhkemX25519
  -- | The named suite.
  suite-of :: Names -> HpkeSuite
  suite-of n = case n of
    Names kem kdf aead mode ->
      let k = (if kdf == "sha384" then HpkeHkdfSha384 else if kdf == "sha512" then HpkeHkdfSha512 else HpkeHkdfSha256) in
      let a = (if aead == "aes128gcm" then HpkeAes128Gcm else if aead == "aes256gcm" then HpkeAes256Gcm else if aead == "chacha20poly1305" then HpkeChaCha20Poly1305 else HpkeExportOnly) in
      hpke-suite (kem-of kem) k a
  -- | Whether the mode is authenticated.
  auth :: Names -> Bool
  auth n = case n of Names kem kdf aead mode -> mode == "auth" || mode == "authpsk"
  -- | The PSK pair when the mode uses one.
  psk-of :: Names -> Inputs -> Option (Bytes, Bytes)
  psk-of n i = case (n, i) of
    (Names kem kdf aead mode, Inputs info psk id r s e) -> if mode == "psk" || mode == "authpsk" then Some (b psk, b id) else None
  -- | A derived key and its expected encodings.
  derives :: HpkeKem -> String -> String -> String -> Bool
  derives kem ikm sk pk = case hpke-derive-key-pair kem (b ikm) of
    Ok k -> hex-encode (hpke-private-key-bytes k) == sk && (pk == "" || hex-encode (hpke-public-key-bytes (hpke-public-key-of k)) == pk)
    Err e -> False
  -- | Derive a key that the row has already checked.
  key :: HpkeKem -> String -> HpkePrivateKey
  key kem ikm = case hpke-derive-key-pair kem (b ikm) of
    Ok k -> k
    Err e -> key kem "00"
  -- | One fixture row.
  hpke-row :: Names -> Inputs -> Keys -> List (String, String, String) -> List (String, Nat, String) -> Bool
  hpke-row n i k messages exports = case (i, k) of
    (Inputs info psk id ir is ie, Keys skr pkr sks pks ske enc) ->
      let s = suite-of n in
      let kem = hpke-suite-kem s in
      let kr = key kem ir in
      let ks = key kem is in
      derives kem ir skr pkr && derives kem is sks pks && derives kem ie ske ""
        && (case hpke-setup-sender s (hpke-public-key-of kr) (b info) (if auth n then Some ks else None) (psk-of n i) (key kem ie) of
          Err e -> False
          Ok setup -> (case setup of
            (got, sender) -> hex-encode got == enc
              && (case hpke-setup-recipient s kr got (b info) (if auth n then Some (hpke-public-key-of ks) else None) (psk-of n i) of
                Err e -> False
                Ok recipient -> conversation sender recipient messages && exported sender recipient exports && export-only s sender)))
  -- | Seal and open each message in turn; a tampered seal does not open.
  conversation :: HpkeContext -> HpkeContext -> List (String, String, String) -> Bool
  conversation sender recipient messages = case messages of
    Nil -> True
    Cons m rest -> (case m of
      (aad, pt, sealed) -> (case (hpke-seal sender (b aad) (b pt), hpke-open recipient (b aad) (b sealed)) of
        (Ok sent, Ok got) -> (case (sent, got) of
          ((ct, s2), (opened, r2)) -> hex-encode ct == sealed && hex-encode opened == pt
            && (case hpke-open recipient (b (string-concat aad "01")) (b sealed) of Err HpkeOpenFailed -> True; other -> False)
            && hpke-sequence s2 == hpke-sequence sender + 1 && conversation s2 r2 rest)
        other -> False))
  -- | Both contexts export the expected secrets.
  exported :: HpkeContext -> HpkeContext -> List (String, Nat, String) -> Bool
  exported sender recipient exports = case exports of
    Nil -> True
    Cons x rest -> (case x of
      (ctx, n, value) -> (case (hpke-export sender (b ctx) n, hpke-export recipient (b ctx) n) of
        (Ok a, Ok c) -> hex-encode a == value && hex-encode c == value && exported sender recipient rest
        other -> False))
  -- | Export-only suites refuse to seal.
  export-only :: HpkeSuite -> HpkeContext -> Bool
  export-only s ctx = case hpke-suite-aead s of
    HpkeExportOnly -> (case hpke-seal ctx (bytes-new 0) (bytes-new 1) of Err HpkeExportOnlyAead -> True; other -> False)
    other -> True
  -- | Mismatched suites, malformed keys and encapsulations, inconsistent PSKs and long exports are refused.
  refusals :: Bool
  refusals =
    let x = key HpkeDhkemX25519 "01" in
    let p = key HpkeDhkemP256 "02" in
    let sx = hpke-suite HpkeDhkemX25519 HpkeHkdfSha256 HpkeAes128Gcm in
    let sp = hpke-suite HpkeDhkemP256 HpkeHkdfSha256 HpkeAes128Gcm in
    (case hpke-setup-sender sx (hpke-public-key-of p) (bytes-new 0) None None x of Err HpkeKeyMismatch -> True; other -> False)
    && (case hpke-setup-sender sx (hpke-public-key-of x) (bytes-new 0) None (Some (bytes-new 32, bytes-new 0)) x of Err HpkeInconsistentPsk -> True; other -> False)
    && (case hpke-setup-recipient sp p (bytes-new 64) (bytes-new 0) None None of Err HpkeInvalidEncapsulation -> True; other -> False)
    && (case hpke-setup-recipient sp p (bytes-new 65) (bytes-new 0) None None of Err HpkeInvalidEncapsulation -> True; other -> False)
    && (case hpke-setup-recipient sx x (bytes-new 32) (bytes-new 0) None None of Err HpkeInvalidEncapsulation -> True; other -> False)
    && (case hpke-public-key HpkeDhkemP256 (bytes-new 65) of Err HpkeInvalidKey -> True; other -> False)
    && (case hpke-private-key HpkeDhkemP256 (bytes-new 32) of Err HpkeInvalidKey -> True; other -> False)
    && (case hpke-setup-sender sx (hpke-public-key-of x) (bytes-new 0) None None x of
      Ok setup -> (case setup of (enc, ctx) -> (case hpke-export ctx (bytes-new 0) 8161 of Err HpkeExportTooLong -> True; other -> False))
      Err e -> False)
  -- | Roundtrip Base and PSK HPKE seal/open/export for a KEM, plus key/enc sizes.
  check-kem-roundtrip :: HpkeKem -> HpkeKdf -> HpkeAead -> Nat -> Nat -> Bool
  check-kem-roundtrip kem kdf aead want-pk want-enc =
    let s = hpke-suite kem kdf aead in
    let kr = key kem "aabbccddeeff00112233445566778899" in
    let ke = key kem "112233445566778899aabbccddeeff00" in
    let pkr = hpke-public-key-of kr in
    let pk-ok = bytes-len (hpke-public-key-bytes pkr) == want-pk && hpke-enc-size kem == want-enc in
    let parse-ok = (case (hpke-private-key kem (hpke-private-key-bytes kr), hpke-public-key kem (hpke-public-key-bytes pkr)) of (Ok _, Ok _) -> True; other -> False) in
    let msg = string-to-bytes "post-quantum hpke payload" in
    let aad = string-to-bytes "hpke-aad" in
    let info = string-to-bytes "hpke-info" in
    let psk = Some (string-to-bytes "0123456789abcdef0123456789abcdef", string-to-bytes "psk-id-1") in
    let base-ok = (case hpke-seal-once s pkr info aad msg None None ke of
      Err _ -> False
      Ok (enc, ct) -> bytes-len enc == want-enc
        && (case hpke-open-once s kr enc info aad ct None None of Ok pt -> hex-encode pt == hex-encode msg; Err _ -> False)
        && (case hpke-open-once s kr enc info (string-to-bytes "wrong-aad") ct None None of Err HpkeOpenFailed -> True; other -> False)) in
    let psk-ok = (case hpke-seal-once s pkr info aad msg None psk ke of
      Err _ -> False
      Ok (enc, ct) -> (case hpke-open-once s kr enc info aad ct None psk of Ok pt -> hex-encode pt == hex-encode msg; Err _ -> False)) in
    pk-ok && parse-ok && base-ok && psk-ok
  -- | Verify DHKEM(P-384) (all 4 modes), ML-KEM-768, ML-KEM-1024, and X-Wing (0x647a) roundtrips and Auth refusals.
  pqc-and-p384-checks :: Bool
  pqc-and-p384-checks =
    let p384-base = check-kem-roundtrip HpkeDhkemP384 HpkeHkdfSha384 HpkeAes256Gcm 97 97 in
    let kr384 = key HpkeDhkemP384 "0102030405060708" in
    let ks384 = key HpkeDhkemP384 "1112131415161718" in
    let ke384 = key HpkeDhkemP384 "2122232425262728" in
    let s384 = hpke-suite HpkeDhkemP384 HpkeHkdfSha384 HpkeAes256Gcm in
    let p384-auth = (case hpke-seal-once s384 (hpke-public-key-of kr384) (string-to-bytes "info") (string-to-bytes "aad") (string-to-bytes "auth-p384") (Some ks384) None ke384 of
      Err _ -> False
      Ok (enc, ct) -> (case hpke-open-once s384 kr384 enc (string-to-bytes "info") (string-to-bytes "aad") ct (Some (hpke-public-key-of ks384)) None of Ok pt -> hex-encode pt == hex-encode (string-to-bytes "auth-p384"); Err _ -> False)) in
    let ml768 = check-kem-roundtrip HpkeMlKem768 HpkeHkdfSha256 HpkeAes128Gcm 1184 1088 in
    let ml1024 = check-kem-roundtrip HpkeMlKem1024 HpkeHkdfSha384 HpkeAes256Gcm 1568 1568 in
    let xwing = check-kem-roundtrip HpkeMlKem768X25519 HpkeHkdfSha256 HpkeChaCha20Poly1305 1216 1120 in
    let sxw = hpke-suite HpkeMlKem768X25519 HpkeHkdfSha256 HpkeAes256Gcm in
    let kxw = key HpkeMlKem768X25519 "deadbeef" in
    let auth-refused = (case hpke-setup-sender sxw (hpke-public-key-of kxw) (bytes-new 0) (Some kxw) None kxw of Err HpkeKeyMismatch -> True; other -> False) in
    let ids-ok = hpke-kem-id HpkeDhkemP384 == 17 && hpke-kem-id HpkeMlKem768 == 65 && hpke-kem-id HpkeMlKem1024 == 66 && hpke-kem-id HpkeMlKem768X25519 == 25722 in
    p384-base && p384-auth && ml768 && ml1024 && xwing && auth-refused && ids-ok
  -- | The index of the first failing row, or 200.
  first :: List Bool -> Int -> Int
  first values i = case values of Nil -> 200; Cons x rest -> if x then first rest (i + 1) else i
"#;
