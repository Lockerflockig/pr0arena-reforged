<script setup lang="ts">
import { ref, computed, onMounted, watch } from 'vue'
import { useGameStore } from '../stores/gameStore'
import { connect, send, isConnected, getSessionToken, spectateJoin, getMatchHistory } from '../services/websocket'
import { logger } from '../utils/logger'
import { playMatchFoundSound, playClickSound } from '../utils/sounds'
import DeckSelector from '../components/DeckSelector.vue'
import ModeSelector from '../components/ModeSelector.vue'
import QueueButton from '../components/QueueButton.vue'
import ActiveGamesList from '../components/ActiveGamesList.vue'
import QueuePlayersList from '../components/QueuePlayersList.vue'
import SeasonalAnimation from '../components/SeasonalAnimation.vue'
import { useSeason } from '../composables/useSeason'
import MatchHistory from '../components/MatchHistory.vue'
import type { Deck, GameMode } from '../types/game'

const store = useGameStore()
const { background } = useSeason()

const selectedDeck = ref<Deck | null>(null)
const selectedMode = ref<GameMode | null>(null)
const isQueuing = ref(false)

// Spectator-Modus aus env-Variable
const spectatorEnabled = import.meta.env.VITE_SPECTATOR_ENABLED === 'true'

// Deckbuilder-Modus aus env-Variable
const deckbuilderEnabled = import.meta.env.VITE_DECKBUILDER_ENABLED === 'true'

// Decks und Modes kommen jetzt vom Store (vom Server via connected Event)
const decks = computed(() => store.availableDecks)
const modes = computed(() => store.availableGameModes)
const activeGames = computed(() => store.activeGames)
const queuePlayers = computed(() => store.queuePlayers)

const canQueue = computed(() => selectedDeck.value !== null && selectedMode.value !== null)

// Bei Laden der Lobby verbinden, um Decks/Modes zu erhalten
onMounted(async () => {
  if (!isConnected()) {
    try {
      await connect()
    } catch (e) {
      logger.error('Verbindung fehlgeschlagen:', e)
    }
  }
})

// Watch für Match-Found-Event
watch(() => store.matchFound, (found) => {
  if (found) {
    playMatchFoundSound()
  }
})

function onDeckSelect(deck: Deck) {
  selectedDeck.value = deck
}

function onModeSelect(mode: GameMode) {
  selectedMode.value = mode
}

async function startQueue() {
  if (!canQueue.value) return

  isQueuing.value = true

  // Connect if not already connected
  if (!isConnected()) {
    await connect()
  }

  send({
    type: 'queue_join',
    deck_id: selectedDeck.value!.id,
    game_mode: selectedMode.value!.id,
    session_token: getSessionToken() ?? ''
  })
}

function cancelQueue() {
  isQueuing.value = false
  send({ type: 'queue_leave' })
}

function onSpectateGame(gameId: string) {
  logger.info('Starte Spectator-Modus für Spiel:', gameId)
  spectateJoin(gameId)
}

function openMatchHistory() {
  playClickSound()
  if (!store.playerId) {
    logger.warn('Keine Spieler-ID verfügbar')
    return
  }
  const userId = parseInt(store.playerId, 10)
  if (isNaN(userId)) {
    logger.warn('Ungültige Spieler-ID:', store.playerId)
    return
  }
  store.requestMatchHistory()
  getMatchHistory(userId)
}

function openDeckEditor() {
  playClickSound()
  store.openDeckEditor()
}

</script>

