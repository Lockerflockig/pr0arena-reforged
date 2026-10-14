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
import type { TicketCategory } from '../generated/TicketCategory'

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

const length = computed(() => text.value.trim().length)
const canSend = computed(() => length.value >= MIN && length.value <= MAX && !report.busy)

function submit() {
  if (!canSend.value) return
  const screen = game.current ? 'game' : lobby.page === 'decks' ? 'decks' : 'lobby'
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
</style>
