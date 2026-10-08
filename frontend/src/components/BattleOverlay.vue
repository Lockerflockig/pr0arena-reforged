<script setup lang="ts">
// Zeigt aufgelöste Kämpfe nacheinander an. Rein dekorativ: Der Spielstand dahinter
// ist bereits aktuell; ein Klick überspringt die Anzeige.
import { computed, onUnmounted, watch } from 'vue'
import { useGameStore } from '../stores/game'
import GameCard from './GameCard.vue'

const SHOW_MS = 2200

const game = useGameStore()
const battle = computed(() => game.battles[0] ?? null)

const names = computed(() => game.players?.map((p) => p.name) ?? ['', ''])
/** Unten = eigene Seite (bzw. Platz 0 für Zuschauer) */
const order = computed(() => [game.opp, game.me] as const)

function resultText(): string {
  const b = battle.value
  if (!b) return ''
  if (b.winner === null) return 'Unentschieden'
  if (game.isSpectator) return `${names.value[b.winner]} gewinnt die Runde`
  return b.winner === game.me ? 'Runde gewonnen!' : 'Runde verloren'
}

let timer: ReturnType<typeof setTimeout> | null = null
watch(
  battle,
  (b) => {
    if (timer) clearTimeout(timer)
    if (b) timer = setTimeout(() => game.nextBattle(), SHOW_MS)
  },
  { immediate: true },
)
onUnmounted(() => timer && clearTimeout(timer))
</script>

<template>
  <!-- feste Dauer: Vue wartet per Timer statt auf transitionend (das in Hintergrund-Tabs ausbleibt) -->
  <Transition name="fade" :duration="250">
    <div v-if="battle" class="overlay" @click="game.nextBattle()">
      <div class="stat">{{ battle.stat }}</div>
      <div class="duel">
        <div
          v-for="seat in order"
          :key="seat"
          class="side"
          :class="{ win: battle.winner === seat, lose: battle.winner !== null && battle.winner !== seat }"
        >
          <div class="who">{{ names[seat] }}</div>
          <GameCard :card="battle.cards[seat]" :highlighted-stat="battle.stat" played />
          <div class="value">{{ battle.values[seat] }}</div>
        </div>
      </div>
      <div
        class="result"
        :class="{ good: battle.winner === game.me && !game.isSpectator, bad: battle.winner === game.opp && !game.isSpectator }"
      >
        {{ resultText() }}
      </div>
      <div class="skip">Klicken zum Überspringen</div>
    </div>
  </Transition>
</template>

<style scoped>
.overlay {
  position: fixed;
  inset: 0;
  z-index: 50;
  background: rgba(5, 5, 12, 0.82);
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 18px;
  cursor: pointer;
}
.stat {
  font-size: 1.4rem;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--accent);
}
.duel {
  display: flex;
  gap: 48px;
}
.side {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  transition: transform 0.4s, opacity 0.4s;
}
.side.win {
  transform: scale(1.06);
}
.side.lose {
  opacity: 0.55;
}
.who {
  color: var(--muted);
}
.value {
  font-size: 2.4rem;
  font-weight: bold;
}
.side.win .value {
  color: #6fe36f;
}
.result {
  font-size: 1.6rem;
  font-weight: bold;
}
.result.good {
  color: #6fe36f;
}
.result.bad {
  color: #ff6b6b;
}
.skip {
  font-size: 0.8rem;
  color: var(--muted);
}
.fade-enter-active,
.fade-leave-active {
  transition: opacity 0.25s;
}
.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}
@media (max-width: 700px) {
  .duel {
    gap: 16px;
  }
}
</style>
