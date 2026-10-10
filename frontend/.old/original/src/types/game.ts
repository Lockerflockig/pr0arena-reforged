// === KARTEN & GAME STATE ===

export interface CombatValue {
  unit: string  // z.B. "Reputation", "Diplomatie", etc.
  value: string // Wert als String, z.B. "85"
}

export interface Card {
  id: number
  card_name: string
  base_card_id: number
  image_url: string
  combat_values: CombatValue[]
}

// Trait ist dynamisch und kommt vom Server
export type Trait = string

export type ViewType = 'lobby' | 'game' | 'result' | 'spectator' | 'deck_editor'

export type GamePhase =
  | 'waiting_for_opponent'
  | 'redraw_selection'  // Neue Phase: Karten zum Neu-Ziehen auswählen
  | 'select_card'
  | 'select_trait'
  | 'opponent_selecting'
  | 'cards_played'
  | 'battle'
  | 'drawing'
  | 'game_end'

// === CLIENT -> SERVER MESSAGES ===

export interface ClientAuthenticate {
  type: 'authenticate'
  token: string
}

export interface ClientQueueJoin {
  type: 'queue_join'
  deck_id: number
  game_mode: string
  session_token: string
}

export interface ClientRefreshDecks {
  type: 'refresh_decks'
  session_token: string
}

export interface ClientQueueLeave {
  type: 'queue_leave'
}

export interface ClientSelectCard {
  type: 'select_card'
  card_id: number
}

export interface ClientSelectTrait {
  type: 'select_trait'
  trait: Trait
}

export interface ClientPlayerReady {
  type: 'player_ready'
}

// ClientReconnect entfernt - Server erkennt automatisch ob User neu ist oder reconnected

export interface ClientClaimVictory {
  type: 'claim_victory'
  session_token: string
}

export interface ClientRedrawCards {
  type: 'redraw_cards'
  card_ids: number[]  // IDs der Karten die abgeworfen werden sollen
}

export interface ClientUseSpecial {
  type: 'use_special'
  special: 'chaos_counter' | 'sabotage' | 'mind_swap'
  card_id?: number  // Für Mind Swap
  session_token: string
}

export type ClientMessage =
  | ClientQueueJoin
  | ClientQueueLeave
  | ClientSelectCard
  | ClientSelectTrait
  | ClientPlayerReady
  | ClientClaimVictory
  | ClientRefreshDecks
  | ClientRedrawCards
  | ClientSpectateJoin
  | ClientSpectateLeave
  | ClientUseSpecial
  | ClientGetHistory
  | ClientGetUserCards
  | ClientSaveDeck
  | ClientDeleteDeck
  | ClientGetDeckCards

// === SERVER -> CLIENT MESSAGES ===

export interface ServerConnected {
  type: 'connected'
  player_id: string
  session_token: string
  username: string
  avatar: string
  decks: Deck[]
  game_modes: GameMode[]
}

export interface ServerPong {
  type: 'pong'
}

export interface ServerQueueUpdate {
  type: 'queue_update'
  position: number
  estimated_wait: number
}

export interface ServerQueueLeft {
  type: 'queue_left'
}

export interface ServerQueueJoined {
  type: 'queue_joined'
}

// Spieler in der Queue
export interface QueuePlayer {
  player_id: string
  username: string
  avatar?: string
  game_mode: string
}

export interface ServerQueueStatus {
  type: 'queue_status'
  players: QueuePlayer[]
}

export interface ServerMatchFound {
  type: 'match_found'
  game_id: string
  opponent_id: string
}

export interface ServerGameStart {
  type: 'game_start'
  game_id: string
  game_mode?: string
  opponent_name: string
  player_avatar?: string
  opponent_avatar?: string
  your_hand: Card[]
  your_deck_count: number
  opponent_card_count: number
  opponent_deck_count: number
  starting_player: 'player' | 'opponent'
  // Chaos-Modus spezifisch
  chaos_counter_uses?: number
  sabotage_uses?: number
  mind_swap_uses?: number
}

export interface ServerPhaseChange {
  type: 'phase_change'
  phase: GamePhase
  time_limit?: number
}

export interface ServerCardSelected {
  type: 'card_selected'
  player: 'player' | 'opponent'
}

export interface ServerCardPlayed {
  type: 'card_played'
  player: 'player' | 'opponent'
  card?: Card  // nur bei eigener Karte oder nach reveal
  card_index?: number  // welche Gegnerkarte gespielt wurde
  trait?: Trait  // gewählter Trait (wenn Karte revealed wird)
}

export interface ServerBattleResult {
  type: 'battle_result'
  player_card: Card
  opponent_card: Card
  trait: Trait
  player_value: number
  opponent_value: number
  winner: 'player' | 'opponent' | 'draw'
  player_score: number
  opponent_score: number
  next_turn?: 'player' | 'opponent' | null
}

export interface ServerDrawCard {
  type: 'draw_card'
  card: Card
  your_deck_count: number
  opponent_card_count: number
  opponent_deck_count: number
}

