<script setup lang="ts">
import { computed, watch, ref } from 'vue'
import { useGameStore } from '../stores/gameStore'
import { spectateLeave } from '../services/websocket'
import GameCard from '../components/GameCard.vue'
import CardDeck from '../components/CardDeck.vue'
import DiceAnimation from '../components/DiceAnimation.vue'
import SabotageAnimation from '../components/SabotageAnimation.vue'
import MindSwapAnimation from '../components/MindSwapAnimation.vue'
import SpecialEventToast from '../components/SpecialEventToast.vue'
import { playBattleSound, playWinSound } from '../utils/sounds'
import { useSeason } from '../composables/useSeason'

const store = useGameStore()
const { background } = useSeason()

// Für Battle-Animation
const showBattle = ref(false)
const showGameEnd = ref(false)

// Für Special-Animationen
const showDiceAnimation = ref(false)
const showSabotageAnimation = ref(false)
const showMindSwapAnimation = ref(false)
const mindSwapIsPlayer1 = ref(true)

// Computed für einfacheren Zugriff
const player1 = computed(() => store.spectatorPlayer1)
const player2 = computed(() => store.spectatorPlayer2)
const phase = computed(() => store.spectatorPhase)
const currentTurn = computed(() => store.spectatorCurrentTurn)
const battleResult = computed(() => store.spectatorBattleResult)
const gameMode = computed(() => store.spectatorGameMode)

// Für Spectator: Immer Victory Screen aus Gewinner-Perspektive zeigen
// Der Gewinner wird als "player" übergeben, der Verlierer als "opponent"
const actualWinner = computed(() => {
  const p1Score = player1.value?.score || 0
  const p2Score = player2.value?.score || 0
  return p1Score >= p2Score ? 'player1' : 'player2'
})

// Winner data für GameEndScreen (wird als "player" angezeigt)
const winnerData = computed(() => {
  return actualWinner.value === 'player1' ? player1.value : player2.value
})

// Loser data für GameEndScreen (wird als "opponent" angezeigt)
const loserData = computed(() => {
  return actualWinner.value === 'player1' ? player2.value : player1.value
})

// Watch für Battle-Animation - triggert wenn spectatorBattleResult gesetzt wird
watch(() => store.spectatorBattleResult, (result, oldResult) => {
  console.log('[SpectatorView] spectatorBattleResult changed:', result, 'from:', oldResult)
  if (result && !showBattle.value) {
    console.log('[SpectatorView] Starting battle animation')
    playBattleSound()
    showBattle.value = true

    // Nach 3 Sekunden Battle-Result ausblenden und Karten zurücksetzen
    setTimeout(() => {
      showBattle.value = false
      store.clearSpectatorBattleResult()
    }, 3000)
  }
}, { immediate: true, deep: true })

// Watch für Phase-Änderungen
watch(() => store.spectatorPhase, (newPhase, oldPhase) => {
  console.log('[SpectatorView] ========= PHASE CHANGE =========')
  console.log('[SpectatorView] Phase:', oldPhase, '->', newPhase)
  console.log('[SpectatorView] isSpectator:', store.isSpectator)
  console.log('[SpectatorView] Player1:', player1.value?.name, 'Score:', player1.value?.score)
  console.log('[SpectatorView] Player2:', player2.value?.name, 'Score:', player2.value?.score)

  if (newPhase === 'game_end') {
    console.log('[SpectatorView] *** GAME END DETECTED ***')
    console.log('[SpectatorView] actualWinner:', actualWinner.value)
    console.log('[SpectatorView] winnerData:', winnerData.value?.name, winnerData.value?.score)
    console.log('[SpectatorView] loserData:', loserData.value?.name, loserData.value?.score)
    console.log('[SpectatorView] Setting showGameEnd = true')
    playWinSound()  // Sound abspielen
    showGameEnd.value = true
  }

  // Wenn wir zur battle Phase wechseln und noch keine Animation läuft,
  // aber battleResult vorhanden ist, starte Animation
  if (newPhase === 'battle' && !showBattle.value && store.spectatorBattleResult) {
    console.log('[SpectatorView] Battle phase with result, starting animation')
    playBattleSound()
    showBattle.value = true
    setTimeout(() => {
      showBattle.value = false
      store.clearSpectatorBattleResult()
    }, 3000)
  }

  // Wenn neue Runde beginnt nach battle, sicherstellen dass Karten zurückgesetzt werden
  if ((newPhase === 'select_card' || newPhase === 'select_trait') &&
      (oldPhase === 'battle' || oldPhase === 'cards_played')) {
    console.log('[SpectatorView] New round, clearing battle display')
    showBattle.value = false
  }
}, { immediate: true })

