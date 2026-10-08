<script setup lang="ts">
import { useGameStore } from '../stores/gameStore'
import { onMounted, watch } from 'vue'
import GameCard from '../components/GameCard.vue'
import TraitSelector from '../components/TraitSelector.vue'
import BattleResult from '../components/BattleResult.vue'
import CardDeck from '../components/CardDeck.vue'
import ScoreBoard from '../components/ScoreBoard.vue'
import PlayedCard from '../components/PlayedCard.vue'
import OpponentCard from '../components/OpponentCard.vue'
import OpponentCardRevealed from '../components/OpponentCardRevealed.vue'
import DrawAnimation from '../components/DrawAnimation.vue'
import GameEndScreen from '../components/GameEndScreen.vue'
import OpponentDisconnectedOverlay from '../components/OpponentDisconnectedOverlay.vue'
import RedrawSelection from '../components/RedrawSelection.vue'
import SeasonalAnimation from '../components/SeasonalAnimation.vue'
import { useSeason } from '../composables/useSeason'
import ChaosPanel from '../components/ChaosPanel.vue'
import SpecialEventToast from '../components/SpecialEventToast.vue'
import DiceAnimation from '../components/DiceAnimation.vue'
import SabotageAnimation from '../components/SabotageAnimation.vue'
import MindSwapAnimation from '../components/MindSwapAnimation.vue'
import { send, useMindSwap } from '../services/websocket'
import { logger } from '../utils/logger'
import { playCardSelectSound, playClickSound } from '../utils/sounds'
import type { Trait } from '../types/game'
import { ref, computed } from 'vue'

const store = useGameStore()
const { background } = useSeason()

// Chaos Counter Bonus aus lastSpecialEvent
const chaosCounterBonus = computed(() => {
  if (store.lastSpecialEvent?.special === 'chaos_counter' && store.lastSpecialEvent?.bonus !== undefined) {
    return store.lastSpecialEvent.bonus
  }
  return null
})

// Chaos Counter Gesamtwert (Basis + Bonus)
const chaosCounterTotalValue = computed(() => {
  if (!store.chaosCounterCard || !store.selectedTrait || !chaosCounterBonus.value) return null
  const baseValue = parseInt(
    store.chaosCounterCard.combat_values?.find(cv => cv.unit === store.selectedTrait)?.value || '0'
  )
  return Math.min(baseValue + chaosCounterBonus.value, 99)
})

// Chaos Animation State
const showDiceAnimation = ref(false)
const showSabotageAnimation = ref(false)
const showMindSwapAnimation = ref(false)
const mindSwapIsPlayer = ref(true)

// Computed für die aktuell aktive Animation basierend auf lastSpecialEvent
const activeSpecialAnimation = computed(() => {
  if (!store.lastSpecialEvent) return null
  return store.lastSpecialEvent.special
})

// Sende player_ready wenn GameView zum ersten Mal geladen wird (nach game_start)
onMounted(() => {
  // Wenn wir gerade ein Spiel gestartet haben, sende player_ready
  if (store.gameId && store.currentView === 'game') {
    logger.view('Mounted - Sende initial player_ready')
    send({ type: 'player_ready' })
  }
})

// Watch auf Phase-Wechsel: Wenn zu select_card gewechselt wird, sende player_ready
watch(() => store.phase, (newPhase, oldPhase) => {
  if (newPhase === 'select_card' && oldPhase !== 'select_card') {
    // NICHT senden wenn oldPhase ist 'drawing' (onDrawComplete sendet schon)
    if (oldPhase === 'drawing') {
      logger.view('Phase → select_card (von drawing), skip (onDrawComplete sendet schon)')
    } else {
      logger.view('Phase → select_card (von', oldPhase, '), sende player_ready')
      send({ type: 'player_ready' })
    }
  }
})

// Watch für Chaos-Animationen
watch(() => store.lastSpecialEvent, (event) => {
  if (!event) return

  logger.game('Special Event Animation:', event.special, 'by', event.player)

  // Starte passende Animation
  switch (event.special) {
    case 'chaos_counter':
      showDiceAnimation.value = true
      break
    case 'sabotage':
      showSabotageAnimation.value = true
      break
    case 'mind_swap':
      mindSwapIsPlayer.value = event.player === 'player'
      showMindSwapAnimation.value = true
      break
  }
})

