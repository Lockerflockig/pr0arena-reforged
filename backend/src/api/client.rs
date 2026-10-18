use std::time::Duration;

use reqwest::{Client, RequestBuilder};
use serde::Serialize;
use serde::de::DeserializeOwned;

use super::types::ApiResponse;
use crate::config::Secret;

#[derive(Debug, thiserror::Error)]
pub enum ApiError {
    #[error("Netzwerkfehler: {0}")]
    Network(String),
    #[error("HTTP {0}")]
    Status(reqwest::StatusCode),
    #[error("Antwort nicht lesbar: {0}")]
    Parse(String),
    #[error("pr0data meldet Fehler: {0}")]
    Api(String),
    #[error("Antwort ohne Daten")]
    NoData,
}

/// HTTP-Client für pr0data. Der Server-Key wird nur hier verwendet und nie geloggt.
#[derive(Clone)]
pub struct Pr0DataClient {
    base_url: String,
    client: Client,
    api_key: Secret,
}

impl Pr0DataClient {
    pub fn new(base_url: impl Into<String>, api_key: Secret) -> Self {
        let client = Client::builder().timeout(Duration::from_secs(10)).build().expect("HTTP-Client erstellen");
        Self { base_url: base_url.into().trim_end_matches('/').to_string(), client, api_key }
    }

    fn url(&self, endpoint: &str) -> String {
        format!("{}/api/{}", self.base_url, endpoint)
    }

    fn authed(&self, req: RequestBuilder) -> RequestBuilder {
        req.header("X-ARENA-KEY", self.api_key.expose())
    }

    async fn send<T: DeserializeOwned>(&self, req: RequestBuilder, endpoint: &str) -> Result<ApiResponse<T>, ApiError> {
        let resp = self.authed(req).send().await.map_err(|e| ApiError::Network(e.without_url().to_string()))?;
        let status = resp.status();
        let body = resp.text().await.map_err(|e| ApiError::Network(e.to_string()))?;
        if !status.is_success() {
            tracing::warn!("pr0data {endpoint}: HTTP {status}");
            return Err(ApiError::Status(status));
        }
        let parsed: ApiResponse<T> = serde_json::from_str(&body).map_err(|e| {
            // nach Zeichen kürzen, nicht nach Bytes – ein Umlaut an Stelle 500 ließe sonst den Task abstürzen
            let start: String = body.chars().take(500).collect();
            tracing::warn!("pr0data {endpoint}: Antwort nicht lesbar ({e}): {start}");
            ApiError::Parse(e.to_string())
        })?;
        if !parsed.ok {
            return Err(ApiError::Api(parsed.error.unwrap_or_else(|| "unbekannter Fehler".into())));
        }
        Ok(parsed)
    }

    /// GET mit Pflicht-Daten.
    pub async fn get<T: DeserializeOwned>(&self, endpoint: &str) -> Result<T, ApiError> {
        tracing::debug!("pr0data GET {endpoint}");
        self.send(self.client.get(self.url(endpoint)), endpoint).await?.data.ok_or(ApiError::NoData)
    }

    /// POST; Daten in der Antwort sind optional.
    pub async fn post<B: Serialize, T: DeserializeOwned>(&self, endpoint: &str, body: &B) -> Result<Option<T>, ApiError> {
        tracing::debug!("pr0data POST {endpoint}");
        Ok(self.send(self.client.post(self.url(endpoint)).json(body), endpoint).await?.data)
    }
}