// Watch für Special-Animationen
watch(() => store.spectatorLastSpecialEvent, (event) => {
  if (!event) return

  console.log('[SpectatorView] Special Event:', event.special, 'by', event.player)

  switch (event.special) {
    case 'chaos_counter':
      showDiceAnimation.value = true
      break
    case 'sabotage':
      showSabotageAnimation.value = true
      break
    case 'mind_swap':
      mindSwapIsPlayer1.value = event.player === 'player1'
      showMindSwapAnimation.value = true
      break
  }
})

function onLeaveClick() {
  spectateLeave()
  store.leaveSpectatorMode()
}

function onGameEndClose() {
  showGameEnd.value = false
  onLeaveClick()
}

function onDiceAnimationComplete() {
  showDiceAnimation.value = false
  store.spectatorLastSpecialEvent = null
}

function onSabotageAnimationComplete() {
  showSabotageAnimation.value = false
  store.spectatorLastSpecialEvent = null
}

function onMindSwapAnimationComplete() {
  showMindSwapAnimation.value = false
  store.spectatorLastSpecialEvent = null
}

function getGameModeLabel(mode: string | null): string {
  switch (mode) {
    case 'classic': return 'PvP'
    case 'ai': return 'vs KI'
    default: return mode || ''
  }
}
</script>

