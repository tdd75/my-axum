use my_axum::util::auth::password::{
    PasswordConfig, generate_salt, hash_password_string, hash_password_with_config,
    validate_password_strength, verify_password,
};

#[tokio::test]
async fn test_password_hashing_salts_and_strength() {
    let hash = hash_password_string("StrongP@ss123").await.unwrap();
    assert!(!hash.is_empty());
    assert!(verify_password("StrongP@ss123", &hash).await.is_ok());
    assert!(verify_password("wrong", &hash).await.is_err());

    let custom = hash_password_with_config(
        "StrongP@ss123",
        &PasswordConfig {
            memory_cost: 2048,
            time_cost: 2,
            parallelism: 1,
        },
    )
    .await
    .unwrap();
    assert!(verify_password("StrongP@ss123", &custom).await.is_ok());

    let (salt1, salt2) = (generate_salt(), generate_salt());
    assert!(!salt1.is_empty() && salt1 != salt2);

    assert!(validate_password_strength("StrongP@ss123").is_ok());
    assert!(validate_password_strength("lowercase123!").is_ok());
    for bad in ["weak", "UPPERCASE123!", "nodigitshere!", "nosymbols1234"] {
        assert!(
            validate_password_strength(bad).is_err(),
            "expected error for {bad}"
        );
    }
}
