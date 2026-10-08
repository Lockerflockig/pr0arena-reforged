<script setup lang="ts">
import { computed, ref } from 'vue'
import { send, logout } from '../services/connection'
import { useLobbyStore } from '../stores/lobby'
import { useSessionStore } from '../stores/session'
import { useSettingsStore } from '../stores/settings'
import { playSound } from '../utils/sounds'

const session = useSessionStore()
const lobby = useLobbyStore()
const settings = useSettingsStore()

const vsBot = ref(false)
const showHistory = ref(false)

const modeName = (id: string) => session.modes.find((m) => m.id === id)?.name ?? id
/** Historie: KI-Spiele heißen bei pr0data „ai“ (Classic) bzw. „<modus>_ai“ */
const historyMode = (id: string) => modeName(id === 'ai' ? 'classic' : id.replace(/_ai$/, ''))
const selectedMode = computed(() => session.modes.find((m) => m.id === session.modeId) ?? null)
const canPlay = computed(() => !!session.modeId && session.deckId !== null && !lobby.queuedMode && !lobby.startingGame)
const waitingInMyMode = computed(() => lobby.queue.filter((q) => q.mode === session.modeId && q.name !== session.user?.name))

function play() {
  if (!session.modeId || session.deckId === null) return
  playSound('click')
  const ok = send({ type: 'queue_join', mode: session.modeId, deck_id: session.deckId, vs_bot: vsBot.value && session.botsEnabled })
  if (ok && vsBot.value) lobby.startingGame = true
}

function cancel() {
  send({ type: 'queue_leave' })
}

function spectate(gameId: string) {
  send({ type: 'spectate', game_id: gameId })
}

function openHistory() {
  lobby.history = null
  showHistory.value = true
  send({ type: 'get_history' })
}

function formatDate(s?: string) {
  if (!s) return ''
  const d = new Date(s.replace(' ', 'T') + (s.endsWith('Z') ? '' : 'Z'))
  return isNaN(d.getTime()) ? s : d.toLocaleString('de-DE', { dateStyle: 'short', timeStyle: 'short' })
}
</script>

