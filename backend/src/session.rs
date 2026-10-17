//! Signierte Sitzungs-Tokens. Nichts liegt im Server-Speicher → Logins überleben
//! einen Neustart. Das Token enthält nur User-ID, Name, Avatar und Ablaufzeit.
//!
//! Format: `<payload base64url>.<HMAC-SHA256 base64url>`
//! Der Schlüssel wird aus dem JWT-Secret abgeleitet (HMAC mit festem Kontext),
//! damit ein Sitzungs-Token nie als pr0data-Token (oder umgekehrt) durchgeht.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::Sha256;

use crate::config::Secret;
use crate::net::protocol::UserInfo;

type HmacSha256 = Hmac<Sha256>;

const CONTEXT: &[u8] = b"pr0arena-session-v1";

#[derive(Serialize, Deserialize)]
struct Payload {
    /// User-ID
    u: i64,
    n: String,
    a: String,
    /// Ablauf (Unix-Sekunden)
    e: u64,
    /// Passwort-Version eigener Konten (nach dem Zurücksetzen gelten ältere Sitzungen nicht mehr)
    #[serde(default, skip_serializing_if = "is_zero")]
    v: u32,
}

fn is_zero(v: &u32) -> bool {
    *v == 0
}

#[derive(Clone)]
pub struct SessionSigner {
    key: Vec<u8>,
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or_default()
}

impl SessionSigner {
    pub fn new(jwt_secret: &Secret) -> Self {
        let mut mac = HmacSha256::new_from_slice(jwt_secret.expose().as_bytes()).expect("HMAC akzeptiert jede Schlüssellänge");
        mac.update(CONTEXT);
        Self { key: mac.finalize().into_bytes().to_vec() }
    }

    fn sign(&self, data: &[u8]) -> HmacSha256 {
        let mut mac = HmacSha256::new_from_slice(&self.key).expect("HMAC akzeptiert jede Schlüssellänge");
        mac.update(data);
        mac
    }

    pub fn issue(&self, user: &UserInfo, ttl: std::time::Duration) -> String {
        self.issue_versioned(user, ttl, 0)
    }

    /// Wie `issue`, mit Passwort-Version (eigene Konten)
    pub fn issue_versioned(&self, user: &UserInfo, ttl: std::time::Duration, version: u32) -> String {
        let payload = Payload { u: user.id, n: user.name.clone(), a: user.avatar.clone(), e: now() + ttl.as_secs(), v: version };
        let body = B64.encode(serde_json::to_vec(&payload).expect("serialisierbar"));
        let sig = B64.encode(self.sign(body.as_bytes()).finalize().into_bytes());
        format!("{body}.{sig}")
    }

    /// Gültiges, nicht abgelaufenes Token → User. Prüft die Signatur in konstanter Zeit.
    pub fn verify(&self, token: &str) -> Option<UserInfo> {
        self.verify_versioned(token).map(|(user, _)| user)
    }

    /// Wie `verify`, dazu die Passwort-Version
    pub fn verify_versioned(&self, token: &str) -> Option<(UserInfo, u32)> {
        let (body, sig) = token.split_once('.')?;
        let sig = B64.decode(sig).ok()?;
        self.sign(body.as_bytes()).verify_slice(&sig).ok()?;
        let p: Payload = serde_json::from_slice(&B64.decode(body).ok()?).ok()?;
        (p.e > now()).then_some((UserInfo { id: p.u, name: p.n, avatar: p.a }, p.v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn user() -> UserInfo {
        UserInfo { id: 7, name: "Anna".into(), avatar: "a.png".into() }
    }

    #[test]
    fn roundtrip_and_tamper_protection() {
        let s = SessionSigner::new(&Secret::new("geheim"));
        let token = s.issue(&user(), Duration::from_secs(60));
        let u = s.verify(&token).expect("gültig");
        assert_eq!((u.id, u.name.as_str()), (7, "Anna"));

        // Payload verändert (andere User-ID) → ungültig
        let (_, sig) = token.split_once('.').unwrap();
        let forged = B64.encode(br#"{"u":1,"n":"X","a":"","e":99999999999}"#);
        assert!(s.verify(&format!("{forged}.{sig}")).is_none());

        // anderes Secret → ungültig
        assert!(SessionSigner::new(&Secret::new("anderes")).verify(&token).is_none());
        assert!(s.verify("kaputt").is_none());
    }

    #[test]
    fn version_roundtrip_and_old_tokens() {
        let s = SessionSigner::new(&Secret::new("geheim"));
        let token = s.issue_versioned(&user(), Duration::from_secs(60), 3);
        assert_eq!(s.verify_versioned(&token).unwrap().1, 3);
        // Tokens ohne Version (pr0data-Konten, ältere Sitzungen) → 0
        assert_eq!(s.verify_versioned(&s.issue(&user(), Duration::from_secs(60))).unwrap().1, 0);
    }

    #[test]
    fn expired_token_is_rejected() {
        let s = SessionSigner::new(&Secret::new("geheim"));
        let token = s.issue(&user(), Duration::from_secs(0));
        assert!(s.verify(&token).is_none());
    }
}
