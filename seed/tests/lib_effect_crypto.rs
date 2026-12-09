//! Randomized key generation and random-nonce GCM: generated keys sign, verify and agree,
//! ML-KEM keys encapsulate and decapsulate to the same shared key, hedged P-256 signatures verify
//! and differ, HPKE messages sealed to generated keys with fresh ephemeral keys open, independent generations
//! differ, and random-nonce messages open and reject tampering.
mod common;

/// Generate, use and cross-check keys and sealed messages in one native run.
#[test]
fn generated_keys_and_random_nonces_work_end_to_end() {
    let dir = common::project("effect_crypto", &[
        ("Effect.Crypto.cinch", include_str!("../prelude/effect/crypto.cinch")),
        ("Effect.Random.cinch", include_str!("../prelude/effect/random.cinch")),
        ("Crypto.Aes.cinch", include_str!("../prelude/crypto/aes.cinch")),
        ("Crypto.Cipher.cinch", include_str!("../prelude/crypto/cipher.cinch")),
        ("Crypto.Ed25519.cinch", include_str!("../prelude/crypto/ed25519.cinch")),
        ("Crypto.X25519.cinch", include_str!("../prelude/crypto/x25519.cinch")),
        ("Crypto.Field25519.cinch", include_str!("../prelude/crypto/field25519.cinch")),
        ("Text.Sha512.cinch", include_str!("../prelude/text/sha512.cinch")),
        ("Crypto.MlKem.cinch", include_str!("../prelude/crypto/ml-kem.cinch")),
        ("Crypto.MlDsa.cinch", include_str!("../prelude/crypto/ml-dsa.cinch")),
        ("Crypto.P256.cinch", include_str!("../prelude/crypto/p256.cinch")),
        ("Crypto.P384.cinch", include_str!("../prelude/crypto/p384.cinch")),
        ("Crypto.Ecdsa.cinch", include_str!("../prelude/crypto/ecdsa.cinch")),
        ("Crypto.Hmac.cinch", include_str!("../prelude/crypto/hmac.cinch")),
        ("Crypto.Hpke.cinch", include_str!("../prelude/crypto/hpke.cinch")),
        ("Crypto.ChaCha20Poly1305.cinch", include_str!("../prelude/crypto/chacha20-poly1305.cinch")),
        ("Crypto.Kdf.cinch", include_str!("../prelude/crypto/kdf.cinch")),
        ("Text.Digest.cinch", include_str!("../prelude/text/digest.cinch")),
        ("Crypto.ConstantTime.cinch", include_str!("../prelude/crypto/constant-time.cinch")),
        ("Text.Sha3.cinch", include_str!("../prelude/text/sha3.cinch")),
        ("Text.Binary.cinch", include_str!("../prelude/text/binary.cinch")),
        ("Data.Bytes.Build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("Data.Bytes.Word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("Main.cinch", MAIN),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

/// Every public and private declaration has canonical module-owned documentation.
#[test]
fn effect_crypto_declarations_have_canonical_documentation() {
    common::assert_documented("Effect.Crypto", include_str!("../prelude/effect/crypto.cinch"));
}

const MAIN: &str = r#"-- | End-to-end randomized crypto checks.
module Main where
  import Effect.Crypto
  import Crypto.Aes
  import Crypto.Cipher
  import Crypto.Ed25519
  import Crypto.X25519
  import Crypto.MlDsa
  import Crypto.MlKem
  import Crypto.P256
  import Crypto.P384
  import Crypto.Ecdsa
  import Crypto.Hpke
  -- | Byte equality.
  same :: Bytes -> Bytes -> Bool
  same a b = eq-i64 (bytes-compare a b) 0
  -- | Agreement between two generated keys.
  agree :: X25519PrivateKey -> X25519PrivateKey -> Bool
  agree a b = case (x25519-shared a (x25519-public-key b), x25519-shared b (x25519-public-key a)) of
    (Ok s1, Ok s2) -> same s1 s2
    other -> False
  -- | A randomized encapsulation opens to its shared key.
  kem-ok :: MlKemDecapsulationKey -> (Bytes, Bytes) -> Bool
  kem-ok dk sealed = case sealed of (shared, c) -> (case mlkem-decapsulate dk c of Ok opened -> same opened shared; Err e -> False)
  -- | Two hedged P-256 signatures of one message both verify and differ.
  signs-twice :: P256PrivateKey -> Result EcdsaError Bytes -> Result EcdsaError Bytes -> Bytes -> Bool
  signs-twice pk a b message = case (a, b) of
    (Ok s1, Ok s2) -> ecdsa-verify-der (p256-public-key-of pk) message s1 && ecdsa-verify-der (p256-public-key-of pk) message s2 && not (same s1 s2)
    other -> False
  -- | Two hedged P-384 signatures of one message both verify and differ.
  signs-twice-p384 :: P384PrivateKey -> Result EcdsaError Bytes -> Result EcdsaError Bytes -> Bytes -> Bool
  signs-twice-p384 pk a b message = case (a, b) of
    (Ok s1, Ok s2) -> ecdsa-p384-verify-der (p384-public-key-of pk) message s1 && ecdsa-p384-verify-der (p384-public-key-of pk) message s2 && not (same s1 s2)
    other -> False
  -- | Two hedged ML-DSA signatures of one message both verify and differ.
  signs-twice-mldsa :: MlDsaPrivateKey -> Result MlDsaError Bytes -> Result MlDsaError Bytes -> Bytes -> Bool
  signs-twice-mldsa sk a b message = case (a, b) of
    (Ok s1, Ok s2) -> mldsa-verify (mldsa-public-key-of sk) message (bytes-new 0) s1 && mldsa-verify (mldsa-public-key-of sk) message (bytes-new 0) s2 && not (same s1 s2)
    other -> False
  -- | A random HPKE seal opens under the recipient key, and two seals of one message differ.
  hpke-ok :: HpkeSuite -> HpkePrivateKey -> Result HpkeError (Bytes, Bytes) -> Result HpkeError (Bytes, Bytes) -> Bytes -> Bool
  hpke-ok s recipient a c message = case (a, c) of
    (Ok x, Ok y) -> (case (x, y) of
      ((e1, c1), (e2, c2)) -> not (same e1 e2) && (case hpke-open-once s recipient e1 (bytes-new 0) (bytes-new 0) c1 None None of Ok p -> same p message; Err e -> False))
    other -> False
  -- | Run the checks.
  main :: Unit ->{IO r} Int
  main unit = with (io = newIO ()) in
    let k1 = ed25519-generate () in
    let k2 = ed25519-generate () in
    let message = string-to-bytes "generated keys sign" in
    let signed = ed25519-verify (ed25519-public-key k1) message (ed25519-sign k1 message) && not (same (ed25519-seed k1) (ed25519-seed k2)) in
    let x1 = x25519-generate () in
    let x2 = x25519-generate () in
    let agreed = agree x1 x2 in
    let dk = mlkem-generate MlKem768 in
    let other = mlkem-generate MlKem768 in
    let pk = p256-generate () in
    let pk2 = p256-generate () in
    let ecdsa-ok = signs-twice pk (ecdsa-sign-random pk message) (ecdsa-sign-random pk message) message && not (same (p256-private-key-bytes pk) (p256-private-key-bytes pk2)) in
    let p384k = p384-generate () in
    let p384k2 = p384-generate () in
    let ecdsa384-ok = signs-twice-p384 p384k (ecdsa-p384-sign-random p384k message) (ecdsa-p384-sign-random p384k message) message && not (same (p384-private-key-bytes p384k) (p384-private-key-bytes p384k2)) in
    let dsa1 = mldsa-generate MlDsa65 in
    let dsa2 = mldsa-generate MlDsa65 in
    let mldsa-ok = signs-twice-mldsa dsa1 (mldsa-sign dsa1 message (bytes-new 0)) (mldsa-sign dsa1 message (bytes-new 0)) message && not (same (mldsa-private-key-bytes dsa1) (mldsa-private-key-bytes dsa2)) in
    let hs = hpke-suite HpkeDhkemX25519 HpkeHkdfSha256 HpkeChaCha20Poly1305 in
    let hr = hpke-generate HpkeDhkemX25519 in
    let hpke = hpke-ok hs hr (hpke-seal-random hs (hpke-public-key-of hr) (bytes-new 0) (bytes-new 0) message) (hpke-seal-random hs (hpke-public-key-of hr) (bytes-new 0) (bytes-new 0) message) message in
    let hs-xw = hpke-suite HpkeMlKem768X25519 HpkeHkdfSha256 HpkeAes256Gcm in
    let hr-xw = hpke-generate HpkeMlKem768X25519 in
    let hpke-xw = hpke-ok hs-xw hr-xw (hpke-seal-random hs-xw (hpke-public-key-of hr-xw) (bytes-new 0) (bytes-new 0) message) (hpke-seal-random hs-xw (hpke-public-key-of hr-xw) (bytes-new 0) (bytes-new 0) message) message in
    let kem = kem-ok dk (mlkem-encapsulate (mlkem-encapsulation-key-of dk)) && not (same (mlkem-decapsulation-key-bytes dk) (mlkem-decapsulation-key-bytes other)) in
    case aes-generate-key 32 of
      Err e -> 3
      Ok key ->
        let g = gcm (aes-cipher key) in
        (case (gcm-seal-random g message (bytes-new 2), gcm-seal-random g message (bytes-new 2)) of
          (Ok a, Ok b) ->
            let opened = case gcm-open-random g a (bytes-new 2) of Ok out -> same out message; Err e -> False in
            let distinct = not (same a b) && bytes-len a == 12 + bytes-len message + 16 in
            let rejected = case gcm-open-random g a (bytes-new 3) of Err AuthenticationFailed -> True; other -> False in
            if signed && agreed && kem && ecdsa-ok && ecdsa384-ok && mldsa-ok && hpke && hpke-xw && opened && distinct && rejected then 0 else 1
          other -> 2)
"#;
