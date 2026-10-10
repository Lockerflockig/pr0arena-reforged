use jsonwebtoken::{decode, Algorithm, DecodingKey, Validation};
use serde::Deserialize;

/// User data embedded in JWT
#[derive(Debug, Clone, Deserialize)]
pub struct JwtUser {
    pub user_id: i64,
    pub username: String,
    pub avatar: String,
    /// The user's API token for subsequent API calls
    pub token: String,
}

/// JWT Claims structure matching the token format
#[derive(Debug, Deserialize)]
pub struct JwtClaims {
    pub user: JwtUser,
    pub roles: Vec<String>,
    pub iss: String,
    pub aud: String,
    pub iat: i64,
    pub nbf: i64,
    pub exp: i64,
}

/// JWT validation errors
#[derive(Debug)]
pub enum JwtError {
    /// Token is invalid or malformed
    InvalidToken(String),
    /// Token has expired
    Expired,
    /// Token issuer/audience mismatch
    ValidationFailed(String),
}

impl std::fmt::Display for JwtError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            JwtError::InvalidToken(msg) => write!(f, "Invalid token: {}", msg),
            JwtError::Expired => write!(f, "Token has expired"),
            JwtError::ValidationFailed(msg) => write!(f, "Validation failed: {}", msg),
        }
    }
}

impl std::error::Error for JwtError {}

/// JWT Validator for authenticating WebSocket connections
#[derive(Clone)]
pub struct JwtValidator {
    secret: Vec<u8>,
    issuer: String,
    audience: String,
}

impl JwtValidator {
    /// Create a new JWT validator with the given secret
    pub fn new(secret: &str, issuer: String, audience: String) -> Self {
        Self {
            secret: secret.as_bytes().to_vec(),
            issuer,
            audience
        }
    }

    /// Validate a JWT token and extract claims
    pub fn validate(&self, token: &str) -> Result<JwtClaims, JwtError> {
        let mut validation = Validation::new(Algorithm::HS256);
        // exp wird standardmäßig geprüft; nbf (gültig ab) zusätzlich
        validation.validate_nbf = true;
        validation.set_issuer(std::slice::from_ref(&self.issuer));
        validation.set_audience(std::slice::from_ref(&self.audience));

        let token_data = decode::<JwtClaims>(
            token,
            &DecodingKey::from_secret(&self.secret),
            &validation,
        )
        .map_err(|e| {
            match e.kind() {
                jsonwebtoken::errors::ErrorKind::ExpiredSignature => JwtError::Expired,
                jsonwebtoken::errors::ErrorKind::InvalidIssuer
                | jsonwebtoken::errors::ErrorKind::InvalidAudience => {
                    JwtError::ValidationFailed(e.to_string())
                }
                _ => JwtError::InvalidToken(e.to_string()),
            }
        })?;

        Ok(token_data.claims)
    }

    /// Extract user info from a valid token
    pub fn get_user(&self, token: &str) -> Result<JwtUser, JwtError> {
        let claims = self.validate(token)?;
        Ok(claims.user)
    }
}