export interface ServerOpponentDrew {
  type: 'opponent_drew'
  opponent_card_count: number
  opponent_deck_count: number
}

export interface ServerGameEnd {
  type: 'game_end'
  winner: 'player' | 'opponent' | 'draw'
  player_score: number
  opponent_score: number
  rating_change?: number
}

export interface ServerTimerStarted {
  type: 'timer_started'
  duration: number
  is_your_turn: boolean
}

export interface ServerError {
  type: 'error'
  message: string
  code?: string
}

export interface ServerBatch {
  type: 'batch'
  sequence: number
  messages: ServerMessage[]
}

// Bereits verbunden (blockiert)
export interface ServerAlreadyConnected {
  type: 'already_connected'
}

// Gegner hat Verbindung verloren
export interface ServerOpponentDisconnected {
  type: 'opponent_disconnected'
  reconnect_timeout: number      // 60 Sekunden
  claim_victory_available_in: number  // 30 Sekunden
}

// Gegner ist zurück
export interface ServerOpponentReconnected {
  type: 'opponent_reconnected'
}

// Claim Victory Button aktivieren
export interface ServerClaimVictoryAvailable {
  type: 'claim_victory_available'
}

// Sieg durch Claim
export interface ServerVictoryClaimed {
  type: 'victory_claimed'
  reason: string
}

// Niederlage durch Disconnect
export interface ServerDefeatByDisconnect {
  type: 'defeat_by_disconnect'
  reason: string
}

// Decks wurden aktualisiert
export interface ServerDecksRefreshed {
  type: 'decks_refreshed'
  decks: Deck[]
}

// Redraw abgeschlossen - neue Karten vom Server
export interface ServerRedrawComplete {
  type: 'redraw_complete'
  new_cards: Card[]  // Die neu gezogenen Karten
  your_deck_count: number  // Aktualisierter Deck-Count
}

// Game State für Reconnect - kompletter Spielzustand
export interface ServerGameState {
  type: 'game_state'
  game_id: string
  game_mode?: string
  opponent_name: string
  your_hand: Card[]
  your_deck_count: number
  opponent_card_count: number
  opponent_deck_count: number
  player_avatar?: string
  opponent_avatar?: string
  phase: GamePhase
  player_score: number
  opponent_score: number
  your_played_card?: Card
  opponent_played_card?: Card
  opponent_has_played: boolean
  opponent_disconnected?: boolean
  selected_trait?: string
  current_turn: 'player' | 'opponent'
  // Chaos-Modus spezifisch
  chaos_counter_uses?: number
  sabotage_uses?: number
  mind_swap_uses?: number
}

// === SPECTATOR TYPES ===

// Info über ein laufendes Spiel (für Lobby-Liste)
export interface ActiveGameInfo {
  game_id: string
  player1_name: string
  player2_name: string
  player1_avatar?: string
  player2_avatar?: string
  game_mode: string
  spectator_count: number
}

// Liste aller aktiven Spiele
export interface ServerGamesList {
  type: 'games_list'
  games: ActiveGameInfo[]
}

// Neues Spiel hinzugefügt
export interface ServerGameAdded {
  type: 'game_added'
  game: ActiveGameInfo
}

// Spiel entfernt (beendet)
export interface ServerGameRemoved {
  type: 'game_removed'
  game_id: string
}

// Spieler-Info für Spectator (mit allen Details)
export interface SpectatorPlayerInfo {
  name: string
  avatar?: string
  hand: Card[]
  deck_count: number
  score: number
  selected_card?: Card
  selected_trait?: string
}

// Kompletter Spielzustand für Spectator
export interface ServerSpectateState {
  type: 'spectate_state'
  game_id: string
  game_mode: string
  phase: GamePhase
  current_turn: 'player1' | 'player2'
  player1: SpectatorPlayerInfo
  player2: SpectatorPlayerInfo
}

// Spielzustand-Update für Spectator
export interface ServerSpectateUpdate {
  type: 'spectate_update'
  // Optionale Felder - nur was sich geändert hat
  player1_hand?: Card[]
  player2_hand?: Card[]
  player1_deck_count?: number
  player2_deck_count?: number
  player1_selected_card?: Card
  player2_selected_card?: Card
  player1_selected_trait?: string
  player2_selected_trait?: string
  phase?: GamePhase
  current_turn?: 'player1' | 'player2'
  player1_score?: number
  player2_score?: number
  // Battle Result für Animation
  battle_result?: {
    winner: 'player1' | 'player2' | 'draw'
    trait: string
    player1_value: number
    player2_value: number
    // Karten optional falls vom Backend mitgesendet
    player1_card?: Card
    player2_card?: Card
  }
  // Chaos-Modus: Special-Event für Spectators
  special_event?: {
    special: 'chaos_counter' | 'sabotage' | 'mind_swap'
    player: 'player1' | 'player2'
    random_card?: Card
    bonus?: number
    destroyed_card?: Card
    swapped_cards?: { from: Card; to: Card }
  }
}

