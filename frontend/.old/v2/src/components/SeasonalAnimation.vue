<template>
  <div class="seasonal-container" v-if="isVisible && theme.flyingAnimation.enabled">
    <div
      class="flying-object"
      :class="{ flying: isFlying, [theme.id]: true }"
      :style="animationStyle"
    >
      <!-- Trail-Effekte -->
      <div class="trail trail-1" :style="trailStyle"></div>
      <div class="trail trail-2" :style="trailStyle"></div>
      <div class="trail trail-3" :style="trailStyle"></div>
      <!-- Animiertes Objekt -->
      <img :src="theme.flyingAnimation.image" :alt="theme.name" />
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, computed, onMounted, onUnmounted } from 'vue'
import { activeTheme } from '../config/seasons'

// Props für Konfiguration
const props = withDefaults(defineProps<{
  minInterval?: number  // Minimum Zeit zwischen Flügen (in ms)
  maxInterval?: number  // Maximum Zeit zwischen Flügen (in ms)
  flightDuration?: number  // Dauer eines Fluges (in ms)
  scale?: number  // Skalierung
}>(), {
  minInterval: 30000,   // 30 Sekunden
  maxInterval: 120000,  // 2 Minuten
  flightDuration: 8000, // 8 Sekunden Flugzeit
  scale: 1
})

const theme = activeTheme
const isVisible = ref(false)
const isFlying = ref(false)
const startY = ref(10)

let intervalId: ReturnType<typeof setTimeout> | null = null

// Animation Style
const animationStyle = computed(() => ({
  '--start-y': `${startY.value}%`,
  '--flight-duration': `${props.flightDuration}ms`,
  '--object-scale': props.scale,
  '--object-width': `${theme.flyingAnimation.width}px`,
  '--object-height': `${theme.flyingAnimation.height}px`
}))

// Trail Style basierend auf Theme
const trailStyle = computed(() => ({
  background: `linear-gradient(90deg, transparent, ${theme.flyingAnimation.trailColor})`
}))

// Startet einen einzelnen Flug
const startFlight = () => {
  // Zufällige Y-Position zwischen 5% und 25% von oben
  startY.value = Math.random() * 20 + 5

  isVisible.value = true

  requestAnimationFrame(() => {
    isFlying.value = true
  })

  setTimeout(() => {
    isFlying.value = false
    isVisible.value = false
    scheduleNextFlight()
  }, props.flightDuration)
}

// Plant den nächsten Flug
const scheduleNextFlight = () => {
  const delay = Math.random() * (props.maxInterval - props.minInterval) + props.minInterval
  intervalId = setTimeout(startFlight, delay)
}

onMounted(() => {
  if (!theme.flyingAnimation.enabled) return

  // Ersten Flug nach kurzer Verzögerung starten
  const initialDelay = Math.random() * 10000 + 5000
  intervalId = setTimeout(startFlight, initialDelay)
})

onUnmounted(() => {
  if (intervalId) {
    clearTimeout(intervalId)
  }
})
</script>

<style scoped>
.seasonal-container {
  position: fixed;
  top: 0;
  left: 0;
  width: 100%;
  height: 100%;
  pointer-events: none;
  z-index: 5;
  overflow: hidden;
}

.flying-object {
  position: absolute;
  top: var(--start-y, 10%);
  left: -500px;
  transform: translateX(0) scale(var(--object-scale, 1));
  transform-origin: center center;
  transition: none;
}

.flying-object img {
  width: var(--object-width, 400px);
  height: var(--object-height, 160px);
  object-fit: contain;
  filter: drop-shadow(3px 6px 12px rgba(0, 0, 0, 0.5));
  position: relative;
  z-index: 2;
}

.flying-object.flying {
  animation: flyAcross var(--flight-duration, 8000ms) linear forwards;
}

.flying-object.flying img {
  animation: objectBob 0.6s ease-in-out infinite;
}

/* Trail-Effekte */
.trail {
  position: absolute;
  top: 50%;
  right: 100%;
  transform: translateY(-50%);
  width: 120px;
  height: 16px;
  border-radius: 8px;
  opacity: 0;
}

.flying-object.flying .trail {
  animation: trailFade 0.3s ease-out infinite;
}

.trail-1 {
  margin-right: -20px;
  width: 100px;
  height: 12px;
  animation-delay: 0s !important;
}

.trail-2 {
  margin-right: 60px;
  width: 80px;
  height: 10px;
  animation-delay: 0.1s !important;
  opacity: 0.6;
}

.trail-3 {
  margin-right: 120px;
  width: 60px;
  height: 8px;
  animation-delay: 0.2s !important;
  opacity: 0.3;
}

@keyframes flyAcross {
  0% {
    transform: translateX(0) scale(var(--object-scale, 1));
  }
  100% {
    transform: translateX(calc(100vw + 1000px)) scale(var(--object-scale, 1));
  }
}

@keyframes objectBob {
  0%, 100% {
    transform: translateY(0) rotate(2deg);
  }
  50% {
    transform: translateY(-6px) rotate(-2deg);
  }
}

@keyframes trailFade {
  0% {
    opacity: 0.8;
    transform: translateY(-50%) scaleX(1);
  }
  100% {
    opacity: 0;
    transform: translateY(-50%) scaleX(0.5);
  }
}
</style>
