//! Crypto.SigV4 (AWS Signature Version 4 signing & presigning) and Crypto.Sasl
//! (PLAIN, EXTERNAL, ANONYMOUS, CRAM-MD5, SCRAM-SHA-256/512 + -PLUS channel binding
//! client & server, OAUTHBEARER, and mechanism negotiation) verified against official
//! AWS SigV4, RFC 7677, RFC 2195, and RFC 7628 vectors.
mod common;

#[test]
fn sigv4_and_sasl_match_aws_and_rfc_vectors() {
    let dir = common::project(
        "sasl_sigv4",
        &[
            ("data/bytes/build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
            ("data/bytes/word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
            ("crypto/constant-time.cinch", include_str!("../prelude/crypto/constant-time.cinch")),
            ("text/digest.cinch", include_str!("../prelude/text/digest.cinch")),
            ("text/hex.cinch", include_str!("../prelude/text/hex.cinch")),
            ("text/base64.cinch", include_str!("../prelude/text/base64.cinch")),
            ("crypto/hmac.cinch", include_str!("../prelude/crypto/hmac.cinch")),
            ("crypto/sig-v4.cinch", include_str!("../prelude/crypto/sig-v4.cinch")),
            ("crypto/sasl/plain.cinch", include_str!("../prelude/crypto/sasl/plain.cinch")),
            ("crypto/sasl/scram.cinch", include_str!("../prelude/crypto/sasl/scram.cinch")),
            ("crypto/sasl/oauth-bearer.cinch", include_str!("../prelude/crypto/sasl/oauth-bearer.cinch")),
            ("crypto/sasl.cinch", include_str!("../prelude/crypto/sasl.cinch")),
            ("Main.cinch", include_str!("fixtures/sasl-sigv4-consumer.cinch")),
        ],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}
