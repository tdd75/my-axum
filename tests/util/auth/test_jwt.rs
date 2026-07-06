use jiff::SignedDuration;
use my_axum::util::auth::jwt::{decode_token, encode_token};
use uuid::Uuid;

#[test]
fn encodes_and_decodes_token() {
    let token = encode_token(
        Uuid::from_u128(123),
        "access",
        SignedDuration::from_mins(30),
        "secret",
    )
    .unwrap();
    let claims = decode_token(&token, "access", "secret").unwrap();

    assert_eq!(claims.sub, Uuid::from_u128(123));
    assert_eq!(claims.exp - claims.iat, 30 * 60);
    assert!(!claims.jti.is_empty());
}

#[test]
fn rejects_wrong_secret() {
    let token = encode_token(
        Uuid::from_u128(123),
        "access",
        SignedDuration::from_mins(30),
        "secret",
    )
    .unwrap();
    assert!(decode_token(&token, "access", "wrong-secret").is_err());
}

#[test]
fn rejects_expired_token() {
    let token = encode_token(
        Uuid::from_u128(123),
        "access",
        SignedDuration::from_hours(-1),
        "secret",
    )
    .unwrap();
    assert!(decode_token(&token, "access", "secret").is_err());
}
