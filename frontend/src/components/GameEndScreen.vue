<script setup lang="ts">
import { ref, onMounted, computed } from 'vue'
import { playWinSound, playLossSound, playClickSound } from '../utils/sounds'
import { useSeason } from '../composables/useSeason'
import type { VictoryEffectType, LossEffectType } from '../config/seasons'

const props = defineProps<{
  winner: 'player' | 'opponent' | 'draw'
  playerScore: number
  opponentScore: number
  playerName: string
  opponentName: string
  playerAvatar?: string | null
  opponentAvatar?: string | null
  disconnectReason?: string | null
}>()

const emit = defineEmits<{
  close: []
}>()

const { victoryEffects } = useSeason()

const phase = ref<'intro' | 'reveal' | 'particles' | 'done'>('intro')
const particles = ref<{ id: number; x: number; y: number; color: string; delay: number }[]>([])

// Effekt-Typen aus Theme
const winEffect = computed<VictoryEffectType>(() => victoryEffects.value.winEffect)
const loseEffect = computed<LossEffectType>(() => victoryEffects.value.loseEffect)
const winColors = computed(() => victoryEffects.value.winColors)
const loseColors = computed(() => victoryEffects.value.loseColors)

// Draw-Farben (goldene/neutrale Farben)
const drawColors = ['#ffd700', '#ffb700', '#ffa500', '#ffcc00', '#ffe066']

const getRandomColor = (colors: string[]): string => {
  const index = Math.floor(Math.random() * colors.length)
  return colors[index] ?? '#ffffff'
}

// Schneeflocken-Symbole
const snowflakes = ['❄', '❅', '❆', '✻', '✼']
const getRandomSnowflake = () => snowflakes[Math.floor(Math.random() * snowflakes.length)]

// Konfetti-Symbole
const confettiSymbols = ['🎉', '🎊', '✨', '⭐', '💫']
const getRandomConfetti = () => confettiSymbols[Math.floor(Math.random() * confettiSymbols.length)]

// Blütenblätter
const petalSymbols = ['🌸', '🌺', '🌷', '💮', '🏵️']
const getRandomPetal = () => petalSymbols[Math.floor(Math.random() * petalSymbols.length)]

// Funken/Sparkles
const sparkleSymbols = ['✨', '⭐', '💫', '🌟', '⚡']
const getRandomSparkle = () => sparkleSymbols[Math.floor(Math.random() * sparkleSymbols.length)]

onMounted(() => {
  const colors = props.winner === 'player'
    ? winColors.value
    : props.winner === 'draw'
      ? drawColors
      : loseColors.value

  for (let i = 0; i < 50; i++) {
    particles.value.push({
      id: i,
      x: Math.random() * 100,
      y: Math.random() * 100,
      color: getRandomColor(colors),
      delay: Math.random() * 2
    })
  }

  if (props.winner === 'player') {
    playWinSound()
  } else if (props.winner === 'opponent') {
    playLossSound()
  }
  // Bei Draw wird kein Sound abgespielt (neutral)

  setTimeout(() => phase.value = 'reveal', 500)
  setTimeout(() => phase.value = 'particles', 1500)
  setTimeout(() => phase.value = 'done', 2500)
})
</script>

