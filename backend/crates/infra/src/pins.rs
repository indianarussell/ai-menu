use application::PinHasher;
use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use async_trait::async_trait;
use domain::{Pin, RepoError};

/// Argon2id with the settings OWASP recommends: 19 MiB of memory, two passes.
/// A fast hash would let a stolen database give up every six-digit PIN in
/// seconds.
pub struct Argon2Pins;

/// Each hash has its own random salt.
fn hash(pin: &str) -> Result<String, String> {
    let hash = Argon2::default().hash_password(pin.as_bytes()).map_err(|e| e.to_string())?;
    Ok(hash.to_string())
}

fn verify(pin: &str, hash: &str) -> bool {
    PasswordHash::new(hash)
        .is_ok_and(|parsed| Argon2::default().verify_password(pin.as_bytes(), &parsed).is_ok())
}

#[async_trait]
impl PinHasher for Argon2Pins {
    async fn hash(&self, pin: &Pin) -> Result<String, RepoError> {
        let pin = pin.as_str().to_owned();
        // On a thread of its own: it is slow, and other requests must go on.
        tokio::task::spawn_blocking(move || hash(&pin))
            .await
            .map_err(|e| e.to_string())
            .and_then(|done| done)
            .map_err(|e| RepoError::Other(format!("PIN hash: {e}")))
    }

    async fn verify(&self, pin: &Pin, hash: &str) -> bool {
        let (pin, hash) = (pin.as_str().to_owned(), hash.to_owned());
        tokio::task::spawn_blocking(move || verify(&pin, &hash)).await.unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_pin_never_gives_the_same_hash() {
        let (one, two) = (hash("480213").unwrap(), hash("480213").unwrap());
        assert!(one.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"), "{one}");
        assert!(one != two && one.len() <= 200 && !one.contains("480213"));
        assert!(verify("480213", &one) && !verify("480214", &one) && !verify("480213", "broken"));
    }
}