<template>
  <div class="spectator-view" :style="{ backgroundImage: `url('${background}')` }">
    <!-- Leave Button -->
    <button class="leave-button" @click="onLeaveClick">
      Verlassen
    </button>

    <!-- Spectator Badge -->
    <div class="spectator-badge">
      ZUSCHAUER
      <span class="game-mode-badge">{{ getGameModeLabel(gameMode) }}</span>
    </div>

    <!-- Player 1 Bereich (oben) -->
    <div class="player-area player1-area">
      <div class="player-info">
        <img
          v-if="player1?.avatar"
          :src="player1.avatar"
          :alt="player1.name"
          class="player-avatar"
        />
        <div v-else class="player-avatar placeholder">?</div>
        <span class="player-name">{{ player1?.name || 'Spieler 1' }}</span>
        <span class="player-score">{{ player1?.score || 0 }}</span>
      </div>

      <div class="hand">
        <GameCard
          v-for="card in player1?.hand || []"
          :key="card.id"
          :card="card"
          :selected="player1?.selected_card?.id === card.id"
          class="hand-card"
        />
      </div>

      <CardDeck :card-count="player1?.deck_count || 0" class="deck" />
    </div>

    <!-- Battlefield Mitte -->
    <div class="battlefield">
      <!-- Status -->
      <div class="status">
        <span v-if="phase === 'select_card' || phase === 'select_trait'">
          {{ currentTurn === 'player1' ? player1?.name : player2?.name }} wählt...
        </span>
        <span v-else-if="phase === 'cards_played'">Karten werden aufgedeckt...</span>
        <span v-else-if="phase === 'battle' && showBattle">Kampf!</span>
        <span v-else-if="phase === 'redraw_selection'">Karten werden getauscht...</span>
      </div>

      <!-- Gespielte Karten mit integriertem Battle Result -->
      <div v-if="player1?.selected_card || player2?.selected_card" class="played-cards">
        <!-- Spieler 1 Karte (links) -->
        <div class="played-card-container">
          <GameCard
            v-if="player1?.selected_card"
            :card="player1.selected_card"
            :selected="false"
            class="played-card"
            :class="{ 'winner-card': showBattle && battleResult?.winner === 'player1', 'loser-card': showBattle && battleResult?.winner === 'player2' }"
          />
          <div v-else class="card-placeholder">?</div>
          <!-- Trait Label oder Battle Value -->
          <div class="card-info">
            <span v-if="showBattle && battleResult" class="battle-value" :class="{ winner: battleResult.winner === 'player1' }">
              {{ battleResult.trait }}: {{ battleResult.player1Value }}
            </span>
            <span v-else-if="player1?.selected_trait" class="trait-label">{{ player1.selected_trait }}</span>
          </div>
        </div>

        <!-- Mitte: VS oder Battle Result -->
        <div class="battle-center">
          <template v-if="showBattle && battleResult">
            <div class="vs battle-vs">VS</div>
            <div class="winner-announcement">
              <span v-if="battleResult.winner === 'player1'" class="winner">
                {{ player1?.name }} gewinnt!
              </span>
              <span v-else-if="battleResult.winner === 'player2'" class="winner">
                {{ player2?.name }} gewinnt!
              </span>
              <span v-else class="draw">Unentschieden!</span>
            </div>
          </template>
          <div v-else class="vs">VS</div>
        </div>

        <!-- Spieler 2 Karte (rechts) -->
        <div class="played-card-container">
          <GameCard
            v-if="player2?.selected_card"
            :card="player2.selected_card"
            :selected="false"
            class="played-card"
            :class="{ 'winner-card': showBattle && battleResult?.winner === 'player2', 'loser-card': showBattle && battleResult?.winner === 'player1' }"
          />
          <div v-else class="card-placeholder">?</div>
          <!-- Trait Label oder Battle Value -->
          <div class="card-info">
            <span v-if="showBattle && battleResult" class="battle-value" :class="{ winner: battleResult.winner === 'player2' }">
              {{ battleResult.trait }}: {{ battleResult.player2Value }}
            </span>
            <span v-else-if="player2?.selected_trait" class="trait-label">{{ player2.selected_trait }}</span>
          </div>
        </div>
      </div>
    </div>

    <!-- Player 2 Bereich (unten) -->
    <div class="player-area player2-area">
      <div class="player-info">
        <img
          v-if="player2?.avatar"
          :src="player2.avatar"
          :alt="player2.name"
          class="player-avatar"
        />
        <div v-else class="player-avatar placeholder">?</div>
        <span class="player-name">{{ player2?.name || 'Spieler 2' }}</span>
        <span class="player-score">{{ player2?.score || 0 }}</span>
      </div>

      <div class="hand">
        <GameCard
          v-for="card in player2?.hand || []"
          :key="card.id"
          :card="card"
          :selected="player2?.selected_card?.id === card.id"
          class="hand-card"
        />
      </div>

      <CardDeck :card-count="player2?.deck_count || 0" class="deck" />
    </div>

    <!-- Spectator Game End Screen -->
    <Teleport to="body">
      <div v-if="showGameEnd" class="spectator-game-end-overlay">
        <div class="spectator-game-end-content">
          <h1 class="spectator-game-end-title">🏆 Spiel beendet!</h1>

          <div class="spectator-game-end-result">
            <!-- Gewinner -->
            <div class="spectator-player-result winner-side">
              <img
                v-if="winnerData?.avatar"
                :src="winnerData.avatar"
                :alt="winnerData.name"
                class="result-avatar"
              />
              <div v-else class="result-avatar placeholder">👤</div>
              <span class="result-name">{{ winnerData?.name || 'Spieler' }}</span>
              <span class="result-score winner-score">{{ winnerData?.score || 0 }}</span>
              <span class="winner-label">GEWINNER</span>
            </div>

            <div class="result-vs">VS</div>

            <!-- Verlierer -->
            <div class="spectator-player-result loser-side">
              <img
                v-if="loserData?.avatar"
                :src="loserData.avatar"
                :alt="loserData.name"
                class="result-avatar"
              />
              <div v-else class="result-avatar placeholder">👤</div>
              <span class="result-name">{{ loserData?.name || 'Spieler' }}</span>
              <span class="result-score">{{ loserData?.score || 0 }}</span>
            </div>
          </div>

          <button class="spectator-game-end-button" @click="onGameEndClose">
            Zurück zur Lobby
          </button>
        </div>
      </div>
    </Teleport>

    <!-- Special Event Toast (Fallback wenn keine Animation) -->
    <Teleport to="body">
      <SpecialEventToast
        v-if="store.spectatorLastSpecialEvent && !showDiceAnimation && !showSabotageAnimation && !showMindSwapAnimation"
        :event="store.spectatorLastSpecialEvent"
      />
    </Teleport>

    <!-- Special Animationen -->
    <Teleport to="body">
      <DiceAnimation
        v-if="showDiceAnimation"
        @complete="onDiceAnimationComplete"
      />
    </Teleport>

    <Teleport to="body">
      <SabotageAnimation
        v-if="showSabotageAnimation"
        :destroyed-card="store.spectatorLastSpecialEvent?.special === 'sabotage' ? store.spectatorLastSpecialEvent?.destroyed_card : undefined"
        @complete="onSabotageAnimationComplete"
      />
    </Teleport>

    <Teleport to="body">
      <MindSwapAnimation
        v-if="showMindSwapAnimation"
        :is-player="mindSwapIsPlayer1"
        @complete="onMindSwapAnimationComplete"
      />
    </Teleport>
  </div>
