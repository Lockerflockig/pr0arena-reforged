<template>
  <div class="santa-container" v-if="isVisible">
    <div
      class="santa-sleigh"
      :class="{ flying: isFlying }"
      :style="santaStyle"
    >
      <!-- Trail-Effekte (verblassende Spuren) -->
      <div class="trail trail-1"></div>
      <div class="trail trail-2"></div>
      <div class="trail trail-3"></div>
      <!-- Santa Bild -->
      <img src="/images/santa-sleigh.png" alt="Santa" />
    </div>
  </div>
</template>

<script setup lang="ts">
import { ref, computed, onMounted, onUnmounted } from 'vue'

// Props für Konfiguration
const props = withDefaults(defineProps<{
  minInterval?: number  // Minimum Zeit zwischen Flügen (in ms)
  maxInterval?: number  // Maximum Zeit zwischen Flügen (in ms)
  flightDuration?: number  // Dauer eines Fluges (in ms)
  scale?: number  // Skalierung (1 = 400px breit, Standard)
}>(), {
  minInterval: 30000,   // 30 Sekunden
  maxInterval: 120000,  // 2 Minuten
  flightDuration: 8000, // 8 Sekunden Flugzeit
  scale: 1              // Standard: volle Größe (400px)
})

const isVisible = ref(false)
const isFlying = ref(false)
const startY = ref(10)

let intervalId: ReturnType<typeof setTimeout> | null = null

// Zufällige Y-Position für Variation
const santaStyle = computed(() => ({
  '--start-y': `${startY.value}%`,
  '--flight-duration': `${props.flightDuration}ms`,
  '--santa-scale': props.scale
}))

// Startet einen einzelnen Flug
const startFlight = () => {
  // Zufällige Y-Position zwischen 5% und 25% von oben
  startY.value = Math.random() * 20 + 5

  isVisible.value = true

  // Kurze Verzögerung, dann Animation starten
  requestAnimationFrame(() => {
    isFlying.value = true
  })

  // Nach Flugzeit verstecken
  setTimeout(() => {
    isFlying.value = false
    isVisible.value = false

    // Nächsten Flug planen
    scheduleNextFlight()
  }, props.flightDuration)
}

// Plant den nächsten Flug
const scheduleNextFlight = () => {
  const delay = Math.random() * (props.maxInterval - props.minInterval) + props.minInterval
  intervalId = setTimeout(startFlight, delay)
}

onMounted(() => {
  // Ersten Flug nach kurzer Verzögerung starten (5-15 Sekunden)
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
.santa-container {
  position: fixed;
  top: 0;
  left: 0;
  width: 100%;
  height: 100%;
  pointer-events: none;
  z-index: 5;
  overflow: hidden;
}

.santa-sleigh {
  position: absolute;
  top: var(--start-y, 10%);
  left: -500px;
  transform: translateX(0) scale(var(--santa-scale, 1));
  transform-origin: center center;
  transition: none;
}

.santa-sleigh img {
  width: 400px;
  height: 160px;
  object-fit: contain;
  filter: drop-shadow(3px 6px 12px rgba(0, 0, 0, 0.5));
  position: relative;
  z-index: 2;
}

.santa-sleigh.flying {
  animation: flyAcross var(--flight-duration, 8000ms) linear forwards;
}

.santa-sleigh.flying img {
  animation: santaBob 0.6s ease-in-out infinite;
}

/* Trail-Effekte - verblassende Spuren hinter dem Schlitten */
.trail {
  position: absolute;
  top: 50%;
  right: 100%;
  transform: translateY(-50%);
  width: 120px;
  height: 16px;
  border-radius: 8px;
  opacity: 0;
  background: linear-gradient(90deg, transparent, rgba(255, 150, 50, 0.6));
}

.santa-sleigh.flying .trail {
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
    transform: translateX(0) scale(var(--santa-scale, 1));
  }
  100% {
    transform: translateX(calc(100vw + 1000px)) scale(var(--santa-scale, 1));
  }
}

@keyframes santaBob {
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
