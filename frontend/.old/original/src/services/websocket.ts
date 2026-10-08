import { useGameStore } from '../stores/gameStore'
import type { ClientMessage, ServerMessage } from '../types/game'
import { logger } from '../utils/logger'

let socket: WebSocket | null = null
let reconnectAttempts = 0
let connectPromise: Promise<void> | null = null
const MAX_RECONNECT_ATTEMPTS = 5

// Storage Keys
const SESSION_TOKEN_KEY = 'pr0arena_session_token'
const USER_TOKEN_KEY = 'pr0arena_user_token'

// User Token in localStorage speichern für Browser-Restart Persistenz
function getUserTokenFromStorage(): string | null {
  try {
    return localStorage.getItem(USER_TOKEN_KEY)
  } catch {
    return null
  }
}

function saveUserToken(token: string | null) {
  try {
    if (token) {
      localStorage.setItem(USER_TOKEN_KEY, token)
    } else {
      localStorage.removeItem(USER_TOKEN_KEY)
    }
  } catch {
    // localStorage nicht verfügbar
  }
}

// Session Token in localStorage speichern für Browser-Restart Persistenz
function getSessionTokenFromStorage(): string | null {
  try {
    return localStorage.getItem(SESSION_TOKEN_KEY)
  } catch {
    return null
  }
}

function saveSessionToken(token: string | null) {
  try {
    if (token) {
      localStorage.setItem(SESSION_TOKEN_KEY, token)
    } else {
      localStorage.removeItem(SESSION_TOKEN_KEY)
    }
  } catch {
    // localStorage nicht verfügbar
  }
}

let savedUserToken: string | null = getUserTokenFromStorage()
let sessionToken: string | null = getSessionTokenFromStorage()

interface GameConfig {
  wsUrl: string
}

interface WindowWithConfig extends Window {
  gameConfig?: GameConfig
}

function getConfig(): GameConfig {
  return (window as WindowWithConfig).gameConfig ?? {
    wsUrl: import.meta.env.VITE_WS_URL
  }
}

function getUserTokenFromUrl(): string | null {
  const urlParams = new URLSearchParams(window.location.search)
  const token = urlParams.get('userToken')
  console.log('[WS DEBUG] getUserTokenFromUrl called, token found:', !!token)

  // Remove token from URL after extraction
  if (token) {
    urlParams.delete('userToken')
    const newSearch = urlParams.toString()
    const newUrl = window.location.pathname + (newSearch ? '?' + newSearch : '')
    window.history.replaceState({}, '', newUrl)

    // Speichere userToken in localStorage für Browser-Restart
    saveUserToken(token)
    console.log('[WS DEBUG] Token saved to localStorage')
    logger.debug('UserToken aus URL extrahiert und gespeichert')
  }

  return token
}

