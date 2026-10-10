<script setup lang="ts">
import { ref, onMounted } from 'vue'
import type { Card } from '../types/game'

const props = defineProps<{
  givenCard?: Card
  receivedCard?: Card
  isPlayer: boolean // true = wir haben Mind Swap genutzt, false = Gegner
}>()

const emit = defineEmits<{
  complete: []
}>()

const phase = ref<'swap' | 'reveal'>('swap')
const isVisible = ref(true)

onMounted(() => {
  // Erster Swap-Sound
  const swapSound1 = new Audio('/sounds/swap.mp3')
  swapSound1.volume = 0.5
  swapSound1.play().catch(() => {})

  // Zweiter Swap-Sound nach 0.5s
  setTimeout(() => {
    const swapSound2 = new Audio('/sounds/swap.mp3')
    swapSound2.volume = 0.5
    swapSound2.play().catch(() => {})
  }, 500)

  // Nach 1.5 Sekunden: Reveal Phase
  setTimeout(() => {
    phase.value = 'reveal'
  }, 1500)

  // Nach 3 Sekunden: Animation beenden
  setTimeout(() => {
    isVisible.value = false
    emit('complete')
  }, 3000)
})
</script>

<template>
  <div v-if="isVisible" class="mindswap-overlay">
    <div class="mindswap-container">
      <!-- Swap Phase: Zwei Karten tauschen sich -->
      <div v-if="phase === 'swap'" class="swap-phase">
        <div class="swap-label">MIND SWAP!</div>

        <div class="cards-swap">
          <!-- Unsere Karte (geht nach oben zum Gegner) -->
          <div class="swap-card card-going-up">
            <div class="card-inner player-card">
              <div class="card-glow"></div>
              <span class="card-icon">🃏</span>
            </div>
          </div>

          <!-- Gegner-Karte (kommt nach unten zu uns) -->
          <div class="swap-card card-going-down">
            <div class="card-inner opponent-card">
              <div class="card-glow"></div>
              <span class="card-icon">🃏</span>
            </div>
          </div>

          <!-- Swap Arrows -->
          <div class="swap-arrows">
            <span class="arrow arrow-up">↑</span>
            <span class="arrow arrow-down">↓</span>
          </div>
        </div>
      </div>

      <!-- Reveal Phase: Zeige getauschte Karten -->
      <div v-if="phase === 'reveal'" class="reveal-phase">
        <div class="reveal-text" v-if="isPlayer">
          Karte getauscht!
        </div>
        <div class="reveal-text" v-else>
          Gegner hat getauscht!
        </div>

        <div class="reveal-cards">
          <div class="reveal-card given" v-if="givenCard || !isPlayer">
            <div class="card-label">{{ isPlayer ? 'Abgegeben' : 'Erhalten' }}</div>
            <div class="card-visual">
              <span v-if="givenCard">{{ givenCard.card_name }}</span>
              <span v-else class="card-icon">🃏</span>
            </div>
          </div>

          <div class="swap-icon">⇄</div>

          <div class="reveal-card received" v-if="receivedCard || isPlayer">
            <div class="card-label">{{ isPlayer ? 'Erhalten' : 'Abgegeben' }}</div>
            <div class="card-visual">
              <span v-if="receivedCard">{{ receivedCard.card_name }}</span>
              <span v-else class="card-icon">🃏</span>
            </div>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.mindswap-overlay {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  bottom: 0;
  background: rgba(0, 0, 20, 0.9);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 3000;
}

.mindswap-container {
  display: flex;
  flex-direction: column;
  align-items: center;
}

/* === SWAP PHASE === */
.swap-phase {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 30px;
}

.swap-label {
  color: #6496ff;
  font-size: 3rem;
  font-weight: bold;
  text-shadow: 0 0 30px rgba(100, 150, 255, 0.8);
  animation: glowPulse 0.5s infinite alternate;
}

@keyframes glowPulse {
  from { text-shadow: 0 0 20px rgba(100, 150, 255, 0.5); }
  to { text-shadow: 0 0 40px rgba(100, 150, 255, 1); }
}