<template>
  <div class="game-end-overlay" :class="[winner, phase]">
    <!-- Hintergrund-Partikel -->
    <div class="particles">
      <div
        v-for="p in particles"
        :key="p.id"
        class="particle"
        :style="{
          left: p.x + '%',
          top: p.y + '%',
          backgroundColor: p.color,
          animationDelay: p.delay + 's'
        }"
      ></div>
    </div>

    <!-- Lichtblitz -->
    <div class="flash"></div>

    <!-- Hauptinhalt -->
    <div class="content">
      <!-- Trophy / Skull / Balance Icon -->
      <div class="icon-container">
        <div v-if="winner === 'player'" class="trophy">🏆</div>
        <div v-else-if="winner === 'draw'" class="balance">⚖️</div>
        <div v-else class="skull">💀</div>
      </div>

      <!-- Titel -->
      <h1 class="title">
        <span v-if="winner === 'player'" class="win-text">SIEG!</span>
        <span v-else-if="winner === 'draw'" class="draw-text">UNENTSCHIEDEN!</span>
        <span v-else class="lose-text">NIEDERLAGE</span>
      </h1>

      <!-- Score -->
      <div class="final-score">
        <div class="score-side">
          <img v-if="playerAvatar" :src="playerAvatar" class="avatar" alt="Player Avatar" />
          <div v-else class="avatar-placeholder">👤</div>
          <span class="score">{{ playerScore }}</span>
          <span class="name">{{ playerName }}</span>
        </div>
        <div class="score-divider">:</div>
        <div class="score-side">
          <img v-if="opponentAvatar" :src="opponentAvatar" class="avatar" alt="Opponent Avatar" />
          <div v-else class="avatar-placeholder">👤</div>
          <span class="score">{{ opponentScore }}</span>
          <span class="name">{{ opponentName }}</span>
        </div>
      </div>

      <!-- Untertitel -->
      <p class="subtitle">
        <span v-if="disconnectReason">{{ disconnectReason }}</span>
        <span v-else-if="winner === 'player'">GG!</span>
        <span v-else-if="winner === 'draw'">Gleichstand!</span>
        <span v-else>unlucky!</span>
      </p>

      <!-- Button -->
      <button v-if="phase === 'done'" class="continue-btn" @click="playClickSound(); emit('close')">
        Weiter
      </button>
    </div>

    <!-- === WIN EFFECTS === -->

    <!-- Feuerwerk (fireworks) -->
    <div v-if="winner === 'player' && winEffect === 'fireworks'" class="effect-container">
      <div
        v-for="n in 30"
        :key="'fw-' + n"
        class="firework"
        :style="{
          left: (5 + Math.random() * 90) + '%',
          animationDelay: (Math.random() * 5) + 's',
          '--fw-duration': (3 + Math.random() * 2) + 's',
          '--fw-color': getRandomColor(winColors),
          '--fw-height': (55 + Math.random() * 40) + 'vh',
          '--fw-scale': (0.5 + Math.random() * 1)
        }"
      >
        <div v-for="i in 12" :key="i" class="spark" :style="{ '--angle': i * 30 + 'deg' }"></div>
      </div>
    </div>

    <!-- Schnee (snow) -->
    <div v-if="winner === 'player' && winEffect === 'snow'" class="effect-container">
      <span
        v-for="n in 50"
        :key="'snow-' + n"
        class="snowflake"
        :style="{
          left: Math.random() * 100 + '%',
          animationDelay: Math.random() * 5 + 's',
          animationDuration: (4 + Math.random() * 4) + 's',
          fontSize: (14 + Math.random() * 20) + 'px',
          opacity: 0.7 + Math.random() * 0.3
        }"
      >{{ getRandomSnowflake() }}</span>
    </div>

    <!-- Konfetti (confetti) -->
    <div v-if="winner === 'player' && winEffect === 'confetti'" class="effect-container">
      <span
        v-for="n in 40"
        :key="'conf-' + n"
        class="confetti"
        :style="{
          left: Math.random() * 100 + '%',
          animationDelay: Math.random() * 3 + 's',
          animationDuration: (3 + Math.random() * 3) + 's',
          fontSize: (16 + Math.random() * 16) + 'px'
        }"
      >{{ getRandomConfetti() }}</span>
    </div>

    <!-- Funken (sparkles) -->
    <div v-if="winner === 'player' && winEffect === 'sparkles'" class="effect-container">
      <span
        v-for="n in 35"
        :key="'spark-' + n"
        class="sparkle"
        :style="{
          left: Math.random() * 100 + '%',
          top: Math.random() * 100 + '%',
          animationDelay: Math.random() * 2 + 's',
          fontSize: (18 + Math.random() * 24) + 'px'
        }"
      >{{ getRandomSparkle() }}</span>
    </div>

    <!-- Blütenblätter (petals) -->
    <div v-if="winner === 'player' && winEffect === 'petals'" class="effect-container">
      <span
        v-for="n in 40"
        :key="'petal-' + n"
        class="petal"
        :style="{
          left: Math.random() * 100 + '%',
          animationDelay: Math.random() * 4 + 's',
          animationDuration: (5 + Math.random() * 4) + 's',
          fontSize: (18 + Math.random() * 18) + 'px'
        }"
      >{{ getRandomPetal() }}</span>
    </div>

    <!-- === LOSE EFFECTS === -->

    <!-- Regen (rain) -->
    <div v-if="winner === 'opponent' && loseEffect === 'rain'" class="effect-container">
      <div
        v-for="n in 80"
        :key="'rain-' + n"
        class="raindrop"
        :style="{
          left: Math.random() * 100 + '%',
          animationDelay: Math.random() * 2 + 's',
          animationDuration: (0.5 + Math.random() * 0.5) + 's',
          opacity: 0.4 + Math.random() * 0.4
        }"
      ></div>
    </div>

    <!-- Hagel (hail) -->
    <div v-if="winner === 'opponent' && loseEffect === 'hail'" class="effect-container">
      <div
        v-for="n in 50"
        :key="'hail-' + n"
        class="hailstone"
        :style="{
          left: Math.random() * 100 + '%',
          animationDelay: Math.random() * 2 + 's',
          animationDuration: (0.4 + Math.random() * 0.3) + 's',
          width: (6 + Math.random() * 10) + 'px',
          height: (6 + Math.random() * 10) + 'px'
        }"
      ></div>
    </div>

    <!-- Asche (ashes) -->
    <div v-if="winner === 'opponent' && loseEffect === 'ashes'" class="effect-container">
      <div
        v-for="n in 60"
        :key="'ash-' + n"
        class="ash"
        :style="{
          left: Math.random() * 100 + '%',
          animationDelay: Math.random() * 3 + 's',
          animationDuration: (3 + Math.random() * 3) + 's',
          width: (4 + Math.random() * 8) + 'px',
          height: (4 + Math.random() * 8) + 'px',
          opacity: 0.3 + Math.random() * 0.5
        }"
      ></div>
    </div>

    <!-- Tränen (tears) -->
    <div v-if="winner === 'opponent' && loseEffect === 'tears'" class="effect-container">
      <span
        v-for="n in 30"
        :key="'tear-' + n"
        class="tear"
        :style="{
          left: Math.random() * 100 + '%',
          animationDelay: Math.random() * 2 + 's',
          animationDuration: (1 + Math.random() * 1) + 's',
          fontSize: (16 + Math.random() * 12) + 'px'
        }"
      >💧</span>
    </div>

    <!-- === DRAW EFFECT === -->
    <!-- Goldene Sparkles für Unentschieden -->
    <div v-if="winner === 'draw'" class="effect-container">
      <span
        v-for="n in 40"
        :key="'draw-sparkle-' + n"
        class="draw-sparkle"
        :style="{
          left: Math.random() * 100 + '%',
          top: Math.random() * 100 + '%',
          animationDelay: Math.random() * 3 + 's',
          fontSize: (20 + Math.random() * 28) + 'px'
        }"
      >{{ getRandomSparkle() }}</span>
    </div>
  </div>