export function connect(): Promise<void> {
  // Bereits verbunden - sofort resolven
  if (socket?.readyState === WebSocket.OPEN) {
    logger.debug('WebSocket bereits verbunden, überspringe connect()')
    return Promise.resolve()
  }

  // Verbindung wird gerade aufgebaut - warte auf diese
  if (socket?.readyState === WebSocket.CONNECTING && connectPromise) {
    logger.debug('WebSocket verbindet bereits, warte auf bestehende Verbindung')
    return connectPromise
  }

  connectPromise = new Promise((resolve, reject) => {
    const config = getConfig()
    const store = useGameStore()

    // Check for new userToken in URL
    const urlToken = getUserTokenFromUrl()

    // If we got a new token from URL, use it (and clear old session)
    if (urlToken) {
      if (savedUserToken && savedUserToken !== urlToken) {
        logger.info('Neuer userToken erkannt, lösche alte Session')
        clearSession()
      }
      savedUserToken = urlToken
    }

    // Build WebSocket URL - kein Token in URL mehr!
    const wsUrl = `${config.wsUrl}/ws`

    if (!savedUserToken) {
      logger.warn('Kein userToken verfügbar - Authentifizierung wird fehlschlagen')
    }

    store.connectionStatus = 'connecting'
    socket = new WebSocket(wsUrl)

    socket.onopen = () => {
      logger.info('WebSocket verbunden')
      reconnectAttempts = 0
      store.reconnectAttempt = 0
      store.connectionStatus = 'connected'

      // Authentifizierung - Server erkennt automatisch ob Reconnect oder neu
      if (savedUserToken) {
        const authMessage = {
          type: 'authenticate',
          token: savedUserToken
        }
        logger.info('Sende authenticate mit JWT Token')
        socket?.send(JSON.stringify(authMessage))
      } else {
        logger.warn('Keine Authentifizierung möglich - kein userToken vorhanden')
      }

      resolve()
    }

    socket.onmessage = (event) => {
      try {
        const message: ServerMessage = JSON.parse(event.data)
        logger.debug('Server:', message)
        handleServerMessage(message)
      } catch (e) {
        logger.error('Fehler beim Parsen der Nachricht:', e)
      }
    }

    socket.onclose = () => {
      logger.info('WebSocket geschlossen')
      store.connectionStatus = 'disconnected'
      connectPromise = null
      attemptReconnect()
    }

    socket.onerror = (error) => {
      logger.error('WebSocket Fehler:', error)
      store.connectionStatus = 'error'
      connectPromise = null
      reject(error)
    }
  })

  return connectPromise
}

function attemptReconnect() {
  const store = useGameStore()
  if (reconnectAttempts < MAX_RECONNECT_ATTEMPTS) {
    reconnectAttempts++
    store.reconnectAttempt = reconnectAttempts
    store.connectionStatus = 'connecting'
    logger.info(`Reconnect Versuch ${reconnectAttempts}/${MAX_RECONNECT_ATTEMPTS}`)
    setTimeout(() => connect(), 2000 * reconnectAttempts)
  }
}