.cards-swap {
  position: relative;
  width: 300px;
  height: 300px;
  display: flex;
  align-items: center;
  justify-content: center;
}

.swap-card {
  position: absolute;
  width: 80px;
  height: 110px;
}

.card-inner {
  width: 100%;
  height: 100%;
  border-radius: 10px;
  display: flex;
  align-items: center;
  justify-content: center;
  position: relative;
  overflow: hidden;
}

.player-card {
  background: linear-gradient(135deg, #1a1a4e 0%, #2a2a6e 100%);
  border: 3px solid #6496ff;
}

.opponent-card {
  background: linear-gradient(135deg, #4e1a1a 0%, #6e2a2a 100%);
  border: 3px solid #ff6464;
}

.card-glow {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  bottom: 0;
  background: radial-gradient(circle, rgba(255,255,255,0.3) 0%, transparent 70%);
  animation: cardGlow 0.5s infinite alternate;
}

@keyframes cardGlow {
  from { opacity: 0.3; }
  to { opacity: 0.7; }
}

.card-icon {
  font-size: 2rem;
  z-index: 1;
}

.card-going-up {
  animation: swapUp 1.5s ease-in-out forwards;
}

@keyframes swapUp {
  0% {
    transform: translateY(100px) rotate(0deg);
    opacity: 1;
  }
  50% {
    transform: translateY(0) translateX(-50px) rotate(-15deg) scale(1.2);
    opacity: 1;
  }
  100% {
    transform: translateY(-100px) rotate(0deg);
    opacity: 0.5;
  }
}

.card-going-down {
  animation: swapDown 1.5s ease-in-out forwards;
}

@keyframes swapDown {
  0% {
    transform: translateY(-100px) rotate(0deg);
    opacity: 0.5;
  }
  50% {
    transform: translateY(0) translateX(50px) rotate(15deg) scale(1.2);
    opacity: 1;
  }
  100% {
    transform: translateY(100px) rotate(0deg);
    opacity: 1;
  }
}

.swap-arrows {
  position: absolute;
  display: flex;
  flex-direction: column;
  gap: 20px;
  font-size: 3rem;
}

.arrow {
  color: #6496ff;
  text-shadow: 0 0 20px #6496ff;
}

.arrow-up {
  animation: moveUp 0.5s infinite alternate;
}

@keyframes moveUp {
  from { transform: translateY(5px); opacity: 0.5; }
  to { transform: translateY(-5px); opacity: 1; }
}

.arrow-down {
  animation: moveDown 0.5s infinite alternate;
}

@keyframes moveDown {
  from { transform: translateY(-5px); opacity: 0.5; }
  to { transform: translateY(5px); opacity: 1; }
}

/* === REVEAL PHASE === */
.reveal-phase {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 30px;
  animation: fadeIn 0.5s ease-out;
}

@keyframes fadeIn {
  from { opacity: 0; transform: scale(0.8); }
  to { opacity: 1; transform: scale(1); }
}

.reveal-text {
  color: #4ade80;
  font-size: 2rem;
  font-weight: bold;
  text-shadow: 0 0 20px rgba(74, 222, 128, 0.5);
}

.reveal-cards {
  display: flex;
  align-items: center;
  gap: 30px;
}

.reveal-card {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
}

.card-label {
  color: #aaa;
  font-size: 1rem;
  text-transform: uppercase;
}

.card-visual {
  width: 100px;
  height: 140px;
  background: linear-gradient(135deg, #1a1a2e 0%, #16213e 100%);
  border: 3px solid #6496ff;
  border-radius: 10px;
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 0.9rem;
  color: white;
  text-align: center;
  padding: 10px;
}

.given .card-visual {
  border-color: #ff6464;
  opacity: 0.6;
}

.received .card-visual {
  border-color: #4ade80;
  box-shadow: 0 0 20px rgba(74, 222, 128, 0.3);
}

.swap-icon {
  font-size: 2rem;
  color: #6496ff;
  animation: swapPulse 0.5s infinite alternate;
}

@keyframes swapPulse {
  from { transform: scale(1); }
  to { transform: scale(1.2); }
}
</style>
