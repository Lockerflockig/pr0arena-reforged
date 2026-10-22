<script setup lang="ts">
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import { send, logout, serverText } from '../services/connection'
import { useBoosterStore } from '../stores/boosters'
import { useLobbyStore } from '../stores/lobby'
import { useSessionStore } from '../stores/session'
import { playSfx } from '../utils/audio'
import { loadPatchnotes, markPatchnotesSeen, patchnotes, unseen } from '../utils/patchnotes'
import { loadServerLayouts } from '../cardLayouts'
import { localeTag, t } from '../i18n'
import { modeName as modeLabel } from '../modes'
import { playerName } from '../utils/players'
import { vFocusTrap } from '../utils/focusTrap'
import TournamentPanel from '../components/TournamentPanel.vue'
import { useBackButton } from '../utils/backButton'
import { useReportStore } from '../stores/report'
import { useCardBackStore } from '../stores/cardbacks'

const session = useSessionStore()
const boosters = useBoosterStore()
const lobby = useLobbyStore()
const report = useReportStore()
const cardBacks = useCardBackStore()
// Rückseiten für die Vorschau neben der Deckwahl (auch nach einer Freischaltung neu)
watch(
  () => [session.status, cardBacks.backs === null] as const,
  ([status, missing]) => {
    if (status === 'online' && missing) send({ type: 'get_card_backs' })
  },
  { immediate: true },
)
const deckBack = computed(() => (cardBacks.backs ? cardBacks.backFor(session.deckId) : null))


const vsBot = ref(false)
const showHistory = ref(false)
const showLeaderboard = ref(false)
/** Rangliste: gegen Menschen oder gegen die KI */
const boardTab = ref<'pvp' | 'ai'>('pvp')
const board = computed(() => {
  const all = lobby.leaderboard
  if (!all) return null
  const pvp = boardTab.value === 'pvp'
  return all[boardTab.value].map((e) => {
    const wins = pvp ? e.wins_vs_human : e.wins_vs_ai
    const games = pvp ? e.games_vs_human : e.games_vs_ai
    return { id: e.user_id, name: e.name, wins, games, rate: games ? Math.round((wins / games) * 100) : 0 }
  })
})
const showPatchnotes = ref(false)
// KI vom Server deaktiviert → Auswahl zurücksetzen (sonst würde still gegen Menschen gesucht)
watch(
  () => session.botsEnabled,
  (on) => {
    if (!on) vsBot.value = false
  },
)
// Zurück-Taste schließt die Dialoge der Lobby
for (const r of [showHistory, showLeaderboard, showPatchnotes]) {
  useBackButton(r, () => {
    r.value = false
    return true
  })
}
function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape') {
    showHistory.value = false
    showLeaderboard.value = false
    showPatchnotes.value = false
  }
}
onMounted(() => {
  window.addEventListener('keydown', onKey)
  // bei jedem Betreten der Lobby (z.B. nach einem Spiel): im Dev-Panel Veröffentlichtes kommt so ohne Neuladen an
  void loadPatchnotes()
  // im Dev-Panel aufgezogene Wertfelder
  void loadServerLayouts()
})
onUnmounted(() => window.removeEventListener('keydown', onKey))

const modeName = (id: string) => modeLabel(id, session.modes.find((m) => m.id === id)?.name)
/** Historie: KI-Spiele heißen bei pr0data „ai“ (Classic) bzw. „<modus>_ai“ */
const historyMode = (id: string) => modeName(id === 'ai' ? 'classic' : id.replace(/_ai$/, ''))
const selectedMode = computed(() => session.modes.find((m) => m.id === session.modeId) ?? null)
const busy = computed(() => !!lobby.queuedMode || lobby.startingGame)
// Gewähltes Deck prüfen lassen (Sets, Deckgröße) – bei Wechsel und wenn sich die Regeln ändern
watch(
  () => [session.deckId, session.deckChecks, session.status] as const,
  ([id, checks, status]) => {
    if (id !== null && status === 'online' && !(id in checks)) send({ type: 'check_deck', deck_id: id })
  },
  { immediate: true },
)
const deckProblemText = computed(() => (session.deckProblem ? serverText(session.deckProblem) : null))
function editDeck() {
  lobby.editDeckId = session.deckId
  lobby.page = 'decks'
}
const showTournaments = computed(
  () =>
    session.tournamentsEnabled ||
    lobby.tournaments.some((x) => x.status !== 'finished' && x.status !== 'cancelled' && x.players.some((p) => p.user_id === session.user?.id)),
)
/** Draft: Deck entsteht erst in der Draft-Runde */
const isDraft = computed(() => session.modeId === 'draft')
const canPlay = computed(
  () => !!session.modeId && !busy.value && (isDraft.value || (session.deckId !== null && !session.deckProblem)),
)
const waitingInMyMode = computed(() =>
  lobby.queue.filter((q) => q.mode === session.modeId && q.name !== session.user?.name),
)