function handleServerMessage(message: ServerMessage) {
  const store = useGameStore()

  switch (message.type) {
    case 'connected':
      logger.info('Connected as player:', message.player_id, 'username:', message.username)
      // Save session token for reconnects (auch in sessionStorage für Page-Refresh)
      sessionToken = message.session_token
      saveSessionToken(sessionToken)
      logger.debug('Session token saved:', sessionToken)
      store.handleConnected(message)
      break

    case 'pong':
      // Ping/Pong für Keep-Alive
      break

    case 'queue_joined':
      logger.debug('Queue joined successfully')
      break

    case 'queue_update':
      store.queuePosition = message.position
      store.estimatedWait = message.estimated_wait
      break

    case 'queue_left':
      store.queuePosition = null
      store.estimatedWait = null
      break

    case 'match_found':
      logger.info('Match found! Game ID:', message.game_id, 'Opponent:', message.opponent_id)
      store.handleMatchFound(message.game_id)
      break

    case 'game_start':
      store.startGame(message)
      break

    case 'game_state':
      // Reconnect: Kompletten Spielzustand wiederherstellen
      logger.info('Reconnect - Spielzustand empfangen')
      store.handleGameState(message)
      break

    case 'phase_change':
      logger.ws('phase_change:', message.phase)

      // WICHTIG: Niemals game_end Phase überschreiben (außer durch neues game_end)!
      // Dies verhindert, dass der Game End Screen verschwindet
      if (store.phase === 'game_end' && message.phase !== 'game_end') {
        logger.ws('Ignoriere phase_change weil Phase bereits game_end ist:', message.phase)
        break
      }

      // WICHTIG: Ignoriere phase_change während redraw_selection wenn Spieler noch nicht bestätigt hat
      // (außer es ist explizit redraw_selection oder das Backend schickt game_end/error)
      if (store.phase === 'redraw_selection' && !store.redrawConfirmed) {
        if (message.phase !== 'redraw_selection' && message.phase !== 'game_end') {
          logger.ws('Ignoriere phase_change während redraw_selection:', message.phase)
          break
        }
      }

      // WICHTIG: Falls eine Karte zum Ziehen bereitsteht, diese zur Hand hinzufügen
      // bevor die Phase wechselt (verhindert Kartenverlust bei Race Conditions)
      if (store.drawingCard && message.phase !== 'drawing') {
        logger.ws('phase_change: Füge pending drawingCard zur Hand hinzu:', store.drawingCard.card_name)
        store.hand.push(store.drawingCard)
        store.drawingCard = null
      }

      store.phase = message.phase
      // isMyTurn basierend auf Phase aktualisieren
      if (message.phase === 'select_card' || message.phase === 'select_trait') {
        store.isMyTurn = true
      } else if (message.phase === 'opponent_selecting') {
        store.isMyTurn = false
      }
      // Wenn Phase von redraw_selection wechselt, Redraw-State zurücksetzen
      if (message.phase !== 'redraw_selection') {
        store.redrawConfirmed = false
        store.redrawSelectedCards = []
      }
      break

    case 'card_selected':
      logger.debug(`${message.player} hat eine Karte gewählt`)
      if (message.player === 'opponent') {
        logger.ws('Gegner hat Karte ausgewählt - warte auf Battle')
      } else if (message.player === 'player') {
        logger.ws('Eigene Kartenauswahl bestätigt')
        store.selectionLocked = true
      }
      break

    case 'card_played':
      // Auch im Spectator-Modus behandeln
      if (store.isSpectator) {
        logger.game('[Spectator] card_played empfangen:', message)
        store.handleSpectatorCardPlayed(message)
      } else {
        store.handleCardPlayed(message)
      }
      break

    case 'battle_result':
      // Auch im Spectator-Modus behandeln
      if (store.isSpectator) {
        logger.game('[Spectator] battle_result empfangen:', message)
        store.handleSpectatorBattleResult(message)
      } else {
        store.handleBattleResult(message)
      }
      break

    case 'draw_card':
      store.handleDrawCard(message)
      break

    case 'opponent_drew':
      store.opponentCardCount = message.opponent_card_count
      store.opponentDeckCount = message.opponent_deck_count
      break

    case 'game_end':
      // Auch im Spectator-Modus behandeln
      // Prüfe isSpectator ODER ob wir gerade im Spectator-Phase sind (falls spectate_left schon kam)
      if (store.isSpectator || store.spectatorPhase !== null) {
        logger.game('[Spectator] game_end empfangen:', message)
        logger.game('[Spectator] isSpectator:', store.isSpectator, 'spectatorPhase:', store.spectatorPhase)
        store.handleSpectatorGameEnd(message)
      } else {
        store.handleGameEnd(message)
      }
      break

    case 'timer_started':
      // Timer-Anzeige wurde entfernt, aber die Spiellogik bleibt erhalten
      logger.ws('Neue Runde beginnt, is_your_turn:', message.is_your_turn)

      // WICHTIG: Niemals game_end Phase überschreiben!
      // Timer für nächste Runde ist irrelevant wenn Spiel bereits beendet
      // Prüfe auch pendingGameEnd - das bedeutet game_end kam während Battle
      if (store.phase === 'game_end' || store.gameWinner !== null || store.pendingGameEnd !== null) {
        logger.ws('Ignoriere timer_started weil Spiel bereits beendet ist (phase:', store.phase, 'winner:', store.gameWinner, 'pending:', store.pendingGameEnd, ')')
        break
      }

      // WICHTIG: Ignoriere während redraw_selection wenn Spieler noch nicht bestätigt hat
      if (store.phase === 'redraw_selection' && !store.redrawConfirmed) {
        logger.ws('Ignoriere timer_started während redraw_selection')
        break
      }

      // Wenn wir aus redraw_selection kommen, Redraw-State zurücksetzen
      if (store.phase === 'redraw_selection') {
        store.redrawConfirmed = false
        store.redrawSelectedCards = []
      }

      // WICHTIG: Falls eine Karte zum Ziehen bereitsteht (draw_card kam vor timer_started),
      // diese jetzt zur Hand hinzufügen, damit keine Karte verloren geht!
      if (store.drawingCard) {
        logger.ws('timer_started: Füge pending drawingCard zur Hand hinzu:', store.drawingCard.card_name)
        store.hand.push(store.drawingCard)
        store.drawingCard = null
      }

      // Battle-State zurücksetzen falls noch aktiv
      // WICHTIG: pendingGameEnd NICHT löschen - wird für Game End Screen benötigt!
      if (store.phase === 'battle') {
        logger.ws('timer_started während battle Phase - setze Battle-State zurück')
        store.battleResult = null
        store.pendingNextTurn = null
        // pendingGameEnd NICHT hier zurücksetzen - kann zu fehlendem Game End Screen führen!
      }

      // Chaos Counter State zurücksetzen
      store.chaosCounterActive = false
      store.chaosCounterCard = null

      store.isMyTurn = message.is_your_turn

      // Neue Runde beginnt - Auswahl-Daten der vorherigen Runde zurücksetzen
      store.selectedCard = null
      store.selectedTrait = null
      store.opponentSelectedCard = null
      store.opponentSelectedTrait = null
      store.selectionLocked = false

      // Phase basierend auf is_your_turn setzen
      if (message.is_your_turn) {
        store.phase = 'select_card'
      } else {
        store.phase = 'opponent_selecting'
      }
      break

    case 'error':
      // Differenzierte Token-Löschung basierend auf Fehlertyp
      if (message.message?.includes('Authentication failed') ||
          message.message?.includes('Authentication token required')) {
        // userToken ist ungültig → alle Tokens löschen, neu einloggen nötig
        logger.warn('Auth-Token ungültig, lösche alle Tokens')
        clearAllTokens()
        reconnectAttempts = MAX_RECONNECT_ATTEMPTS
      } else if (message.message?.includes('Invalid session') ||
                 message.message?.includes('session token')) {
        // Session ungültig, aber userToken könnte noch gültig sein
        logger.warn('Session ungültig, lösche nur session_token')
        clearSession()
        reconnectAttempts = MAX_RECONNECT_ATTEMPTS
      }
      store.handleError(message)
      break

    case 'batch':
      logger.debug(`Batch message with ${message.messages.length} messages (sequence: ${message.sequence})`)
      for (const innerMessage of message.messages) {
        handleServerMessage(innerMessage)
      }
      break

    case 'already_connected':
      logger.warn('Bereits verbunden - nur Session löschen (nicht userToken)')
      // User ist gültig, nur woanders verbunden → Tab schließen reicht
      clearSession()  // NUR session_token löschen, NICHT userToken!
      reconnectAttempts = MAX_RECONNECT_ATTEMPTS
      store.handleAlreadyConnected()
      break

    case 'opponent_disconnected':
      store.handleOpponentDisconnected(message)
      break

    case 'opponent_reconnected':
      store.handleOpponentReconnected()
      break

    case 'claim_victory_available':
      store.handleClaimVictoryAvailable()
      break

    case 'victory_claimed':
      store.handleVictoryClaimed(message)
      break

    case 'defeat_by_disconnect':
      store.handleDefeatByDisconnect(message)
      break

    case 'decks_refreshed':
      store.handleDecksRefreshed(message)
      break

    case 'redraw_complete':
      store.handleRedrawComplete(message)
      break

    // === CHAOS MODE MESSAGES ===

    case 'special_used':
      store.handleSpecialUsed(message)
      break

    // === SPECTATOR MESSAGES ===

    case 'games_list':
      store.handleGamesList(message)
      break

    case 'queue_status':
      store.handleQueueStatus(message)
      break

    case 'game_added':
      store.handleGameAdded(message)
      break

    case 'game_removed':
      store.handleGameRemoved(message)
      break

    case 'spectate_state':
      store.handleSpectateState(message)
      break

    case 'spectate_update':
      store.handleSpectateUpdate(message)
      break

    case 'spectate_left':
      store.handleSpectateLeft(message.reason)
      break

    case 'spectate_special_used':
      store.handleSpectateSpecialUsed(message)
      break

    case 'match_history':
      store.handleMatchHistory(message)
      break

    // === DECK EDITOR MESSAGES ===

    case 'user_cards':
      store.handleUserCards(message)
      break

    case 'deck_saved':
      store.handleDeckSaved(message)
      break

    case 'deck_deleted':
      store.handleDeckDeleted(message)
      break

    case 'deck_cards':
      store.handleDeckCards(message)
      break
  }
}

