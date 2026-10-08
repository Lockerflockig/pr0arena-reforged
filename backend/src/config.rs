#[derive(Debug, Clone)]
pub struct Config {
    pub host: String,
    pub port: u16,
    pub api_base_url: String,
    pub api_key: Option<String>,
    /// Optional test user name. When set, clients can authenticate without a token
    /// and will be logged in as this test user with deck ID 0.
    pub test_user: Option<String>,
    /// Optional path to local settings file (JSON). When set, settings are loaded
    /// from this file instead of the API. Useful for local testing.
    pub settings_file: Option<String>,

    // === Connection Timeouts ===
    /// Ping-Intervall in Sekunden (wie oft wird gepingt)
    pub ping_interval_secs: u64,
    /// Pong-Timeout in Sekunden (nach wie langer Zeit ohne Pong wird getrennt)
    pub pong_timeout_secs: u64,
    /// Session-Timeout in Sekunden (wie lange bleibt Session nach Disconnect erhalten)
    pub session_timeout_secs: u64,
    /// Claim-Victory-Delay in Sekunden (ab wann kann Gegner Sieg beanspruchen)
    pub claim_victory_delay_secs: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            host: std::env::var("HOST").unwrap_or_else(|_| "0.0.0.0".to_string()),
            port: std::env::var("PORT")
                .ok()
                .and_then(|p| p.parse().ok())
                .unwrap_or(8080),
            api_base_url: std::env::var("API_BASE_URL")
                .unwrap_or_else(|_| "https://tcg.pr0data.com".to_string()),
            api_key: std::env::var("API_KEY")
                .ok()
                .or_else(|| Some("user_def456".to_string())), // Development fallback
            test_user: std::env::var("TEST_USER").ok(),
            settings_file: std::env::var("SETTINGS_FILE").ok(),

            // Connection Timeouts
            ping_interval_secs: std::env::var("PING_INTERVAL_SECS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(30),
            pong_timeout_secs: std::env::var("PONG_TIMEOUT_SECS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(60),
            session_timeout_secs: std::env::var("SESSION_TIMEOUT_SECS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(120),
            claim_victory_delay_secs: std::env::var("CLAIM_VICTORY_DELAY_SECS")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(60),
        }
    }
}

impl Config {
    pub fn address(&self) -> String {
        format!("{}:{}", self.host, self.port)
    }
}