// Animation Complete Handlers
function onDiceAnimationComplete() {
  showDiceAnimation.value = false
  store.lastSpecialEvent = null  // Event sofort zurücksetzen, damit Toast nicht erneut erscheint
  logger.game('Dice Animation complete')
}

function onSabotageAnimationComplete() {
  showSabotageAnimation.value = false
  store.lastSpecialEvent = null  // Event sofort zurücksetzen
  logger.game('Sabotage Animation complete')
}

function onMindSwapAnimationComplete() {
  showMindSwapAnimation.value = false
  store.lastSpecialEvent = null  // Event sofort zurücksetzen
  logger.game('Mind Swap Animation complete')
}

function onCardClick(card: typeof store.hand[0]) {
  console.log('[GameView] onCardClick, mindSwapSelecting:', store.mindSwapSelecting)

  // Mind Swap Modus: Karte für Tausch auswählen
  if (store.mindSwapSelecting) {
    console.log('[GameView] Mind Swap: Sending card', card.id, card.card_name)
    playCardSelectSound()
    store.mindSwapSelecting = false
    logger.game('Mind Swap mit Karte:', card.id, card.card_name)
    useMindSwap(card.id)
    return
  }

  // Normale Kartenauswahl
  if (store.phase === 'select_card' || store.phase === 'select_trait') {
    playCardSelectSound()
    store.selectCard(card)
    // Message wird erst beim Play-Button gesendet
  }
}

function onTraitSelect(trait: Trait) {
  playClickSound()
  store.selectTrait(trait)
  // Message wird erst beim Play-Button gesendet
}

function onPlayClick() {
  playClickSound()
  if (store.confirmPlay()) {
    // Karte immer senden
    if (store.selectedCard) {
      send({ type: 'select_card', card_id: store.selectedCard.id })
    }
    // Trait nur senden wenn wir den Trait wählen dürfen (= wir sind am Zug)
    // Counter-Spieler sendet nur select_card, der Trait kommt vom Gegner
    if (store.selectedTrait && store.isMyTurn) {
      send({ type: 'select_trait', trait: store.selectedTrait })
    }
  }
}

function onDiscardComplete() {
  store.resetRound()
  // Sende player_ready an Backend - Spieler ist bereit für nächste Runde
  send({ type: 'player_ready' })
  logger.view('player_ready nach Discard gesendet')
}

function onDrawComplete() {
  store.finishDrawing()
  // Sende player_ready an Backend - Spieler ist bereit für nächste Runde
  send({ type: 'player_ready' })
  logger.view('player_ready gesendet')
}

function onGameEnd() {
  store.currentView = 'lobby'
}

// === REDRAW FUNKTIONEN ===

function onRedrawToggle(cardId: number) {
  playCardSelectSound()
  store.toggleRedrawCard(cardId)
}

function onRedrawConfirm() {
  playClickSound()
  // Defensive Check: Prüfe ob wir noch in der richtigen Phase sind
  if (store.phase !== 'redraw_selection') {
    logger.warn('onRedrawConfirm: Nicht in redraw_selection Phase')
    return
  }

  if (store.confirmRedraw()) {
    // Kopiere die IDs, bevor sie zurückgesetzt werden könnten
    const cardIds = [...(store.redrawSelectedCards || [])]
    // Sende die gewählten Karten-IDs zum Server
    send({
      type: 'redraw_cards',
      card_ids: cardIds
    })
    logger.view('Redraw gesendet:', cardIds)
  }
}

function onRedrawSkip() {
  playClickSound()
  // Defensive Check: Prüfe ob wir noch in der richtigen Phase sind
  if (store.phase !== 'redraw_selection') {
    logger.warn('onRedrawSkip: Nicht in redraw_selection Phase')
    return
  }

  if (store.skipRedraw()) {
    // Sende leere Liste zum Server (keine Karten tauschen)
    send({
      type: 'redraw_cards',
      card_ids: []
    })
    logger.view('Redraw übersprungen')
  }
}

// === CHAOS MODE FUNKTIONEN ===

