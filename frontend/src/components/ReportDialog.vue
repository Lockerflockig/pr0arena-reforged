<script setup lang="ts">
// Problem melden: Fehler, Spieler (unfaires Verhalten, Mehrfach-Accounts …) oder Sonstiges.
// Landet als Ticket in der Warteschlange des Dev-Panels.
import { computed, onUnmounted, ref, watch } from 'vue'
import { send } from '../services/connection'
import { useReportStore } from '../stores/report'
import { useGameStore } from '../stores/game'
import { useLobbyStore } from '../stores/lobby'
import { t, type Key } from '../i18n'
import { vFocusTrap } from '../utils/focusTrap'
import { useBackButton } from '../utils/backButton'
import type { TicketCategory } from '../generated/TicketCategory'
import type { TicketStatus } from '../generated/TicketStatus'
import { localeTag } from '../i18n'

const MIN = 10
const MAX = 2000

const report = useReportStore()
const game = useGameStore()
const lobby = useLobbyStore()

const categories: { id: TicketCategory; label: Key }[] = [
  { id: 'bug', label: 'report.catBug' },
  { id: 'player', label: 'report.catPlayer' },
  { id: 'other', label: 'report.catOther' },
]
const category = ref<TicketCategory>('bug')
const text = ref('')
const player = ref('')

watch(
  () => report.open,
  (open) => {
    if (!open) return
    category.value = 'bug'
    text.value = ''
    player.value = report.suggestedPlayer
  },
)
// „Meine Meldungen“: beim Öffnen des Reiters laden (und nach einer Bearbeitung durch einen Admin)
watch(
  () => [report.open, report.tab, report.mine === null] as const,
  ([open, tab, missing]) => {
    if (open && tab === 'mine' && missing) send({ type: 'get_my_reports' })
  },
)
function retryMine() {
  report.mineFailed = false
  send({ type: 'get_my_reports' })
}
const STATUS: Record<TicketStatus, Key> = { open: 'report.statusOpen', in_progress: 'report.statusInProgress', closed: 'report.statusClosed' }
const CATEGORY: Record<TicketCategory, Key> = { bug: 'report.catBug', player: 'report.catPlayer', other: 'report.catOther' }
function when(s: string) {
  const d = new Date(s.replace(' ', 'T') + 'Z')
  return isNaN(d.getTime()) ? s : d.toLocaleString(localeTag.value, { dateStyle: 'short', timeStyle: 'short' })
}

const length = computed(() => text.value.trim().length)
const canSend = computed(() => length.value >= MIN && length.value <= MAX && !report.busy)

function submit() {
  if (!canSend.value) return
  const screen = game.current ? 'game' : lobby.page === 'main' ? 'lobby' : lobby.page
  const sent = send({
    type: 'report',
    category: category.value,
    text: text.value.trim(),
    reported_player: category.value === 'player' && player.value.trim() ? player.value.trim() : null,
    context: { screen, user_agent: navigator.userAgent },
  })
  if (sent) report.busy = true
}

function close() {
  report.open = false
}
useBackButton(
  () => report.open,
  () => {
    close()
    return true
  },
)

function onKey(e: KeyboardEvent) {
  if (report.open && e.key === 'Escape') close()
}
window.addEventListener('keydown', onKey)
onUnmounted(() => window.removeEventListener('keydown', onKey))
</script>

