<script setup lang="ts">
// Draft-Turniere in der Lobby: eröffnen, beitreten, starten (Eröffner), KO-Baum mit laufenden Matches.
import { computed } from 'vue'
import type { TournamentView } from '../protocol'
import { send } from '../services/connection'
import { useLobbyStore } from '../stores/lobby'
import { useSessionStore } from '../stores/session'
import { askConfirm } from '../utils/confirm'
import { t } from '../i18n'

const props = defineProps<{ busy: boolean }>()
const lobby = useLobbyStore()
const session = useSessionStore()

const me = computed(() => session.user?.id)
const draftOn = computed(() => session.modes.some((m) => m.id === 'draft'))
const active = (s: TournamentView['status']) => s === 'open' || s === 'draft' || s === 'running'
/** Turnier, in dem ich gerade (noch) mitspiele */
const mine = computed(() =>
  lobby.tournaments.find((x) => active(x.status) && x.players.some((p) => p.user_id === me.value && !p.left && !p.out)),
)
const canCreate = computed(() => draftOn.value && !mine.value && !props.busy)

const isMember = (x: TournamentView) => x.players.some((p) => p.user_id === me.value && !p.left)
const isHost = (x: TournamentView) => x.host_id === me.value
const canStart = (x: TournamentView) => x.status === 'open' && isHost(x) && x.sizes.includes(x.players.length)
const name = (x: TournamentView, i: number | null) => (i === null ? '–' : (x.players[i]?.name ?? '?'))
/** Matches einer Runde paarweise (das Paar führt ins selbe Match der nächsten Runde) */
const pairs = <T,>(round: T[]): T[][] => (round.length === 1 ? [round] : Array.from({ length: round.length / 2 }, (_, k) => round.slice(2 * k, 2 * k + 2)))
function addBot() {
  send({ type: 'tournament_add_bot' })
}
const roundName = (x: TournamentView, r: number) => {
  const left = x.rounds.length - r
  return left === 1 ? t('tournament.final') : left === 2 ? t('tournament.semis') : t('tournament.round', { n: r + 1 })
}

function create() {
  send({ type: 'tournament_create' })
}
function join(x: TournamentView) {
  send({ type: 'tournament_join', id: x.id })
}
async function leave(x: TournamentView) {
  const running = x.status !== 'open'
  if (running && !(await askConfirm(t('tournament.leaveConfirm'), { ok: t('tournament.leave'), danger: true }))) return
  send({ type: 'tournament_leave' })
}
function start() {
  send({ type: 'tournament_start' })
}
function watch(gameId: string) {
  send({ type: 'spectate', game_id: gameId })
}
</script>

<template>
  <section class="panel tournaments">
    <div class="head">
      <div class="label">{{ t('tournament.title') }}</div>
      <button v-if="draftOn" class="ghost" :disabled="!canCreate" @click="create">{{ t('tournament.create') }}</button>
    </div>
    <p v-if="!lobby.tournaments.length" class="muted small">{{ draftOn ? t('tournament.none') : t('tournament.off') }}</p>

    <article v-for="x in lobby.tournaments" :key="x.id" class="tournament" :class="x.status">
      <header>
        <div>
          <strong>{{ x.name }}</strong>
          <span class="status">{{ t(`tournament.status.${x.status}`) }}</span>
        </div>
        <div class="muted small">
          {{ t('tournament.players', { n: x.players.length, max: x.max_players }) }} · {{ t('tournament.pot', { n: x.pot }) }} ·
          {{ x.draft_once ? t('tournament.draftOnce') : t('tournament.draftPerMatch') }}
        </div>
      </header>

      <ul class="players">
        <li v-for="p in x.players" :key="p.user_id" :class="{ out: p.out, left: p.left, me: p.user_id === me }">
          <span v-if="p.place" class="place">{{ p.place }}.</span>
          {{ p.name }}
          <span v-if="p.bot" class="bot-tag">{{ t('common.ai') }}</span>
          <span v-if="p.user_id === x.host_id" class="muted small" :title="t('tournament.host')">★</span>
          <span v-if="p.prize" class="prize">+{{ p.prize }}</span>
        </li>
      </ul>

      <div v-if="x.status === 'open'" class="actions">
        <template v-if="isMember(x)">
          <button v-if="isHost(x)" class="primary" :disabled="!canStart(x)" @click="start">{{ t('tournament.start') }}</button>
          <button v-if="isHost(x) && session.botsEnabled" class="ghost" :disabled="x.players.length >= x.max_players" @click="addBot">
            {{ t('tournament.addBot') }}
          </button>
          <button class="ghost" @click="leave(x)">{{ t('tournament.leave') }}</button>
          <span v-if="isHost(x) && !canStart(x)" class="muted small">{{ t('tournament.sizes', { sizes: x.sizes.join(', ') }) }}</span>
          <span v-else-if="!isHost(x)" class="muted small">{{ t('tournament.waitHost', { name: x.host }) }}</span>
        </template>
        <button v-else class="primary" :disabled="busy || !!mine || x.players.length >= x.max_players" @click="join(x)">
          {{ t('tournament.join') }}
        </button>
      </div>
      <div v-else-if="(x.status === 'running' || x.status === 'draft') && isMember(x) && !x.players.find((p) => p.user_id === me)?.out" class="actions">
        <span class="muted small">{{ x.status === 'draft' ? t('tournament.drafting') : t('tournament.waitMatch') }}</span>
        <button class="ghost" @click="leave(x)">{{ t('tournament.leave') }}</button>
      </div>

      <!-- Turnierbaum: Runden als Spalten, je zwei Matches führen ins nächste -->
      <div v-if="x.rounds.length" class="bracket" :style="{ '--rows': x.rounds[0]?.length ?? 1 }">
        <div v-for="(round, r) in x.rounds" :key="r" class="round" :class="{ last: r === x.rounds.length - 1 }">
          <div class="round-head muted small">{{ roundName(x, r) }} · {{ t('tournament.bestOf', { n: round[0]?.best_of ?? 1 }) }}</div>
          <div class="column">
            <div v-for="(pair, k) in pairs(round)" :key="k" class="pair">
              <div v-for="(m, i) in pair" :key="i" class="match" :class="{ live: m.live, mine: m.players.some((p) => p !== null && x.players[p]?.user_id === me) }">
                <div
                  v-for="(p, s) in m.players"
                  :key="s"
                  class="slot"
                  :class="{ won: m.winner !== null && m.winner === p, lost: m.winner !== null && p !== null && m.winner !== p }"
                >
                  <span class="who">{{ name(x, p) }}</span>
                  <span v-if="m.score" class="score">{{ m.score[s] }}</span>
                </div>
                <div v-if="m.live" class="match-foot">
                  <span class="live-tag"><span class="pulse" /> {{ t('tournament.live') }}</span>
                  <button v-if="m.game_id && !isMember(x)" class="link small" @click="watch(m.game_id)">{{ t('lobby.watch') }}</button>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </article>
  </section>
