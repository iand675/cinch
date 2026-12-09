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
            ("Data.Bytes.Build.cinch", include_str!("../prelude/data/bytes/build.cinch")),
            ("Data.Bytes.Word.cinch", include_str!("../prelude/data/bytes/word.cinch")),
            ("Crypto.ConstantTime.cinch", include_str!("../prelude/crypto/constant-time.cinch")),
            ("Text.Digest.cinch", include_str!("../prelude/text/digest.cinch")),
            ("Text.Hex.cinch", include_str!("../prelude/text/hex.cinch")),
            ("Text.Base64.cinch", include_str!("../prelude/text/base64.cinch")),
            ("Crypto.Hmac.cinch", include_str!("../prelude/crypto/hmac.cinch")),
            ("Crypto.SigV4.cinch", include_str!("../prelude/crypto/sig-v4.cinch")),
            ("Crypto.Sasl.Plain.cinch", include_str!("../prelude/crypto/sasl/plain.cinch")),
            ("Crypto.Sasl.Scram.cinch", include_str!("../prelude/crypto/sasl/scram.cinch")),
            ("Crypto.Sasl.OAuthBearer.cinch", include_str!("../prelude/crypto/sasl/oauth-bearer.cinch")),
            ("Crypto.Sasl.cinch", include_str!("../prelude/crypto/sasl.cinch")),
            ("Main.cinch", include_str!("fixtures/sasl-sigv4-consumer.cinch")),
        ],
    );
    assert_eq!(common::run(&dir, "Main.cinch"), 0);
    common::cleanup(&dir);
}