function play() {
  if (!session.modeId || (session.deckId === null && !isDraft.value)) return
  playSfx('click')
  const vs = vsBot.value && session.botsEnabled
  const deckId = isDraft.value ? 0 : (session.deckId ?? 0)
  if (send({ type: 'queue_join', mode: session.modeId, deck_id: deckId, vs_bot: vs }) && vs) {
    lobby.startingGame = true
  }
}

function openLeaderboard() {
  lobby.leaderboard = null
  showLeaderboard.value = true
  send({ type: 'get_leaderboard' })
}

function openPatchnotes() {
  showPatchnotes.value = true
  markPatchnotesSeen()
  void loadPatchnotes().then(markPatchnotesSeen)
}

function openHistory() {
  lobby.history = null
  showHistory.value = true
  send({ type: 'get_history' })
}

function formatDay(s: string) {
  const d = new Date(s + 'T00:00:00')
  return isNaN(d.getTime()) ? s : d.toLocaleDateString(localeTag.value, { dateStyle: 'medium' })
}

function formatDate(s?: string) {
  if (!s) return ''
  const d = new Date(s.replace(' ', 'T') + (s.endsWith('Z') ? '' : 'Z'))
  return isNaN(d.getTime()) ? s : d.toLocaleString(localeTag.value, { dateStyle: 'short', timeStyle: 'short' })
}
</script>

