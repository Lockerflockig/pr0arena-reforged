use std::sync::Arc;
use std::time::Duration;
use reqwest::Client;
use serde::de::DeserializeOwned;
use super::types::ApiResponse;

/// Error type for API operations
#[derive(Debug)]
pub enum ApiError {
    NetworkError(String),
    ParseError(String),
    ApiError(String),
    Timeout,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::NetworkError(msg) => write!(f, "Network error: {}", msg),
            ApiError::ParseError(msg) => write!(f, "Parse error: {}", msg),
            ApiError::ApiError(msg) => write!(f, "API error: {}", msg),
            ApiError::Timeout => write!(f, "Request timeout"),
        }
    }
}

impl std::error::Error for ApiError {}

/// pr0game API client
#[derive(Clone)]
pub struct Pr0GameApiClient {
    pub(super) base_url: String,
    pub(super) client: Arc<Client>,
    pub(super) api_key: Option<String>,
}

impl Pr0GameApiClient {
    /// Create a new API client
    pub fn new(base_url: String, api_key: Option<String>) -> Self {
        let client = Client::builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| Client::new());

        Self {
            base_url,
            client: Arc::new(client),
            api_key,
        }
    }

    /// Make a GET request to an endpoint
    pub async fn get<T: DeserializeOwned>(
        &self,
        endpoint: &str,
    ) -> Result<ApiResponse<T>, ApiError> {
        let url = format!("{}/api/{}", self.base_url, endpoint);

        tracing::debug!("API GET request to: {}", url);

        let mut request = self.client.get(&url);

        // Add API key header if available
        if let Some(ref key) = self.api_key {
            request = request.header("X-ARENA-KEY", key);
        }

        let response = request
            .send()
            .await
            .map_err(|e| ApiError::NetworkError(e.to_string()))?;

        // Check HTTP status
        let status = response.status();
        if !status.is_success() {
            return Err(ApiError::ApiError(format!(
                "HTTP {} - {}",
                status,
                status.canonical_reason().unwrap_or("Unknown")
            )));
        }

        // Get raw text first for better error logging
        let raw_text = response.text().await
            .map_err(|e| ApiError::ParseError(format!("Failed to read response body: {}", e)))?;

        let api_response: ApiResponse<T> = serde_json::from_str(&raw_text)
            .map_err(|e| {
                tracing::error!("Failed to parse API response from {}: {}", url, e);
                tracing::error!("Raw response (first 2000 chars): {}", &raw_text[..raw_text.len().min(2000)]);
                ApiError::ParseError(e.to_string())
            })?;

        // Check if API returned ok: false
        if !api_response.ok {
            return Err(ApiError::ApiError(
                api_response
                    .error
                    .unwrap_or_else(|| "Unknown API error".to_string()),
            ));
        }

        Ok(api_response)
    }

    /// Make a direct GET request (without ApiResponse wrapper)
    /// Used for endpoints that return data directly without ok/function wrapper
    pub async fn get_direct<T: DeserializeOwned>(
        &self,
        endpoint: &str,
    ) -> Result<T, ApiError> {
        let url = format!("{}/api/{}", self.base_url, endpoint);

        tracing::debug!("API GET request (direct) to: {}", url);

        let mut request = self.client.get(&url);

        // Add API key header if available
        if let Some(ref key) = self.api_key {
            request = request.header("X-ARENA-KEY", key);
        }

        let response = request
            .send()
            .await
            .map_err(|e| ApiError::NetworkError(e.to_string()))?;

        // Check HTTP status
        if !response.status().is_success() {
            return Err(ApiError::ApiError(format!(
                "HTTP {} - {}",
                response.status(),
                response.status().canonical_reason().unwrap_or("Unknown")
            )));
        }

        let data: T = response
            .json()
            .await
            .map_err(|e| ApiError::ParseError(e.to_string()))?;

        Ok(data)
    }

    /// Make a POST request to an endpoint
    pub async fn post<T: DeserializeOwned, B: serde::Serialize>(
        &self,
        endpoint: &str,
        body: &B,
    ) -> Result<ApiResponse<T>, ApiError> {
        let url = format!("{}/api/{}", self.base_url, endpoint);

        tracing::debug!("API POST request to: {}", url);

        let mut request = self.client.post(&url).json(body);

        // Add API key header if available
        if let Some(ref key) = self.api_key {
            request = request.header("X-ARENA-KEY", key);
        }

        let response = request
            .send()
            .await
            .map_err(|e| ApiError::NetworkError(e.to_string()))?;

        // Check HTTP status
        if !response.status().is_success() {
            return Err(ApiError::ApiError(format!(
                "HTTP {} - {}",
                response.status(),
                response.status().canonical_reason().unwrap_or("Unknown")
            )));
        }

        let api_response: ApiResponse<T> = response
            .json()
            .await
            .map_err(|e| ApiError::ParseError(e.to_string()))?;

        // Check if API returned ok: false
        if !api_response.ok {
            return Err(ApiError::ApiError(
                api_response
                    .error
                    .unwrap_or_else(|| "Unknown API error".to_string()),
            ));
        }

        Ok(api_response)
    }
}
