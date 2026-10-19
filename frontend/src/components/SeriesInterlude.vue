<script setup lang="ts">
// Draft „Best of“: Zwischenbild nach jedem Teilspiel – Sieg/Niederlage, Punkte, Runden, Stand der Serie.
// Schließt nach ein paar Sekunden oder per Klick; mit Animationen als Warp ins nächste Spiel.
import { computed, nextTick, onUnmounted, ref, watch } from 'vue'
import type { Seat } from '../protocol'
import { useGameStore, type BattleEvent } from '../stores/game'
import DecidingRound from './DecidingRound.vue'
import { useSettingsStore } from '../stores/settings'
import { useSessionStore } from '../stores/session'
import { playSfx } from '../utils/audio'
import { assembleFromCenter, motionAllowed, playWarp } from '../utils/warp'
import { playerName } from '../utils/players'
import { vFocusTrap } from '../utils/focusTrap'
import { t } from '../i18n'

interface GameSummary {
  winner: number
  points: [number, number]
  rounds: number
  duel: boolean
}
interface Series {
  best_of: number
  needed: number
  wins: [number, number]
  games: GameSummary[]
}

/** So lange bleibt das Zwischenbild stehen */
const SHOW_MS = 7000

const game = useGameStore()
const settings = useSettingsStore()
const session = useSessionStore()

const series = computed(() => (game.view?.extra as { series?: Series } | undefined)?.series ?? null)
const count = computed(() => series.value?.games.length ?? 0)
/** Eigener Platz zuerst; Zuschauer: Platz 1 */
const me = computed(() => (game.isSpectator ? 0 : game.me))
const other = computed(() => (me.value === 0 ? 1 : 0))

const shown = ref<{ n: number; g: GameSummary; wins: [number, number]; battle: BattleEvent | null } | null>(null)
const remaining = ref(0)
let timer: ReturnType<typeof setInterval> | null = null
let delay: ReturnType<typeof setTimeout> | null = null

watch(count, (n, before) => {
  const s = series.value
  // Serie vorbei → das normale Ergebnis übernimmt
  if (!s || n <= (before ?? 0) || game.view?.outcome) return
  const g = s.games[n - 1]!
  const next = { n, g, wins: [...s.wins] as [number, number], battle: game.lastBattle }
  if (delay) clearTimeout(delay)
  delay = setTimeout(() => show(next), game.battleAnimLeft())
})

function show(next: NonNullable<typeof shown.value>) {
  const g = next.g
  shown.value = next
  remaining.value = SHOW_MS
  if (!game.isSpectator) playSfx(g.winner === game.me ? 'win' : 'loss')
  if (timer) clearInterval(timer)
  timer = setInterval(() => {
    remaining.value -= 100
    if (remaining.value <= 0) void close()
  }, 100)
}
onUnmounted(() => {
  if (timer) clearInterval(timer)
  if (delay) clearTimeout(delay)
})

async function close() {
  if (timer) clearInterval(timer)
  timer = null
  if (!shown.value) return
  shown.value = null
  if (settings.fx && session.feature('screen_transitions') && motionAllowed()) {
    await playWarp()
    await nextTick()
    const board = document.querySelector('.board')
    if (board) assembleFromCenter(board)
  }
}

const won = computed(() => !!shown.value && !game.isSpectator && shown.value.g.winner === game.me)
const title = computed(() => {
  const s = shown.value
  if (!s) return ''
  if (game.isSpectator) return t('interlude.playerWins', { name: playerName(game.players![s.g.winner]!) })
  return won.value ? t('result.victory') : t('result.defeat')
})
const name = (seat: number) => (game.players ? playerName(game.players[seat]!) : '')
</script>

<template>
  <div v-if="shown && series" class="interlude pop-in" @click.self="close">
    <div v-focus-trap class="box panel" role="dialog" aria-modal="true" :aria-label="t('interlude.game', { n: shown.n })">
      <div class="muted small caps">{{ t('interlude.game', { n: shown.n }) }} · {{ t('tournament.bestOf', { n: series.best_of }) }}</div>
      <h2 :class="{ good: won, bad: !won && !game.isSpectator }">{{ title }}</h2>
      <div class="points">
        <span>{{ shown.g.points[me] }}</span><span class="muted">:</span><span>{{ shown.g.points[other] }}</span>
      </div>
      <div class="muted small">
        {{ t('interlude.rounds', { n: shown.g.rounds }) }}<template v-if="shown.g.duel"> · {{ t('interlude.duel') }}</template>
      </div>

      <DecidingRound v-if="shown.battle" :battle="shown.battle" :game-winner="shown.g.winner as Seat" />

      <div class="series">
        <div v-for="seat in [me, other]" :key="seat" class="side">
          <span class="name">{{ name(seat) }}</span>
          <span class="dots" :aria-label="t('interlude.wins', { n: shown.wins[seat] ?? 0 })">
            <span v-for="i in series.needed" :key="i" class="dot" :class="{ on: i <= (shown.wins[seat] ?? 0) }" />
          </span>
        </div>
      </div>

      <button class="primary" @click="close">{{ t('interlude.next', { n: shown.n + 1 }) }}</button>
      <div class="bar"><span :style="{ width: (remaining / SHOW_MS) * 100 + '%' }" /></div>
    </div>
  </div>
</template>

<style scoped>
.interlude {
  position: fixed;
  inset: 0;
  z-index: 80;
  display: grid;
  place-items: center;
  background: rgba(3, 5, 12, 0.72);
  backdrop-filter: blur(3px);
}
.box {
  min-width: min(360px, 92vw);
  padding: 22px 26px 18px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  text-align: center;
}
.caps {
  text-transform: uppercase;
  letter-spacing: 0.08em;
}
h2 {
  margin: 0;
  font-size: 2rem;
  letter-spacing: 0.06em;
}
h2.good {
  color: var(--accent);
  text-shadow: 0 0 18px rgba(94, 231, 255, 0.45);
}
h2.bad {
  color: var(--bad, #ff5d6c);
}
.points {
  display: flex;
  gap: 10px;
  font-size: 2.2rem;
  font-weight: 700;
  font-variant-numeric: tabular-nums;
}
.series {
  display: flex;
  flex-direction: column;
  gap: 6px;
  width: 100%;
  margin: 6px 0;
}
.side {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 12px;
}
.name {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.dots {
  display: flex;
  gap: 5px;
}
.dot {
  width: 12px;
  height: 12px;
  border-radius: 50%;
  border: 1px solid var(--line-strong);
}
.dot.on {
  background: var(--accent);
  border-color: var(--accent);
  box-shadow: 0 0 8px rgba(94, 231, 255, 0.5);
}
.bar {
  width: 100%;
  height: 3px;
  background: var(--surface-2);
  border-radius: 2px;
  overflow: hidden;
}
.bar span {
  display: block;
  height: 100%;
  background: var(--accent);
  transition: width 0.1s linear;
}
</style>