// Mind Swap toggle - wird von ChaosPanel aufgerufen
function onMindSwapClick() {
  console.log('[GameView] onMindSwapClick called')
  console.log('[GameView] Current mindSwapSelecting:', store.mindSwapSelecting)
  console.log('[GameView] mindSwapUses:', store.mindSwapUses)
  console.log('[GameView] isMyTurn:', store.isMyTurn)
  console.log('[GameView] phase:', store.phase)

  playClickSound()

  // Toggle Mind-Swap Auswahlmodus
  store.mindSwapSelecting = !store.mindSwapSelecting
  console.log('[GameView] mindSwapSelecting now:', store.mindSwapSelecting)

  if (store.mindSwapSelecting) {
    logger.game('Mind Swap: Wähle eine Karte zum Tauschen!')
  } else {
    logger.game('Mind Swap abgebrochen')
  }
}

</script>

<template>
  <div class="game" :style="{ backgroundImage: `url('${background}')` }">
    <!-- Seasonal Animation -->
    <SeasonalAnimation :min-interval="45000" :max-interval="180000" />

    <!-- Score oben rechts -->
    <div class="score-container">
      <ScoreBoard
        :player-score="store.playerScore"
        :opponent-score="store.opponentScore"
        :player-name="store.playerName"
        :opponent-name="store.opponentName"
        :player-avatar="store.playerAvatar"
        :opponent-avatar="store.opponentAvatar"
      />
    </div>

    <!-- Chaos Panel (nur im Chaos-Modus) -->
    <div class="chaos-container" v-if="store.gameMode === 'chaos'">
      <ChaosPanel @mindSwap="onMindSwapClick" />
    </div>

    <!-- Gegner-Bereich -->
    <div class="opponent-area">
      <CardDeck :card-count="store.opponentDeckCount" class="opponent-deck" />
      <div class="opponent-cards">
        <OpponentCard
          v-for="n in store.opponentCardCount"
          :key="n"
          :playing="store.opponentPlayingIndex === n - 1 && (store.phase === 'cards_played' || store.phase === 'battle')"
        />
      </div>
    </div>

    <!-- Spielfeld Mitte -->
    <div class="battlefield">
      <div class="status" v-if="store.phase === 'select_card' || store.phase === 'select_trait' || store.phase === 'opponent_selecting' || store.phase === 'waiting_for_opponent'">
        <!-- Nur anzeigen wenn ich am Zug bin -->
        <span v-if="store.phase === 'select_card' && store.isMyTurn">Wähle eine Karte!</span>
        <span v-else-if="store.phase === 'select_trait' && store.isMyTurn">Wähle einen Trait!</span>
        <!-- Warte-Nachricht wenn Gegner am Zug ist -->
        <span v-else-if="(store.phase === 'select_card' || store.phase === 'select_trait') && !store.isMyTurn">Warte auf Gegner...</span>
        <span v-else-if="store.phase === 'opponent_selecting' || store.phase === 'waiting_for_opponent'">Warte auf Gegner...</span>
      </div>

      <!-- Gegner hat Karte revealed -->
      <OpponentCardRevealed
        v-if="store.opponentSelectedCard && store.opponentSelectedTrait && (store.phase === 'select_card' || store.phase === 'select_trait')"
        :card="store.opponentSelectedCard"
        :trait="store.opponentSelectedTrait"
      />

      <!-- Trait-Auswahl - jede Runde wenn Spieler dran ist -->
      <TraitSelector
        v-if="store.phase === 'select_trait' && store.selectedCard && !store.selectionLocked && !store.opponentSelectedTrait"
        :card="store.selectedCard"
        :selected-trait="store.selectedTrait"
        @select="onTraitSelect"
      />

      <!-- Play Button -->
      <button
        v-if="store.phase === 'select_trait' && store.selectedCard && store.selectedTrait && !store.selectionLocked"
        class="play-button"
        @click="onPlayClick"
      >
        PLAY
      </button>

      <!-- Waiting Indicator nach Play -->
      <div v-if="store.selectionLocked && store.phase === 'select_trait'" class="waiting-locked">
        <div class="locked-card">
          <p class="locked-text">Karte gespielt!</p>
          <p class="locked-subtext">Warte auf Gegner...</p>
        </div>
      </div>

      <div class="played-cards" v-if="store.phase === 'cards_played'">
        <PlayedCard
          v-if="store.selectedCard"
          :card="store.selectedCard"
          side="player"
        />
        <div class="vs-placeholder">VS</div>
        <PlayedCard
          v-if="store.opponentSelectedCard"
          :card="store.opponentSelectedCard"
          side="opponent"
        />
      </div>

      <template v-if="store.phase === 'battle' && store.battleResult && !showDiceAnimation">
        <BattleResult
          :player-card="store.battleResult.playerCard"
          :opponent-card="store.battleResult.opponentCard"
          :trait="store.battleResult.trait"
          :winner="store.battleResult.winner"
          :player-value="store.battleResult.playerValue"
          :opponent-value="store.battleResult.opponentValue"
          @discard-complete="onDiscardComplete"
        />
      </template>

      <div class="draw-container" v-if="store.phase === 'drawing' && store.drawingCard">
        <p class="draw-text">Neue Karte!</p>
        <DrawAnimation
          :card="store.drawingCard"
          side="player"
          @complete="onDrawComplete"
        />
      </div>
    </div>

    <!-- Spieler-Bereich -->
    <div class="player-area">
      <!-- Mind Swap Hinweis -->
      <div v-if="store.mindSwapSelecting" class="mind-swap-hint">
        🔄 Wähle eine Karte für Mind Swap!
      </div>
      <div class="hand" :class="{ 'hand-locked': store.selectionLocked, 'mind-swap-mode': store.mindSwapSelecting }">
        <GameCard
          v-for="(card, index) in store.hand"
          :key="card.id"
          :card="card"
          :selected="store.selectedCard?.id === card.id && store.phase === 'select_trait'"
          :played="store.selectedCard?.id === card.id && (store.phase === 'cards_played' || store.phase === 'battle')"
          :highlighted-trait="store.opponentSelectedTrait ?? undefined"
          :style="{ '--card-index': index, '--total-cards': store.hand.length }"
          class="hand-card"
          @click="onCardClick(card)"
        />
      </div>
      <CardDeck :card-count="store.deckCount" class="player-deck" />
    </div>
  </div>

  <!-- Spiel-Ende Screen AUSSERHALB des .game divs -->
  <Teleport to="body">
    <GameEndScreen
      v-if="store.phase === 'game_end' && store.gameWinner"
      :winner="store.gameWinner"
      :player-score="store.playerScore"
      :opponent-score="store.opponentScore"
      :player-name="store.playerName"
      :opponent-name="store.opponentName"
      :player-avatar="store.playerAvatar"
      :opponent-avatar="store.opponentAvatar"
      :disconnect-reason="store.disconnectReason"
      @close="onGameEnd"
    />
  </Teleport>

  <!-- Gegner Disconnected Overlay -->
  <Teleport to="body">
    <OpponentDisconnectedOverlay />
  </Teleport>

  <!-- Redraw Selection Overlay (am Spielbeginn) -->
  <Teleport to="body">
    <RedrawSelection
      v-if="store.phase === 'redraw_selection'"
      :hand="store.hand"
      :selected-cards="store.redrawSelectedCards"
      :confirmed="store.redrawConfirmed"
      @toggle="onRedrawToggle"
      @confirm="onRedrawConfirm"
      @skip="onRedrawSkip"
    />
  </Teleport>

  <!-- Chaos Counter Aktiv Overlay - verstecken wenn Battle bereit ist -->
  <Teleport to="body">
    <div v-if="store.chaosCounterActive && store.chaosCounterCard && !store.battleResult" class="chaos-counter-overlay">
      <div class="chaos-counter-content">
        <h2 class="chaos-counter-title">🎲 Chaos Counter!</h2>
        <p class="chaos-counter-text">Zufällige Karte wird gespielt:</p>
        <GameCard :card="store.chaosCounterCard" class="chaos-counter-card" />
        <p class="chaos-counter-trait" v-if="store.selectedTrait">
          Trait: <strong>{{ store.selectedTrait }}</strong>
        </p>
        <p v-if="chaosCounterBonus" class="chaos-counter-bonus">
          +{{ chaosCounterBonus }} Bonus auf {{ store.selectedTrait }}!
          <span v-if="chaosCounterTotalValue" class="chaos-counter-total">
            = {{ chaosCounterTotalValue }}
          </span>
        </p>
        <p class="chaos-counter-waiting">Karte automatisch gespielt!</p>
      </div>
    </div>
  </Teleport>

  <!-- Special Event Toast (Chaos-Modus) - nur wenn keine Animation läuft -->
  <Teleport to="body">
    <SpecialEventToast
      v-if="store.lastSpecialEvent && !showDiceAnimation && !showSabotageAnimation && !showMindSwapAnimation"
      :event="store.lastSpecialEvent"
    />
  </Teleport>

  <!-- Chaos Counter: Würfel-Animation -->
  <Teleport to="body">
    <DiceAnimation
      v-if="showDiceAnimation"
      @complete="onDiceAnimationComplete"
    />
  </Teleport>

  <!-- Sabotage: Laser + Explosion Animation -->
  <Teleport to="body">
    <SabotageAnimation
      v-if="showSabotageAnimation"
      :destroyed-card="store.lastSpecialEvent?.special === 'sabotage' ? store.lastSpecialEvent?.destroyed_card : undefined"
      @complete="onSabotageAnimationComplete"
    />
  </Teleport>

  <!-- Mind Swap: Kartentausch-Animation -->
  <Teleport to="body">
    <MindSwapAnimation
      v-if="showMindSwapAnimation"
      :is-player="mindSwapIsPlayer"
      :given-card="store.lastSpecialEvent?.special === 'mind_swap' && mindSwapIsPlayer ? undefined : store.lastSpecialEvent?.received_card"
      :received-card="store.lastSpecialEvent?.special === 'mind_swap' ? store.lastSpecialEvent?.new_card : undefined"
      @complete="onMindSwapAnimationComplete"
    />
  </Teleport>

