<script setup lang="ts">
import { ref, onMounted } from 'vue'
import type { Card } from '../types/game'
import { playLaserSound, playExplosionSound } from '../utils/sounds'

const props = defineProps<{
  destroyedCard?: Card  // Die zerstörte Karte (nur für Opfer sichtbar)
}>()

const emit = defineEmits<{
  complete: []
}>()

const phase = ref<'laser' | 'explosion' | 'fragments'>('laser')
const isVisible = ref(true)

// Generiere zufällige Fragment-Positionen
const fragments = ref<Array<{ id: number; x: number; y: number; rotation: number; delay: number }>>([])

// Laser Sound SOFORT bei Component-Erstellung abspielen (vor Mount/Render)
playLaserSound()

// Explosion nach 1 Sekunde
setTimeout(() => {
  phase.value = 'explosion'
  playExplosionSound()
}, 1000)

onMounted(() => {
  // Generiere 12 Fragmente
  for (let i = 0; i < 12; i++) {
    fragments.value.push({
      id: i,
      x: (Math.random() - 0.5) * 600,
      y: (Math.random() - 0.5) * 600,
      rotation: Math.random() * 720 - 360,
      delay: Math.random() * 0.2
    })
  }

  // Nach 1.5 Sekunden: Fragmente fliegen
  setTimeout(() => {
    phase.value = 'fragments'
  }, 1500)

  // Nach 3.5 Sekunden: Animation beenden
  setTimeout(() => {
    isVisible.value = false
    emit('complete')
  }, 3500)
})
</script>

<template>
  <div v-if="isVisible" class="sabotage-overlay">
    <!-- Laser Phase -->
    <div v-if="phase === 'laser'" class="laser-container">
      <div class="laser-source"></div>
      <div class="laser-beam"></div>
      <div class="target-card">
        <!-- Zeige echte Karte wenn verfügbar (nur für Opfer) -->
        <div v-if="props.destroyedCard" class="real-card">
          <img :src="props.destroyedCard.image_url" :alt="props.destroyedCard.card_name" class="card-image" />
          <div class="card-name">{{ props.destroyedCard.card_name }}</div>
        </div>
        <!-- Zeige Kartenrückseite wenn keine Karteninfo (für Angreifer) -->
        <div v-else class="card-back">
          <div class="card-pattern"></div>
        </div>
      </div>
      <div class="laser-impact"></div>
    </div>

    <!-- Explosion Phase -->
    <div v-if="phase === 'explosion'" class="explosion-container">
      <div class="explosion">
        <div class="explosion-ring ring-1"></div>
        <div class="explosion-ring ring-2"></div>
        <div class="explosion-ring ring-3"></div>
        <div class="explosion-core"></div>
      </div>
      <div class="sabotage-label">SABOTAGE!</div>
    </div>

    <!-- Fragments Phase -->
    <div v-if="phase === 'fragments'" class="fragments-container">
      <div
        v-for="fragment in fragments"
        :key="fragment.id"
        class="card-fragment"
        :style="{
          '--end-x': fragment.x + 'px',
          '--end-y': fragment.y + 'px',
          '--rotation': fragment.rotation + 'deg',
          '--delay': fragment.delay + 's'
        }"
      ></div>
      <div class="destroyed-text">Karte zerstört!</div>
    </div>
  </div>
</template>

<style scoped>
.sabotage-overlay {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  bottom: 0;
  background: rgba(0, 0, 0, 0.85);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 3000;
}

/* === LASER PHASE === */
.laser-container {
  position: relative;
  width: 100%;
  height: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
}

