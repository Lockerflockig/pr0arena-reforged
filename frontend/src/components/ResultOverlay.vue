<script setup lang="ts">
// Ergebnis-Bildschirm: Rundenverlauf, beste Karte, Highlights, Revanche gegen die KI.
// Effekte (Supernova, Glitch in GameView) nur mit Einstellung „Animationen“; nichts wartet aufs Animationsende.
import { computed, nextTick, onUnmounted, ref, watch } from 'vue'
import type { Card, EndReason, Seat } from '../protocol'
import { send } from '../services/connection'
import { useGameStore } from '../stores/game'
import { useLobbyStore } from '../stores/lobby'
import { useSessionStore } from '../stores/session'
import { useSettingsStore } from '../stores/settings'
import { ABILITIES } from '../modes'
import { duckMusic, playSfx } from '../utils/audio'
import { motionAllowed, playSupernova } from '../utils/warp'
import { t, tp, type Key } from '../i18n'
import { playerName } from '../utils/players'
import { vFocusTrap } from '../utils/focusTrap'
import StatOverlay from './StatOverlay.vue'

const emit = defineEmits<{ leave: [] }>()

/** Kurz warten, damit die letzte Runde noch zu sehen ist (bei Niederlage läuft währenddessen der Glitch) */
const DELAY_MS = 1200
/** Musik während des Ergebnis-Bildschirms leiser */
const MUSIC_DUCK = 0.35

const game = useGameStore()
const lobby = useLobbyStore()
const session = useSessionStore()
/** Effekte: Einstellung des Spielers und Funktion für alle */
const fxOn = computed(() => settings.fx && session.feature('end_effects'))
const settings = useSettingsStore()
const outcome = computed(() => game.view?.outcome ?? null)
const names = computed(() => game.players?.map(playerName) ?? ['', ''])

const visible = ref(false)
const fx = ref<HTMLCanvasElement | null>(null)
let timer: ReturnType<typeof setTimeout> | null = null
watch(
  () => !!outcome.value,
  (ended) => {
    if (timer) clearTimeout(timer)
    visible.value = false
    if (!ended) return
    timer = setTimeout(async () => {
      visible.value = true
      duckMusic(MUSIC_DUCK)
      // Sound erst mit dem Overlay, nicht schon beim Spielende
      const sfx = game.endSfx
      game.endSfx = null
      await nextTick()
      if (sfx) playSfx(sfx)
      if (tone.value === 'good' && fx.value && fxOn.value && motionAllowed()) playSupernova(fx.value)
    }, DELAY_MS)
  },
  { immediate: true },
)
onUnmounted(() => {
  if (timer) clearTimeout(timer)
  duckMusic(1)
})

/** Aus wessen Sicht (Zuschauer: Sitz 0 bzw. der Gewinner) */
const me = computed<Seat>(() => game.me)
const opp = computed<Seat>(() => game.opp)
const subject = computed<Seat>(() => (game.isSpectator ? (outcome.value?.winner ?? 0) : me.value))

/** Grund nur zeigen, wenn du gewonnen hast, weil der Gegner aufgegeben hat oder rausgeflogen ist */
const OPPONENT_LOST: Partial<Record<EndReason, Key>> = {
  forfeit: 'result.opponentForfeit',
  disconnect: 'result.opponentDisconnect',
  inactivity: 'result.opponentInactive',
}
const reason = computed(() => {
  const o = outcome.value
  if (o?.reason === 'admin') return t('result.adminEnd')
  if (!o || game.isSpectator || o.winner !== me.value) return ''
  const key = OPPONENT_LOST[o.reason]
  return key ? t(key) : ''
})

const title = computed(() => {
  const o = outcome.value
  if (!o) return ''
  if (o.reason === 'aborted') return t('result.aborted')
  if (o.winner === null) return t('result.draw')
  if (game.isSpectator) return t('result.playerWins', { name: names.value[o.winner]! })
  return o.winner === me.value ? t('result.victory') : t('result.defeat')
})

const tone = computed(() => {
  const o = outcome.value
  if (!o || game.isSpectator || o.winner === null) return 'neutral'
  return o.winner === me.value ? 'good' : 'bad'
})

const score = computed(() => {
  const v = game.view
  return v ? `${v.players[me.value].score} : ${v.players[opp.value].score}` : ''
})

// ---------- Rundenverlauf ----------
const log = computed(() => game.view?.log ?? [])
const rounds = computed(() =>
  log.value.map((r) => {
    const s = subject.value
    const kind = r.winner === null ? 'draw' : r.winner === s ? 'won' : 'lost'
    return {
      round: r.round,
      kind,
      blocked: !!r.blocked,
      title:
        t('result.roundTitle', { round: r.round, stat: r.stat, a: r.values[s], b: r.values[s === 0 ? 1 : 0] }) +
        (r.blocked ? t('result.blockedSuffix') : ''),
    }
  }),
)