<template>
  <div class="lobby">
    <header>
      <h1>pr0game <span class="accent">Arena</span></h1>
      <nav>
        <button class="ghost" :disabled="busy" @click="lobby.page = 'decks'">{{ t('lobby.decks') }}</button>
        <button v-if="boosters.enabled" class="ghost" :disabled="busy" @click="lobby.page = 'collection'">{{ t('collection.title') }}</button>
        <button class="ghost" @click="openHistory">{{ t('lobby.history') }}</button>
        <button v-if="session.feature('leaderboard')" class="ghost" @click="openLeaderboard">{{ t('lobby.leaderboard') }}</button>
        <button class="ghost" :title="t('music.open')" @click="lobby.playlistOpen = true">♪ {{ t('music.button') }}</button>
        <button v-if="session.feature('patchnotes')" class="ghost" :class="{ unseen }" @click="openPatchnotes">
          {{ t('lobby.patchnotes') }}<span v-if="unseen" class="dot" :aria-label="t('lobby.new')"></span>
        </button>
        <button class="ghost coins" :title="t('cardbacks.open')" :aria-label="t('cardbacks.open') + ': ' + cardBacks.coins" @click="cardBacks.open = true">
          🌑 {{ cardBacks.coins }}
        </button>
        <button class="ghost user" :title="t('profile.title')" @click="lobby.page = 'profile'">
          <img v-if="session.user?.avatar" :src="session.user.avatar" alt="" />
          {{ session.user?.name }}
        </button>
        <button class="ghost" :title="t('report.open')" :aria-label="t('report.open')" @click="report.show()">⚑</button>
        <button class="ghost" :title="t('lobby.logout')" :aria-label="t('lobby.logout')" @click="logout">⏻</button>
      </nav>
    </header>

    <main>
      <section class="play panel">
        <div class="label">{{ t('lobby.mode') }}</div>
        <div class="modes">
          <button
            v-for="m in session.modes"
            :key="m.id"
            class="mode"
            :class="{ on: m.id === session.modeId }"
            :disabled="busy"
            @click="session.selectMode(m.id)"
          >
            {{ modeName(m.id) }}
          </button>
        </div>

        <template v-if="isDraft">
          <div class="label">{{ t('lobby.opponent') }}</div>
          <div class="row">
            <p class="muted small draft-hint">{{ t('lobby.draftHint') }}</p>
            <div class="seg">
              <button class="chip" :class="{ on: !vsBot }" :disabled="busy" @click="vsBot = false">{{ t('common.human') }}</button>
              <button
                class="chip"
                :class="{ on: vsBot }"
                :disabled="!session.botsEnabled || busy"
                :title="session.botsEnabled ? '' : t('lobby.botsDisabled')"
                @click="vsBot = true"
              >
                {{ t('common.ai') }}
              </button>
            </div>
          </div>
        </template>
        <div v-if="!isDraft" class="label">{{ t('lobby.deck') }}</div>
        <div v-if="isDraft" />
        <div v-else-if="session.decks.length === 0" class="muted">
          {{ t('lobby.noDeck') }}
          <button class="ghost link-accent" @click="lobby.page = 'decks'">{{ t('lobby.createNow') }}</button>
        </div>
        <div v-else class="row">
          <select
            :value="session.deckId ?? undefined"
            :disabled="busy"
            :aria-label="t('lobby.deck')"
            @change="session.selectDeck(Number(($event.target as HTMLSelectElement).value))"
          >
            <option v-for="d in session.decks" :key="d.id" :value="d.id">{{ d.name }}</option>
          </select>
          <button v-if="deckBack" class="deck-back" :title="t('cardbacks.deckBack')" :aria-label="t('cardbacks.deckBack')" :disabled="busy" @click="editDeck">
            <img :src="deckBack.image" alt="" />
          </button>
          <div class="seg">
            <button class="chip" :class="{ on: !vsBot }" :disabled="busy" @click="vsBot = false">{{ t('common.human') }}</button>
            <button
              class="chip"
              :class="{ on: vsBot }"
              :disabled="!session.botsEnabled || busy"
              :title="session.botsEnabled ? '' : t('lobby.botsDisabled')"
              @click="vsBot = true"
            >
              {{ t('common.ai') }}
            </button>
          </div>
        </div>
        <p v-if="deckProblemText && !isDraft" class="deck-problem" role="alert">
          {{ deckProblemText }}
          <button class="ghost link-accent" @click="editDeck">{{ t('lobby.editDeck') }}</button>
        </p>

        <div class="cta">
          <template v-if="lobby.queuedMode">
            <div class="searching"><span class="spinner" /> {{ t('lobby.searching', { mode: modeName(lobby.queuedMode) }) }}</div>
            <button class="ghost" @click="send({ type: 'queue_leave' })">{{ t('common.cancel') }}</button>
          </template>
          <div v-else-if="lobby.startingGame" class="searching"><span class="spinner" /> {{ t('lobby.starting') }}</div>
          <template v-else>
            <button class="primary big" :disabled="!canPlay" @click="play">
              {{ selectedMode ? t('lobby.playMode', { mode: modeName(selectedMode.id) }) : t('lobby.play') }}
            </button>
            <div v-if="!vsBot && waitingInMyMode.length" class="muted small">
              {{ t('lobby.waiting', { names: waitingInMyMode.map((q) => q.name).join(', ') }) }}
            </div>
          </template>
        </div>
      </section>

      <!-- Turniere aus: kein Bereich – außer man steckt noch in einem laufenden -->
      <TournamentPanel v-if="showTournaments" class="tournament-panel" :busy="busy" />

      <aside>
        <section class="panel list">
          <div class="label">{{ t('lobby.runningGames') }}</div>
          <p v-if="lobby.games.length === 0" class="muted">{{ t('common.empty') }}</p>
          <ul>
            <li v-for="g in lobby.games" :key="g.game_id">
              <div>
                <div>{{ playerName(g.players[0]) }} <span class="muted">{{ t('common.vs') }}</span> {{ playerName(g.players[1]) }}</div>
                <div class="muted small">{{ modeName(g.mode) }} · {{ g.spectators }} 👁</div>
              </div>
              <button class="ghost" :disabled="busy" @click="send({ type: 'spectate', game_id: g.game_id })">
                {{ t('lobby.watch') }}
              </button>
            </li>
          </ul>
        </section>
        <section class="panel list">
          <div class="label">{{ t('lobby.queue') }}</div>
          <p v-if="lobby.queue.length === 0" class="muted">{{ t('common.empty') }}</p>
          <ul>
            <li v-for="(q, i) in lobby.queue" :key="i">
              {{ q.name }} <span class="muted small">{{ modeName(q.mode) }}</span>
            </li>
          </ul>
        </section>
      </aside>
    </main>

    <div v-if="showLeaderboard" class="modal pop-in" @click.self="showLeaderboard = false">
      <div v-focus-trap class="box panel" role="dialog" aria-modal="true" :aria-label="t('lobby.leaderboard')">
        <div class="box-head">
          <h2>{{ t('lobby.leaderboard') }}</h2>
          <button class="ghost" :aria-label="t('common.close')" @click="showLeaderboard = false">✕</button>
        </div>
        <p v-if="lobby.leaderboard !== null && lobby.leaderboardSince" class="muted small since">
          {{ t('lobby.leaderboardSince', { date: formatDate(lobby.leaderboardSince) }) }}
        </p>
        <div class="chips board-tabs" role="tablist" :aria-label="t('lobby.leaderboard')">
          <button
            v-for="tab in ['pvp', 'ai'] as const"
            :key="tab"
            role="tab"
            class="chip"
            :class="{ on: boardTab === tab }"
            :aria-selected="boardTab === tab"
            @click="boardTab = tab"
          >
            {{ tab === 'pvp' ? t('lobby.boardPvp') : t('lobby.boardAi') }}
          </button>
        </div>
        <p v-if="board === null" class="muted">{{ t('common.loading') }}</p>
        <p v-else-if="board.length === 0" class="muted">{{ t('lobby.noGames') }}</p>
        <table v-else class="leaderboard">
          <thead>
            <tr>
              <th>#</th>
              <th>{{ t('lobby.player') }}</th>
              <th class="num">{{ t('lobby.wins') }}</th>
              <th class="num">{{ t('lobby.games') }}</th>
              <th class="num">{{ t('lobby.winRate') }}</th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="(e, i) in board" :key="e.id" :class="{ me: e.id === session.user?.id }">
              <td class="muted num">{{ i + 1 }}</td>
              <td>{{ e.name }}</td>
              <td class="num"><strong>{{ e.wins }}</strong></td>
              <td class="muted num">{{ e.games }}</td>
              <td class="muted num">{{ e.rate }} %</td>
            </tr>
          </tbody>
        </table>
        <p class="muted small">{{ boardTab === 'pvp' ? t('lobby.boardPvpHint') : t('lobby.boardAiHint') }}</p>
      </div>
    </div>

    <div v-if="showPatchnotes" class="modal pop-in" @click.self="showPatchnotes = false">
      <div v-focus-trap class="box panel" role="dialog" aria-modal="true" :aria-label="t('lobby.patchnotes')">
        <div class="box-head">
          <h2>{{ t('lobby.patchnotes') }}</h2>
          <button class="ghost" :aria-label="t('common.close')" @click="showPatchnotes = false">✕</button>
        </div>
        <p v-if="!patchnotes?.length" class="muted">{{ t('lobby.noEntries') }}</p>
        <article v-for="n in patchnotes ?? []" :key="n.date + n.title" class="note">
          <h3>
            {{ n.title }} <span class="muted small">{{ formatDay(n.date) }}</span>
          </h3>
          <ul>
            <li v-for="(item, i) in n.items" :key="i">{{ item }}</li>
          </ul>
        </article>
      </div>
    </div>

    <div v-if="showHistory" class="modal pop-in" @click.self="showHistory = false">
        <div v-focus-trap class="box panel" role="dialog" aria-modal="true" :aria-label="t('lobby.history')">
          <div class="box-head">
            <h2>{{ t('lobby.history') }}</h2>
            <button class="ghost" :aria-label="t('common.close')" @click="showHistory = false">✕</button>
          </div>
          <p v-if="lobby.history === null" class="muted">{{ t('common.loading') }}</p>
          <p v-else-if="lobby.history.length === 0" class="muted">{{ t('common.empty') }}</p>
          <table v-else>
            <tbody>
              <tr v-for="(m, i) in lobby.history" :key="m.id ?? i">
                <td :class="m.winner_id === session.user?.id ? 'good' : 'bad'">
                  {{ m.winner_id === session.user?.id ? t('lobby.win') : t('lobby.loss') }}
                </td>
                <td>
                  {{ m.winner_id === session.user?.id ? m.loser_username : m.winner_username }}
                  <span v-if="m.pvp_flag === 0" class="muted">{{ t('lobby.aiSuffix') }}</span>
                </td>
                <td class="num">
                  {{
                    m.winner_id === session.user?.id
                      ? `${m.winner_points}:${m.loser_points}`
                      : `${m.loser_points}:${m.winner_points}`
                  }}
                </td>
                <td class="muted">{{ historyMode(m.gamemode) }}</td>
                <td class="muted num">{{ formatDate(m.fought_at) }}</td>
              </tr>
            </tbody>
          </table>
        </div>
    </div>
  </div>