.laser-source {
  position: absolute;
  left: 10%;
  width: 60px;
  height: 60px;
  background: radial-gradient(circle, #ff0000 0%, #cc0000 50%, #660000 100%);
  border-radius: 50%;
  box-shadow: 0 0 30px #ff0000, 0 0 60px #ff0000;
  animation: pulseSource 0.2s infinite alternate;
}

@keyframes pulseSource {
  from { transform: scale(1); }
  to { transform: scale(1.2); }
}

.laser-beam {
  position: absolute;
  left: calc(10% + 60px);
  width: 0;
  height: 8px;
  background: linear-gradient(90deg, #ff0000, #ff6666, #ff0000);
  box-shadow: 0 0 20px #ff0000, 0 0 40px #ff3333;
  animation: shootLaser 0.8s ease-out forwards;
}

@keyframes shootLaser {
  from { width: 0; }
  to { width: calc(40% - 60px); }
}

.target-card {
  position: absolute;
  left: 50%;
  transform: translateX(-50%);
  width: 100px;
  height: 140px;
  perspective: 500px;
}

.card-back {
  width: 100%;
  height: 100%;
  background: linear-gradient(135deg, #1a1a2e 0%, #16213e 100%);
  border: 3px solid #ee8866;
  border-radius: 10px;
  display: flex;
  align-items: center;
  justify-content: center;
  animation: cardShake 0.1s infinite;
}

@keyframes cardShake {
  0%, 100% { transform: translateX(0); }
  25% { transform: translateX(-5px) rotate(-2deg); }
  75% { transform: translateX(5px) rotate(2deg); }
}

.card-pattern {
  width: 60px;
  height: 80px;
  background: repeating-linear-gradient(
    45deg,
    #ee8866 0px,
    #ee8866 10px,
    transparent 10px,
    transparent 20px
  );
  opacity: 0.5;
  border-radius: 5px;
}

.real-card {
  width: 100%;
  height: 100%;
  background: linear-gradient(135deg, #1a1a2e 0%, #16213e 100%);
  border: 3px solid #ee8866;
  border-radius: 10px;
  overflow: hidden;
  display: flex;
  flex-direction: column;
  animation: cardShake 0.1s infinite;
}

.card-image {
  width: 100%;
  height: 100px;
  object-fit: cover;
}

.card-name {
  padding: 4px;
  font-size: 0.6rem;
  color: white;
  text-align: center;
  background: rgba(0, 0, 0, 0.5);
  font-weight: bold;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.laser-impact {
  position: absolute;
  left: 50%;
  transform: translateX(-50%);
  width: 30px;
  height: 30px;
  background: radial-gradient(circle, #ffffff 0%, #ff6666 50%, transparent 100%);
  border-radius: 50%;
  animation: impactGlow 0.2s infinite alternate;
}

@keyframes impactGlow {
  from { transform: translateX(-50%) scale(1); opacity: 0.8; }
  to { transform: translateX(-50%) scale(1.5); opacity: 1; }
}

/* === EXPLOSION PHASE === */
.explosion-container {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 30px;
}

.explosion {
  position: relative;
  width: 200px;
  height: 200px;
}

.explosion-ring {
  position: absolute;
  top: 50%;
  left: 50%;
  transform: translate(-50%, -50%);
  border-radius: 50%;
  border: 4px solid;
}

.ring-1 {
  width: 50px;
  height: 50px;
  border-color: #ff6600;
  animation: expandRing 0.5s ease-out forwards;
}

.ring-2 {
  width: 50px;
  height: 50px;
  border-color: #ff9900;
  animation: expandRing 0.5s ease-out 0.1s forwards;
}

.ring-3 {
  width: 50px;
  height: 50px;
  border-color: #ffcc00;
  animation: expandRing 0.5s ease-out 0.2s forwards;
}

@keyframes expandRing {
  from {
    width: 50px;
    height: 50px;
    opacity: 1;
  }
  to {
    width: 300px;
    height: 300px;
    opacity: 0;
  }
}

.explosion-core {
  position: absolute;
  top: 50%;
  left: 50%;
  transform: translate(-50%, -50%);
  width: 80px;
  height: 80px;
  background: radial-gradient(circle, #ffffff 0%, #ffcc00 30%, #ff6600 60%, #ff0000 100%);
  border-radius: 50%;
  box-shadow: 0 0 50px #ff6600, 0 0 100px #ff3300;
  animation: explosionCore 0.5s ease-out forwards;
}

@keyframes explosionCore {
  0% { transform: translate(-50%, -50%) scale(0); opacity: 1; }
  50% { transform: translate(-50%, -50%) scale(1.5); opacity: 1; }
  100% { transform: translate(-50%, -50%) scale(2); opacity: 0; }
}

.sabotage-label {
  color: #ff4444;
  font-size: 3rem;
  font-weight: bold;
  text-shadow: 0 0 20px #ff0000, 0 0 40px #ff0000;
  animation: shakeText 0.1s infinite;
}

@keyframes shakeText {
  0%, 100% { transform: translateX(0); }
  25% { transform: translateX(-5px); }
  75% { transform: translateX(5px); }
}

/* === FRAGMENTS PHASE === */
.fragments-container {
  position: relative;
  width: 100%;
  height: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
}

.card-fragment {
  position: absolute;
  width: 30px;
  height: 40px;
  background: linear-gradient(135deg, #1a1a2e 0%, #ee8866 100%);
  border: 1px solid #ee8866;
  clip-path: polygon(0 0, 100% 20%, 80% 100%, 10% 80%);
  animation: flyFragment 2s ease-out forwards;
  animation-delay: var(--delay);
}

@keyframes flyFragment {
  0% {
    transform: translate(0, 0) rotate(0deg);
    opacity: 1;
  }
  100% {
    transform: translate(var(--end-x), var(--end-y)) rotate(var(--rotation));
    opacity: 0;
  }
}

.destroyed-text {
  position: absolute;
  color: #ff6666;
  font-size: 2rem;
  font-weight: bold;
  text-shadow: 0 0 10px #ff0000;
  animation: fadeInUp 0.5s ease-out;
}

@keyframes fadeInUp {
  from {
    opacity: 0;
    transform: translateY(30px);
  }
  to {
    opacity: 1;
    transform: translateY(0);
  }
}
</style>
