<script setup lang="ts">
import { computed, nextTick, onUnmounted, ref, watch } from 'vue'
import type { EndReason } from '../protocol'
import { useGameStore } from '../stores/game'
import { playSfx } from '../utils/audio'

defineEmits<{ leave: [] }>()

/** Kurz warten, damit die letzte Runde noch zu sehen ist */
const DELAY_MS = 1200

const game = useGameStore()
const outcome = computed(() => game.view?.outcome ?? null)
const names = computed(() => game.players?.map((p) => p.name) ?? ['', ''])

const visible = ref(false)
let timer: ReturnType<typeof setTimeout> | null = null
watch(
  () => !!outcome.value,
  (ended) => {
    if (timer) clearTimeout(timer)
    visible.value = false
    if (ended)
      timer = setTimeout(() => {
        visible.value = true
        // Sound erst mit dem Overlay, nicht schon beim Spielende
        const sfx = game.endSfx
        game.endSfx = null
        if (sfx) void nextTick(() => playSfx(sfx))
      }, DELAY_MS)
  },
  { immediate: true },
)
onUnmounted(() => timer && clearTimeout(timer))

/** Grund nur zeigen, wenn du gewonnen hast, weil der Gegner aufgegeben hat oder rausgeflogen ist */
const OPPONENT_LOST: Partial<Record<EndReason, string>> = {
  forfeit: 'Gegner hat aufgegeben',
  disconnect: 'Gegner war zu lange getrennt',
  inactivity: 'Gegner war zu lange inaktiv',
}
const reason = computed(() => {
  const o = outcome.value
  if (!o || game.isSpectator || o.winner !== game.me) return ''
  return OPPONENT_LOST[o.reason] ?? ''
})

const title = computed(() => {
  const o = outcome.value
  if (!o) return ''
  if (o.reason === 'aborted') return 'Abgebrochen'
  if (o.winner === null) return 'Unentschieden'
  if (game.isSpectator) return `${names.value[o.winner]} gewinnt`
  return o.winner === game.me ? 'Gewonnen' : 'Verloren'
})

const tone = computed(() => {
  const o = outcome.value
  if (!o || game.isSpectator || o.winner === null) return ''
  return o.winner === game.me ? 'good' : 'bad'
})

const score = computed(() => {
  const v = game.view
  return v ? `${v.players[game.me].score} : ${v.players[game.opp].score}` : ''
})
</script>

<template>
  <div v-if="outcome && visible" class="overlay pop-in">
      <div class="box panel" :class="tone">
        <h2>{{ title }}</h2>
        <div class="score num">{{ score }}</div>
        <div v-if="reason" class="muted">{{ reason }}</div>
        <button class="primary" autofocus @click="$emit('leave')">Zur Lobby</button>
        <div v-if="!game.closed" class="saving muted">Ergebnis wird gespeichert…</div>
      </div>
  </div>
</template>

<style scoped>
.overlay {
  position: fixed;
  inset: 0;
  z-index: 40;
  background: rgba(2, 3, 8, 0.65);
  backdrop-filter: blur(3px);
  display: grid;
  place-items: center;
}
.box {
  padding: 32px 48px;
  text-align: center;
  display: flex;
  flex-direction: column;
  gap: 10px;
  min-width: 300px;
  background: rgba(10, 12, 22, 0.95);
}
.box.good {
  border-color: rgba(93, 252, 155, 0.5);
  box-shadow: 0 0 40px rgba(93, 252, 155, 0.12);
}
.box.bad {
  border-color: rgba(255, 93, 115, 0.5);
  box-shadow: 0 0 40px rgba(255, 93, 115, 0.1);
}
h2 {
  font-size: 2.2rem;
  font-weight: 600;
  letter-spacing: 0.02em;
}
.good h2 {
  color: var(--good);
}
.bad h2 {
  color: var(--bad);
}
.score {
  font-size: 1.5rem;
}
button {
  margin-top: 8px;
}
.saving {
  font-size: 0.78rem;
}
</style>
