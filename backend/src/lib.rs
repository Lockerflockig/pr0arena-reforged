use std::sync::Arc;
use std::collections::HashMap;
use tokio::sync::RwLock;

pub mod actions;
pub mod ai;
pub mod api;
pub mod auth;
pub mod config;
pub mod handlers;
pub mod messages;
pub mod models;
pub mod modes;
pub mod services;

use api::{CombatSettings, GameSettings};
use crate::api::{GameResult, Pr0GameApiClient};
use crate::config::Config;
use crate::handlers::connection::Manager;

/// Default combat settings used when API is unavailable
fn default_combat_settings() -> CombatSettings {
    CombatSettings {
        max_score: 5,
        initial_hand_size: 3,
        turn_time_limit: 30,
        chaos: api::ChaosModeSettings::default(),
        enabled_modes: api::EnabledGameModes::default(),
    }
}

/// Load settings from a local JSON file
fn load_settings_from_file(path: &str) -> Result<GameSettings, String> {
    let content = std::fs::read_to_string(path)
        .map_err(|e| format!("Failed to read settings file '{}': {}", path, e))?;

    serde_json::from_str(&content)
        .map_err(|e| format!("Failed to parse settings file '{}': {}", path, e))
}

/// Cache for combat settings loaded at server start
pub struct SettingsCache {
    settings: RwLock<CombatSettings>,
}

impl SettingsCache {
    pub fn new() -> Self {
        Self {
            settings: RwLock::new(default_combat_settings()),
        }
    }

    /// Get cached combat settings
    pub async fn get(&self) -> CombatSettings {
        self.settings.read().await.clone()
    }

    /// Update cached settings
    pub async fn set(&self, settings: CombatSettings) {
        let mut cache = self.settings.write().await;
        *cache = settings;
    }
}

impl Default for SettingsCache {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone)]
pub struct AppState {
    /// Zentraler Connection Manager (ersetzt SessionManager, Lobby, SpectatorManager)
    pub manager: Arc<Manager>,
    pub game_store: Arc<services::game_store::GameStore>,
    pub game_mode: Arc<modes::ClassicMode>,
    pub ai_mode: Arc<modes::AiMode>,
    pub chaos_mode: Arc<modes::ChaosMode>,
    pub ready_players: Arc<RwLock<HashMap<String, (u64, Vec<String>)>>>,
    pub api_client: Arc<Pr0GameApiClient>,
    pub jwt_validator: Arc<auth::JwtValidator>,
    pub settings_cache: Arc<SettingsCache>,
    pub config: Config,
    pub history: Arc<RwLock<Vec<GameResult>>>,
}

impl AppState {
    pub async fn new(config: Config) -> Self {
        // Use api_key for both JWT validation and API calls
        let jwt_secret = config.api_key.clone().unwrap_or_default();

        // Create api_client first so we can use it to load history
        let api_client = Arc::new(Pr0GameApiClient::new(config.api_base_url.clone(), config.api_key.clone()));
        let history = Self::load_match_history(&api_client).await;

        if config.test_user.is_some() {
            tracing::warn!("TEST_USER is enabled - clients can authenticate without a token!");
        }

        Self {
            manager: Arc::new(Manager::new()),
            game_store: Arc::new(services::game_store::GameStore::new()),
            game_mode: Arc::new(modes::ClassicMode::new()),
            ai_mode: Arc::new(modes::AiMode::new()),
            chaos_mode: Arc::new(modes::ChaosMode::new()),
            ready_players: Arc::new(RwLock::new(HashMap::new())),
            api_client,
            jwt_validator: Arc::new(auth::JwtValidator::new(&jwt_secret, config.api_base_url.clone(), config.api_base_url.clone())),
            settings_cache: Arc::new(SettingsCache::new()),
            config,
            history: Arc::new(RwLock::new(history)),
        }
    }

    /// safely loads the match-history from the pr0game-api
    pub async fn load_match_history(api_client: &Arc<Pr0GameApiClient>) -> Vec<GameResult> {
        api_client.get_match_history().await.unwrap_or_else(|e| {
            tracing::warn!("failed to load match-history from API: {}", e);
            Vec::new()
        })
    }

    /// Gibt den test_user zurück (für Kompatibilität)
    pub fn test_user(&self) -> Option<&str> {
        self.config.test_user.as_deref()
    }

    /// Load combat settings from file (if configured) or API, and cache them
    pub async fn load_combat_settings(&self) -> CombatSettings {
        // Try loading from file first if configured
        if let Some(ref path) = self.config.settings_file {
            match load_settings_from_file(path) {
                Ok(settings) => {
                    let cs = &settings.combat_settings;
                    tracing::info!(
                        "Loaded combat settings from file '{}': max_score={}, initial_hand_size={}, turn_time_limit={}",
                        path, cs.max_score, cs.initial_hand_size, cs.turn_time_limit
                    );
                    tracing::info!(
                        "Enabled modes: classic={}, ai={}, chaos={}",
                        cs.enabled_modes.classic, cs.enabled_modes.ai, cs.enabled_modes.chaos
                    );
                    if cs.enabled_modes.chaos {
                        tracing::info!(
                            "Chaos settings: counter_uses={}, counter_bonus={}, sabotage_uses={}, mind_swap_uses={}",
                            cs.chaos.chaos_counter_uses, cs.chaos.chaos_counter_bonus,
                            cs.chaos.sabotage_uses, cs.chaos.mind_swap_uses
                        );
                    }
                    self.settings_cache.set(settings.combat_settings.clone()).await;
                    return settings.combat_settings;
                }
                Err(e) => {
                    tracing::warn!("{}", e);
                    tracing::warn!("Falling back to API settings...");
                }
            }
        }

        // Load from API
        match self.api_client.get_settings().await {
            Ok(settings) => {
                let cs = &settings.combat_settings;
                tracing::info!(
                    "Loaded combat settings from API: max_score={}, initial_hand_size={}, turn_time_limit={}",
                    cs.max_score, cs.initial_hand_size, cs.turn_time_limit
                );
                tracing::info!(
                    "Enabled modes: classic={}, ai={}, chaos={}",
                    cs.enabled_modes.classic, cs.enabled_modes.ai, cs.enabled_modes.chaos
                );
                if cs.enabled_modes.chaos {
                    tracing::info!(
                        "Chaos settings: counter_uses={}, counter_bonus={}, sabotage_uses={}, mind_swap_uses={}",
                        cs.chaos.chaos_counter_uses, cs.chaos.chaos_counter_bonus,
                        cs.chaos.sabotage_uses, cs.chaos.mind_swap_uses
                    );
                }
                self.settings_cache.set(settings.combat_settings.clone()).await;
                settings.combat_settings
            }
            Err(e) => {
                tracing::warn!("Failed to load settings from API: {}. Using defaults.", e);
                default_combat_settings()
            }
        }
    }

    /// Get cached combat settings
    pub async fn get_combat_settings(&self) -> CombatSettings {
        self.settings_cache.get().await
    }

    /// Refresh combat settings from API
    pub async fn refresh_combat_settings(&self) -> CombatSettings {
        self.load_combat_settings().await
    }
}