export function send(message: ClientMessage) {
  if (socket?.readyState === WebSocket.OPEN) {
    // Add session_token to every message
    const messageWithToken = { ...message, session_token: sessionToken }

    logger.debug('Client:', messageWithToken)
    socket.send(JSON.stringify(messageWithToken))
  } else {
    logger.warn('WebSocket nicht verbunden')
  }
}

export function disconnect() {
  socket?.close()
  socket = null
}

export function clearToken() {
  savedUserToken = null
  saveUserToken(null)
}

export function clearSession() {
  sessionToken = null
  saveSessionToken(null)
}

export function clearAllTokens() {
  clearToken()
  clearSession()
  logger.info('Alle Tokens gelöscht - Neu-Authentifizierung erforderlich')
}

export function isConnected(): boolean {
  return socket?.readyState === WebSocket.OPEN
}

export function getSessionToken(): string | null {
  return sessionToken
}

export function claimVictory() {
  send({ type: 'claim_victory', session_token: sessionToken ?? '' })
}

export function refreshDecks() {
  send({ type: 'refresh_decks', session_token: sessionToken ?? '' })
}

// === CHAOS MODE FUNCTIONS ===

export function useChaosCounter(cardId: number) {
  send({ type: 'use_special', special: 'chaos_counter', card_id: cardId, session_token: sessionToken ?? '' })
}

