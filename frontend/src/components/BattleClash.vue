<script setup lang="ts">
// Kampf auf dem Tisch. Dezent: die zweite Karte kommt dazu, die Werte zählen hoch, der höhere pulsiert, beide
// blenden aus. Duell: dazu stoßen die Karten zusammen, die unterlegene zerbricht, beide gleiten zum Sieger.
// Dauer siehe BATTLE_ANIM_MS (Ergebnis und Zwischenbild warten darauf).
import { computed, onMounted, onUnmounted, ref } from 'vue'
import type { Seat } from '../protocol'
import { BATTLE_ANIM_MS, useGameStore, type BattleAnimMode, type BattleEvent } from '../stores/game'
import GameCard from './GameCard.vue'

const props = defineProps<{ battle: BattleEvent; mode: BattleAnimMode }>()
const game = useGameStore()

const attacker = computed<Seat>(() => props.battle.attacker)
const defender = computed<Seat>(() => (attacker.value === 0 ? 1 : 0))
/** Angreifer links (lag schon auf dem Tisch), Verteidiger rechts */
const order = computed<[Seat, Seat]>(() => [attacker.value, defender.value])
const winner = computed(() => (props.battle.blocked ? null : props.battle.winner))
/** Verteidiger kommt aus seiner Hand: Gegner von oben, man selbst von unten */
const fromY = computed(() => (defender.value === game.me ? '45vh' : '-45vh'))
/** Am Ende gleiten beide Karten zur Hand des Siegers */
const exitY = computed(() => (winner.value === null ? '0px' : winner.value === game.me ? '30vh' : '-30vh'))

/** Werte zählen hoch, nachdem die zweite Karte liegt */
const shown = ref<[number, number]>([0, 0])
let raf = 0
onMounted(() => {
  const start = performance.now() + BATTLE_ANIM_MS[props.mode] * 0.18
  const dur = BATTLE_ANIM_MS[props.mode] * 0.22
  const step = (now: number) => {
    const t = Math.max(0, Math.min(1, (now - start) / dur))
    const ease = 1 - (1 - t) ** 3
    shown.value = [Math.round(props.battle.values[0] * ease), Math.round(props.battle.values[1] * ease)]
    if (t < 1) raf = requestAnimationFrame(step)
  }
  raf = requestAnimationFrame(step)
})
onUnmounted(() => cancelAnimationFrame(raf))
</script>

<template>
  <div
    class="clash"
    :class="mode"
    :style="{ '--dur': BATTLE_ANIM_MS[mode] + 'ms', '--from-y': fromY, '--exit-y': exitY }"
    aria-hidden="true"
  >
    <div
      v-for="(s, i) in order"
      :key="s"
      class="side"
      :class="[i === 0 ? 'att' : 'def', { win: winner === s, lose: winner !== null && winner !== s }]"
    >
      <!-- je Ebene eine Animation: Zusammenstoß → Leuchten/Zerbrechen → Karte -->
      <div class="card-wrap">
        <div class="breaker">
          <GameCard :card="battle.cards[s]" :highlighted-stat="battle.stat" />
          <svg v-if="mode === 'clash' && winner !== null && winner !== s" class="crack" viewBox="0 0 100 150" preserveAspectRatio="none">
            <polyline points="8,20 34,58 22,80 52,96 44,124 70,142" />
            <polyline points="34,58 64,50 92,64" />
            <polyline points="52,96 80,104" />
          </svg>
        </div>
      </div>
      <div class="value num">{{ shown[s] }}</div>
    </div>
  </div>
</template>

<style scoped>
.clash {
  position: absolute;
  inset: 0;
  z-index: 5;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 28px;
  pointer-events: none;
  --card-w: calc(var(--card-base, 150px) * 0.85);
}
.side {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  animation: fade-out var(--dur) both;
}
.def .card-wrap {
  animation: fly-in var(--dur) both;
}
.card-wrap {
  /* Einflug über `translate`/`scale`, Zusammenstoß über `transform` – laufen unabhängig */
  position: relative;
}
.breaker {
  position: relative;
}
.value {
  font-size: 1.6rem;
  font-weight: 700;
  min-width: 2ch;
  text-align: center;
}
.win .value {
  color: var(--good, var(--accent));
  animation: pulse var(--dur) both;
}
.lose .value {
  color: var(--muted);
}

/* ---- Duell ---- */
.clash.clash .side {
  animation: exit var(--dur) both;
}
.clash.clash .att .card-wrap {
  animation: bump-right var(--dur) both;
}
.clash.clash .def .card-wrap {
  animation:
    fly-in-fast var(--dur) both,
    bump-left var(--dur) both;
}
.clash.clash .win .breaker {
  animation: glow var(--dur) both;
}
.clash.clash .lose .breaker {
  animation: break var(--dur) both;
}
.crack {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  fill: none;
  stroke: rgba(255, 255, 255, 0.85);
  stroke-width: 1.6;
  filter: drop-shadow(0 0 3px rgba(255, 93, 115, 0.9));
  stroke-dasharray: 200;
  animation: crack var(--dur) both;
}

@keyframes fly-in {
  0% {
    translate: 0 var(--from-y);
    scale: 0.6;
  }
  30%,
  100% {
    translate: 0 0;
    scale: 1;
  }
}
@keyframes fly-in-fast {
  0% {
    translate: 0 var(--from-y);
    scale: 0.6;
  }
  20%,
  100% {
    translate: 0 0;
    scale: 1;
  }
}
@keyframes fade-out {
  0%,
  78% {
    opacity: 1;
  }
  100% {
    opacity: 0;
  }
}
@keyframes pulse {
  0%,
  40% {
    transform: none;
  }
  55% {
    transform: scale(1.35);
    text-shadow: 0 0 18px currentColor;
  }
  75%,
  100% {
    transform: scale(1.1);
  }
}
@keyframes bump-right {
  0%,
  40% {
    transform: none;
  }
  47% {
    transform: translateX(18px) rotate(2deg);
  }
  54%,
  100% {
    transform: none;
  }
}
@keyframes bump-left {
  0%,
  40% {
    transform: none;
  }
  47% {
    transform: translateX(-18px) rotate(-2deg);
  }
  54%,
  100% {
    transform: none;
  }
}
@keyframes glow {
  0%,
  50% {
    filter: none;
  }
  62%,
  78% {
    filter: drop-shadow(0 0 18px rgba(94, 231, 255, 0.75));
  }
  100% {
    filter: none;
  }
}
@keyframes break {
  0%,
  50% {
    filter: none;
    transform: none;
    opacity: 1;
  }
  60% {
    filter: grayscale(1) brightness(0.7);
    transform: rotate(-3deg) translateY(4px);
  }
  76% {
    filter: grayscale(1) brightness(0.5);
    transform: rotate(-6deg) translateY(16px);
    opacity: 0.7;
  }
  100% {
    filter: grayscale(1) brightness(0.4);
    transform: rotate(-8deg) translateY(30px);
    opacity: 0;
  }
}
@keyframes crack {
  0%,
  50% {
    stroke-dashoffset: 200;
    opacity: 0;
  }
  58% {
    opacity: 1;
  }
  66%,
  100% {
    stroke-dashoffset: 0;
    opacity: 1;
  }
}
@keyframes exit {
  0%,
  72% {
    translate: 0 0;
    opacity: 1;
  }
  100% {
    translate: 0 var(--exit-y);
    opacity: 0;
  }
}
</style>