<template>
  <div class="lobby" :style="{ backgroundImage: `url('${background}')` }">
    <!-- Seasonal Animation -->
    <SeasonalAnimation :min-interval="30000" :max-interval="120000" />

    <div class="lobby-header">
      <!-- Spieler-Info mit Avatar -->
      <div class="player-info" v-if="store.playerName">
        <img
          v-if="store.playerAvatar"
          :src="store.playerAvatar"
          :alt="store.playerName"
          class="player-avatar"
        />
        <div v-else class="player-avatar-placeholder">
          {{ store.playerName.charAt(0).toUpperCase() }}
        </div>
        <span class="player-name">{{ store.playerName }}</span>
        <button
          class="history-btn"
          @click="openMatchHistory"
          :disabled="store.matchHistoryLoading"
          title="Match-Historie"
        >
          <svg viewBox="0 0 24 24" width="20" height="20">
            <path fill="currentColor" d="M13 3a9 9 0 0 0-9 9H1l3.89 3.89.07.14L9 12H6c0-3.87 3.13-7 7-7s7 3.13 7 7-3.13 7-7 7c-1.93 0-3.68-.79-4.94-2.06l-1.42 1.42A8.954 8.954 0 0 0 13 21a9 9 0 0 0 0-18zm-1 5v5l4.28 2.54.72-1.21-3.5-2.08V8H12z"/>
          </svg>
          <span v-if="store.matchHistoryLoading" class="loading-spinner-small"></span>
        </button>
        <button
          v-if="deckbuilderEnabled"
          class="deck-editor-btn"
          @click="openDeckEditor"
          title="Deck-Editor"
        >
          <svg viewBox="0 0 24 24" width="20" height="20">
            <path fill="currentColor" d="M19.14 12.94c.04-.31.06-.63.06-.94 0-.31-.02-.63-.06-.94l2.03-1.58c.18-.14.23-.41.12-.61l-1.92-3.32c-.12-.22-.37-.29-.59-.22l-2.39.96c-.5-.38-1.03-.7-1.62-.94l-.36-2.54c-.04-.24-.24-.41-.48-.41h-3.84c-.24 0-.43.17-.47.41l-.36 2.54c-.59.24-1.13.57-1.62.94l-2.39-.96c-.22-.08-.47 0-.59.22L2.74 8.87c-.12.21-.08.47.12.61l2.03 1.58c-.04.31-.06.63-.06.94s.02.63.06.94l-2.03 1.58c-.18.14-.23.41-.12.61l1.92 3.32c.12.22.37.29.59.22l2.39-.96c.5.38 1.03.7 1.62.94l.36 2.54c.05.24.24.41.48.41h3.84c.24 0 .44-.17.47-.41l.36-2.54c.59-.24 1.13-.56 1.62-.94l2.39.96c.22.08.47 0 .59-.22l1.92-3.32c.12-.22.07-.47-.12-.61l-2.01-1.58zM12 15.6c-1.98 0-3.6-1.62-3.6-3.6s1.62-3.6 3.6-3.6 3.6 1.62 3.6 3.6-1.62 3.6-3.6 3.6z"/>
          </svg>
        </button>
      </div>
      <h1>Pr0game Arena</h1>
    </div>

    <!-- Match History Modal -->
    <MatchHistory />

    <div class="lobby-content">
      <!-- Reconnect-Anzeige -->
      <div v-if="store.connectionStatus === 'connecting' && store.reconnectAttempt > 0" class="reconnect-state">
        <div class="spinner"></div>
        <p class="reconnect-text">Verbindung wird wiederhergestellt...</p>
        <p class="reconnect-attempt">Versuch {{ store.reconnectAttempt }} von {{ store.maxReconnectAttempts }}</p>
      </div>

      <!-- Initiale Verbindung -->
      <div v-else-if="store.connectionStatus === 'connecting' || store.connectionStatus === 'disconnected'" class="loading-state">
        <div class="spinner"></div>
        <p>Verbinde mit Server...</p>
      </div>

      <!-- Verbunden, aber Daten werden noch geladen -->
      <div v-else-if="store.connectionStatus === 'connected' && !store.lobbyDataLoaded" class="loading-state">
        <div class="spinner"></div>
        <p>Lade Decks und Spielmodi...</p>
      </div>

      <!-- Loading wenn Modes fehlen -->
      <div v-else-if="modes.length === 0" class="loading-state">
        <div class="spinner"></div>
        <p>Lade Spielmodi...</p>
      </div>

      <template v-else>
        <div class="selection-area">
          <DeckSelector
            :decks="decks"
            :selected-deck="selectedDeck"
            @select="onDeckSelect"
          />

          <ModeSelector
            :modes="modes"
            :selected-mode="selectedMode"
            @select="onModeSelect"
          />
        </div>

        <div v-if="store.matchFound" class="match-found">
          <div class="match-found-icon">⚔️</div>
          <h2>Match gefunden!</h2>
          <p>Spiel wird gestartet...</p>
        </div>

        <QueueButton
          v-else
          :disabled="!canQueue"
          :queuing="isQueuing"
          @click="startQueue"
          @cancel="cancelQueue"
        />

        <!-- Spieler in der Warteschlange -->
        <QueuePlayersList
          v-if="queuePlayers.length > 0"
          :players="queuePlayers"
        />

        <!-- Laufende Spiele (mit/ohne Zuschauen je nach Einstellung) -->
        <ActiveGamesList
          v-if="activeGames.length > 0"
          :games="activeGames"
          :spectate-enabled="spectatorEnabled"
          @spectate="onSpectateGame"
        />
      </template>
    </div>
  </div>
</template>

<style scoped>
.lobby {
  min-height: 100dvh; /* Dynamic viewport height für mobile */
  width: 100vw;
  background-size: cover;
  background-position: center center;
  background-repeat: no-repeat;
  background-attachment: fixed;
  padding: 40px;
  display: flex;
  flex-direction: column;
  align-items: center;
  overflow-y: auto;
  overflow-x: hidden;
  -webkit-overflow-scrolling: touch; /* Smooth scroll auf iOS */
}

.lobby-header {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 15px;
  margin-bottom: 40px;
}

.player-info {
  display: flex;
  align-items: center;
  gap: 12px;
  background: rgba(26, 26, 46, 0.9);
  padding: 10px 20px;
  border-radius: 30px;
  border: 2px solid gold;
}

.player-avatar {
  width: 40px;
  height: 40px;
  border-radius: 50%;
  object-fit: cover;
  border: 2px solid gold;
}

