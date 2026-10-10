<script setup lang="ts">
import { ref, onMounted } from 'vue'

const emit = defineEmits<{
  complete: []
}>()

const isVisible = ref(true)
const diceValue = ref(1)
const isRolling = ref(true)

// Würfel-Werte während der Animation
const rollInterval = ref<number | null>(null)

onMounted(() => {
  // Sound abspielen
  const audio = new Audio('/sounds/dice.mp3')
  audio.volume = 0.6
  audio.play().catch(() => {})

  // Würfel-Animation: Werte schnell wechseln
  rollInterval.value = window.setInterval(() => {
    diceValue.value = Math.floor(Math.random() * 6) + 1
  }, 100)

  // Nach 2.5 Sekunden stoppen und finalen Wert zeigen
  setTimeout(() => {
    if (rollInterval.value) {
      clearInterval(rollInterval.value)
    }
    isRolling.value = false
    diceValue.value = Math.floor(Math.random() * 6) + 1
  }, 2500)

  // Nach 3 Sekunden Animation beenden
  setTimeout(() => {
    isVisible.value = false
    emit('complete')
  }, 3000)
})
</script>

<template>
  <div v-if="isVisible" class="dice-overlay">
    <div class="dice-container" :class="{ rolling: isRolling }">
      <div class="dice">
        <div class="dice-face">
          <!-- Würfel-Punkte basierend auf Wert -->
          <template v-if="diceValue === 1">
            <span class="dot center"></span>
          </template>
          <template v-else-if="diceValue === 2">
            <span class="dot top-right"></span>
            <span class="dot bottom-left"></span>
          </template>
          <template v-else-if="diceValue === 3">
            <span class="dot top-right"></span>
            <span class="dot center"></span>
            <span class="dot bottom-left"></span>
          </template>
          <template v-else-if="diceValue === 4">
            <span class="dot top-left"></span>
            <span class="dot top-right"></span>
            <span class="dot bottom-left"></span>
            <span class="dot bottom-right"></span>
          </template>
          <template v-else-if="diceValue === 5">
            <span class="dot top-left"></span>
            <span class="dot top-right"></span>
            <span class="dot center"></span>
            <span class="dot bottom-left"></span>
            <span class="dot bottom-right"></span>
          </template>
          <template v-else>
            <span class="dot top-left"></span>
            <span class="dot top-right"></span>
            <span class="dot middle-left"></span>
            <span class="dot middle-right"></span>
            <span class="dot bottom-left"></span>
            <span class="dot bottom-right"></span>
          </template>
        </div>
      </div>
      <div class="dice-label">CHAOS COUNTER!</div>
      <div v-if="!isRolling" class="dice-result">Zufallskarte + Bonus!</div>
    </div>
  </div>
</template>

<style scoped>
.dice-overlay {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  bottom: 0;
  background: rgba(0, 0, 0, 0.8);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 3000;
  animation: fadeIn 0.2s ease-out;
}

@keyframes fadeIn {
  from { opacity: 0; }
  to { opacity: 1; }
}

.dice-container {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 20px;
}

.dice {
  width: 120px;
  height: 120px;
  perspective: 600px;
}

.dice-face {
  width: 100%;
  height: 100%;
  background: linear-gradient(135deg, #fff 0%, #e0e0e0 100%);
  border-radius: 20px;
  position: relative;
  box-shadow:
    0 10px 30px rgba(0, 0, 0, 0.5),
    inset 0 2px 10px rgba(255, 255, 255, 0.8);
  transform-style: preserve-3d;
}

.rolling .dice-face {
  animation: rollDice 0.5s infinite ease-in-out;
}

@keyframes rollDice {
  0% { transform: rotateX(0deg) rotateY(0deg) rotateZ(0deg); }
  25% { transform: rotateX(90deg) rotateY(45deg) rotateZ(45deg); }
  50% { transform: rotateX(180deg) rotateY(90deg) rotateZ(90deg); }
  75% { transform: rotateX(270deg) rotateY(135deg) rotateZ(135deg); }
  100% { transform: rotateX(360deg) rotateY(180deg) rotateZ(180deg); }
}

.dot {
  position: absolute;
  width: 20px;
  height: 20px;
  background: radial-gradient(circle, #1a1a1a 0%, #000 100%);
  border-radius: 50%;
  box-shadow: inset 0 2px 4px rgba(255, 255, 255, 0.2);
}

/* Positionen für die Punkte */
.top-left { top: 20px; left: 20px; }
.top-right { top: 20px; right: 20px; }
.middle-left { top: 50%; left: 20px; transform: translateY(-50%); }
.middle-right { top: 50%; right: 20px; transform: translateY(-50%); }
.center { top: 50%; left: 50%; transform: translate(-50%, -50%); }
.bottom-left { bottom: 20px; left: 20px; }
.bottom-right { bottom: 20px; right: 20px; }

.dice-label {
  color: #ffd700;
  font-size: 2rem;
  font-weight: bold;
  text-shadow: 0 0 20px rgba(255, 215, 0, 0.8);
  animation: pulse 0.5s infinite alternate;
}

@keyframes pulse {
  from { transform: scale(1); opacity: 0.8; }
  to { transform: scale(1.1); opacity: 1; }
}

.dice-result {
  color: #4ade80;
  font-size: 1.5rem;
  font-weight: bold;
  animation: slideUp 0.3s ease-out;
}

@keyframes slideUp {
  from {
    opacity: 0;
    transform: translateY(20px);
  }
  to {
    opacity: 1;
    transform: translateY(0);
  }
}
</style>
