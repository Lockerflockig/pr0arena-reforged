import { defineStore } from 'pinia'
import type {
  Card,
  Trait,
  GamePhase,
  ViewType,
  Deck,
  GameMode,
  ServerConnected,
  ServerGameStart,
  ServerGameState,
  ServerCardPlayed,
  ServerBattleResult,
  ServerDrawCard,
  ServerGameEnd,
  ServerError,
  ServerOpponentDisconnected,
  ServerVictoryClaimed,
  ServerDefeatByDisconnect,
  ServerDecksRefreshed,
  ServerRedrawComplete,
  ActiveGameInfo,
  ServerGamesList,
  ServerGameAdded,
  ServerGameRemoved,
  ServerSpectateState,
  ServerSpectateUpdate,
  ServerSpectateSpecialUsed,
  SpectatorPlayerInfo,
  QueuePlayer,
  ServerQueueStatus,
  ServerSpecialUsed,
  GameResult,
  ServerMatchHistory,
  UserCard,
  DeckCard,
  ServerUserCards,
  ServerDeckSaved,
  ServerDeckDeleted,
  ServerDeckCards,
} from '../types/game'
import { logger } from '../utils/logger'

// BattleResult für lokale Anzeige
export interface BattleResultDisplay {
  playerCard: Card
  opponentCard: Card
  trait: Trait
  winner: 'player' | 'opponent' | 'draw'
  playerValue: number  // Tatsächlicher Kampfwert (inkl. Bonus)
  opponentValue: number  // Tatsächlicher Kampfwert (inkl. Bonus)
}

interface GameState {
  // Connection
  connectionStatus: 'disconnected' | 'connecting' | 'connected' | 'error'
  reconnectAttempt: number
  maxReconnectAttempts: number
  playerId: string | null

  // Lobby
  currentView: ViewType
  queuePosition: number | null
  estimatedWait: number | null
  matchFound: boolean
  availableDecks: Deck[]
  availableGameModes: GameMode[]
  lobbyDataLoaded: boolean  // True wenn Decks/Modes vom Server empfangen wurden

  // Game Info
  gameId: string | null
  playerName: string
  opponentName: string
  playerAvatar: string | null
  opponentAvatar: string | null

  // Cards
  hand: Card[]
  deckCount: number
  opponentCardCount: number
  opponentDeckCount: number

  // Game Mode
  gameMode: string | null

  // Chaos Mode Special Uses
  chaosCounterUses: number
  sabotageUses: number
  mindSwapUses: number
  // Chaos Mode UI State
  mindSwapSelecting: boolean  // Ob Mind Swap Kartenauswahl aktiv ist
  chaosCounterActive: boolean  // Ob Chaos Counter aktiviert wurde (blockiert weitere Aktionen)
  chaosCounterCard: Card | null  // Die für Chaos Counter ausgewählte Karte (zur Anzeige)
  lastSpecialEvent: ServerSpecialUsed | null  // Letztes Special-Event für Animation

  // Game State
  phase: GamePhase
  currentTurn: 'player' | 'opponent'
  selectedCard: Card | null
  opponentSelectedCard: Card | null
  opponentPlayingIndex: number | null
  selectedTrait: Trait | null
  opponentSelectedTrait: Trait | null

  // Battle
  battleResult: BattleResultDisplay | null

  // Score
  playerScore: number
  opponentScore: number
  maxScore: number
  gameWinner: 'player' | 'opponent' | 'draw' | null

  isMyTurn: boolean

  // Locked State (nach Play-Button)
  selectionLocked: boolean

  // Drawing
  drawingCard: Card | null

  // Next turn (stored from battle result for use after animation)
  pendingNextTurn: 'player' | 'opponent' | null

  // Pending game end (stored when game_end arrives during battle animation)
  pendingGameEnd: { winner: 'player' | 'opponent' | 'draw', playerScore: number, opponentScore: number } | null

  // Redraw-Phase (Karten-Austausch am Spielbeginn)
  redrawSelectedCards: number[]  // IDs der Karten die ausgetauscht werden sollen
  redrawConfirmed: boolean  // Ob Redraw bestätigt wurde

  // Error
  lastError: string | null

  // Opponent Disconnect Tracking
  opponentDisconnected: boolean
  opponentReconnectCountdown: number | null  // Sekunden bis Auto-Forfeit
  canClaimVictory: boolean
  disconnectReason: string | null
  disconnectCountdownInterval: ReturnType<typeof setInterval> | null

  // === LOBBY ===
  activeGames: ActiveGameInfo[]  // Liste aller laufenden Spiele
  queuePlayers: QueuePlayer[]  // Spieler in der Warteschlange

  // === SPECTATOR ===
  isSpectator: boolean  // Ob wir gerade zuschauen
  spectatingGameId: string | null  // Welches Spiel wir anschauen
  spectatorPlayer1: SpectatorPlayerInfo | null
  spectatorPlayer2: SpectatorPlayerInfo | null
  spectatorCurrentTurn: 'player1' | 'player2' | null
  spectatorPhase: GamePhase | null
  spectatorGameMode: string | null
  spectatorBattleResult: {
    winner: 'player1' | 'player2' | 'draw'
    trait: string
    player1Value: number
    player2Value: number
  } | null
  spectatorLastSpecialEvent: ServerSpectateSpecialUsed | null  // Letztes Special-Event für Zuschauer-Animation

  // === MATCH HISTORY ===
  matchHistory: GameResult[]
  matchHistoryLoading: boolean
  showMatchHistory: boolean

  // Battle Animation Protection
  spectatorBattleAnimationActive: boolean

  // === DECK EDITOR ===
  deckEditorUserCards: UserCard[]           // Alle Karten des Users
  deckEditorLoading: boolean                // Lädt gerade Daten
  deckEditorDeckCards: DeckCard[]           // Karten des aktuell bearbeiteten Decks
  deckEditorDeckId: number | null           // ID des bearbeiteten Decks (null = neues Deck)
  deckEditorDeckName: string                // Name des bearbeiteten Decks
  deckEditorSelectedCardIds: number[]       // IDs der ausgewählten Karten für das Deck
  deckEditorSaving: boolean                 // Speichert gerade
  deckEditorError: string | null            // Fehlermeldung
  recentlyDeletedDeckIds: Set<number>       // Kürzlich gelöschte Deck-IDs (für Race-Condition-Fix)
  deckEditorOriginalName: string            // Original Name beim Laden (für Dirty-Check)
  deckEditorOriginalCardIds: number[]       // Original Karten-IDs beim Laden (für Dirty-Check)
}