</template>

<style scoped>
.game-end-overlay {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  bottom: 0;
  width: 100%;
  height: 100%;
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 9999;
  overflow: hidden;
  margin: 0;
  padding: 0;
  background: rgba(0, 0, 0, 0.75);
}

/* Lichtblitz */
.flash {
  position: absolute;
  top: 0;
  left: 0;
  width: 100%;
  height: 100%;
  background: white;
  opacity: 0;
  animation: flash 0.5s ease-out forwards;
  pointer-events: none;
}

@keyframes flash {
  0% { opacity: 0.8; }
  100% { opacity: 0; }
}

/* Partikel */
.particles {
  position: absolute;
  width: 100%;
  height: 100%;
  pointer-events: none;
}

.particle {
  position: absolute;
  width: 10px;
  height: 10px;
  border-radius: 50%;
  opacity: 0;
  animation: particleFly 3s ease-out infinite;
}

@keyframes particleFly {
  0% { transform: scale(0) translateY(0); opacity: 1; }
  100% { transform: scale(1) translateY(-200px); opacity: 0; }
}

/* Hauptinhalt */
.content {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  text-align: center;
  z-index: 10;
}

.icon-container {
  animation: bounceIn 0.8s cubic-bezier(0.68, -0.55, 0.265, 1.55) forwards;
  opacity: 0;
}