<template>
  <div class="lobby">
    <header>
      <h1>pr0game Arena</h1>
      <div class="user">
        <img v-if="session.user?.avatar" :src="session.user.avatar" alt="" />
        <span>{{ session.user?.name }}</span>
        <button class="link" :disabled="!!lobby.queuedMode" @click="lobby.page = 'decks'">Decks</button>
        <button class="link" @click="openHistory">Historie</button>
        <button class="link" @click="settings.open = true">Einstellungen</button>
        <button class="link" @click="logout">Abmelden</button>
      </div>
    </header>

    <main>
      <section class="play">
        <h2>1. Modus wählen</h2>
        <div class="modes">
          <button
            v-for="m in session.modes"
            :key="m.id"
            class="mode"
            :class="{ active: m.id === session.modeId }"
            :disabled="!!lobby.queuedMode"
            @click="session.selectMode(m.id)"
          >
            <strong>{{ m.name }}</strong>
          </button>
        </div>

        <h2>2. Deck &amp; Gegner</h2>
        <div v-if="session.decks.length === 0" class="hint">
          Du hast noch kein Deck.
          <button class="link" @click="lobby.page = 'decks'">Jetzt eins erstellen</button>
        </div>
        <div v-else class="row">
          <select
            :value="session.deckId ?? undefined"
            :disabled="!!lobby.queuedMode"
            @change="session.selectDeck(Number(($event.target as HTMLSelectElement).value))"
          >
            <option v-for="d in session.decks" :key="d.id" :value="d.id">{{ d.name }}</option>
          </select>
          <div class="toggle" :class="{ disabled: !!lobby.queuedMode }">
            <button :class="{ on: !vsBot }" :disabled="!!lobby.queuedMode" @click="vsBot = false">Mensch</button>
            <button
              :class="{ on: vsBot }"
              :disabled="!session.botsEnabled || !!lobby.queuedMode"
              :title="session.botsEnabled ? '' : 'KI-Spiele sind gerade deaktiviert'"
              @click="vsBot = true"
            >
              KI
            </button>
          </div>
        </div>

        <div class="cta">
          <template v-if="lobby.queuedMode">
            <div class="searching">
              <span class="spinner" /> Suche Gegner für {{ modeName(lobby.queuedMode) }}…
            </div>
            <button @click="cancel">Abbrechen</button>
          </template>
          <template v-else-if="lobby.startingGame">
            <div class="searching"><span class="spinner" /> Spiel wird vorbereitet…</div>
          </template>
          <template v-else>
            <button class="primary big" :disabled="!canPlay" @click="play">
              {{ selectedMode ? `${selectedMode.name} spielen` : 'Spielen' }}
            </button>
            <div v-if="!vsBot && waitingInMyMode.length" class="hint">
              {{ waitingInMyMode.map((q) => q.name).join(', ') }} wartet bereits – sofortiges Spiel!
            </div>
          </template>
        </div>
      </section>

      <aside>
        <section>
          <h3>Laufende Spiele</h3>
          <p v-if="lobby.games.length === 0" class="hint">leer</p>
          <ul>
            <li v-for="g in lobby.games" :key="g.game_id" class="game">
              <div>
                <strong>{{ g.players[0].name }}</strong> vs <strong>{{ g.players[1].name }}</strong>
                <div class="hint">{{ modeName(g.mode) }} · {{ g.spectators }} Zuschauer</div>
              </div>
              <button :disabled="!!lobby.queuedMode" @click="spectate(g.game_id)">Zuschauen</button>
            </li>
          </ul>
        </section>
        <section>
          <h3>Warteschlange</h3>
          <p v-if="lobby.queue.length === 0" class="hint">leer</p>
          <ul>
            <li v-for="(q, i) in lobby.queue" :key="i">{{ q.name }} <span class="hint">· {{ modeName(q.mode) }}</span></li>
          </ul>
        </section>
      </aside>
    </main>

    <div v-if="showHistory" class="modal" @click.self="showHistory = false">
      <div class="box">
        <h3>Deine letzten Spiele</h3>
        <p v-if="lobby.history === null" class="hint">Lädt…</p>
        <p v-else-if="lobby.history.length === 0" class="hint">Noch keine Spiele.</p>
        <table v-else>
          <tbody>
            <tr v-for="(m, i) in lobby.history" :key="m.id ?? i">
              <td :class="m.winner_id === session.user?.id ? 'win' : 'loss'">
                {{ m.winner_id === session.user?.id ? 'Sieg' : 'Niederlage' }}
              </td>
              <td>
                vs
                {{ m.winner_id === session.user?.id ? m.loser_username : m.winner_username }}
                <span v-if="m.pvp_flag === 0" class="hint">(KI)</span>
              </td>
              <td>
                {{ m.winner_id === session.user?.id ? `${m.winner_points}:${m.loser_points}` : `${m.loser_points}:${m.winner_points}` }}
              </td>
              <td class="hint">{{ historyMode(m.gamemode) }}</td>
              <td class="hint">{{ formatDate(m.fought_at) }}</td>
            </tr>
          </tbody>
        </table>
        <button @click="showHistory = false">Schließen</button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.lobby {
  max-width: 1100px;
  margin: 0 auto;
  padding: 24px 16px 48px;
}
header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  margin-bottom: 24px;
}
.user {
  display: flex;
  align-items: center;
  gap: 12px;
}
.user img {
  width: 32px;
  height: 32px;
  border-radius: 50%;
}
main {
  display: grid;
  grid-template-columns: 1fr 320px;
  gap: 24px;
}
section,
aside > section {
  background: rgba(10, 10, 21, 0.8);
  border: 1px solid #2a2a3e;
  border-radius: 14px;
  padding: 20px;
}
aside {
  display: flex;
  flex-direction: column;
  gap: 16px;
}
h2 {
  font-size: 1rem;
  color: var(--muted);
  margin: 4px 0 10px;
}
h2:not(:first-child) {
  margin-top: 22px;
}
h3 {
  margin-bottom: 10px;
}
.modes {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
  gap: 12px;
}
.mode {
  text-align: center;
  padding: 16px;
  font-size: 1.1rem;
  border-radius: 12px;
  border: 2px solid #333348;
  background: #161624;
  color: inherit;
  font: inherit;
  cursor: pointer;
}
.mode.active {
  border-color: var(--accent);
  background: #221616;
}
.row {
  display: flex;
  gap: 12px;
  flex-wrap: wrap;
}
select {
  flex: 1;
  min-width: 200px;
  padding: 10px;
  border-radius: 8px;
  background: #161624;
  color: inherit;
  border: 1px solid #44445c;
  font: inherit;
}
.toggle {
  display: flex;
  border: 1px solid #44445c;
  border-radius: 8px;
  overflow: hidden;
}
.toggle button {
  border: 0;
  border-radius: 0;
  padding: 10px 18px;
}
.toggle button.on {
  background: var(--accent);
  color: #fff;
}
.cta {
  margin-top: 24px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
}
.big {
  font-size: 1.2rem;
  padding: 14px 40px;
}
.searching {
  display: flex;
  align-items: center;
  gap: 10px;
  font-size: 1.1rem;
}
.spinner {
  width: 18px;
  height: 18px;
  border: 3px solid #44445c;
  border-top-color: var(--accent);
  border-radius: 50%;
  animation: spin 0.8s linear infinite;
}
@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}
ul {
  list-style: none;
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.game {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 8px;
}
.hint {
  color: var(--muted);
  font-size: 0.85rem;
}
.modal {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.6);
  display: grid;
  place-items: center;
  z-index: 30;
}
.modal .box {
  background: #12121f;
  border: 1px solid #333348;
  border-radius: 14px;
  padding: 20px;
  max-height: 80vh;
  overflow: auto;
  min-width: min(560px, 92vw);
  display: flex;
  flex-direction: column;
  gap: 12px;
}
table {
  border-collapse: collapse;
}
td {
  padding: 6px 8px;
  border-bottom: 1px solid #22222f;
}
td.win {
  color: #6fe36f;
}
td.loss {
  color: #ff6b6b;
}
@media (max-width: 800px) {
  main {
    grid-template-columns: 1fr;
  }
}
</style>