</template>

<style scoped>
.spectator-view {
  display: flex;
  flex-direction: column;
  min-height: 100vh;
  min-height: 100dvh;
  width: 100vw;
  padding: 20px;
  background-size: cover;
  background-position: center center;
  background-repeat: no-repeat;
  background-attachment: fixed;
  position: relative;
}

.spectator-view::before {
  content: '';
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  bottom: 0;
  background: rgba(0, 0, 0, 0.6);
  z-index: 0;
}

.spectator-view > * {
  position: relative;
  z-index: 1;
}

.leave-button {
  position: absolute;
  top: 20px;
  left: 20px;
  background: rgba(255, 100, 100, 0.8);
  color: white;
  border: 2px solid #ff6b6b;
  padding: 10px 20px;
  border-radius: 10px;
  cursor: pointer;
  font-weight: bold;
  font-size: 0.9rem;
  transition: all 0.2s ease;
  z-index: 100;
}

.leave-button:hover {
  background: #ff6b6b;
  transform: scale(1.05);
}

.spectator-badge {
  position: absolute;
  top: 20px;
  right: 20px;
  background: rgba(102, 126, 234, 0.9);
  color: white;
  padding: 8px 16px;
  border-radius: 20px;
  font-weight: bold;
  font-size: 0.85rem;
  display: flex;
  align-items: center;
  gap: 10px;
  z-index: 100;
}

.game-mode-badge {
  background: rgba(255, 255, 255, 0.2);
  padding: 2px 8px;
  border-radius: 10px;
  font-size: 0.75rem;
}

.player-area {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 20px;
  padding: 15px;
}

.player1-area {
  margin-top: 60px;
}

.player-info {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 5px;
  min-width: 100px;
}

.player-avatar {
  width: 50px;
  height: 50px;
  border-radius: 50%;
  object-fit: cover;
  border: 3px solid gold;
}

