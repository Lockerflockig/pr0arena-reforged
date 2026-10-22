<script setup lang="ts">
// Draft-Turniere in der Lobby: eröffnen, beitreten, starten (Eröffner), KO-Baum mit laufenden Matches.
import { computed } from 'vue'
import type { TournamentView } from '../protocol'
import { send } from '../services/connection'
import { useLobbyStore } from '../stores/lobby'
import { useSessionStore } from '../stores/session'
import { askConfirm } from '../utils/confirm'
import TournamentBracket from './TournamentBracket.vue'
import TournamentHistory from './TournamentHistory.vue'
import { deckSource, tournamentFormat as format } from '../utils/tournament'
import { modeName as modeLabel } from '../modes'
import { t } from '../i18n'

const props = defineProps<{ busy: boolean }>()
const lobby = useLobbyStore()
const session = useSessionStore()

const me = computed(() => session.user?.id)
const draftOn = computed(() => session.tournamentsEnabled)
const active = (s: TournamentView['status']) => s === 'open' || s === 'draft' || s === 'running'
/** Turnier, in dem ich gerade (noch) mitspiele */
const mine = computed(() =>
  lobby.tournaments.find((x) => active(x.status) && x.players.some((p) => p.user_id === me.value && !p.left && !p.out)),
)
const canCreate = computed(() => draftOn.value && !mine.value && !props.busy)

/** Name des in der Lobby gewählten Decks (Turniere mit eigenen Decks) */
const myDeck = computed(() => session.decks.find((d) => d.id === session.deckId)?.name ?? null)
const modeName = (id: string) => modeLabel(id, session.modes.find((m) => m.id === id)?.name)
const isMember = (x: TournamentView) => x.players.some((p) => p.user_id === me.value && !p.left)
const isHost = (x: TournamentView) => x.host_id === me.value
const canStart = (x: TournamentView) => x.status === 'open' && isHost(x) && x.sizes.includes(x.players.length)
function addBot() {
  send({ type: 'tournament_add_bot' })
}
function removeBot(id: number) {
  send({ type: 'tournament_remove_bot', id })
}
/** Laufende und offene (neueste zuerst), dazu nur das zuletzt beendete; ältere stehen im Verlauf */
const shown = computed(() => {
  const ended = lobby.tournaments.find((x) => !active(x.status))
  return [...lobby.tournaments.filter((x) => active(x.status)), ...(ended ? [ended] : [])]
})
function openHistory() {
  lobby.tournamentHistory = null
  lobby.tournamentHistoryOpen = true
  send({ type: 'get_tournament_history' })
}

function create() {
  send({ type: 'tournament_create', deck_id: session.deckId ?? undefined })
}
function join(x: TournamentView) {
  send({ type: 'tournament_join', id: x.id, deck_id: session.deckId ?? undefined })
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
      <div class="head-actions">
        <button class="ghost" @click="openHistory">{{ t('tournament.history') }}</button>
        <button v-if="draftOn" class="ghost" :disabled="!canCreate" @click="create">{{ t('tournament.create') }}</button>
      </div>
    </div>
    <p v-if="!shown.length" class="muted small">{{ t('tournament.none') }}</p>

    <article v-for="x in shown" :key="x.id" class="tournament" :class="x.status">
      <header>
        <div>
          <strong>{{ x.name }}</strong>
          <span class="status">{{ t(`tournament.status.${x.status}`) }}</span>
        </div>
        <div class="facts">
          <span class="fact mode">{{ modeName(x.rules) }}</span>
          <span class="fact">{{ deckSource(x) }}</span>
          <span class="fact">{{ format(x) }}</span>
          <span class="fact pot">{{ t('tournament.pot', { n: x.pot }) }}</span>
        </div>
        <div class="muted small">{{ t('tournament.players', { n: x.players.length, max: x.max_players }) }}</div>
      </header>

      <ul class="players">
        <li v-for="p in x.players" :key="p.user_id" :class="{ out: p.out, left: p.left, me: p.user_id === me }">
          <span v-if="p.place" class="place">{{ p.place }}.</span>
          {{ p.name }}
          <span v-if="p.bot" class="bot-tag">{{ t('common.ai') }}</span>
          <span v-if="p.deck" class="muted small" :title="t('lobby.deck')">· {{ p.deck }}</span>
          <span v-if="p.user_id === x.host_id" class="muted small" :title="t('tournament.host')">★</span>
          <span v-if="p.prize" class="prize">+{{ p.prize }}</span>
          <button
            v-if="p.bot && x.status === 'open' && isHost(x)"
            class="remove"
            :aria-label="t('tournament.removeBot', { name: p.name })"
            :title="t('tournament.removeBot', { name: p.name })"
            @click="removeBot(p.user_id)"
          >
            ✕
          </button>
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
        <template v-else>
          <button class="primary" :disabled="busy || !!mine || x.players.length >= x.max_players || (x.own_decks && !myDeck)" @click="join(x)">
            {{ t('tournament.join') }}
          </button>
          <span v-if="x.own_decks" class="muted small">
            {{ myDeck ? t('tournament.withDeck', { name: myDeck }) : t('tournament.needDeck') }}
          </span>
        </template>
      </div>
      <div v-else-if="(x.status === 'running' || x.status === 'draft') && isMember(x) && !x.players.find((p) => p.user_id === me)?.out" class="actions">
        <span class="muted small">{{ x.status === 'draft' ? t('tournament.drafting') : t('tournament.waitMatch') }}</span>
        <button class="ghost" @click="leave(x)">{{ t('tournament.leave') }}</button>
      </div>

      <TournamentBracket v-if="x.rounds.length" :tournament="x" :me="me" :can-watch="!isMember(x)" @watch="watch" />
    </article>
    <TournamentHistory />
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
  flex-wrap: wrap;
  justify-content: space-between;
  align-items: center;
  gap: 6px;
}
.head-actions {
  display: flex;
  gap: 4px;
}
.tournament {
  min-width: 0;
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
.facts {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  margin: 6px 0 4px;
}
.fact {
  font-size: 12px;
  padding: 2px 8px;
  border: 1px solid var(--line);
  border-radius: 999px;
}
.fact.mode {
  color: var(--accent);
  border-color: var(--accent-soft);
}
.remove {
  border: 0;
  background: none;
  padding: 0 2px;
  margin-left: 2px;
  color: var(--muted);
  cursor: pointer;
  font-size: 11px;
}
.remove:hover {
  color: var(--bad);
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
.bot-tag {
  font-size: 0.7rem;
  color: var(--muted);
  border: 1px solid var(--line);
  border-radius: 4px;
  padding: 0 4px;
}
</style>
