use super::client::{Pr0GameApiClient, ApiError};
use super::types::{ApiResponse, GameSettings, CardData, UserDeck, UserProfile, UserDeckInfo, GameResult, GameResultResponse, RandomDeckInfo, UserCard, SaveDeckRequest, SaveDeckResponse, DeleteDeckRequest};
use crate::models::card::Card;

impl Pr0GameApiClient {
    /// Get game settings from API
    /// Endpoint: GET /api/getsettings
    pub async fn get_settings(&self) -> Result<GameSettings, ApiError> {
        let response = self.get::<GameSettings>("getsettings").await?;

        response.data.ok_or_else(|| {
            ApiError::ApiError("No data in settings response".to_string())
        })
    }

    /// Get all games played
    /// Endpoint: GET /api/getmatchresults
    pub async fn get_match_history(&self) -> Result<Vec<GameResult>, ApiError> {
        tracing::debug!("=== LOADING MATCH HISTORY FROM API ===");
        // API returns data directly as Vec<GameResult>, not wrapped in MatchHistory
        let response = self.get::<Vec<GameResult>>("getmatchresults").await?;
        let history = response.data.ok_or_else(|| {
            ApiError::ApiError("No data in matchhistory response".to_string())
        })?;

        tracing::info!("Loaded {} matches from API", history.len());
        for (i, game) in history.iter().enumerate() {
            tracing::debug!(
                "  [{}] id={:?} winner={}({:?}) loser={}({:?}) score={}:{} mode={} rounds={:?}",
                i,
                game.id,
                game.winner_id,
                game.winner_username,
                game.loser_id,
                game.loser_username,
                game.winner_points,
                game.loser_points,
                game.gamemode,
                game.data.as_ref().map(|d| d.len())
            );
            tracing::debug!(
                "       winner_avatar={:?} loser_avatar={:?}",
                game.winner_avatar,
                game.loser_avatar
            );
            if let Some(ref rounds) = game.data {
                for (r_idx, round) in rounds.iter().enumerate() {
                    tracing::debug!("       round[{}]: {:?}", r_idx, round);
                }
            }
        }

        Ok(history)
    }
    /// Get all available cards
    /// Endpoint: GET /api/getcards (hypothetical)
    pub async fn get_cards(&self) -> Result<Vec<Card>, ApiError> {
        let response = self.get::<CardData>("getcards").await?;

        let card_data = response.data.ok_or_else(|| {
            ApiError::ApiError("No data in cards response".to_string())
        })?;

        Ok(card_data.cards)
    }

    /// Get user's deck
    /// Endpoint: GET /api/getdeck?user_id=xxx (hypothetical)
    pub async fn get_user_deck(&self, user_id: &str) -> Result<Vec<Card>, ApiError> {
        let endpoint = format!("getdeck?deck_id={}", user_id);
        let response = self.get::<UserDeck>(&endpoint).await?;

        let deck = response.data.ok_or_else(|| {
            ApiError::ApiError("No data in deck response".to_string())
        })?;

        Ok(deck.cards)
    }

    /// Get a specific card by ID
    /// Endpoint: GET /api/getcard?id=xxx (hypothetical)
    pub async fn get_card(&self, card_id: u32) -> Result<Card, ApiError> {
        let endpoint = format!("getcard?id={}", card_id);
        let response = self.get::<Card>(&endpoint).await?;

        response.data.ok_or_else(|| {
            ApiError::ApiError("No data in card response".to_string())
        })
    }

    /// Get deck cards
    /// Endpoint: GET /api/getdeckcards?deck_id=deck_id
    /// Returns card data (id, name, image, combat_values)
    pub async fn get_deck_cards(&self, deck_id: i32) -> Result<Vec<Card>, ApiError> {
        let endpoint = format!("getdeckcards?deck_id={}", deck_id);
        let response = self.get::<Vec<Card>>(&endpoint).await?;
        response.data.ok_or_else(|| {
            ApiError::ApiError("No data in deck response".to_string())
        })
    }

