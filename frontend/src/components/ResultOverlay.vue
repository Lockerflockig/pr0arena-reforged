<script setup lang="ts">
import { computed } from 'vue'
import type { EndReason } from '../protocol'
import { useGameStore } from '../stores/game'

defineEmits<{ leave: [] }>()

const game = useGameStore()
const outcome = computed(() => game.view?.outcome ?? null)
const names = computed(() => game.players?.map((p) => p.name) ?? ['', ''])

const REASONS: Record<EndReason, string> = {
  score_reached: 'Punktziel erreicht',
  out_of_cards: 'Keine Karten mehr',
  round_limit: 'Rundenlimit erreicht',
  forfeit: 'Aufgegeben',
  disconnect: 'Verbindung zu lange getrennt',
  inactivity: 'Zu lange inaktiv',
  aborted: 'Spiel abgebrochen',
}

const title = computed(() => {
  const o = outcome.value
  if (!o) return ''
  if (o.reason === 'aborted') return 'Spiel abgebrochen'
  if (o.winner === null) return 'Unentschieden'
  if (game.isSpectator) return `${names.value[o.winner]} gewinnt`
  return o.winner === game.me ? 'Sieg!' : 'Niederlage'
})

const tone = computed(() => {
  const o = outcome.value
  if (!o || game.isSpectator || o.winner === null) return ''
  return o.winner === game.me ? 'good' : 'bad'
})

const score = computed(() => {
  const v = game.view
  if (!v) return ''
  return `${v.players[game.me].score} : ${v.players[game.opp].score}`
})
</script>

<template>
  <div v-if="outcome && game.battles.length === 0" class="overlay">
    <div class="box">
      <h2 :class="tone">{{ title }}</h2>
      <div class="score">{{ score }}</div>
      <div class="reason">{{ REASONS[outcome.reason] }}</div>
      <button class="primary" @click="$emit('leave')">Zur Lobby</button>
      <div v-if="!game.closed" class="saving">Ergebnis wird gespeichert…</div>
    </div>
  </div>
</template>

<style scoped>
.overlay {
  position: fixed;
  inset: 0;
  z-index: 40;
  background: rgba(5, 5, 12, 0.7);
  display: grid;
  place-items: center;
}
.box {
  background: #12121f;
  border: 1px solid #333348;
  border-radius: 16px;
  padding: 32px 48px;
  text-align: center;
  display: flex;
  flex-direction: column;
  gap: 10px;
  min-width: 300px;
}
h2 {
  font-size: 2.4rem;
}
h2.good {
  color: #6fe36f;
}
h2.bad {
  color: #ff6b6b;
}
.score {
  font-size: 1.6rem;
}
.reason,
.saving {
  color: var(--muted);
}
.saving {
  font-size: 0.8rem;
}
</style>