// ---------- Beste Karte: meiste gewonnene Runden, bei Gleichstand höchster Wert ----------
const mvp = computed<{ card: Card; wins: number } | null>(() => {
  const s = subject.value
  const wins = new Map<number, { wins: number; best: number }>()
  for (const r of log.value) {
    if (r.winner !== s) continue
    const id = r.base_card_ids[s]
    const e = wins.get(id) ?? { wins: 0, best: 0 }
    wins.set(id, { wins: e.wins + 1, best: Math.max(e.best, r.values[s]) })
  }
  let top: { id: number; wins: number; best: number } | null = null
  for (const [id, e] of wins) if (!top || e.wins > top.wins || (e.wins === top.wins && e.best > top.best)) top = { id, ...e }
  const card = top ? game.cardByBase(top.id) : null
  return card && top ? { card, wins: top.wins } : null
})

// ---------- Highlights ----------
const highlights = computed(() => {
  const s = subject.value
  const out: string[] = []
  const won = outcome.value?.winner === s

  // Comeback: größter Rückstand des Gewinners
  let mine = 0
  let theirs = 0
  let worst = { gap: 0, at: '' }
  for (const r of log.value) {
    if (r.winner !== null && !r.blocked) {
      if (r.winner === s) mine++
      else theirs++
    }
    if (theirs - mine > worst.gap) worst = { gap: theirs - mine, at: `${mine}:${theirs}` }
  }
  if (won && worst.gap >= 2) out.push(t('result.comeback', { score: worst.at }))
  if (won && theirs === 0 && log.value.length > 0) out.push(t('result.shutout'))

  const strongest = log.value.reduce<{ v: number; stat: string } | null>(
    (best, r) => (r.attacker === s && (!best || r.values[s] > best.v) ? { v: r.values[s], stat: r.stat } : best),
    null,
  )
  if (strongest) out.push(t('result.strongest', { stat: strongest.stat, value: strongest.v }))

  const used = Object.entries(game.abilityCounts[s] ?? {})
    .filter(([, n]) => n)
    .map(([a, n]) => `${ABILITIES[a as keyof typeof ABILITIES]?.icon ?? a} ${n}`)
  if (used.length) out.push(t('result.abilities', { list: used.join(' · ') }))

  if (game.startedAt) {
    const secs = Math.max(0, Math.round((Date.now() - game.startedAt) / 1000))
    const dauer = `${Math.floor(secs / 60)}:${String(secs % 60).padStart(2, '0')} min`
    const n = log.value.length
    out.push(n ? tp('result.roundsDuration', n, { duration: dauer }) : t('result.duration', { duration: dauer }))
  }
  return out.slice(0, 4)
})

// ---------- Revanche (nur gegen die KI) ----------
const canRematch = computed(
  () =>
    !game.isSpectator &&
    !!game.players?.[opp.value]?.bot &&
    outcome.value?.reason !== 'aborted' &&
    session.deckId !== null &&
    !!game.view?.mode,
)
function rematch() {
  const mode = game.view?.mode
  const deck = session.deckId
  if (!mode || deck === null || !game.closed) return
  if (!send({ type: 'queue_join', mode, deck_id: deck, vs_bot: true })) return
  playSfx('click')
  // startingGame: kein Rückwärts-Warp in die Lobby, sondern direkt der Warp ins neue Spiel
  lobby.startingGame = true
  game.clear()
}
function leave() {
  emit('leave')
}
</script>

