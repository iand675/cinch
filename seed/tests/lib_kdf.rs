//! RFC 5869 test case 1 and independently calculated HMAC-SHA-256 derivations.
//! PBKDF2 vectors use Python hashlib.pbkdf2_hmac. The long output crosses
//! the one-byte block-counter boundary, and includes a partial final block.
mod common;

#[test]
fn key_derivations_match_rfc_and_independent_vectors() {
    let dir = common::project("key_derivation", &[
        ("crypto/kdf.cinch", include_str!("../prelude/crypto/kdf.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("text/digest.cinch", include_str!("../prelude/text/digest.cinch")),
        ("Main.cinch", include_str!("fixtures/kdf-consumer.cinch")),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}

#[test]
fn prepared_hmac_keys_and_states_match_sha256_and_sha512_vectors() {
    let dir = common::project("hmac_states", &[
        ("crypto/hmac.cinch", include_str!("../prelude/crypto/hmac.cinch")),
        ("crypto/kdf.cinch", include_str!("../prelude/crypto/kdf.cinch")),
        ("crypto/constant-time.cinch", include_str!("../prelude/crypto/constant-time.cinch")),
        ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
        ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
        ("text/digest.cinch", include_str!("../prelude/text/digest.cinch")),
        ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
        ("Main.cinch", include_str!("fixtures/hmac-consumer.cinch")),
    ]);
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}