.player-avatar.placeholder {
  background: rgba(255, 215, 0, 0.2);
  display: flex;
  align-items: center;
  justify-content: center;
  color: gold;
  font-size: 1.5rem;
  font-weight: bold;
}

.player-name {
  color: white;
  font-weight: bold;
  font-size: 1rem;
  max-width: 100px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.player-score {
  color: gold;
  font-size: 1.5rem;
  font-weight: bold;
}

.hand {
  display: flex;
  gap: 10px;
  flex-wrap: wrap;
  justify-content: center;
}

.hand-card {
  transform: scale(0.85);
}

.deck {
  transform: scale(0.7);
}

.battlefield {
  flex: 1;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 20px;
  position: relative;
}

.status {
  color: gold;
  font-size: 1.3rem;
  font-weight: bold;
  text-shadow: 0 0 10px rgba(255, 215, 0, 0.5);
}

.played-cards {
  display: flex;
  align-items: center;
  gap: 30px;
}

.played-card-container {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
}

.played-card {
  transform: scale(1.1);
}

.card-placeholder {
  width: 140px;
  height: 200px;
  background: rgba(255, 255, 255, 0.1);
  border: 3px dashed rgba(255, 215, 0, 0.3);
  border-radius: 10px;
  display: flex;
  align-items: center;
  justify-content: center;
  color: rgba(255, 215, 0, 0.5);
  font-size: 3rem;
}

.card-info {
  min-height: 30px;
  display: flex;
  align-items: center;
  justify-content: center;
}

.trait-label {
  color: gold;
  font-weight: bold;
  background: rgba(0, 0, 0, 0.5);
  padding: 5px 15px;
  border-radius: 15px;
}

.battle-value {
  color: white;
  font-weight: bold;
  background: rgba(0, 0, 0, 0.7);
  padding: 8px 20px;
  border-radius: 15px;
  font-size: 1.2rem;
  border: 2px solid rgba(255, 255, 255, 0.3);
}

.battle-value.winner {
  color: #4ade80;
  border-color: #4ade80;
  background: rgba(74, 222, 128, 0.2);
  animation: winnerPulse 0.5s ease-out;
}

@keyframes winnerPulse {
  0% { transform: scale(1); }
  50% { transform: scale(1.1); }
  100% { transform: scale(1); }
}

.battle-center {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  min-width: 150px;
}

.vs {
  color: #ff6b6b;
  font-size: 2.5rem;
  font-weight: bold;
  text-shadow: 0 0 10px red;
}

.battle-vs {
  font-size: 2rem;
  animation: battleVsPulse 0.5s ease-out;
}

@keyframes battleVsPulse {
  0% { transform: scale(1.5); opacity: 0; }
  100% { transform: scale(1); opacity: 1; }
}

.winner-announcement {
  font-size: 1.3rem;
  font-weight: bold;
  text-align: center;
  animation: winnerSlideIn 0.5s ease-out;
}

@keyframes winnerSlideIn {
  0% { transform: translateY(20px); opacity: 0; }
  100% { transform: translateY(0); opacity: 1; }
}

.winner-announcement .winner {
  color: #4ade80;
  text-shadow: 0 0 10px rgba(74, 222, 128, 0.5);
}

.winner-announcement .draw {
  color: #fbbf24;
  text-shadow: 0 0 10px rgba(251, 191, 36, 0.5);
}

/* Gewinner/Verlierer Karten-Effekte */
.played-card.winner-card {
  filter: drop-shadow(0 0 15px rgba(74, 222, 128, 0.8));
  transform: scale(1.15);
}

.played-card.loser-card {
  filter: grayscale(0.5) brightness(0.7);
  transform: scale(1.05);
}


/* Mobile */
@media (max-width: 768px) {
  .spectator-view {
    padding: 10px;
  }

  .player-area {
    flex-direction: column;
    gap: 10px;
  }

  .player1-area {
    margin-top: 80px;
  }

  .hand-card {
    transform: scale(0.6);
  }

  .played-card {
    transform: scale(0.8);
  }

  .card-placeholder {
    width: 100px;
    height: 140px;
  }

  .game-end-content {
    padding: 30px;
    margin: 20px;
  }
}

/* === SPECTATOR GAME END OVERLAY === */
.spectator-game-end-overlay {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  bottom: 0;
  background: rgba(0, 0, 0, 0.9);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 9999;
  animation: fadeIn 0.3s ease-out;
}

@keyframes fadeIn {
  from { opacity: 0; }
  to { opacity: 1; }
}

.spectator-game-end-content {
  background: linear-gradient(135deg, #1a1a2e 0%, #16213e 100%);
  border: 3px solid gold;
  border-radius: 20px;
  padding: 40px 60px;
  text-align: center;
  box-shadow: 0 0 50px rgba(255, 215, 0, 0.3);
  animation: scaleIn 0.4s ease-out;
}

@keyframes scaleIn {
  from { transform: scale(0.8); opacity: 0; }
  to { transform: scale(1); opacity: 1; }
}

.spectator-game-end-title {
  color: gold;
  font-size: 2.5rem;
  margin: 0 0 30px 0;
  text-shadow: 0 0 20px rgba(255, 215, 0, 0.5);
}

.spectator-game-end-result {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 40px;
  margin-bottom: 30px;
}

.spectator-player-result {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  padding: 20px;
  border-radius: 15px;
  min-width: 150px;
}

.winner-side {
  background: rgba(74, 222, 128, 0.15);
  border: 2px solid #4ade80;
}

.loser-side {
  background: rgba(255, 100, 100, 0.1);
  border: 2px solid rgba(255, 100, 100, 0.3);
  opacity: 0.8;
}

.result-avatar {
  width: 70px;
  height: 70px;
  border-radius: 50%;
  object-fit: cover;
  border: 3px solid gold;
}

.result-avatar.placeholder {
  background: rgba(255, 215, 0, 0.2);
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 2rem;
}

.result-name {
  color: white;
  font-size: 1.2rem;
  font-weight: bold;
  max-width: 150px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.result-score {
  color: #aaa;
  font-size: 3rem;
  font-weight: bold;
}

.winner-score {
  color: #4ade80;
  text-shadow: 0 0 15px rgba(74, 222, 128, 0.5);
}

.winner-label {
  color: #4ade80;
  font-size: 0.9rem;
  font-weight: bold;
  background: rgba(74, 222, 128, 0.2);
  padding: 5px 15px;
  border-radius: 20px;
  letter-spacing: 2px;
}

.result-vs {
  color: #ff6b6b;
  font-size: 2rem;
  font-weight: bold;
  text-shadow: 0 0 10px red;
}

.spectator-game-end-button {
  padding: 15px 40px;
  font-size: 1.2rem;
  background: linear-gradient(145deg, #667eea, #764ba2);
  border: 2px solid gold;
  color: white;
  border-radius: 10px;
  cursor: pointer;
  font-weight: bold;
  transition: all 0.3s ease;
}

.spectator-game-end-button:hover {
  transform: scale(1.05);
  box-shadow: 0 0 20px rgba(102, 126, 234, 0.5);
}

/* Mobile für Spectator Game End */
@media (max-width: 600px) {
  .spectator-game-end-content {
    padding: 25px 20px;
    margin: 15px;
  }

  .spectator-game-end-title {
    font-size: 1.8rem;
  }

  .spectator-game-end-result {
    flex-direction: column;
    gap: 20px;
  }

  .spectator-player-result {
    min-width: 120px;
    padding: 15px;
  }

  .result-avatar {
    width: 50px;
    height: 50px;
  }

  .result-score {
    font-size: 2rem;
  }

  .result-vs {
    font-size: 1.5rem;
  }
}
</style>