.intro .icon-container { opacity: 0; transform: scale(0); }
.reveal .icon-container,
.particles .icon-container,
.done .icon-container { opacity: 1; transform: scale(1); }

@keyframes bounceIn {
  0% { transform: scale(0); opacity: 0; }
  50% { transform: scale(1.2); }
  100% { transform: scale(1); opacity: 1; }
}

.trophy, .skull, .balance {
  font-size: 8rem;
  filter: drop-shadow(0 0 30px currentColor);
  animation: pulse 1.5s infinite alternate;
}

.trophy { color: gold; }
.skull { color: #ff4444; }
.balance { color: #ffd700; }

@keyframes pulse {
  from { transform: scale(1); }
  to { transform: scale(1.1); }
}

.title {
  margin: 20px 0;
  font-size: 4rem;
  text-transform: uppercase;
  letter-spacing: 10px;
  animation: titleSlide 0.5s ease-out 0.3s both;
}

@keyframes titleSlide {
  from { transform: translateY(50px); opacity: 0; }
  to { transform: translateY(0); opacity: 1; }
}

.win-text {
  color: #00ff00;
  text-shadow: 0 0 20px #00ff00, 0 0 40px #00ff00, 0 0 60px #00ff00;
}

.lose-text {
  color: #ff4444;
  text-shadow: 0 0 20px #ff4444, 0 0 40px #ff4444;
}

.draw-text {
  color: #ffd700;
  text-shadow: 0 0 20px #ffd700, 0 0 40px #ffb700, 0 0 60px #ffa500;
}

.final-score {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 30px;
  margin: 30px 0;
  animation: fadeIn 0.5s ease-out 0.6s both;
}

@keyframes fadeIn {
  from { opacity: 0; }
  to { opacity: 1; }
}

.score-side {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
}

.score-side .avatar {
  width: 60px;
  height: 60px;
  border-radius: 50%;
  object-fit: cover;
  border: 3px solid gold;
  box-shadow: 0 0 20px rgba(255, 215, 0, 0.5);
}

.score-side .avatar-placeholder {
  width: 60px;
  height: 60px;
  border-radius: 50%;
  background: rgba(255, 215, 0, 0.2);
  border: 3px solid gold;
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 2rem;
  box-shadow: 0 0 20px rgba(255, 215, 0, 0.5);
}

.score-side .score {
  font-size: 4rem;
  font-weight: bold;
  color: gold;
  text-shadow: 2px 2px 4px rgba(0, 0, 0, 0.8);
}

.score-side .name {
  color: #aaa;
  font-size: 1.2rem;
}

.score-divider {
  font-size: 4rem;
  color: white;
  text-shadow: 2px 2px 4px rgba(0, 0, 0, 0.8);
}

.subtitle {
  color: #aaa;
  font-size: 1.4rem;
  margin-bottom: 30px;
  animation: fadeIn 0.5s ease-out 0.9s both;
}

.continue-btn {
  padding: 15px 50px;
  font-size: 1.3rem;
  background: linear-gradient(145deg, #1a1a2e, #16213e);
  border: 2px solid gold;
  color: white;
  border-radius: 10px;
  cursor: pointer;
  transition: all 0.3s;
  animation: fadeIn 0.5s ease-out 1.2s both;
}

.continue-btn:hover {
  transform: scale(1.05);
  box-shadow: 0 0 20px rgba(255, 215, 0, 0.5);
}

/* === EFFECT CONTAINER === */
.effect-container {
  position: absolute;
  top: 0;
  left: 0;
  width: 100%;
  height: 100%;
  pointer-events: none;
  overflow: hidden;
}

/* === WIN EFFECTS === */

/* Feuerwerk */
.firework {
  position: absolute;
  bottom: 0;
  animation: fireworkRise var(--fw-duration, 3s) ease-out infinite;
  transform: scale(var(--fw-scale, 1));
}

.spark {
  position: absolute;
  width: 5px;
  height: 5px;
  background: var(--fw-color, gold);
  border-radius: 50%;
  animation: sparkExplode var(--fw-duration, 3s) ease-out infinite;
  transform: rotate(var(--angle)) translateY(0);
  box-shadow: 0 0 8px var(--fw-color, gold), 0 0 12px var(--fw-color, gold);
}

@keyframes fireworkRise {
  0% {
    transform: translateY(0) scale(var(--fw-scale, 1));
    opacity: 1;
  }
  45% {
    transform: translateY(calc(-1 * var(--fw-height, 70vh))) scale(var(--fw-scale, 1));
    opacity: 1;
  }
  50% {
    transform: translateY(calc(-1 * var(--fw-height, 70vh))) scale(var(--fw-scale, 1));
    opacity: 0;
  }
  100% {
    transform: translateY(calc(-1 * var(--fw-height, 70vh))) scale(var(--fw-scale, 1));
    opacity: 0;
  }
}

@keyframes sparkExplode {
  0%, 44% {
    transform: rotate(var(--angle)) translateY(0);
    opacity: 0;
  }
  45% {
    transform: rotate(var(--angle)) translateY(0);
    opacity: 1;
  }
  100% {
    transform: rotate(var(--angle)) translateY(120px);
    opacity: 0;
  }
}

/* Schnee */
.snowflake {
  position: absolute;
  top: -40px;
  color: white;
  text-shadow: 0 0 10px rgba(255, 255, 255, 0.9), 0 0 20px rgba(200, 230, 255, 0.6);
  animation: snowfall 5s linear infinite;
}

@keyframes snowfall {
  0% { transform: translateY(0) translateX(0) rotate(0deg); opacity: 0; }
  10% { opacity: 1; }
  90% { opacity: 1; }
  100% { transform: translateY(100vh) translateX(30px) rotate(360deg); opacity: 0; }
}

/* Konfetti */
.confetti {
  position: absolute;
  top: -40px;
  animation: confettiFall 4s ease-in-out infinite;
}

@keyframes confettiFall {
  0% { transform: translateY(0) rotate(0deg) scale(1); opacity: 0; }
  10% { opacity: 1; }
  50% { transform: translateY(50vh) rotate(180deg) scale(1.2); }
  90% { opacity: 1; }
  100% { transform: translateY(100vh) rotate(360deg) scale(0.8); opacity: 0; }
}

/* Funken */
.sparkle {
  position: absolute;
  animation: sparkleGlow 2s ease-in-out infinite;
}

@keyframes sparkleGlow {
  0%, 100% { opacity: 0; transform: scale(0.5); }
  50% { opacity: 1; transform: scale(1.2); }
}

/* Blütenblätter */
.petal {
  position: absolute;
  top: -40px;
  animation: petalFall 6s ease-in-out infinite;
}

@keyframes petalFall {
  0% { transform: translateY(0) translateX(0) rotate(0deg); opacity: 0; }
  10% { opacity: 1; }
  50% { transform: translateY(50vh) translateX(50px) rotate(180deg); }
  90% { opacity: 0.8; }
  100% { transform: translateY(100vh) translateX(-20px) rotate(360deg); opacity: 0; }
}

/* === LOSE EFFECTS === */

/* Regen */
.raindrop {
  position: absolute;
  top: -20px;
  width: 2px;
  height: 20px;
  background: linear-gradient(to bottom, transparent, #6ba3e0);
  border-radius: 0 0 2px 2px;
  animation: rainfall 0.6s linear infinite;
}

@keyframes rainfall {
  0% { transform: translateY(0); }
  100% { transform: translateY(100vh); }
}

/* Hagel */
.hailstone {
  position: absolute;
  top: -20px;
  background: radial-gradient(circle at 30% 30%, rgba(255, 255, 255, 0.95), rgba(200, 220, 240, 0.8));
  border-radius: 50%;
  box-shadow: 0 0 5px rgba(200, 220, 255, 0.5), inset 0 0 3px rgba(255, 255, 255, 0.8);
  animation: hailfall 0.5s linear infinite;
}

@keyframes hailfall {
  0% { transform: translateY(0) rotate(0deg); }
  100% { transform: translateY(100vh) rotate(180deg); }
}

/* Asche */
.ash {
  position: absolute;
  top: -20px;
  background: #444;
  border-radius: 50%;
  animation: ashfall 4s ease-in-out infinite;
}

@keyframes ashfall {
  0% { transform: translateY(0) translateX(0); opacity: 0; }
  10% { opacity: 0.6; }
  50% { transform: translateY(50vh) translateX(30px); }
  90% { opacity: 0.3; }
  100% { transform: translateY(100vh) translateX(-10px); opacity: 0; }
}

/* Tränen */
.tear {
  position: absolute;
  top: -30px;
  animation: tearfall 1.5s ease-in infinite;
  filter: grayscale(50%);
}

@keyframes tearfall {
  0% { transform: translateY(0) scale(1); opacity: 0; }
  20% { opacity: 0.8; }
  100% { transform: translateY(100vh) scale(0.8); opacity: 0; }
}

/* === DRAW EFFECT === */
.draw-sparkle {
  position: absolute;
  animation: drawSparkleGlow 2.5s ease-in-out infinite;
  filter: drop-shadow(0 0 10px #ffd700);
}

@keyframes drawSparkleGlow {
  0%, 100% {
    opacity: 0;
    transform: scale(0.3) rotate(0deg);
  }
  50% {
    opacity: 1;
    transform: scale(1.3) rotate(180deg);
  }
}

/* Tablet */
@media (max-width: 768px) {
  .trophy, .skull, .balance { font-size: 6rem; }
  .title { font-size: 3rem; letter-spacing: 6px; }
  .final-score { gap: 20px; margin: 20px 0; }
  .score-side .avatar, .score-side .avatar-placeholder { width: 50px; height: 50px; }
  .score-side .avatar-placeholder { font-size: 1.5rem; }
  .score-side .score { font-size: 3rem; }
  .score-side .name { font-size: 1rem; }
  .score-divider { font-size: 3rem; }
  .subtitle { font-size: 1.2rem; margin-bottom: 20px; }
  .continue-btn { padding: 12px 40px; font-size: 1.1rem; }
}

/* Mobile */
@media (max-width: 480px) {
  .trophy, .skull, .balance { font-size: 4rem; }
  .title { font-size: 2rem; letter-spacing: 3px; margin: 15px 0; }
  .final-score { gap: 15px; margin: 15px 0; }
  .score-side { gap: 8px; }
  .score-side .avatar, .score-side .avatar-placeholder { width: 40px; height: 40px; }
  .score-side .avatar-placeholder { font-size: 1.2rem; }
  .score-side .score { font-size: 2.5rem; }
  .score-side .name { font-size: 0.9rem; }
  .score-divider { font-size: 2.5rem; }
  .subtitle { font-size: 1rem; margin-bottom: 15px; }
  .continue-btn { padding: 10px 30px; font-size: 1rem; }
}
</style>