<template>
  <div v-if="outcome && visible" class="overlay pop-in" :class="[tone, { fx: fxOn }]">
    <canvas ref="fx" class="fx-canvas" aria-hidden="true" />
    <div v-focus-trap class="box panel" :class="tone" role="dialog" aria-modal="true" :aria-label="title">
      <h2 class="title" aria-hidden="true">
        <span v-for="(ch, i) in title" :key="i" class="ch" :style="{ '--i': i }">{{ ch === ' ' ? ' ' : ch }}</span>
      </h2>
      <div class="score num">{{ score }}</div>
      <div v-if="reason" class="muted">{{ reason }}</div>

      <ol v-if="rounds.length" class="strip" :aria-label="t('result.roundStrip')">
        <li v-for="(r, i) in rounds" :key="r.round" :class="r.kind" :title="r.title" :style="{ '--i': i }">
          {{ r.blocked ? '⛉' : '' }}
        </li>
      </ol>

      <div v-if="mvp" class="mvp">
        <div class="mvp-card">
          <img :src="mvp.card.image_url" :alt="mvp.card.name" />
          <StatOverlay :card="mvp.card" />
        </div>
        <div class="mvp-text">
          <span class="label">{{ t('result.bestCard') }}</span>
          <strong>{{ mvp.card.name }}</strong>
          <span class="muted">{{ tp('result.roundsWon', mvp.wins) }}</span>
        </div>
      </div>

      <ul v-if="highlights.length" class="highlights">
        <li v-for="h in highlights" :key="h">{{ h }}</li>
      </ul>

      <div class="buttons">
        <button v-if="canRematch" class="primary" :disabled="!game.closed" autofocus @click="rematch">{{ t('result.rematch') }}</button>
        <button :class="canRematch ? 'ghost' : 'primary'" :autofocus="!canRematch" @click="leave">{{ t('result.toLobby') }}</button>
      </div>
      <div v-if="!game.closed" class="saving muted">{{ t('result.saving') }}</div>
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
  padding: 16px;
}
.overlay.bad {
  background:
    radial-gradient(ellipse at center, rgba(255, 93, 115, 0.08), transparent 70%),
    rgba(2, 3, 8, 0.72);
}
/* Niederlage: Scanlines wie auf einem alten Monitor */
.overlay.bad.fx::after {
  content: '';
  position: absolute;
  inset: 0;
  pointer-events: none;
  background: repeating-linear-gradient(0deg, rgba(255, 255, 255, 0.035) 0 1px, transparent 1px 3px);
}
.fx-canvas {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  pointer-events: none;
}
.box {
  position: relative;
  padding: 28px 40px;
  text-align: center;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 12px;
  min-width: 300px;
  max-width: min(520px, 100%);
  background: rgba(10, 12, 22, 0.95);
}
.box.good {
  border-color: rgba(93, 252, 155, 0.5);
  box-shadow: 0 0 40px rgba(93, 252, 155, 0.15);
}
.box.bad {
  border-color: rgba(255, 93, 115, 0.5);
  box-shadow: 0 0 40px rgba(255, 93, 115, 0.12);
}
.fx .box {
  animation: box-in 500ms cubic-bezier(0.16, 1, 0.3, 1) backwards;
}
@keyframes box-in {
  from {
    opacity: 0;
    transform: scale(0.6);
  }
}

/* Titel: Buchstabe für Buchstabe in der Mono-Schrift, wie auf einem Terminal */
.title {
  font-family: var(--font-mono);
  font-size: clamp(1.6rem, 7vw, 2.6rem);
  font-weight: 700;
  letter-spacing: 0.12em;
  white-space: nowrap;
}
.good .title {
  color: var(--good);
  text-shadow: 0 0 18px rgba(93, 252, 155, 0.5);
}
.bad .title {
  color: var(--bad);
  text-shadow: 0 0 14px rgba(255, 93, 115, 0.45);
}
.fx .ch {
  display: inline-block;
  animation: type-in 60ms steps(1) backwards;
  animation-delay: calc(250ms + var(--i) * 70ms);
}
@keyframes type-in {
  from {
    opacity: 0;
  }
}
/* Niederlage: Titel flackert kurz, mit Farbversatz */
.fx .bad .title {
  animation: title-glitch 900ms steps(2) 800ms backwards;
}
@keyframes title-glitch {
  0%,
  30%,
  60% {
    text-shadow:
      -3px 0 rgba(94, 231, 255, 0.8),
      3px 0 rgba(255, 93, 115, 0.9);
    transform: translateX(2px);
  }
  15%,
  45%,
  75% {
    opacity: 0.4;
    transform: translateX(-2px);
  }
}

.score {
  font-size: 1.6rem;
}

/* Rundenverlauf: ein Kästchen pro Runde */
.strip {
  list-style: none;
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 4px;
}
.strip li {
  width: 16px;
  height: 16px;
  display: grid;
  place-items: center;
  font-size: 0.6rem;
  border: 1px solid var(--line-strong);
  color: var(--text);
}
.strip li.won {
  background: rgba(93, 252, 155, 0.55);
  border-color: var(--good);
}
.strip li.lost {
  background: rgba(255, 93, 115, 0.45);
  border-color: var(--bad);
}
.fx .strip li {
  animation: pip-in 200ms var(--ease) backwards;
  animation-delay: calc(700ms + var(--i) * 60ms);
}
@keyframes pip-in {
  from {
    opacity: 0;
    transform: scale(0.2);
  }
}

/* Beste Karte */
.mvp {
  display: flex;
  align-items: center;
  gap: 14px;
  text-align: left;
  padding: 8px 12px;
  border: 1px solid var(--line);
  background: var(--surface);
}
.mvp-card {
  position: relative;
  width: 64px;
  flex: none;
}
.mvp img {
  width: 64px;
  aspect-ratio: 2 / 3;
  object-fit: contain;
  display: block;
}
.mvp-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
}
.mvp-text strong {
  font-size: 1.05rem;
}
.mvp-text .muted {
  font-size: 0.8rem;
}
.fx .mvp {
  animation: pip-in 300ms var(--ease) 1100ms backwards;
}

.highlights {
  list-style: none;
  display: flex;
  flex-direction: column;
  gap: 2px;
  font-size: 0.85rem;
  color: var(--muted);
}
.fx .highlights {
  animation: type-in 200ms ease 1300ms backwards;
}

.buttons {
  display: flex;
  gap: 8px;
  margin-top: 6px;
}
.saving {
  font-size: 0.78rem;
}
</style>