// Spectator hat verlassen / wurde entfernt
export interface ServerSpectateLeft {
  type: 'spectate_left'
  reason?: string
}

export type ServerMessage =
  | ServerConnected
  | ServerPong
  | ServerQueueUpdate
  | ServerQueueLeft
  | ServerQueueJoined
  | ServerQueueStatus
  | ServerMatchFound
  | ServerGameStart
  | ServerGameState
  | ServerPhaseChange
  | ServerCardSelected
  | ServerCardPlayed
  | ServerBattleResult
  | ServerDrawCard
  | ServerOpponentDrew
  | ServerGameEnd
  | ServerTimerStarted
  | ServerError
  | ServerBatch
  | ServerAlreadyConnected
  | ServerOpponentDisconnected
  | ServerOpponentReconnected
  | ServerClaimVictoryAvailable
  | ServerVictoryClaimed
  | ServerDefeatByDisconnect
  | ServerDecksRefreshed
  | ServerRedrawComplete
  | ServerGamesList
  | ServerGameAdded
  | ServerGameRemoved
  | ServerSpectateState
  | ServerSpectateUpdate
  | ServerSpectateLeft
  | ServerSpecialUsed
  | ServerSpectateSpecialUsed
  | ServerMatchHistory
  | ServerUserCards
  | ServerDeckSaved
  | ServerDeckDeleted
  | ServerDeckCards

// === CHAOS MODE TYPES ===

export type ChaosSpecial = 'chaos_counter' | 'sabotage' | 'mind_swap'

export interface ServerSpecialUsed {
  type: 'special_used'
  special: ChaosSpecial
  player: 'player' | 'opponent'
  uses_remaining: number
  // Chaos Counter spezifisch
  random_card?: Card
  bonus?: number
  // Sabotage spezifisch
  destroyed_card?: Card
  opponent_deck_count?: number
  // Mind Swap spezifisch
  new_card?: Card
  given_card_id?: number
  received_card?: Card
  lost_card_id?: number
}

// Spectator-Version für Special-Events
export interface ServerSpectateSpecialUsed {
  type: 'spectate_special_used'
  special: ChaosSpecial
  player: 'player1' | 'player2'
  card?: Card           // Chaos Counter: die Zufallskarte
  bonus?: number        // Chaos Counter: Bonus-Wert
  destroyed_card?: Card // Sabotage: zerstörte Karte
}

export interface ClientSpectateJoin {
  type: 'spectate_join'
  session_token: string
  game_id: string
}

export interface ClientSpectateLeave {
  type: 'spectate_leave'
  session_token: string
}

export interface ClientGetHistory {
  type: 'get_history'
  session_token: string
  user_id: number
}

// === DECK EDITOR CLIENT MESSAGES ===

export interface ClientGetUserCards {
  type: 'get_user_cards'
  session_token: string
}

export interface ClientSaveDeck {
  type: 'save_deck'
  session_token: string
  name: string
  cards: number[]  // Array von Card IDs
  deck_id?: number  // Optional: Wenn vorhanden = Update, sonst = Neu
}

export interface ClientDeleteDeck {
  type: 'delete_deck'
  session_token: string
  deck_id: number
}

export interface ClientGetDeckCards {
  type: 'get_deck_cards'
  session_token: string
  deck_id: number
}

// === MATCH HISTORY ===

export interface RoundLog {
  round: number
  winner_card_name: string
  winner_trait: string
  winner_value: number
  loser_card_name: string
  loser_trait: string
  loser_value: number
  winner_player: 'winner' | 'loser'  // Bezieht sich auf den Match-Gewinner
}

export interface GameResult {
  id?: number
  winner_id: number
  winner_username?: string
  loser_id: number
  loser_username?: string
  winner_points: number
  loser_points: number
  fought_at?: string
  winner_deck_id: number
  loser_deck_id: number
  gamemode: string
  pvp_flag: number
  human_id?: number
  data?: RoundLog[]
}

export interface ServerMatchHistory {
  type: 'match_history'
  matches: GameResult[]
}

// === DECK EDITOR SERVER MESSAGES ===

// Karte wie sie im Deck-Editor angezeigt wird
export interface UserCard {
  id: number
  name: string
  internal_name: string
  base_card_id: number
  thumbnail_url: string
}

export interface ServerUserCards {
  type: 'user_cards'
  cards: UserCard[]
}

export interface ServerDeckSaved {
  type: 'deck_saved'
  deck_id: number
  name: string
}

export interface ServerDeckDeleted {
  type: 'deck_deleted'
  deck_id: number
}

// Karte im Deck (mit mehr Details)
export interface DeckCard {
  id: number
  name: string
  base_card_id: number
  image_url: string
}

export interface ServerDeckCards {
  type: 'deck_cards'
  deck_id: number
  cards: DeckCard[]
}

// === LOBBY ===

export interface Deck {
  id: number
  name: string
  image?: string
}

export interface GameMode {
  id: string
  name: string
  description: string
}