</template>

<style scoped>
.game {
  display: flex;
  flex-direction: column;
  min-height: 100vh;
  min-height: 100dvh; /* Dynamic viewport height für mobile */
  width: 100vw;
  padding: 20px;
  background-size: cover;
  background-position: center center;
  background-repeat: no-repeat;
  background-attachment: fixed;
  position: relative;
  overflow-y: auto;
  overflow-x: hidden;
  -webkit-overflow-scrolling: touch; /* Smooth scroll auf iOS */
}

.game::before {
  content: '';
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  bottom: 0;
  background: rgba(0, 0, 0, 0.6);
  z-index: 0;
}

.game > * {
  position: relative;
  z-index: 1;
}

.score-container {
  position: absolute;
  top: 20px;
  right: 20px;
  z-index: 10;
}

.opponent-area {
  flex: 0 0 auto;
  display: flex;
  justify-content: center;
  align-items: center;
  gap: 40px;
  padding: 10px;
}

.opponent-cards {
  display: flex;
  gap: 5px;
}


.battlefield {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 20px;
}

.status {
  color: gold;
  font-size: 1.5rem;
  font-weight: bold;
}

.played-cards {
  display: flex;
  align-items: center;
  gap: 30px;
}

.vs-placeholder {
  color: red;
  font-size: 3rem;
  font-weight: bold;
  text-shadow: 0 0 10px red;
}