</template>

<style scoped>
.tournaments {
  padding: 16px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.head {
  display: flex;
  justify-content: space-between;
  align-items: center;
}
.tournament {
  border: 1px solid var(--line);
  border-radius: 10px;
  padding: 12px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.tournament.finished,
.tournament.cancelled {
  opacity: 0.75;
}
header > div:first-child {
  display: flex;
  gap: 8px;
  align-items: baseline;
}
.status {
  font-size: 0.75rem;
  color: var(--accent);
}
.players {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.players li {
  padding: 3px 9px;
  border: 1px solid var(--line);
  border-radius: 999px;
  font-size: 0.85rem;
}
.players li.me {
  border-color: var(--accent);
}
.players li.out,
.players li.left {
  opacity: 0.5;
}
.players li.left {
  text-decoration: line-through;
}
.place {
  font-weight: 700;
}
.prize {
  color: var(--accent);
  margin-left: 4px;
}
.actions {
  display: flex;
  gap: 8px;
  align-items: center;
  flex-wrap: wrap;
}
.bracket {
  --match-h: 58px;
  --gap: 26px;
  display: flex;
  gap: var(--gap);
  overflow-x: auto;
  padding: 2px 2px 6px;
}
.round {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 150px;
}
.round-head {
  white-space: nowrap;
}
/* alle Spalten gleich hoch → Paare und Matches liegen auf der Mitte ihrer Vorgänger */
.column {
  display: flex;
  flex-direction: column;
  min-height: calc(var(--rows) * (var(--match-h) + 12px));
  flex: 1;
}
.pair {
  position: relative;
  flex: 1;
  display: flex;
  flex-direction: column;
  justify-content: space-around;
}
.match {
  position: relative;
  min-height: var(--match-h);
  border: 1px solid var(--line);
  border-radius: 8px;
  padding: 5px 8px;
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 2px;
  font-size: 0.85rem;
  background: var(--surface-1, rgba(255, 255, 255, 0.02));
}
.match.live {
  border-color: var(--accent);
  box-shadow: 0 0 12px rgba(94, 231, 255, 0.18);
}
.match.mine {
  outline: 1px dashed var(--accent);
  outline-offset: 2px;
}
/* Linien: Match → senkrechter Strich des Paares → nächste Runde */
.round:not(.last) .match::after {
  content: '';
  position: absolute;
  top: 50%;
  right: calc(var(--gap) / -2);
  width: calc(var(--gap) / 2);
  border-top: 1px solid var(--line-strong);
}
.round:not(.last) .pair::before {
  content: '';
  position: absolute;
  top: 25%;
  bottom: 25%;
  right: calc(var(--gap) / -2);
  border-right: 1px solid var(--line-strong);
}
.round:not(.last) .pair::after {
  content: '';
  position: absolute;
  top: 50%;
  right: calc(var(--gap) * -1);
  width: calc(var(--gap) / 2);
  border-top: 1px solid var(--line-strong);
}
.slot {
  display: flex;
  justify-content: space-between;
  gap: 8px;
}
.who {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.score {
  font-variant-numeric: tabular-nums;
  font-weight: 700;
}
.slot.won {
  font-weight: 700;
  color: var(--accent);
}
.slot.lost {
  opacity: 0.5;
}
.match-foot {
  display: flex;
  justify-content: space-between;
  align-items: center;
}
.live-tag {
  font-size: 0.7rem;
  color: var(--accent);
  display: inline-flex;
  align-items: center;
  gap: 4px;
}
.pulse {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--accent);
  animation: pulse 1.2s ease-in-out infinite;
}
@keyframes pulse {
  50% {
    opacity: 0.3;
  }
}
.bot-tag {
  font-size: 0.7rem;
  color: var(--muted);
  border: 1px solid var(--line);
  border-radius: 4px;
  padding: 0 4px;
}
</style>