</template>

<style scoped>
.lobby {
  max-width: 1100px;
  margin: 0 auto;
  padding: 22px 18px 48px;
}
header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 12px;
  margin-bottom: 26px;
  flex-wrap: wrap;
}
.accent {
  color: var(--accent);
}
nav {
  display: flex;
  align-items: center;
  gap: 4px;
  /* auf schmalen Bildschirmen umbrechen statt rechts aus dem Bild zu laufen */
  flex-wrap: wrap;
  justify-content: flex-end;
}
.user {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 0 10px;
  color: var(--muted);
}
.coins {
  font-variant-numeric: tabular-nums;
}
.deck-back {
  padding: 0;
  width: 30px;
  aspect-ratio: 2 / 3;
  background: none;
  border: none;
  flex: none;
}
.deck-back img {
  width: 100%;
  height: 100%;
  object-fit: contain;
  display: block;
}
.user img {
  width: 26px;
  height: 26px;
  border-radius: 50%;
}
main {
  display: grid;
  /* minmax(0, …): breite Inhalte (Turnierbaum) scrollen in ihrer Karte, statt die Lobby breiter als den Bildschirm zu machen */
  grid-template-columns: minmax(0, 1fr) 320px;
  gap: 18px;
  align-items: start;
}
.play {
  padding: 22px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}
