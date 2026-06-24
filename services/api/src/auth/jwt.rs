//! JWT session tokens. We issue a short-lived HS256 token whose subject is the
//! user id; the auth extractor verifies it on every request.

use chrono::Utc;
use jsonwebtoken::{decode, encode, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Registered claims we use. `sub` is the user id; `iat`/`exp` are unix seconds.
#[derive(Debug, Serialize, Deserialize)]
pub struct Claims {
    pub sub: Uuid,
    pub iat: i64,
    pub exp: i64,
}

/// Mint a token for `user_id`, valid for `ttl_secs` from now.
pub fn issue(user_id: Uuid, secret: &str, ttl_secs: i64) -> anyhow::Result<String> {
    let now = Utc::now().timestamp();
    let claims = Claims {
        sub: user_id,
        iat: now,
        exp: now + ttl_secs,
    };
    let token = encode(
        &Header::default(),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )?;
    Ok(token)
}

/// Verify a token's signature and expiry, returning its claims.
pub fn verify(token: &str, secret: &str) -> anyhow::Result<Claims> {
    let data = decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &Validation::default(), // HS256, checks `exp`
    )?;
    Ok(data.claims)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn issued_token_verifies() {
        let id = Uuid::new_v4();
        let token = issue(id, "test-secret", 3600).unwrap();
        let claims = verify(&token, "test-secret").unwrap();
        assert_eq!(claims.sub, id);
    }

    #[test]
    fn wrong_secret_is_rejected() {
        let token = issue(Uuid::new_v4(), "secret-a", 3600).unwrap();
        assert!(verify(&token, "secret-b").is_err());
    }

    #[test]
    fn expired_token_is_rejected() {
        // Well past jsonwebtoken's default 60s leeway so expiry definitely trips.
        let token = issue(Uuid::new_v4(), "secret", -3600).unwrap();
        assert!(verify(&token, "secret").is_err());
    }
}