.player-area {
  flex: 0 0 auto;
  display: flex;
  justify-content: center;
  align-items: center;
  gap: 40px;
  padding: 10px;
  position: relative;
}

.hand {
  display: flex;
  gap: 15px;
  transition: opacity 0.3s ease;
}

.hand-locked {
  opacity: 0.5;
  pointer-events: none;
}

.mind-swap-hint {
  position: absolute;
  top: -60px;
  left: 50%;
  transform: translateX(-50%);
  color: #64c8ff;
  font-size: 1.3rem;
  font-weight: bold;
  text-align: center;
  padding: 12px 25px;
  background: rgba(100, 150, 255, 0.3);
  border: 2px solid #64c8ff;
  border-radius: 12px;
  white-space: nowrap;
  z-index: 100;
  animation: mindSwapPulse 1s ease-in-out infinite;
  box-shadow: 0 0 20px rgba(100, 150, 255, 0.4);
}

@keyframes mindSwapPulse {
  0%, 100% {
    box-shadow: 0 0 10px rgba(100, 150, 255, 0.3);
    transform: scale(1);
  }
  50% {
    box-shadow: 0 0 20px rgba(100, 150, 255, 0.6);
    transform: scale(1.02);
  }
}

.mind-swap-mode .hand-card {
  cursor: pointer;
  transition: all 0.2s ease;
}