.play .label:not(:first-child) {
  margin-top: 10px;
}
.modes {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(140px, 1fr));
  gap: 10px;
}
.mode {
  padding: 22px 12px;
  font-size: 1.1rem;
  font-weight: 600;
}
.mode.on {
  border-color: var(--accent);
  color: var(--accent);
  background: var(--accent-soft);
  box-shadow: 0 0 20px rgba(94, 231, 255, 0.12);
}
.row {
  display: flex;
  gap: 10px;
  flex-wrap: wrap;
}
select {
  flex: 1;
  min-width: 200px;
}
.seg {
  display: flex;
  gap: 6px;
}
.draft-hint {
  flex: 1;
  margin: 0;
}
.deck-problem {
  margin: 10px 0 0;
  font-size: 0.85rem;
  color: var(--warn);
}
.cta {
  margin-top: 16px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
}
.big {
  font-size: 1.15rem;
  padding: 14px 44px;
}
.searching {
  display: flex;
  align-items: center;
  gap: 10px;
  font-size: 1.05rem;
}
.spinner {
  width: 16px;
  height: 16px;
  border: 2px solid var(--line-strong);
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: spin 0.7s linear infinite;
}
@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}
.link-accent {
  color: var(--accent);
}
aside {
  display: flex;
  flex-direction: column;
  gap: 14px;
  grid-column: 2;
  grid-row: 1 / span 2;
}
.tournament-panel {
  grid-column: 1;
}
.list {
  padding: 16px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
ul {
  list-style: none;
  display: flex;
  flex-direction: column;
  gap: 8px;
}
li {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 8px;
}
.small {
  font-size: 0.8rem;
}
.modal {
  position: fixed;
  inset: 0;
  z-index: 30;
  background: rgba(2, 3, 8, 0.6);
  backdrop-filter: blur(3px);
  display: grid;
  place-items: center;
}
.box {
  width: min(640px, 94vw);
  max-height: 80vh;
  overflow: auto;
  padding: 18px 20px;
  background: rgba(10, 12, 22, 0.97);
}
.box-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  margin-bottom: 10px;
}
h2 {
  font-size: 1.1rem;
  font-weight: 600;
}
table {
  width: 100%;
  border-collapse: collapse;
  font-size: 0.9rem;
}
td {
  padding: 7px 6px;
  border-bottom: 1px solid var(--line);
}
.good {
  color: var(--good);
}
.bad {
  color: var(--bad);
}
@media (max-width: 820px) {
  main {
    grid-template-columns: minmax(0, 1fr);
  }
  aside,
  .tournament-panel {
    grid-column: auto;
    grid-row: auto;
  }
}
/* Handy: Navigation kompakter und über die volle Breite */
@media (max-width: 600px) {
  nav {
    width: 100%;
    justify-content: flex-start;
  }
  nav button {
    padding: 6px 10px;
    font-size: 0.85rem;
  }
  .user {
    padding: 0 4px;
    margin-left: auto;
  }
}
.board-tabs {
  display: flex;
  gap: 6px;
  margin-bottom: 10px;
}
.leaderboard th {
  font-weight: 500;
  color: var(--muted);
  font-size: 0.8rem;
}
.leaderboard th.num,
.leaderboard td.num {
  text-align: right;
}
.leaderboard tr.me td {
  color: var(--accent);
}
.unseen {
  position: relative;
}
.dot {
  position: absolute;
  top: 4px;
  right: 4px;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--accent);
  box-shadow: 0 0 8px var(--accent);
}
.note + .note {
  margin-top: 16px;
  padding-top: 14px;
  border-top: 1px solid var(--line);
}
.note h3 {
  font-size: 0.98rem;
  font-weight: 600;
  margin-bottom: 6px;
}
.note ul {
  margin: 0;
  padding-left: 18px;
  display: grid;
  gap: 4px;
  font-size: 0.9rem;
}
</style>
