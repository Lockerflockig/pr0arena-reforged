<script setup lang="ts">
// Turnierkarte vor jedem eigenen Turnier-Match (ca. 5 s, App.vue steuert Warp und Dauer):
// wo man im Baum steht, gegen wen es geht, Ergebnisse der anderen.
import { computed } from 'vue'
import { useGameStore } from '../stores/game'
import { useLobbyStore } from '../stores/lobby'
import { useSessionStore } from '../stores/session'
import { playerName } from '../utils/players'
import TournamentBracket from '../components/TournamentBracket.vue'
import { t } from '../i18n'

defineProps<{ durationMs: number }>()
const game = useGameStore()
const lobby = useLobbyStore()
const session = useSessionStore()

const gameId = computed(() => game.current?.game_id ?? '')
const tour = computed(() => lobby.tournaments.find((x) => gameId.value.startsWith(x.id + '-')) ?? null)
/** Spiel-ID „<turnier>-<runde>-<match>“ */
const current = computed<[number, number] | null>(() => {
  const m = gameId.value.match(/-(\d+)-(\d+)$/)
  return m ? [Number(m[1]), Number(m[2])] : null
})
const roundName = computed(() => {
  const x = tour.value
  const r = current.value?.[0]
  if (!x || r === undefined) return ''
  const left = x.rounds.length - r
  return left === 1 ? t('tournament.final') : left === 2 ? t('tournament.semis') : t('tournament.round', { n: r + 1 })
})
const bestOf = computed(() => {
  const c = current.value
  return c ? (tour.value?.rounds[c[0]]?.[c[1]]?.best_of ?? 1) : 1
})
/** Gegner wie im Baum benannt (KI-Plätze „KI 3“ statt „KI“) */
const opponent = computed(() => {
  const x = tour.value
  const c = current.value
  const m = x && c ? x.rounds[c[0]]?.[c[1]] : undefined
  const other = m?.players.map((p) => (p === null ? null : x!.players[p])).find((p) => p && p.user_id !== session.user?.id)
  return other?.name ?? (game.players ? playerName(game.players[game.me === 0 ? 1 : 0]!) : '')
})
</script>

<template>
  <main class="map" :style="{ '--duration': durationMs + 'ms' }">
    <div class="head">
      <div class="muted small caps">{{ tour?.name }}</div>
      <h1>{{ roundName }}</h1>
      <div class="vs">
        <span class="me">{{ session.user?.name }}</span>
        <span class="muted">{{ t('common.vs') }}</span>
        <span>{{ opponent }}</span>
      </div>
      <div class="muted small">{{ t('tournament.bestOf', { n: bestOf }) }}</div>
    </div>
    <div v-if="tour" class="panel map-board">
      <TournamentBracket :tournament="tour" :me="session.user?.id" :current="current" />
    </div>
    <div class="bar"><span /></div>
  </main>
</template>

<style scoped>
.map {
  min-height: 100vh;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 22px;
  padding: 24px 16px;
}
.head {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
  text-align: center;
}
.caps {
  text-transform: uppercase;
  letter-spacing: 0.1em;
}
h1 {
  margin: 0;
  font-size: 2.2rem;
  letter-spacing: 0.04em;
  color: var(--accent);
  text-shadow: 0 0 22px rgba(94, 231, 255, 0.35);
}
.vs {
  display: flex;
  gap: 12px;
  font-size: 1.3rem;
  font-weight: 600;
}
.vs .me {
  color: var(--accent);
}
.map-board {
  padding: 16px 18px;
  max-width: 100%;
  overflow-x: auto;
}
/* große Bildschirme: Baum größer */
@media (min-width: 900px) and (min-height: 640px) {
  .map-board {
    zoom: 1.35;
  }
}
.bar {
  width: min(420px, 80vw);
  height: 3px;
  background: var(--surface-2);
  border-radius: 2px;
  overflow: hidden;
}
.bar span {
  display: block;
  height: 100%;
  background: var(--accent);
  animation: shrink var(--duration) linear forwards;
}
@keyframes shrink {
  from {
    width: 100%;
  }
  to {
    width: 0;
  }
}
</style>