.mind-swap-mode .hand-card:hover {
  transform: translateY(-15px) scale(1.05);
  filter: drop-shadow(0 0 15px rgba(100, 150, 255, 0.8));
}

.draw-container {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 20px;
}

.draw-text {
  color: gold;
  font-size: 1.5rem;
  font-weight: bold;
  animation: pulse 0.5s infinite alternate;
}

@keyframes pulse {
  from { opacity: 0.7; }
  to { opacity: 1; }
}

.play-button {
  padding: 20px 60px;
  font-size: 2rem;
  font-weight: bold;
  color: white;
  background: linear-gradient(135deg, #667eea 0%, #764ba2 100%);
  border: 3px solid gold;
  border-radius: 15px;
  cursor: pointer;
  box-shadow: 0 8px 20px rgba(0, 0, 0, 0.4);
  transition: all 0.3s ease;
  text-transform: uppercase;
  letter-spacing: 2px;
}

.play-button:hover {
  transform: translateY(-3px);
  box-shadow: 0 12px 30px rgba(102, 126, 234, 0.6);
  background: linear-gradient(135deg, #764ba2 0%, #667eea 100%);
}

.play-button:active {
  transform: translateY(-1px);
}

.waiting-locked {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 20px;
}

.locked-card {
  background: rgba(26, 26, 46, 0.9);
  border: 2px solid gold;
  border-radius: 15px;
  padding: 30px 50px;
  text-align: center;
}

.locked-text {
  color: gold;
  font-size: 1.8rem;
  font-weight: bold;
  margin: 0 0 10px 0;
}

.locked-subtext {
  color: #aaa;
  font-size: 1.2rem;
  margin: 0;
  animation: pulse 1s infinite alternate;
}

/* Tablet */
@media (max-width: 768px) {
  .game {
    padding: 15px;
  }

  .score-container {
    top: 15px;
    right: 15px;
  }

  .opponent-area, .player-area {
    gap: 20px;
    padding: 8px;
  }

  .hand {
    gap: 10px;
  }

  .battlefield {
    gap: 15px;
  }

  .status {
    font-size: 1.2rem;
  }

  .vs-placeholder {
    font-size: 2.5rem;
  }

  .play-button {
    padding: 15px 40px;
    font-size: 1.5rem;
  }

  .draw-text {
    font-size: 1.2rem;
  }

  .locked-text {
    font-size: 1.4rem;
  }

  .locked-subtext {
    font-size: 1rem;
  }
}

/* Mobile - Hearthstone-Style Layout */
@media (max-width: 480px) {
  .game {
    padding: 5px;
    padding-bottom: 0;
  }

  .score-container {
    top: 8px;
    left: 50%;
    right: auto;
    transform: translateX(-50%);
  }

  /* Gegner-Bereich kompakter */
  .opponent-area {
    gap: 8px;
    padding: 60px 5px 5px 5px; /* Platz für Score */
    justify-content: center;
  }

  .opponent-cards {
    gap: 2px;
  }

  /* Gegner-Deck auf Mobile verstecken */
  .opponent-deck {
    display: none;
  }

  /* Battlefield nimmt mehr Platz ein */
  .battlefield {
    gap: 10px;
    flex: 1;
    min-height: 0;
  }

  .status {
    font-size: 1rem;
    padding: 8px 16px;
    background: rgba(0, 0, 0, 0.6);
    border-radius: 20px;
  }

  .played-cards {
    gap: 10px;
  }

  .vs-placeholder {
    font-size: 1.5rem;
  }

  .play-button {
    padding: 12px 30px;
    font-size: 1.2rem;
    letter-spacing: 1px;
  }

  .draw-text {
    font-size: 1rem;
  }

  .locked-card {
    padding: 15px 25px;
  }

  .locked-text {
    font-size: 1.1rem;
  }

  .locked-subtext {
    font-size: 0.85rem;
  }

  /* Spieler-Bereich: Gefächerte Hand wie Hearthstone */
  .player-area {
    padding: 0;
    gap: 0;
    position: relative;
    min-height: 120px;
    margin-top: auto;
  }

  /* Deck auf Mobile verstecken oder minimal */
  .player-deck {
    position: absolute;
    right: 5px;
    bottom: 10px;
    transform: scale(0.4);
    transform-origin: bottom right;
    opacity: 0.7;
  }

  /* Gefächerte Karten-Hand */
  .hand {
    display: flex;
    justify-content: center;
    align-items: flex-end;
    gap: 0;
    padding: 0 10px 10px 10px;
    width: 100%;
    position: relative;
  }

  /* Karten-Fächer-Effekt */
  .hand .hand-card {
    --spread: 25px; /* Horizontaler Abstand */
    --rotation: 5deg; /* Rotationswinkel */
    --lift: 3px; /* Vertikaler Versatz */

    position: relative;
    margin-left: calc(-1 * var(--spread));
    transform-origin: bottom center;
    transform:
      rotate(calc((var(--card-index) - (var(--total-cards) - 1) / 2) * var(--rotation)))
      translateY(calc(abs(var(--card-index) - (var(--total-cards) - 1) / 2) * var(--lift)));
    transition: transform 0.2s ease, margin 0.2s ease, z-index 0s;
    z-index: calc(var(--card-index) + 1);
  }

  .hand .hand-card:first-child {
    margin-left: 0;
  }

  /* Ausgewählte Karte hebt sich ab */
  .hand .hand-card:active,
  .hand .hand-card.selected {
    transform: translateY(-30px) scale(1.1) !important;
    z-index: 100 !important;
    margin-left: 10px;
    margin-right: 10px;
  }
}

/* === CHAOS MODE STYLES === */

.chaos-container {
  position: absolute;
  bottom: 20px;
  left: 20px;
  z-index: 10;
}

/* Chaos Counter Overlay */
.chaos-counter-overlay {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  bottom: 0;
  background: rgba(0, 0, 0, 0.85);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 2500;
}

.chaos-counter-content {
  background: linear-gradient(135deg, #1a1a2e 0%, #16213e 100%);
  border: 3px solid #ff6b6b;
  border-radius: 20px;
  padding: 30px;
  text-align: center;
  box-shadow: 0 0 50px rgba(255, 100, 100, 0.3);
  animation: chaosCounterPulse 1s ease-in-out infinite;
}

@keyframes chaosCounterPulse {
  0%, 100% { box-shadow: 0 0 30px rgba(255, 100, 100, 0.3); }
  50% { box-shadow: 0 0 60px rgba(255, 100, 100, 0.5); }
}

.chaos-counter-title {
  color: #ff6b6b;
  font-size: 1.8rem;
  margin: 0 0 15px 0;
}

.chaos-counter-text {
  color: #aaa;
  font-size: 1.1rem;
  margin: 0 0 20px 0;
}

.chaos-counter-card {
  margin: 0 auto 20px auto;
  transform: scale(1.1);
}

.chaos-counter-trait {
  color: #64c8ff;
  font-size: 1.3rem;
  margin: 10px 0;
}

.chaos-counter-trait strong {
  color: gold;
}

.chaos-counter-bonus {
  color: #4ade80;
  font-size: 1.5rem;
  font-weight: bold;
  margin: 10px 0;
  text-shadow: 0 0 10px rgba(74, 222, 128, 0.5);
}

.chaos-counter-total {
  color: gold;
  font-size: 1.8rem;
  margin-left: 10px;
  text-shadow: 0 0 15px rgba(255, 215, 0, 0.7);
  animation: bonusPulse 1s ease-in-out infinite;
}

@keyframes bonusPulse {
  0%, 100% { transform: scale(1); }
  50% { transform: scale(1.1); }
}

.chaos-counter-waiting {
  color: #4ade80;
  font-size: 1.2rem;
  font-weight: bold;
}

/* Mobile Anpassungen für Chaos */
@media (max-width: 480px) {
  .chaos-container {
    bottom: 130px;
    left: 10px;
  }

  .mind-swap-hint {
    font-size: 1rem;
    padding: 8px 15px;
  }
}
</style>