.player-avatar-placeholder {
  width: 40px;
  height: 40px;
  border-radius: 50%;
  background: linear-gradient(135deg, #667eea 0%, #764ba2 100%);
  display: flex;
  align-items: center;
  justify-content: center;
  color: white;
  font-weight: bold;
  font-size: 1.2rem;
  border: 2px solid gold;
}

.player-name {
  color: gold;
  font-weight: bold;
  font-size: 1.1rem;
}

.history-btn {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 36px;
  height: 36px;
  margin-left: 8px;
  background: rgba(255, 215, 0, 0.1);
  border: 2px solid rgba(255, 215, 0, 0.4);
  border-radius: 50%;
  color: gold;
  cursor: pointer;
  transition: all 0.2s ease;
}

.history-btn:hover:not(:disabled) {
  background: rgba(255, 215, 0, 0.2);
  border-color: gold;
  transform: scale(1.1);
  box-shadow: 0 0 15px rgba(255, 215, 0, 0.3);
}

.history-btn:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.deck-editor-btn {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 36px;
  height: 36px;
  background: rgba(255, 215, 0, 0.1);
  border: 2px solid rgba(255, 215, 0, 0.4);
  border-radius: 50%;
  color: gold;
  cursor: pointer;
  transition: all 0.2s ease;
}

.deck-editor-btn:hover {
  background: rgba(255, 215, 0, 0.2);
  border-color: gold;
  transform: scale(1.1);
  box-shadow: 0 0 15px rgba(255, 215, 0, 0.3);
}

.loading-spinner-small {
  width: 16px;
  height: 16px;
  border: 2px solid rgba(255, 215, 0, 0.2);
  border-top-color: gold;
  border-radius: 50%;
  animation: spin 1s linear infinite;
  position: absolute;
}

h1 {
  color: gold;
  font-size: 3rem;
  margin: 0;
  text-shadow: 0 0 20px rgba(255, 215, 0, 0.5), 2px 2px 4px rgba(0, 0, 0, 0.8);
}

.loading-state {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 20px;
  padding: 40px;
}

.loading-state p {
  color: #aaa;
  font-size: 1.2rem;
}

.reconnect-state {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 15px;
  padding: 40px;
  background: rgba(255, 165, 0, 0.1);
  border: 2px solid orange;
  border-radius: 16px;
}

.reconnect-text {
  color: orange;
  font-size: 1.3rem;
  font-weight: bold;
  margin: 0;
}

.reconnect-attempt {
  color: #aaa;
  font-size: 1rem;
  margin: 0;
}

.spinner {
  width: 50px;
  height: 50px;
  border: 4px solid rgba(255, 215, 0, 0.2);
  border-top-color: gold;
  border-radius: 50%;
  animation: spin 1s linear infinite;
}

@keyframes spin {
  to { transform: rotate(360deg); }
}

.lobby-content {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 40px;
  width: 100%;
  max-width: 800px;
}

.selection-area {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 30px;
  width: 100%;
}

/* Tablet */
@media (max-width: 768px) {
  .lobby {
    padding: 30px;
  }

  h1 {
    font-size: 2.5rem;
  }

  .lobby-header {
    margin-bottom: 30px;
  }

  .lobby-content {
    gap: 30px;
  }

  .selection-area {
    grid-template-columns: 1fr;
    gap: 20px;
  }

  .match-found {
    padding: 30px;
  }

  .match-found-icon {
    font-size: 3rem;
  }

  .match-found h2 {
    font-size: 1.8rem;
  }

  .match-found p {
    font-size: 1.1rem;
  }
}

/* Mobile */
@media (max-width: 480px) {
  .lobby {
    padding: 15px;
  }

  h1 {
    font-size: 2rem;
  }

  .lobby-header {
    margin-bottom: 20px;
    gap: 10px;
  }

  .lobby-content {
    gap: 20px;
  }

  .selection-area {
    gap: 15px;
  }

  .match-found {
    padding: 20px;
  }

  .match-found-icon {
    font-size: 2.5rem;
    margin-bottom: 15px;
  }

  .match-found h2 {
    font-size: 1.5rem;
  }

  .match-found p {
    font-size: 1rem;
  }
}

.match-found {
  background: rgba(255, 215, 0, 0.2);
  border: 3px solid gold;
  border-radius: 16px;
  padding: 40px;
  text-align: center;
  animation: pulse 2s ease-in-out infinite;
}

.match-found-icon {
  font-size: 4rem;
  margin-bottom: 20px;
  animation: bounce 1s ease-in-out infinite;
}

.match-found h2 {
  color: gold;
  font-size: 2rem;
  margin: 0 0 10px 0;
  text-shadow: 0 0 10px rgba(255, 215, 0, 0.5);
}

.match-found p {
  color: #ccc;
  font-size: 1.2rem;
  margin: 0;
}

@keyframes pulse {
  0%, 100% {
    box-shadow: 0 0 20px rgba(255, 215, 0, 0.3);
  }
  50% {
    box-shadow: 0 0 40px rgba(255, 215, 0, 0.6);
  }
}

@keyframes bounce {
  0%, 100% {
    transform: translateY(0);
  }
  50% {
    transform: translateY(-10px);
  }
}
</style>
