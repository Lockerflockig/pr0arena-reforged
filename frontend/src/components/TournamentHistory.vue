<script setup lang="ts">
// Beendete Turniere: Platzierungen, Preise, Turnierbaum zum Aufklappen.
import { useLobbyStore } from '../stores/lobby'
import { useSessionStore } from '../stores/session'
import type { TournamentView } from '../protocol'
import TournamentBracket from './TournamentBracket.vue'
import { modeName as modeLabel } from '../modes'
import { deckSource, tournamentFormat } from '../utils/tournament'
import { vFocusTrap } from '../utils/focusTrap'
import { useBackButton } from '../utils/backButton'
import { t } from '../i18n'

const lobby = useLobbyStore()
const session = useSessionStore()

const close = () => (lobby.tournamentHistoryOpen = false)
useBackButton(
  () => lobby.tournamentHistoryOpen,
  () => {
    close()
    return true
  },
)

const modeName = (id: string) => modeLabel(id, session.modes.find((m) => m.id === id)?.name)
const ranking = (x: TournamentView) => x.players.filter((p) => p.place).sort((a, b) => a.place! - b.place!)
/** SQLite speichert UTC ohne Zone */
const when = (at: string) => new Date(at.replace(' ', 'T') + 'Z').toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })
</script>

<template>
  <div v-if="lobby.tournamentHistoryOpen" class="modal pop-in" @click.self="close" @keydown.esc="close">
    <div v-focus-trap class="box panel" role="dialog" aria-modal="true" :aria-label="t('tournament.historyTitle')">
      <div class="head">
        <h2>{{ t('tournament.historyTitle') }}</h2>
        <button class="ghost" :aria-label="t('common.close')" @click="close">✕</button>
      </div>
      <p v-if="lobby.tournamentHistory && lobby.tournamentHistorySince" class="muted small since">
        {{ t('tournament.historySince', { date: when(lobby.tournamentHistorySince) }) }}
      </p>
      <p v-if="!lobby.tournamentHistory" class="muted">{{ t('common.loading') }}</p>
      <p v-else-if="!lobby.tournamentHistory.length" class="muted">{{ t('tournament.historyEmpty') }}</p>
      <ol v-else class="list">
        <li v-for="r in lobby.tournamentHistory" :key="r.tournament.id" class="entry">
          <div class="top">
            <strong>{{ r.tournament.name }}</strong>
            <span class="muted small">{{ when(r.finished_at) }}</span>
          </div>
          <div class="muted small">
            {{ modeName(r.tournament.rules) }} · {{ deckSource(r.tournament) }} · {{ tournamentFormat(r.tournament) }} · {{ t('tournament.pot', { n: r.tournament.pot }) }}
          </div>
          <ul class="ranking">
            <li v-for="p in ranking(r.tournament)" :key="p.user_id" :class="{ me: p.user_id === session.user?.id }">
              <span class="place">{{ p.place }}.</span> {{ p.name }}
              <span v-if="p.bot" class="bot-tag">{{ t('common.ai') }}</span>
              <span v-if="p.prize" class="prize">+{{ p.prize }}</span>
            </li>
          </ul>
          <details v-if="r.tournament.rounds.length">
            <summary class="small">{{ t('tournament.bracket') }}</summary>
            <TournamentBracket :tournament="r.tournament" :me="session.user?.id" />
          </details>
        </li>
      </ol>
    </div>
  </div>
</template>

<style scoped>
.modal {
  position: fixed;
  inset: 0;
  z-index: 75;
  background: rgba(2, 3, 8, 0.6);
  backdrop-filter: blur(3px);
  display: grid;
  place-items: center;
}
.box {
  width: min(680px, 94vw);
  max-height: 88vh;
  padding: 22px;
  display: flex;
  flex-direction: column;
  gap: 12px;
  background: rgba(10, 12, 22, 0.97);
}
.head {
  display: flex;
  justify-content: space-between;
  align-items: center;
}
h2 {
  font-size: 1.1rem;
  font-weight: 600;
}
.list {
  list-style: none;
  margin: 0;
  padding: 0;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.entry {
  border: 1px solid var(--line);
  border-radius: 10px;
  padding: 10px 12px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.top {
  display: flex;
  justify-content: space-between;
  gap: 8px;
  flex-wrap: wrap;
}
.ranking {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.ranking li {
  font-size: 0.85rem;
  padding: 2px 8px;
  border: 1px solid var(--line);
  border-radius: 999px;
}
.ranking li.me {
  border-color: var(--accent);
}
.place {
  font-weight: 700;
}
.prize {
  color: var(--accent);
  margin-left: 4px;
}
.bot-tag {
  font-size: 10px;
  color: var(--muted);
  margin-left: 4px;
}
summary {
  cursor: pointer;
  color: var(--muted);
}
details[open] summary {
  margin-bottom: 8px;
}
</style>
