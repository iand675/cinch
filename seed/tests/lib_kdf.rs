//! RFC 5869 test case 1 and independently calculated HMAC-SHA-256 derivations.
//! PBKDF2 vectors use Python hashlib.pbkdf2_hmac. The long output crosses
//! the one-byte block-counter boundary, and includes a partial final block.
mod common;

#[test]
fn key_derivations_match_rfc_and_independent_vectors() {
    let dir = common::project("key_derivation", &[
        ("Crypto.Kdf.cinch", include_str!("../prelude/crypto/kdf.cinch")),
        ("Data.Bytes.Build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("Text.Digest.cinch", include_str!("../prelude/text/digest.cinch")),
        ("Main.cinch", include_str!("fixtures/kdf-consumer.cinch")),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

#[test]
fn prepared_hmac_keys_and_states_match_sha256_and_sha512_vectors() {
    let dir = common::project("hmac_states", &[
        ("Crypto.Hmac.cinch", include_str!("../prelude/crypto/hmac.cinch")),
        ("Crypto.Kdf.cinch", include_str!("../prelude/crypto/kdf.cinch")),
        ("Crypto.ConstantTime.cinch", include_str!("../prelude/crypto/constant-time.cinch")),
        ("Data.Bytes.Build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("Data.Bytes.Word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("Text.Digest.cinch", include_str!("../prelude/text/digest.cinch")),
        ("Text.Hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("Main.cinch", include_str!("fixtures/hmac-consumer.cinch")),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}
