use argon2::password_hash::phc::{PasswordHash, SaltString};
use argon2::{Argon2, PasswordHasher, PasswordVerifier};
use color_eyre::eyre;
use std::sync::LazyLock;

/// Configuration for password hashing
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PasswordConfig {
    pub memory_cost: u32,
    pub time_cost: u32,
    pub parallelism: u32,
}

impl Default for PasswordConfig {
    fn default() -> Self {
        Self {
            memory_cost: 4096,
            time_cost: 3,
            parallelism: 1,
        }
    }
}

static DEFAULT_ARGON2: LazyLock<Argon2<'static>> = LazyLock::new(|| {
    let config = PasswordConfig::default();
    Argon2::new(
        argon2::Algorithm::Argon2id,
        argon2::Version::V0x13,
        argon2::Params::new(
            config.memory_cost,
            config.time_cost,
            config.parallelism,
            None,
        )
        .expect("default Argon2 parameters must be valid"),
    )
});

/// Hash a password using Argon2
pub async fn hash_password(password: &str) -> eyre::Result<String> {
    hash_password_with_config(password, &PasswordConfig::default()).await
}

/// Hash a password with custom configuration
pub async fn hash_password_with_config(
    password: &str,
    config: &PasswordConfig,
) -> eyre::Result<String> {
    let password = password.to_owned();
    let config = config.clone();

    tokio::task::spawn_blocking(move || {
        let custom;
        let argon2 = if config == PasswordConfig::default() {
            &*DEFAULT_ARGON2
        } else {
            custom = Argon2::new(
                argon2::Algorithm::Argon2id,
                argon2::Version::V0x13,
                argon2::Params::new(
                    config.memory_cost,
                    config.time_cost,
                    config.parallelism,
                    None,
                )
                .map_err(|e| eyre::eyre!("Failed to create Argon2 params: {}", e))?,
            );
            &custom
        };

        let password_hash = argon2
            .hash_password(password.as_bytes())
            .map_err(|e| eyre::eyre!("Failed to hash password: {}", e))?
            .to_string();

        Ok(password_hash)
    })
    .await
    .map_err(|e| eyre::eyre!("Password hashing task failed: {}", e))?
}

/// Verify a password against a hash
pub async fn verify_password(password: &str, hash: &str) -> eyre::Result<()> {
    let password = password.to_owned();
    let hash = hash.to_owned();

    tokio::task::spawn_blocking(move || {
        let parsed_hash = PasswordHash::new(&hash)
            .map_err(|e| eyre::eyre!("Failed to parse password hash: {}", e))?;

        Argon2::default()
            .verify_password(password.as_bytes(), &parsed_hash)
            .map_err(|e| eyre::eyre!("Password verification failed: {}", e))?;

        Ok(())
    })
    .await
    .map_err(|e| eyre::eyre!("Password verification task failed: {}", e))?
}

/// Hash a plain string password
pub async fn hash_password_string(password: &str) -> eyre::Result<String> {
    hash_password(password).await
}

/// Generate a random salt string
pub fn generate_salt() -> String {
    SaltString::generate().to_string()
}

/// Validate password strength
pub fn validate_password_strength(password: &str) -> eyre::Result<()> {
    if password.len() < 8 {
        return Err(eyre::eyre!("Password must be at least 8 characters long"));
    }

    let has_lower = password.chars().any(|c| c.is_lowercase());
    let has_digit = password.chars().any(|c| c.is_numeric());
    let has_special = password.chars().any(|c| !c.is_alphanumeric());

    if !has_lower {
        return Err(eyre::eyre!(
            "Password must contain at least one lowercase letter"
        ));
    }
    if !has_digit {
        return Err(eyre::eyre!("Password must contain at least one digit"));
    }
    if !has_special {
        return Err(eyre::eyre!(
            "Password must contain at least one special character"
        ));
    }

    Ok(())
}