    /// Get random deck info (metadata + user info, not cards)
    /// Endpoint: GET /api/getrandomdeck?user_id=xxx
    /// `user_id` is optional; if `None` the default value `0` will be used.
    /// Returns deck metadata and owner info (username, avatar)
    pub async fn get_random_deck_info(&self, user_id: Option<i32>) -> Result<RandomDeckInfo, ApiError> {
        let user_id = user_id.unwrap_or(0);
        let endpoint = format!("getrandomdeck?user_id={}", user_id);
        let response = self.get::<RandomDeckInfo>(&endpoint).await?;
        response.data.ok_or_else(|| {
            ApiError::ApiError("No data in random deck response".to_string())
        })
    }

    /// Get random deck with cards loaded
    /// Calls getrandomdeck for metadata, then getdeckcards for actual cards
    /// Returns (deck_info, cards)
    pub async fn get_random_deck_with_cards(&self, user_id: Option<i32>) -> Result<(RandomDeckInfo, Vec<Card>), ApiError> {
        let deck_info = self.get_random_deck_info(user_id).await?;
        let cards = self.get_deck_cards(deck_info.id).await?;
        Ok((deck_info, cards))
    }

    /// Get user profile (including avatar)
    /// Endpoint: GET /api/getuserprofile?user_id=xxx
    pub async fn get_user_profile(&self, user_id: &str) -> Result<UserProfile, ApiError> {
        let endpoint = format!("getuserprofile?user_id={}", user_id);
        let response = self.get::<UserProfile>(&endpoint).await?;

        response.data.ok_or_else(|| {
            ApiError::ApiError("No data in user profile response".to_string())
        })
    }

    /// Get user profile using authentication token
    /// Endpoint: GET /api/getuserprofile
    /// The token is sent in X-ARENA-KEY header and the API returns the authenticated user's profile
    pub async fn get_user_profile_with_token(&self, token: &str) -> Result<UserProfile, ApiError> {
        let url = format!("{}/api/getuserprofile", self.base_url);

        tracing::debug!("API GET request to: {} (with token)", url);

        let response = self.client
            .get(&url)
            .header("X-ARENA-KEY", token)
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

        let api_response: ApiResponse<UserProfile> = response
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

        api_response.data.ok_or_else(|| {
            ApiError::ApiError("No data in user profile response".to_string())
        })
    }

    /// Get user decks by user ID
    /// Endpoint: GET /api/getuserdecks?user_id=xxx
    /// Uses server API key (from .env) in X-ARENA-KEY header
    pub async fn get_user_decks_by_id(&self, user_id: i64) -> Result<Vec<UserDeckInfo>, ApiError> {
        let endpoint = format!("getuserdecks?user_id={}", user_id);
        let response = self.get::<Vec<UserDeckInfo>>(&endpoint).await?;

        response.data.ok_or_else(|| {
            ApiError::ApiError("No data in user decks response".to_string())
        })
    }

    /// Submit game result to API
    /// Endpoint: POST /api/savematchresult
    /// Sends the game outcome to the backend for recording
    pub async fn submit_game_result(&self, result: &GameResult) -> Result<(), ApiError> {
        let url = format!("{}/api/savematchresult", self.base_url);

        tracing::info!(
            "Submitting game result: winner={} ({}pts) vs loser={} ({}pts), mode={}, rounds_count={}",
            result.winner_id, result.winner_points,
            result.loser_id, result.loser_points,
            result.gamemode,
            result.data.as_ref().map(|d| d.len()).unwrap_or(0)
        );

        // Debug: log the full request details
        let payload_json = serde_json::to_string_pretty(result).unwrap_or_else(|_| "Failed to serialize".to_string());
        tracing::debug!("=== REQUEST DEBUG ===");
        tracing::debug!("URL: POST {}", url);
        tracing::debug!("Headers: Content-Type: application/json, X-ARENA-KEY: {}",
            self.api_key.as_ref().map(|k| format!("{}...", &k[..8.min(k.len())])).unwrap_or_else(|| "none".to_string())
        );
        tracing::debug!("Payload:\n{}", payload_json);

        let mut request = self.client.post(&url).json(result);

        // Add API key header if available
        if let Some(ref key) = self.api_key {
            request = request.header("X-ARENA-KEY", key);
        }

        let response = request
            .send()
            .await
            .map_err(|e| ApiError::NetworkError(e.to_string()))?;

        // Log response status and headers
        let status = response.status();
        tracing::debug!("=== RESPONSE DEBUG ===");
        tracing::debug!("Status: {}", status);
        tracing::debug!("Headers: {:?}", response.headers());

        // Get raw response body
        let response_text = response.text().await.unwrap_or_else(|e| format!("Failed to read body: {}", e));
        tracing::debug!("Response body: {}", response_text);

        // Check HTTP status
        if !status.is_success() {
            tracing::error!("Failed to submit game result: HTTP {} - {}", status, response_text);
            return Err(ApiError::ApiError(format!(
                "HTTP {} - {}",
                status,
                status.canonical_reason().unwrap_or("Unknown")
            )));
        }

        // Try to parse response from text
        let result_response: GameResultResponse = serde_json::from_str(&response_text)
            .map_err(|e| ApiError::ParseError(format!("Failed to parse '{}': {}", response_text, e)))?;

        if !result_response.ok {
            let error_msg = result_response.error.unwrap_or_else(|| "Unknown error".to_string());
            tracing::error!("API rejected game result: {}", error_msg);
            return Err(ApiError::ApiError(error_msg));
        }

        tracing::info!("Game result submitted successfully");
        Ok(())
    }

