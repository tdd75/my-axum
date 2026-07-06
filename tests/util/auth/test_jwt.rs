use jiff::SignedDuration;
use my_axum::util::auth::jwt::{decode_token, encode_token};
use uuid::Uuid;

#[test]
fn test_jwt_encode_decode_secret_and_expiry() {
    let id = Uuid::from_u128(123);
    let token = encode_token(id, "access", SignedDuration::from_mins(30), "secret").unwrap();
    let claims = decode_token(&token, "access", "secret").unwrap();
    assert_eq!(claims.sub, id);
    assert_eq!(claims.exp - claims.iat, 30 * 60);
    assert!(!claims.jti.is_empty());

    assert!(decode_token(&token, "access", "wrong-secret").is_err());

    let expired = encode_token(id, "access", SignedDuration::from_hours(-1), "secret").unwrap();
    assert!(decode_token(&expired, "access", "secret").is_err());
}