export function useSabotage() {
  send({ type: 'use_special', special: 'sabotage', session_token: sessionToken ?? '' })
}

export function useMindSwap(cardId: number) {
  send({ type: 'use_special', special: 'mind_swap', card_id: cardId, session_token: sessionToken ?? '' })
}

// === SPECTATOR FUNCTIONS ===

export function spectateJoin(gameId: string) {
  send({ type: 'spectate_join', session_token: sessionToken ?? '', game_id: gameId })
}

export function spectateLeave() {
  send({ type: 'spectate_leave', session_token: sessionToken ?? '' })
}

// === MATCH HISTORY FUNCTIONS ===

export function getMatchHistory(userId: number) {
  send({ type: 'get_history', session_token: sessionToken ?? '', user_id: userId })
}

// === DECK EDITOR FUNCTIONS ===

export function getUserCards() {
  send({ type: 'get_user_cards', session_token: sessionToken ?? '' })
}

export function saveDeck(name: string, cards: number[], deckId?: number) {
  const message: { type: 'save_deck'; session_token: string; name: string; cards: number[]; deck_id?: number } = {
    type: 'save_deck',
    session_token: sessionToken ?? '',
    name,
    cards
  }
  if (deckId !== undefined) {
    message.deck_id = deckId
  }
  send(message as ClientMessage)
}

export function deleteDeck(deckId: number) {
  send({ type: 'delete_deck', session_token: sessionToken ?? '', deck_id: deckId })
}

export function getDeckCards(deckId: number) {
  send({ type: 'get_deck_cards', session_token: sessionToken ?? '', deck_id: deckId })
}