    // ==================== DECK EDITOR ENDPOINTS ====================

    /// Get all cards owned by a user
    /// Endpoint: GET /api/getusercards?user_id=xxx
    pub async fn get_user_cards(&self, user_id: i64) -> Result<Vec<UserCard>, ApiError> {
        let endpoint = format!("getusercards?user_id={}", user_id);
        let response = self.get::<Vec<UserCard>>(&endpoint).await?;

        response.data.ok_or_else(|| {
            ApiError::ApiError("No data in user cards response".to_string())
        })
    }

    /// Save a deck (create new or update existing)
    /// Endpoint: POST /api/saveuserdeck
    pub async fn save_user_deck(&self, request: &SaveDeckRequest) -> Result<SaveDeckResponse, ApiError> {
        let url = format!("{}/api/saveuserdeck", self.base_url);

        tracing::info!(
            "Saving deck for user {}: name='{}', cards={}, deck_id={:?}",
            request.user_id, request.name, request.cards.len(), request.deck_id
        );

        let mut http_request = self.client.post(&url).json(request);

        // Add API key header if available
        if let Some(ref key) = self.api_key {
            http_request = http_request.header("X-ARENA-KEY", key);
        }

        let response = http_request
            .send()
            .await
            .map_err(|e| ApiError::NetworkError(e.to_string()))?;

        if !response.status().is_success() {
            return Err(ApiError::ApiError(format!(
                "HTTP {} - {}",
                response.status(),
                response.status().canonical_reason().unwrap_or("Unknown")
            )));
        }

        let api_response: ApiResponse<SaveDeckResponse> = response
            .json()
            .await
            .map_err(|e| ApiError::ParseError(e.to_string()))?;

        if !api_response.ok {
            return Err(ApiError::ApiError(
                api_response.error.unwrap_or_else(|| "Unknown API error".to_string()),
            ));
        }

        api_response.data.ok_or_else(|| {
            ApiError::ApiError("No data in save deck response".to_string())
        })
    }

    /// Delete a deck
    /// Endpoint: POST /api/deletedeck
    pub async fn delete_deck(&self, deck_id: i32) -> Result<(), ApiError> {
        let url = format!("{}/api/deletedeck", self.base_url);

        tracing::info!("Deleting deck {}", deck_id);

        let request_body = DeleteDeckRequest { deck_id };
        let mut http_request = self.client.post(&url).json(&request_body);

        // Add API key header if available
        if let Some(ref key) = self.api_key {
            http_request = http_request.header("X-ARENA-KEY", key);
        }

        let response = http_request
            .send()
            .await
            .map_err(|e| ApiError::NetworkError(e.to_string()))?;

        if !response.status().is_success() {
            return Err(ApiError::ApiError(format!(
                "HTTP {} - {}",
                response.status(),
                response.status().canonical_reason().unwrap_or("Unknown")
            )));
        }

        let api_response: ApiResponse<()> = response
            .json()
            .await
            .map_err(|e| ApiError::ParseError(e.to_string()))?;

        if !api_response.ok {
            return Err(ApiError::ApiError(
                api_response.error.unwrap_or_else(|| "Unknown API error".to_string()),
            ));
        }

        tracing::info!("Deck {} deleted successfully", deck_id);
        Ok(())
    }
}