<template>
  <div v-if="report.open" class="modal pop-in" @click.self="close">
    <div v-focus-trap class="box panel" role="dialog" aria-modal="true" :aria-label="t('report.title')">
      <h2>{{ t('report.title') }}</h2>

      <div class="seg" role="tablist">
        <button role="tab" class="chip" :class="{ on: report.tab === 'new' }" :aria-selected="report.tab === 'new'" @click="report.tab = 'new'">
          {{ t('report.tabNew') }}
        </button>
        <button role="tab" class="chip" :class="{ on: report.tab === 'mine' }" :aria-selected="report.tab === 'mine'" @click="report.tab = 'mine'">
          {{ t('report.tabMine') }}
        </button>
      </div>

      <template v-if="report.tab === 'mine'">
        <p v-if="report.mine === null && report.mineFailed" class="muted">
          {{ t('server.reports_load_failed') }}
          <button class="ghost" @click="retryMine">{{ t('common.retry') }}</button>
        </p>
        <p v-else-if="report.mine === null" class="muted">{{ t('common.loading') }}</p>
        <p v-else-if="report.mine.length === 0" class="muted">{{ t('report.none') }}</p>
        <ul v-else class="mine">
          <li v-for="r in report.mine" :key="r.id">
            <div class="mine-head">
              <strong>#{{ r.id }}</strong>
              <span class="muted">{{ t(CATEGORY[r.category]) }} · {{ when(r.created_at) }}</span>
              <span class="status" :class="r.status">{{ t(STATUS[r.status]) }}</span>
            </div>
            <p class="mine-text">{{ r.text }}</p>
            <p v-if="r.reply" class="reply"><span class="label">{{ t('report.reply') }}</span> {{ r.reply }}</p>
          </li>
        </ul>
        <div class="buttons">
          <button class="ghost" @click="close">{{ t('common.close') }}</button>
        </div>
      </template>

      <template v-else>
      <div class="seg" role="group" :aria-label="t('report.category')">
        <button
          v-for="c in categories"
          :key="c.id"
          class="chip"
          :class="{ on: category === c.id }"
          :aria-pressed="category === c.id"
          @click="category = c.id"
        >
          {{ t(c.label) }}
        </button>
      </div>

      <label v-if="category === 'player'" class="field">
        <span class="label">{{ t('report.player') }}</span>
        <input v-model="player" maxlength="40" :placeholder="t('report.playerPlaceholder')" />
      </label>

      <label class="field">
        <span class="label">
          {{ t('report.text') }}
          <span class="num muted" :class="{ warn: length > MAX }">{{ length }}/{{ MAX }}</span>
        </span>
        <textarea v-model="text" rows="6" :maxlength="MAX + 200" :placeholder="t(`report.placeholder_${category}` as Key)" autofocus />
      </label>
      <p class="muted note">{{ t('report.note') }}</p>

      <div class="buttons">
        <button class="ghost" @click="close">{{ t('common.cancel') }}</button>
        <button class="primary" :disabled="!canSend" @click="submit">{{ t('report.send') }}</button>
      </div>
      </template>
    </div>
  </div>
</template>

<style scoped>
.modal {
  position: fixed;
  inset: 0;
  z-index: 60;
  background: rgba(2, 3, 8, 0.6);
  backdrop-filter: blur(3px);
  display: grid;
  place-items: center;
}
.box {
  width: min(440px, 92vw);
  padding: 22px;
  display: flex;
  flex-direction: column;
  gap: 16px;
  background: rgba(10, 12, 22, 0.97);
}
h2 {
  font-size: 1.1rem;
  font-weight: 600;
}
.seg {
  display: flex;
  gap: 6px;
  flex-wrap: wrap;
}
.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.field .label {
  display: flex;
  justify-content: space-between;
}
textarea {
  resize: vertical;
  min-height: 110px;
  font: inherit;
}
.warn {
  color: var(--warn);
}
.note {
  font-size: 0.78rem;
}
.buttons {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
.mine {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 10px;
  max-height: 55vh;
  overflow-y: auto;
}
.mine li {
  border: 1px solid var(--line);
  padding: 10px 12px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.mine-head {
  display: flex;
  gap: 8px;
  align-items: baseline;
  flex-wrap: wrap;
  font-size: 0.85rem;
}
.status {
  margin-left: auto;
  font-size: 0.75rem;
  font-weight: 600;
  padding: 1px 8px;
  border: 1px solid var(--line-strong);
}
.status.open {
  color: var(--warn);
}
.status.in_progress {
  color: var(--accent);
}
.status.closed {
  color: var(--muted);
}
.mine-text {
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  font-size: 0.9rem;
  display: -webkit-box;
  -webkit-line-clamp: 3;
  line-clamp: 3;
  -webkit-box-orient: vertical;
  overflow: hidden;
}
.reply {
  font-size: 0.9rem;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  border-left: 2px solid var(--accent);
  padding-left: 8px;
}
.reply .label {
  color: var(--muted);
  font-size: 0.78rem;
}
</style>