export const useGameStore = defineStore('game', {
  state: (): GameState => ({
    // Connection
    connectionStatus: 'disconnected',
    reconnectAttempt: 0,
    maxReconnectAttempts: 5,
    playerId: null,

    // Lobby
    currentView: 'lobby',
    queuePosition: null,
    estimatedWait: null,
    matchFound: false,
    availableDecks: [],
    availableGameModes: [],
    lobbyDataLoaded: false,

    // Game Info
    gameId: null,
    playerName: 'Spieler',
    opponentName: 'Gegner',
    playerAvatar: null,
    opponentAvatar: null,

    // Cards - Dummy Daten für Testing (neue Struktur)
    hand: [
      {
        id: 1,
        card_name: 'Ballermann',
        base_card_id: 1,
        image_url: 'https://placehold.co/140x200/1a1a2e/gold?text=Ballermann',
        combat_values: [
          { unit: 'Reputation', value: '92' },
          { unit: 'Diplomatie', value: '90' },
          { unit: 'Aggressivität', value: '87' },
          { unit: 'Ausdauer', value: '96' },
          { unit: 'Taktik', value: '95' },
          { unit: 'Aktivität', value: '92' }
        ]
      },
      {
        id: 2,
        card_name: 'Ganroc',
        base_card_id: 2,
        image_url: 'https://placehold.co/140x200/1a1a2e/gold?text=Ganroc',
        combat_values: [
          { unit: 'Reputation', value: '45' },
          { unit: 'Diplomatie', value: '60' },
          { unit: 'Aggressivität', value: '80' },
          { unit: 'Ausdauer', value: '70' },
          { unit: 'Taktik', value: '55' },
          { unit: 'Aktivität', value: '40' }
        ]
      },
      {
        id: 3,
        card_name: 'Unnamed1',
        base_card_id: 3,
        image_url: 'https://placehold.co/140x200/1a1a2e/gold?text=Unnamed1',
        combat_values: [
          { unit: 'Reputation', value: '78' },
          { unit: 'Diplomatie', value: '85' },
          { unit: 'Aggressivität', value: '30' },
          { unit: 'Ausdauer', value: '50' },
          { unit: 'Taktik', value: '90' },
          { unit: 'Aktivität', value: '65' }
        ]
      }
    ],
    deckCount: 20,
    opponentCardCount: 5,
    opponentDeckCount: 15,

    // Game Mode
    gameMode: null,

    // Chaos Mode
    chaosCounterUses: 0,
    sabotageUses: 0,
    mindSwapUses: 0,
    mindSwapSelecting: false,
    chaosCounterActive: false,
    chaosCounterCard: null,
    lastSpecialEvent: null,

    // Game State
    phase: 'select_card',
    currentTurn: 'player',
    selectedCard: null,
    opponentSelectedCard: null,
    opponentPlayingIndex: null,
    selectedTrait: null,
    opponentSelectedTrait: null,

    // Battle
    battleResult: null,

    // Score
    playerScore: 0,
    opponentScore: 0,
    maxScore: 3,
    gameWinner: null,

    isMyTurn: false,

    // Locked State
    selectionLocked: false,

    // Drawing
    drawingCard: null,

    // Next turn (stored from battle result)
    pendingNextTurn: null,

    // Pending game end (stored when game_end arrives during battle animation)
    pendingGameEnd: null,

    // Redraw-Phase
    redrawSelectedCards: [],
    redrawConfirmed: false,

    // Error
    lastError: null,

    // Opponent Disconnect Tracking
    opponentDisconnected: false,
    opponentReconnectCountdown: null,
    canClaimVictory: false,
    disconnectReason: null,
    disconnectCountdownInterval: null,

    // === LOBBY ===
    activeGames: [],
    queuePlayers: [],

    // === SPECTATOR ===
    isSpectator: false,
    spectatingGameId: null,
    spectatorPlayer1: null,
    spectatorPlayer2: null,
    spectatorCurrentTurn: null,
    spectatorPhase: null,
    spectatorGameMode: null,
    spectatorBattleResult: null,
    spectatorLastSpecialEvent: null,

    // === MATCH HISTORY ===
    matchHistory: [],
    matchHistoryLoading: false,
    showMatchHistory: false,

    // Battle Animation Protection
    spectatorBattleAnimationActive: false,

    // === DECK EDITOR ===
    deckEditorUserCards: [],
    deckEditorLoading: false,
    deckEditorDeckCards: [],
    deckEditorDeckId: null,
    deckEditorDeckName: '',
    deckEditorSelectedCardIds: [],
    deckEditorSaving: false,
    deckEditorError: null,
    recentlyDeletedDeckIds: new Set(),
    deckEditorOriginalName: '',
    deckEditorOriginalCardIds: []
  }),

  getters: {
    // Prüft ob das Deck ungespeicherte Änderungen hat
    deckEditorIsDirty(): boolean {
      // Neues Deck ist immer "dirty" bis es gespeichert wurde
      if (this.deckEditorDeckId === null && this.deckEditorDeckName.trim() !== '') {
        return true
      }
      // Kein Deck ausgewählt = nicht dirty
      if (this.deckEditorDeckId === null && this.deckEditorDeckName.trim() === '') {
        return false
      }
      // Name geändert?
      if (this.deckEditorDeckName !== this.deckEditorOriginalName) {
        return true
      }
      // Karten geändert? (Vergleiche sortierte Arrays)
      const currentIds = [...this.deckEditorSelectedCardIds].sort((a, b) => a - b)
      const originalIds = [...this.deckEditorOriginalCardIds].sort((a, b) => a - b)
      if (currentIds.length !== originalIds.length) {
        return true
      }
      for (let i = 0; i < currentIds.length; i++) {
        if (currentIds[i] !== originalIds[i]) {
          return true
        }
      }
      return false
    }
  },

  actions: {
    // === SERVER MESSAGE HANDLERS ===

    handleConnected(data: ServerConnected) {
      logger.game('handleConnected:', data)
      this.playerId = data.player_id
      this.playerName = data.username
      this.playerAvatar = data.avatar
      this.availableDecks = data.decks
      this.availableGameModes = data.game_modes
      this.lobbyDataLoaded = true
      // Spielliste leeren - wird vom Server mit games_list aktualisiert
      this.activeGames = []
    },

    handleDecksRefreshed(data: ServerDecksRefreshed) {
      logger.game('Decks refreshed:', data.decks.length)
      // Filtere kürzlich gelöschte Decks heraus (Race-Condition-Fix)
      this.availableDecks = data.decks.filter(d => !this.recentlyDeletedDeckIds.has(d.id))
    },

    // Reconnect: Kompletten Spielzustand wiederherstellen
    handleGameState(data: ServerGameState) {
      logger.game('handleGameState - Reconnect zum Spiel:', data.game_id)

      // Spiel-Info setzen
      this.gameId = data.game_id
      this.opponentName = data.opponent_name
      this.playerAvatar = data.player_avatar ?? null
      this.opponentAvatar = data.opponent_avatar ?? null

      // Karten und Decks
      this.hand = data.your_hand
      this.deckCount = data.your_deck_count
      this.opponentCardCount = data.opponent_card_count
      this.opponentDeckCount = data.opponent_deck_count

      // Spielstand
      this.playerScore = data.player_score
      this.opponentScore = data.opponent_score
      this.phase = data.phase
      this.isMyTurn = data.current_turn === 'player'

      // Gespielte Karten in dieser Runde
      if (data.your_played_card) {
        this.selectedCard = data.your_played_card
        this.selectionLocked = true
      } else {
        this.selectedCard = null
        this.selectionLocked = false
      }

      // Gewählter Trait
      if (data.selected_trait) {
        this.selectedTrait = data.selected_trait
        // Wenn wir eine Karte gespielt haben, war der Trait von uns oder vom Gegner
        if (data.your_played_card) {
          // Trait ist bereits gesetzt
        } else if (data.opponent_has_played) {
          // Gegner hat gespielt und Trait gewählt
          this.opponentSelectedTrait = data.selected_trait
        }
      } else {
        this.selectedTrait = null
        this.opponentSelectedTrait = null
      }

      // Gegner-Status (ob gespielt)
      if (data.opponent_has_played) {
        this.opponentPlayingIndex = 0  // Placeholder für verdeckte Karte
        // Wenn die Karte mitgeschickt wurde (z.B. in cards_played Phase), zeige sie an
        this.opponentSelectedCard = data.opponent_played_card ?? null
      } else {
        this.opponentSelectedCard = null
        this.opponentPlayingIndex = null
      }

      // Gegner-Disconnect-Status wiederherstellen
      this.opponentDisconnected = data.opponent_disconnected ?? false

      // Wechsle zur Spiel-View
      this.currentView = 'game'

      // Redraw State zurücksetzen (falls nicht in redraw phase)
      if (data.phase !== 'redraw_selection') {
        this.redrawSelectedCards = []
        this.redrawConfirmed = false
      }

      // Timer etc. wird vom Server separat gesendet
      this.gameWinner = null
      this.battleResult = null
      this.drawingCard = null
      this.pendingNextTurn = null
      this.pendingGameEnd = null

      // Chaos Mode
      this.gameMode = data.game_mode ?? null
      // Default to 1 use each if chaos mode is active but uses aren't sent from server
      const isChaosReconnect = this.gameMode === 'chaos'
      this.chaosCounterUses = data.chaos_counter_uses ?? (isChaosReconnect ? 1 : 0)
      this.sabotageUses = data.sabotage_uses ?? (isChaosReconnect ? 1 : 0)
      this.mindSwapUses = data.mind_swap_uses ?? (isChaosReconnect ? 1 : 0)
      this.mindSwapSelecting = false
      this.chaosCounterActive = false
      this.chaosCounterCard = null
      this.lastSpecialEvent = null

      logger.game('Spielzustand wiederhergestellt, Phase:', this.phase)
    },

    startGame(data: ServerGameStart) {
      logger.game('startGame:', data)
      this.gameId = data.game_id
      this.opponentName = data.opponent_name
      this.playerAvatar = data.player_avatar ?? null
      this.opponentAvatar = data.opponent_avatar ?? null
      this.hand = data.your_hand
      this.deckCount = data.your_deck_count
      this.opponentCardCount = data.opponent_card_count
      this.opponentDeckCount = data.opponent_deck_count
      this.currentTurn = data.starting_player
      this.isMyTurn = data.starting_player === 'player'
      // Starte mit Redraw-Phase statt direkt ins Spiel
      this.phase = 'redraw_selection'
      logger.game('Phase gesetzt: redraw_selection (Karten-Austausch)')
      this.currentView = 'game'
      this.playerScore = 0
      this.opponentScore = 0
      this.gameWinner = null
      this.matchFound = false
      this.selectionLocked = false

      // WICHTIG: Alle Spielzustände vom vorherigen Spiel zurücksetzen!
      this.selectedCard = null
      this.opponentSelectedCard = null
      this.opponentPlayingIndex = null
      this.selectedTrait = null
      this.opponentSelectedTrait = null
      this.battleResult = null
      this.drawingCard = null
      this.pendingNextTurn = null
      this.pendingGameEnd = null

      // Redraw-State zurücksetzen
      this.redrawSelectedCards = []
      this.redrawConfirmed = false

      // Chaos Mode
      this.gameMode = data.game_mode ?? null
      // Default to 1 use each if chaos mode is active but uses aren't sent from server
      const isChaosMode = this.gameMode === 'chaos'
      this.chaosCounterUses = data.chaos_counter_uses ?? (isChaosMode ? 1 : 0)
      this.sabotageUses = data.sabotage_uses ?? (isChaosMode ? 1 : 0)
      this.mindSwapUses = data.mind_swap_uses ?? (isChaosMode ? 1 : 0)
      this.mindSwapSelecting = false
      this.chaosCounterActive = false
      this.chaosCounterCard = null
      this.lastSpecialEvent = null
    },

    handleCardPlayed(data: ServerCardPlayed) {
      if (data.player === 'opponent') {
        this.opponentPlayingIndex = data.card_index ?? 0
        if (data.card) {
          this.opponentSelectedCard = data.card
          logger.game('Gegner hat Karte gespielt:', data.card.card_name)
        }
        if (data.trait) {
          this.opponentSelectedTrait = data.trait
          logger.game('Gegner hat Trait gewählt:', data.trait)
        }
      } else if (data.player === 'player') {
        // Eigene Karte wurde gespielt (Bestätigung vom Server / Autoplay)
        if (data.card) {
          this.selectedCard = data.card
          logger.game('Eigene Karte gespielt:', data.card.card_name)
        }
        if (data.trait) {
          this.selectedTrait = data.trait
          logger.game('Eigener Trait gewählt:', data.trait)
        }
      }

      // Wenn beide Karten gespielt wurden, zeige cards_played Phase
      if (this.selectedCard && this.opponentSelectedCard) {
        logger.game('Beide Karten gespielt, wechsle zu cards_played Phase')
        this.phase = 'cards_played'
      }
    },

    handleBattleResult(data: ServerBattleResult) {
      logger.game('handleBattleResult:', data)

      // Gespielte Karte aus Hand entfernen!
      this.hand = this.hand.filter(c => c.id !== data.player_card.id)
      logger.game('Karte entfernt, verbleibende Hand:', this.hand.length)

      this.battleResult = {
        playerCard: data.player_card,
        opponentCard: data.opponent_card,
        trait: data.trait,
        winner: data.winner,
        playerValue: data.player_value,
        opponentValue: data.opponent_value
      }
      this.playerScore = data.player_score
      this.opponentScore = data.opponent_score
      logger.game('Scores updated - Player:', this.playerScore, 'Opponent:', this.opponentScore)

      // Phase auf 'battle' setzen - ABER NUR wenn nicht bereits game_end!
      // (game_end kann vor battle_result ankommen)
      if (this.phase !== 'game_end') {
        this.phase = 'battle'
      } else {
        logger.game('Phase ist bereits game_end, überspringe phase=battle')
      }

      // next_turn für nach der Animation speichern (nicht sofort Phase ändern!)
      this.pendingNextTurn = data.next_turn ?? null
      logger.game('Pending next turn:', this.pendingNextTurn)
    },

    handleDrawCard(data: ServerDrawCard) {
      this.drawingCard = data.card
      this.deckCount = data.your_deck_count
      this.opponentCardCount = data.opponent_card_count
      this.opponentDeckCount = data.opponent_deck_count

      // Wenn wir im Battle sind, warte mit Phase-Wechsel bis Battle-Animation fertig ist
      if (this.phase !== 'battle') {
        this.phase = 'drawing'
      }
      // Sonst wird Phase in resetRound geändert (nach Battle-Animation)
    },

    handleGameEnd(data: ServerGameEnd) {
      // WICHTIG: Chaos Counter State zurücksetzen, damit Spiel nicht hängt
      this.chaosCounterActive = false
      this.chaosCounterCard = null
      this.selectionLocked = false
      this.mindSwapSelecting = false

      // Wenn wir gerade in der Battle-Phase oder cards_played Phase sind, verzögere das Game-End
      // bis die Battle-Animation fertig ist (in resetRound)
      // cards_played Phase bedeutet, dass gleich battle_result kommt
      if (this.phase === 'battle' || this.phase === 'cards_played') {
        logger.game('Game end received during battle/cards_played, storing as pending. Current phase:', this.phase)
        this.pendingGameEnd = {
          winner: data.winner,
          playerScore: data.player_score,
          opponentScore: data.opponent_score
        }
        // Scores trotzdem aktualisieren für die Battle-Anzeige
        this.playerScore = data.player_score
        this.opponentScore = data.opponent_score
      } else {
        logger.game('Game end received, showing immediately. Current phase:', this.phase)
        this.gameWinner = data.winner
        this.playerScore = data.player_score
        this.opponentScore = data.opponent_score
        this.phase = 'game_end'
      }
    },

    handleError(data: ServerError) {
      logger.error('Server Error:', data.message)

      // "Nicht dein Zug" Fehler: Selection zurücksetzen und auf korrekte Phase warten
      if (data.message?.includes('Nicht dein Zug')) {
        logger.warn('Nicht dein Zug - setze Auswahl zurück')
        this.selectionLocked = false
        this.selectedCard = null
        this.selectedTrait = null
        // Nicht als lastError setzen, da es nur ein Timing-Problem ist
        return
      }

      this.lastError = data.message

      // Reset saving state wenn im Deck Editor
      if (this.currentView === 'deck_editor' && this.deckEditorSaving) {
        this.deckEditorSaving = false
        this.deckEditorError = data.message
      }
    },

    // === SESSION MANAGEMENT HANDLERS ===

    handleAlreadyConnected() {
      logger.warn('Bereits von anderem Gerät/Browser verbunden')
      this.lastError = 'Du bist bereits in einem anderen Browser/Tab verbunden'
      this.connectionStatus = 'error'
      // Reconnect stoppen - User muss anderen Tab schließen
    },

    handleOpponentDisconnected(data: ServerOpponentDisconnected) {
      logger.game('Gegner disconnected:', data)
      this.opponentDisconnected = true
      this.opponentReconnectCountdown = data.reconnect_timeout
      this.canClaimVictory = false
      // Timer starten (countdown im UI)
      this.startDisconnectCountdown(data.reconnect_timeout, data.claim_victory_available_in)
    },

    handleOpponentReconnected() {
      logger.game('Gegner reconnected')
      // Interval explizit stoppen
      if (this.disconnectCountdownInterval) {
        clearInterval(this.disconnectCountdownInterval)
        this.disconnectCountdownInterval = null
      }
      this.opponentDisconnected = false
      this.opponentReconnectCountdown = null
      this.canClaimVictory = false
    },

    handleClaimVictoryAvailable() {
      logger.game('Claim Victory verfügbar')
      this.canClaimVictory = true
    },

    handleVictoryClaimed(data: ServerVictoryClaimed) {
      logger.game('Victory claimed:', data.reason)
      // Chaos Counter State zurücksetzen
      this.chaosCounterActive = false
      this.chaosCounterCard = null
      this.selectionLocked = false
      this.mindSwapSelecting = false

      // Interval stoppen
      if (this.disconnectCountdownInterval) {
        clearInterval(this.disconnectCountdownInterval)
        this.disconnectCountdownInterval = null
      }
      this.gameWinner = 'player'
      this.disconnectReason = data.reason
      this.phase = 'game_end'
      this.opponentDisconnected = false
      this.opponentReconnectCountdown = null
      this.canClaimVictory = false
    },

    handleDefeatByDisconnect(data: ServerDefeatByDisconnect) {
      logger.game('Defeat by disconnect:', data.reason)
      // Chaos Counter State zurücksetzen
      this.chaosCounterActive = false
      this.chaosCounterCard = null
      this.selectionLocked = false
      this.mindSwapSelecting = false

      this.gameWinner = 'opponent'
      this.disconnectReason = data.reason
      this.phase = 'game_end'
    },

    startDisconnectCountdown(initialSeconds: number, claimAvailableIn: number) {
      // Alten Interval stoppen falls vorhanden
      if (this.disconnectCountdownInterval) {
        clearInterval(this.disconnectCountdownInterval)
        this.disconnectCountdownInterval = null
      }

      // Store claim available time for UI
      const claimTime = claimAvailableIn
      this.opponentReconnectCountdown = initialSeconds

      this.disconnectCountdownInterval = setInterval(() => {
        if (this.opponentReconnectCountdown !== null && this.opponentReconnectCountdown > 0) {
          this.opponentReconnectCountdown--
          // Check if claim victory should become available
          if (this.opponentReconnectCountdown <= (initialSeconds - claimTime) && !this.canClaimVictory) {
            this.canClaimVictory = true
          }
        } else {
          if (this.disconnectCountdownInterval) {
            clearInterval(this.disconnectCountdownInterval)
            this.disconnectCountdownInterval = null
          }
        }
        // Stop if opponent reconnected
        if (!this.opponentDisconnected) {
          if (this.disconnectCountdownInterval) {
            clearInterval(this.disconnectCountdownInterval)
            this.disconnectCountdownInterval = null
          }
        }
      }, 1000)
    },

    // === CLIENT ACTIONS ===

    selectCard(card: Card) {
      if (!this.selectionLocked && (this.phase === 'select_card' || this.phase === 'select_trait')) {
        this.selectedCard = card
        // Wechsel zur Trait-Auswahl-Phase
        if (this.phase === 'select_card') {
          this.phase = 'select_trait'

          // Wenn Gegner bereits einen Trait gewählt hat, übernehme denselben Trait automatisch
          if (this.opponentSelectedTrait) {
            logger.game('Automatische Trait-Übernahme:', this.opponentSelectedTrait)
            this.selectedTrait = this.opponentSelectedTrait
          }
        }
      }
    },

    selectTrait(trait: Trait) {
      if (!this.selectionLocked && this.phase === 'select_trait') {
        this.selectedTrait = trait
      }
    },

    confirmPlay() {
      if (this.selectedCard && this.selectedTrait && !this.selectionLocked) {
        this.selectionLocked = true
        return true
      }
      return false
    },

    finishDrawing() {
      if (this.drawingCard) {
        this.hand.push(this.drawingCard)
      }
      this.drawingCard = null
      this.phase = 'select_card'
      this.selectionLocked = false
    },

    resetRound() {
      // Karte wurde bereits in handleBattleResult entfernt
      // Keine Notwendigkeit, sie hier nochmal zu entfernen

      // State für nächste Runde zurücksetzen
      this.selectedCard = null
      this.opponentSelectedCard = null
      this.opponentPlayingIndex = null
      this.selectedTrait = null
      this.opponentSelectedTrait = null
      this.battleResult = null
      this.selectionLocked = false

      // Chaos Counter zurücksetzen
      this.chaosCounterActive = false
      this.chaosCounterCard = null

      // WICHTIG: Gezogene Karte zur Hand hinzufügen!
      // (draw_card Event kam während battle Phase und wurde verzögert)
      if (this.drawingCard) {
        this.hand.push(this.drawingCard)
        logger.game('Neue Karte zur Hand hinzugefügt:', this.drawingCard.card_name)
        this.drawingCard = null
      }

      // Prüfe ob ein Game-End ansteht (kam während Battle-Animation)
      if (this.pendingGameEnd) {
        logger.game('Pending game end found, showing game end screen')
        this.gameWinner = this.pendingGameEnd.winner
        this.playerScore = this.pendingGameEnd.playerScore
        this.opponentScore = this.pendingGameEnd.opponentScore
        this.phase = 'game_end'
        this.pendingGameEnd = null
        this.pendingNextTurn = null
        return  // Beende hier, keine nächste Runde
      }

      // Phase basierend auf gespeichertem next_turn setzen
      if (this.pendingNextTurn) {
        if (this.pendingNextTurn === 'player') {
          this.phase = 'select_card'
          this.isMyTurn = true
        } else {
          this.phase = 'opponent_selecting'
          this.isMyTurn = false
        }
        logger.game('Phase nach Battle gesetzt:', this.phase)
      }
      // Sonst wird Phase vom Backend gesteuert (z.B. game_end)

      // pendingNextTurn zurücksetzen
      this.pendingNextTurn = null
    },

    resetGame() {
      this.currentView = 'lobby'
      // Spielliste leeren - Server sendet aktuelle Liste
      this.activeGames = []
      this.gameId = null
      this.hand = []
      this.selectedCard = null
      this.opponentSelectedCard = null
      this.selectedTrait = null
      this.opponentSelectedTrait = null
      this.battleResult = null
      this.playerScore = 0
      this.opponentScore = 0
      this.gameWinner = null
      this.phase = 'select_card'
      this.queuePosition = null
      this.estimatedWait = null
      this.matchFound = false
      this.selectionLocked = false
      this.playerAvatar = null
      this.opponentAvatar = null
      this.isMyTurn = false
      this.pendingNextTurn = null
      this.pendingGameEnd = null
      // Redraw State zurücksetzen
      this.redrawSelectedCards = []
      this.redrawConfirmed = false
      // Opponent Disconnect State zurücksetzen
      if (this.disconnectCountdownInterval) {
        clearInterval(this.disconnectCountdownInterval)
        this.disconnectCountdownInterval = null
      }
      this.opponentDisconnected = false
      this.opponentReconnectCountdown = null
      this.canClaimVictory = false
      this.disconnectReason = null
      // Lobby-Daten behalten - werden bei Verbindung aktualisiert
      // lobbyDataLoaded bleibt true wenn bereits geladen
    },

    handleMatchFound(gameId: string) {
      logger.game('Match found, game ID:', gameId)
      this.matchFound = true
      this.gameId = gameId
    },

    // === REDRAW ACTIONS ===

    toggleRedrawCard(cardId: number) {
      if (this.phase !== 'redraw_selection' || this.redrawConfirmed) return

      // Defensive Check
      if (!this.redrawSelectedCards) {
        this.redrawSelectedCards = []
      }

      // Prüfe ob cardId in der Hand existiert
      if (!this.hand || !this.hand.some(card => card && card.id === cardId)) {
        logger.warn('toggleRedrawCard: Karte nicht in Hand:', cardId)
        return
      }

      const index = this.redrawSelectedCards.indexOf(cardId)
      if (index === -1) {
        // Karte hinzufügen
        this.redrawSelectedCards.push(cardId)
        logger.game('Karte für Redraw markiert:', cardId)
      } else {
        // Karte entfernen
        this.redrawSelectedCards.splice(index, 1)
        logger.game('Karte von Redraw entfernt:', cardId)
      }
    },

    confirmRedraw() {
      if (this.phase !== 'redraw_selection' || this.redrawConfirmed) return false

      this.redrawConfirmed = true
      logger.game('Redraw bestätigt mit', this.redrawSelectedCards.length, 'Karten')
      return true
    },

    handleRedrawComplete(data: ServerRedrawComplete) {
      const newCardsCount = data.new_cards?.length ?? 0
      logger.game('Redraw complete:', newCardsCount, 'neue Karten')

      // Defensive Checks
      if (!this.hand) {
        this.hand = []
      }
      if (!this.redrawSelectedCards) {
        this.redrawSelectedCards = []
      }

      // Entferne die abgeworfenen Karten aus der Hand (nur wenn IDs vorhanden)
      if (this.redrawSelectedCards.length > 0) {
        this.hand = this.hand.filter(card => card && !this.redrawSelectedCards.includes(card.id))
      }

      // Füge die neuen Karten hinzu (nur wenn vorhanden)
      if (data.new_cards && data.new_cards.length > 0) {
        this.hand.push(...data.new_cards)
      }

      // Deck-Count aktualisieren
      if (typeof data.your_deck_count === 'number') {
        this.deckCount = data.your_deck_count
      }

      // Redraw-State zurücksetzen (aber redrawConfirmed bleibt true!)
      this.redrawSelectedCards = []
      // WICHTIG: Phase wird NICHT hier gesetzt!
      // Der Server schickt phase_change wenn BEIDE Spieler fertig sind.
      // redrawConfirmed bleibt true, damit phase_change nicht ignoriert wird.
      logger.game('Redraw complete verarbeitet, warte auf Server phase_change')
    },

    // Skippe Redraw (keine Karten tauschen)
    skipRedraw() {
      if (this.phase !== 'redraw_selection' || this.redrawConfirmed) return false

      this.redrawConfirmed = true
      this.redrawSelectedCards = []
      logger.game('Redraw übersprungen')
      return true
    },

    // === CHAOS MODE HANDLERS ===

    handleSpecialUsed(data: ServerSpecialUsed) {
      logger.game('Special used:', data.special, 'by', data.player)

      // Speichere Event für UI-Animation
      this.lastSpecialEvent = data

      // Uses aktualisieren (nur für eigene Specials)
      if (data.player === 'player') {
        switch (data.special) {
          case 'chaos_counter':
            this.chaosCounterUses = data.uses_remaining
            this.chaosCounterActive = false  // Blockade aufheben
            this.chaosCounterCard = null
            break
          case 'sabotage':
            this.sabotageUses = data.uses_remaining
            break
          case 'mind_swap':
            this.mindSwapUses = data.uses_remaining
            this.mindSwapSelecting = false
            break
        }
      }

      // Chaos Counter auch für Gegner zurücksetzen (falls Server es sendet)
      if (data.special === 'chaos_counter') {
        this.chaosCounterActive = false
        this.chaosCounterCard = null
      }

      // Hand aktualisieren bei Mind Swap
      if (data.special === 'mind_swap') {
        if (data.player === 'player' && data.new_card && data.given_card_id !== undefined) {
          // Eigener Mind Swap: Karte entfernen und neue hinzufügen
          this.hand = this.hand.filter(c => c.id !== data.given_card_id)
          this.hand.push(data.new_card)
          logger.game('Mind Swap: Eigene Karte getauscht, neue Karte:', data.new_card.card_name)
        } else if (data.player === 'opponent' && data.received_card && data.lost_card_id !== undefined) {
          // Gegner hat Mind Swap genutzt: Unsere Karte wurde getauscht
          this.hand = this.hand.filter(c => c.id !== data.lost_card_id)
          this.hand.push(data.received_card)
          logger.game('Mind Swap vom Gegner: Karte verloren, neue Karte:', data.received_card.card_name)
        }
      }

      // Deck-Count aktualisieren bei Sabotage
      if (data.special === 'sabotage' && data.opponent_deck_count !== undefined) {
        if (data.player === 'opponent') {
          // Gegner hat unser Deck sabotiert
          this.deckCount = data.opponent_deck_count
        } else {
          // Wir haben Gegner-Deck sabotiert
          this.opponentDeckCount = data.opponent_deck_count
        }
      }

      // Event nach kurzer Zeit zurücksetzen
      setTimeout(() => {
        if (this.lastSpecialEvent === data) {
          this.lastSpecialEvent = null
        }
      }, 3000)
    },

    // Mind Swap Kartenauswahl starten/beenden
    startMindSwapSelection() {
      if (this.mindSwapUses > 0 && this.hand.length > 0) {
        this.mindSwapSelecting = true
      }
    },

    cancelMindSwapSelection() {
      this.mindSwapSelecting = false
    },

    // === SPECTATOR HANDLERS ===

    handleGamesList(data: ServerGamesList) {
      logger.game('Spieleliste empfangen:', data.games.length, 'Spiele')
      this.activeGames = data.games
    },

    handleQueueStatus(data: ServerQueueStatus) {
      logger.game('Queue-Status empfangen:', data.players.length, 'Spieler')
      this.queuePlayers = data.players
    },

    handleGameAdded(data: ServerGameAdded) {
      logger.game('Neues Spiel hinzugefügt:', data.game.game_id)
      // Prüfe ob Spiel schon existiert
      const existingIndex = this.activeGames.findIndex(g => g.game_id === data.game.game_id)
      if (existingIndex === -1) {
        this.activeGames.push(data.game)
      } else {
        // Update existing
        this.activeGames[existingIndex] = data.game
      }
    },

    handleGameRemoved(data: ServerGameRemoved) {
      logger.game('Spiel entfernt:', data.game_id)
      this.activeGames = this.activeGames.filter(g => g.game_id !== data.game_id)

      // Falls wir dieses Spiel gerade anschauen, Game End Screen anzeigen
      if (this.isSpectator && this.spectatingGameId === data.game_id) {
        logger.game('Beobachtetes Spiel beendet, zeige Game End Screen')
        // Nicht sofort zur Lobby - Game End Screen anzeigen lassen
        this.spectatorPhase = 'game_end'
      }
    },

    handleSpectateState(data: ServerSpectateState) {
      logger.game('Spectator State empfangen für Spiel:', data.game_id)
      logger.game('Player1:', data.player1?.name, 'Avatar:', data.player1?.avatar ? 'vorhanden' : 'FEHLT')
      logger.game('Player2:', data.player2?.name, 'Avatar:', data.player2?.avatar ? 'vorhanden' : 'FEHLT')

      this.isSpectator = true
      this.spectatingGameId = data.game_id
      this.spectatorGameMode = data.game_mode
      this.spectatorPhase = data.phase
      this.spectatorCurrentTurn = data.current_turn
      this.spectatorPlayer1 = data.player1
      this.spectatorPlayer2 = data.player2
      this.spectatorBattleResult = null
      this.currentView = 'spectator' as ViewType

      logger.game('Spectator Modus gestartet, Phase:', data.phase)
    },

    handleSpectateUpdate(data: ServerSpectateUpdate) {
      logger.game('Spectator Update empfangen:', JSON.stringify(data))

      // Speichere vorherige Werte für Battle-Erkennung
      const prevPlayer1Score = this.spectatorPlayer1?.score ?? 0
      const prevPlayer2Score = this.spectatorPlayer2?.score ?? 0

      // Speichere vorherige Karten-Auswahl VOR dem Update (für Draw-Erkennung)
      const prevP1Card = this.spectatorPlayer1?.selected_card
      const prevP2Card = this.spectatorPlayer2?.selected_card
      const prevTrait = this.spectatorPlayer1?.selected_trait || this.spectatorPlayer2?.selected_trait
      const prevBothSelected = prevP1Card && prevP2Card && prevTrait

      // Update nur die Felder die gesendet wurden
      if (data.player1_hand !== undefined && this.spectatorPlayer1) {
        this.spectatorPlayer1.hand = data.player1_hand
      }
      if (data.player2_hand !== undefined && this.spectatorPlayer2) {
        this.spectatorPlayer2.hand = data.player2_hand
      }
      if (data.player1_deck_count !== undefined && this.spectatorPlayer1) {
        this.spectatorPlayer1.deck_count = data.player1_deck_count
      }
      if (data.player2_deck_count !== undefined && this.spectatorPlayer2) {
        this.spectatorPlayer2.deck_count = data.player2_deck_count
      }
      if (data.player1_selected_card !== undefined && this.spectatorPlayer1) {
        logger.game('Setze player1 selected_card:', data.player1_selected_card?.card_name)
        this.spectatorPlayer1.selected_card = data.player1_selected_card
      }
      if (data.player2_selected_card !== undefined && this.spectatorPlayer2) {
        logger.game('Setze player2 selected_card:', data.player2_selected_card?.card_name)
        this.spectatorPlayer2.selected_card = data.player2_selected_card
      }
      if (data.player1_selected_trait !== undefined && this.spectatorPlayer1) {
        logger.game('Setze player1 selected_trait:', data.player1_selected_trait)
        this.spectatorPlayer1.selected_trait = data.player1_selected_trait
      }
      if (data.player2_selected_trait !== undefined && this.spectatorPlayer2) {
        logger.game('Setze player2 selected_trait:', data.player2_selected_trait)
        this.spectatorPlayer2.selected_trait = data.player2_selected_trait
      }
      if (data.player1_score !== undefined && this.spectatorPlayer1) {
        this.spectatorPlayer1.score = data.player1_score
      }
      if (data.player2_score !== undefined && this.spectatorPlayer2) {
        this.spectatorPlayer2.score = data.player2_score
      }

      // CLIENT-SEITIGE BATTLE-ERKENNUNG:
      // Wenn Scores sich geändert haben und kein battle_result vom Server kam,
      // erstelle ein synthetisches Battle-Result basierend auf den vorhandenen Daten
      const newPlayer1Score = data.player1_score ?? this.spectatorPlayer1?.score ?? 0
      const newPlayer2Score = data.player2_score ?? this.spectatorPlayer2?.score ?? 0
      const scoreChanged = newPlayer1Score !== prevPlayer1Score || newPlayer2Score !== prevPlayer2Score

      // Nutze vorherige Karten-Auswahl für Battle-Anzeige (falls noch vorhanden)
      // Fallback auf aktuelle Werte
      const p1Card = prevP1Card || this.spectatorPlayer1?.selected_card
      const p2Card = prevP2Card || this.spectatorPlayer2?.selected_card
      const trait = prevTrait || this.spectatorPlayer1?.selected_trait || this.spectatorPlayer2?.selected_trait
      const bothPlayersSelected = p1Card && p2Card && trait

      // Battle nur triggern wenn Score sich ändert
      if (scoreChanged && !data.battle_result && this.spectatorPhase !== 'battle' && bothPlayersSelected) {
        logger.game('Score-Änderung erkannt - erstelle synthetisches Battle')

        // Werte aus combat_values holen
        const p1Value = parseInt(p1Card.combat_values?.find(cv => cv.unit === trait)?.value || '0')
        const p2Value = parseInt(p2Card.combat_values?.find(cv => cv.unit === trait)?.value || '0')

        // Gewinner basierend auf Score-Änderung bestimmen
        let winner: 'player1' | 'player2' | 'draw' = 'draw'
        if (newPlayer1Score > prevPlayer1Score) {
          winner = 'player1'
        } else if (newPlayer2Score > prevPlayer2Score) {
          winner = 'player2'
        }

        logger.game('Synthetisches Battle erstellt:', { trait, p1Value, p2Value, winner })

        this.spectatorPhase = 'battle'
        this.spectatorBattleResult = {
          winner,
          trait,
          player1Value: p1Value,
          player2Value: p2Value
        }

        // Nach Battle-Animation Karten zurücksetzen (3 Sekunden)
        setTimeout(() => {
          logger.game('Battle-Animation fertig, setze Karten zurück')
          if (this.spectatorPlayer1) {
            this.spectatorPlayer1.selected_card = undefined
            this.spectatorPlayer1.selected_trait = undefined
          }
          if (this.spectatorPlayer2) {
            this.spectatorPlayer2.selected_card = undefined
            this.spectatorPlayer2.selected_trait = undefined
          }
          this.spectatorBattleResult = null
          this.spectatorPhase = 'select_card'
        }, 3500)

        return // Nicht weiter verarbeiten, Battle-Logik übernimmt
      }

      if (data.phase !== undefined) {
        logger.game('Setze spectatorPhase:', data.phase)

        // WICHTIG: Wenn Battle-Animation läuft, Phase-Updates ignorieren
        // Die Animation wird nach 3.5 Sekunden selbst die Phase setzen
        if (this.spectatorBattleAnimationActive) {
          logger.game('Battle-Animation aktiv, ignoriere Phase-Update:', data.phase)
          return // Alle weiteren Updates in diesem Aufruf ignorieren
        }

        // WICHTIG: Wenn neue Runde beginnt (select_card/select_trait), Auswahl der vorherigen Runde zurücksetzen
        // Aber NUR wenn wir NICHT gerade ein battle_result verarbeiten
        const isNewRoundPhase = data.phase === 'select_card' || data.phase === 'select_trait'
        const wasInBattle = this.spectatorPhase === 'battle' || this.spectatorPhase === 'cards_played'

        // DRAW-ERKENNUNG: Neue Runde startet, keine Score-Änderung, aber beide Spieler hatten Karten gewählt
        // Das bedeutet ein Unentschieden fand statt!
        // WICHTIG: Nutze prevBothSelected da Karten bereits vom Server-Update gelöscht sein könnten
        if (isNewRoundPhase && !scoreChanged && prevBothSelected && !this.spectatorBattleResult) {
          logger.game('Draw erkannt - Neue Runde ohne Score-Änderung mit beiden Karten gewählt')

          const p1Value = parseInt(prevP1Card!.combat_values?.find(cv => cv.unit === prevTrait)?.value || '0')
          const p2Value = parseInt(prevP2Card!.combat_values?.find(cv => cv.unit === prevTrait)?.value || '0')

          this.spectatorPhase = 'battle'
          this.spectatorBattleAnimationActive = true
          this.spectatorBattleResult = {
            winner: 'draw',
            trait: prevTrait!,
            player1Value: p1Value,
            player2Value: p2Value
          }

          // Nach Battle-Animation Karten zurücksetzen (3 Sekunden)
          setTimeout(() => {
            logger.game('Draw-Animation fertig, setze Karten zurück')
            this.spectatorBattleAnimationActive = false
            if (this.spectatorPlayer1) {
              this.spectatorPlayer1.selected_card = undefined
              this.spectatorPlayer1.selected_trait = undefined
            }
            if (this.spectatorPlayer2) {
              this.spectatorPlayer2.selected_card = undefined
              this.spectatorPlayer2.selected_trait = undefined
            }
            this.spectatorBattleResult = null
            this.spectatorPhase = data.phase!
          }, 3500)

          return // Nicht weiter verarbeiten, Battle-Logik übernimmt
        }

        if (isNewRoundPhase && wasInBattle && !data.battle_result) {
          logger.game('Neue Runde startet, setze Kartenauswahl zurück')
          if (this.spectatorPlayer1) {
            this.spectatorPlayer1.selected_card = undefined
            this.spectatorPlayer1.selected_trait = undefined
          }
          if (this.spectatorPlayer2) {
            this.spectatorPlayer2.selected_card = undefined
            this.spectatorPlayer2.selected_trait = undefined
          }
          // Battle Result auch zurücksetzen falls noch vorhanden
          this.spectatorBattleResult = null
        }

        this.spectatorPhase = data.phase
      }
      if (data.current_turn !== undefined) {
        this.spectatorCurrentTurn = data.current_turn
      }
      if (data.battle_result) {
        logger.game('Battle Result empfangen:', data.battle_result)

        // Karten aus battle_result extrahieren falls vorhanden
        if (data.battle_result.player1_card && this.spectatorPlayer1) {
          this.spectatorPlayer1.selected_card = data.battle_result.player1_card
          this.spectatorPlayer1.selected_trait = data.battle_result.trait
        }
        if (data.battle_result.player2_card && this.spectatorPlayer2) {
          this.spectatorPlayer2.selected_card = data.battle_result.player2_card
          this.spectatorPlayer2.selected_trait = data.battle_result.trait
        }

        // Battle Phase setzen und Animation aktivieren
        this.spectatorPhase = 'battle'
        this.spectatorBattleAnimationActive = true

        this.spectatorBattleResult = {
          winner: data.battle_result.winner,
          trait: data.battle_result.trait,
          player1Value: data.battle_result.player1_value,
          player2Value: data.battle_result.player2_value
        }

        // Nach 3.5 Sekunden Animation beenden und zur nächsten Phase wechseln
        setTimeout(() => {
          logger.game('Battle-Animation Timer abgelaufen, beende Animation')
          this.spectatorBattleAnimationActive = false
          this.spectatorBattleResult = null
          if (this.spectatorPlayer1) {
            this.spectatorPlayer1.selected_card = undefined
            this.spectatorPlayer1.selected_trait = undefined
          }
          if (this.spectatorPlayer2) {
            this.spectatorPlayer2.selected_card = undefined
            this.spectatorPlayer2.selected_trait = undefined
          }
          // Phase auf select_card setzen (Server hat bereits geschickt)
          this.spectatorPhase = 'select_card'
        }, 3500)
      }
    },

    // Card Played im Spectator-Modus behandeln
    handleSpectatorCardPlayed(data: ServerCardPlayed) {
      logger.game('handleSpectatorCardPlayed:', JSON.stringify(data))

      // Im Spectator-Modus: player = player1, opponent = player2
      if (data.player === 'player' && this.spectatorPlayer1) {
        if (data.card) {
          logger.game('Setze player1 Karte:', data.card.card_name)
          this.spectatorPlayer1.selected_card = data.card
        } else {
          logger.game('card_played für player1 ohne Karte empfangen')
        }
        if (data.trait) {
          logger.game('Setze player1 Trait:', data.trait)
          this.spectatorPlayer1.selected_trait = data.trait
        }
      } else if (data.player === 'opponent' && this.spectatorPlayer2) {
        if (data.card) {
          logger.game('Setze player2 Karte:', data.card.card_name)
          this.spectatorPlayer2.selected_card = data.card
        } else {
          logger.game('card_played für player2 ohne Karte empfangen')
        }
        if (data.trait) {
          logger.game('Setze player2 Trait:', data.trait)
          this.spectatorPlayer2.selected_trait = data.trait
        }
      }

      // Phase auf cards_played setzen wenn beide Karten da sind
      if (this.spectatorPlayer1?.selected_card && this.spectatorPlayer2?.selected_card) {
        logger.game('Beide Karten da, setze Phase auf cards_played')
        this.spectatorPhase = 'cards_played'
      }
    },

    // Battle Result im Spectator-Modus behandeln (kommt als separate Nachricht)
    handleSpectatorBattleResult(data: ServerBattleResult) {
      logger.game('handleSpectatorBattleResult:', JSON.stringify(data))

      // Karten setzen (kommen in battle_result mit)
      if (this.spectatorPlayer1) {
        logger.game('Setze player1 Karte aus BattleResult:', data.player_card?.card_name)
        this.spectatorPlayer1.selected_card = data.player_card
        this.spectatorPlayer1.score = data.player_score
      }
      if (this.spectatorPlayer2) {
        logger.game('Setze player2 Karte aus BattleResult:', data.opponent_card?.card_name)
        this.spectatorPlayer2.selected_card = data.opponent_card
        this.spectatorPlayer2.score = data.opponent_score
      }

      // Trait setzen
      if (this.spectatorPlayer1) {
        this.spectatorPlayer1.selected_trait = data.trait
      }
      if (this.spectatorPlayer2) {
        this.spectatorPlayer2.selected_trait = data.trait
      }

      // Phase auf battle setzen
      this.spectatorPhase = 'battle'
      logger.game('Phase auf battle gesetzt')

      // Battle Result für Anzeige setzen
      // Verwende die vom Server gesendeten Werte direkt
      this.spectatorBattleResult = {
        winner: data.winner === 'player' ? 'player1' : data.winner === 'opponent' ? 'player2' : 'draw',
        trait: data.trait,
        player1Value: data.player_value,
        player2Value: data.opponent_value
      }
      logger.game('spectatorBattleResult gesetzt:', this.spectatorBattleResult)
    },

    // Game End im Spectator-Modus behandeln
    handleSpectatorGameEnd(data: ServerGameEnd) {
      logger.game('handleSpectatorGameEnd:', data)
      logger.game('Aktuelle Scores - Player1:', this.spectatorPlayer1?.score, 'Player2:', this.spectatorPlayer2?.score)

      // NICHT die Scores überschreiben - die sind bereits korrekt aus spectate_update
      // data.player_score/opponent_score sind relativ zu einem Spieler, nicht zu player1/player2

      // Phase auf game_end setzen - triggert den Watcher in SpectatorView
      this.spectatorPhase = 'game_end'
      logger.game('spectatorPhase auf game_end gesetzt:', this.spectatorPhase)
    },

    handleSpectateLeft(reason?: string) {
      logger.game('========= SPECTATE LEFT =========')
      logger.game('Reason:', reason)
      logger.game('Current Phase:', this.spectatorPhase)
      logger.game('Current View:', this.currentView)
      logger.game('isSpectator:', this.isSpectator)
      logger.game('Player1:', this.spectatorPlayer1)
      logger.game('Player2:', this.spectatorPlayer2)
      logger.game('Player1 Score:', this.spectatorPlayer1?.score)
      logger.game('Player2 Score:', this.spectatorPlayer2?.score)

      // Wenn Spiel gerade endet, NICHT sofort verlassen - Game End Screen anzeigen lassen
      if (this.spectatorPhase === 'game_end') {
        logger.game('Phase ist bereits game_end - Game End Screen wird angezeigt')
        return
      }

      // IMMER Game End Screen anzeigen - Spectator entscheidet selbst, wann er zur Lobby zurückkehrt
      logger.game('Spiel beendet - zeige Game End Screen für Spectator')
      logger.game('Setze spectatorPhase = game_end')
      this.spectatorPhase = 'game_end'
      logger.game('spectatorPhase nach Setzen:', this.spectatorPhase)
    },

    // Special Used im Spectator-Modus behandeln
    handleSpectateSpecialUsed(data: ServerSpectateSpecialUsed) {
      logger.game('Spectator Special Used:', data.special, 'by', data.player)

      // Event für Animation speichern
      this.spectatorLastSpecialEvent = data

      // Event nach Animation zurücksetzen
      setTimeout(() => {
        if (this.spectatorLastSpecialEvent === data) {
          this.spectatorLastSpecialEvent = null
        }
      }, 3000)
    },

    // Spectator Modus verlassen
    leaveSpectatorMode() {
      this.isSpectator = false
      this.spectatingGameId = null
      this.spectatorPlayer1 = null
      this.spectatorPlayer2 = null
      this.spectatorCurrentTurn = null
      this.spectatorPhase = null
      this.spectatorGameMode = null
      this.spectatorBattleResult = null
      this.spectatorLastSpecialEvent = null
      this.spectatorBattleAnimationActive = false
      // Spielliste leeren - Server sendet aktuelle Liste
      this.activeGames = []
      this.currentView = 'lobby'
    },

    // Spectator Battle Result zurücksetzen (nach Animation)
    clearSpectatorBattleResult() {
      this.spectatorBattleResult = null
      // Auch die gespielten Karten zurücksetzen für nächste Runde
      if (this.spectatorPlayer1) {
        this.spectatorPlayer1.selected_card = undefined
        this.spectatorPlayer1.selected_trait = undefined
      }
      if (this.spectatorPlayer2) {
        this.spectatorPlayer2.selected_card = undefined
        this.spectatorPlayer2.selected_trait = undefined
      }
    },

    // === MATCH HISTORY HANDLERS ===

    handleMatchHistory(data: ServerMatchHistory) {
      logger.game('Match History empfangen:', data.matches.length, 'Matches')
      this.matchHistory = data.matches
      this.matchHistoryLoading = false
      this.showMatchHistory = true
    },

    requestMatchHistory() {
      this.matchHistoryLoading = true
      this.matchHistory = []
    },

    closeMatchHistory() {
      this.showMatchHistory = false
      this.matchHistory = []
    },

    // === DECK EDITOR HANDLERS ===

    handleUserCards(data: ServerUserCards) {
      logger.game('User cards received:', data.cards.length)
      // Füge Base-URL zu relativen thumbnail_url Pfaden hinzu
      const THUMBNAIL_BASE_URL = 'https://pr0data.com'
      this.deckEditorUserCards = data.cards.map(card => ({
        ...card,
        thumbnail_url: card.thumbnail_url?.startsWith('/')
          ? `${THUMBNAIL_BASE_URL}${card.thumbnail_url}`
          : card.thumbnail_url
      }))
      this.deckEditorLoading = false
    },

    handleDeckSaved(data: ServerDeckSaved) {
      logger.game('Deck saved:', data.deck_id, data.name)
      this.deckEditorSaving = false
      this.deckEditorDeckId = data.deck_id
      this.deckEditorDeckName = data.name
      this.deckEditorError = null

      // Original-Werte aktualisieren (Deck ist jetzt "sauber")
      this.deckEditorOriginalName = data.name
      this.deckEditorOriginalCardIds = [...this.deckEditorSelectedCardIds]

      // Deck-Liste aktualisieren (falls Deck bereits existiert, ersetzen)
      const existingIndex = this.availableDecks.findIndex(d => d.id === data.deck_id)
      if (existingIndex !== -1 && this.availableDecks[existingIndex]) {
        this.availableDecks[existingIndex].name = data.name
      } else if (existingIndex === -1) {
        // Neues Deck zur Liste hinzufügen
        this.availableDecks.push({
          id: data.deck_id,
          name: data.name
        })
      }
    },

    handleDeckDeleted(data: ServerDeckDeleted) {
      logger.game('Deck deleted:', data.deck_id)
      // Merke gelöschte ID für Race-Condition-Fix mit decks_refreshed
      this.recentlyDeletedDeckIds.add(data.deck_id)

      // Deck aus der Liste entfernen
      this.availableDecks = this.availableDecks.filter(d => d.id !== data.deck_id)

      // Falls das gelöschte Deck das aktuell bearbeitete war, zurücksetzen
      if (this.deckEditorDeckId === data.deck_id) {
        this.resetDeckEditor()
      }

      // Nach 5 Sekunden die ID wieder freigeben (für potentielle Wiederverwendung)
      setTimeout(() => {
        this.recentlyDeletedDeckIds.delete(data.deck_id)
      }, 5000)
    },

    handleDeckCards(data: ServerDeckCards) {
      logger.game('Deck cards received for deck:', data.deck_id, 'cards:', data.cards.length)
      // Füge Base-URL zu relativen image_url Pfaden hinzu
      const THUMBNAIL_BASE_URL = 'https://pr0data.com'
      this.deckEditorDeckCards = data.cards.map(card => ({
        ...card,
        image_url: card.image_url?.startsWith('/')
          ? `${THUMBNAIL_BASE_URL}${card.image_url}`
          : card.image_url
      }))
      this.deckEditorDeckId = data.deck_id

      // Finde passende User-Karten für jede Deck-Karte
      // Zuerst exakte Variante (card.id) matchen, dann Fallback auf base_card_id
      const userCardsById = new Map<number, UserCard>()
      const userCardsByBase = new Map<number, UserCard[]>()
      for (const card of this.deckEditorUserCards) {
        userCardsById.set(card.id, card)
        const existing = userCardsByBase.get(card.base_card_id) || []
        existing.push(card)
        userCardsByBase.set(card.base_card_id, existing)
      }

      const availableCardIds: number[] = []
      let missingCount = 0

      for (const deckCard of data.cards) {
        // Exakte Variante bevorzugen (gespeicherte card.id)
        const exactMatch = userCardsById.get(deckCard.id)
        if (exactMatch) {
          availableCardIds.push(exactMatch.id)
        } else {
          // Fallback: irgendeine Variante der gleichen Basis-Karte
          const userCardsForBase = userCardsByBase.get(deckCard.base_card_id)
          const fallback = userCardsForBase?.[0]
          if (fallback) {
            availableCardIds.push(fallback.id)
          } else {
            missingCount++
          }
        }
      }

      // Warnung wenn Karten fehlen
      if (missingCount > 0) {
        logger.warn(`${missingCount} Karten im Deck sind nicht mehr in deiner Sammlung`)
        this.deckEditorError = `${missingCount} Karte(n) im Deck nicht mehr verfügbar - bitte ersetzen`
      }

      this.deckEditorSelectedCardIds = availableCardIds
      // Original-Werte speichern für Dirty-Check
      this.deckEditorOriginalCardIds = [...availableCardIds]
      this.deckEditorLoading = false
    },

    // === DECK EDITOR ACTIONS ===

    openDeckEditor() {
      this.currentView = 'deck_editor'
      this.deckEditorLoading = true
      this.deckEditorError = null
      this.resetDeckEditor()
    },

    resetDeckEditor() {
      this.deckEditorDeckCards = []
      this.deckEditorDeckId = null
      this.deckEditorDeckName = ''
      this.deckEditorSelectedCardIds = []
      this.deckEditorSaving = false
      this.deckEditorError = null
      this.deckEditorOriginalName = ''
      this.deckEditorOriginalCardIds = []
    },

    editDeck(deckId: number) {
      const deck = this.availableDecks.find(d => d.id === deckId)
      if (deck) {
        this.deckEditorDeckId = deckId
        this.deckEditorDeckName = deck.name
        this.deckEditorOriginalName = deck.name
        this.deckEditorLoading = true
      }
    },

    createNewDeck() {
      this.resetDeckEditor()
      this.deckEditorDeckName = 'Neues Deck'
    },

    toggleCardSelection(cardId: number) {
      const index = this.deckEditorSelectedCardIds.indexOf(cardId)

      if (index !== -1) {
        // Karte entfernen - braucht keine Card-Daten
        this.deckEditorSelectedCardIds.splice(index, 1)
        this.deckEditorError = null
      } else {
        // Karte hinzufügen - braucht Card-Daten für base_card_id Check
        const card = this.deckEditorUserCards.find(c => c.id === cardId)
        if (!card) return

        // Prüfe ob base_card_id bereits im Deck ist (Radio-Button-Verhalten)
        const baseCardId = card.base_card_id
        const existingCardIndex = this.deckEditorSelectedCardIds.findIndex(id => {
          const existingCard = this.deckEditorUserCards.find(c => c.id === id)
          return existingCard && existingCard.base_card_id === baseCardId
        })

        if (existingCardIndex !== -1) {
          // Ersetze die bestehende Karte mit gleicher base_card_id (Radio-Button)
          this.deckEditorSelectedCardIds.splice(existingCardIndex, 1)
        }

        // Karte hinzufügen
        this.deckEditorSelectedCardIds.push(cardId)
        this.deckEditorError = null
      }
    },

    setDeckName(name: string) {
      this.deckEditorDeckName = name
      if (name.trim()) {
        this.deckEditorError = null
      }
    },

    validateDeck(): boolean {
      // Name prüfen
      if (!this.deckEditorDeckName.trim()) {
        this.deckEditorError = 'Deck-Name darf nicht leer sein'
        return false
      }

      // Genau 20 Karten
      if (this.deckEditorSelectedCardIds.length < 20) {
        this.deckEditorError = `Ein Deck muss genau 20 Karten haben (aktuell: ${this.deckEditorSelectedCardIds.length})`
        return false
      }
      if (this.deckEditorSelectedCardIds.length > 20) {
        this.deckEditorError = `Ein Deck darf maximal 20 Karten haben (aktuell: ${this.deckEditorSelectedCardIds.length})`
        return false
      }

      // Keine doppelten base_card_ids prüfen
      const baseCardIds = new Set<number>()
      for (const cardId of this.deckEditorSelectedCardIds) {
        const card = this.deckEditorUserCards.find(c => c.id === cardId)
        if (card) {
          if (baseCardIds.has(card.base_card_id)) {
            this.deckEditorError = `Doppelte Basis-Karte gefunden (base_card_id: ${card.base_card_id})`
            return false
          }
          baseCardIds.add(card.base_card_id)
        }
      }

      this.deckEditorError = null
      return true
    },

    saveDeckStart() {
      if (!this.validateDeck()) return false
      this.deckEditorSaving = true
      return true
    },

    deleteDeckStart(deckId: number) {
      // Deck aus der bearbeiteten Liste entfernen wenn es gerade bearbeitet wird
      if (this.deckEditorDeckId === deckId) {
        this.resetDeckEditor()
      }
    },

    leaveDeckEditor() {
      this.currentView = 'lobby'
      this.resetDeckEditor()
      this.deckEditorUserCards = []
      this.recentlyDeletedDeckIds.clear()
    },

    setDeckEditorError(error: string | null) {
      this.deckEditorError = error
    }
  }
})
