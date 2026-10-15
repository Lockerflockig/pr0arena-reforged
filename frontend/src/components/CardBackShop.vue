<script setup lang="ts">
// Kartenrückseiten: eigene wählen, im Shop kaufen, Fortschritt zu Meilensteinen sehen.
// Besitz und Preise prüft der Server; hier wird nur angezeigt und angefragt.
import { onMounted, onUnmounted, watch } from 'vue'
import type { CardBackView } from '../protocol'
import { useCardBackStore } from '../stores/cardbacks'
import { useSessionStore } from '../stores/session'
import { send } from '../services/connection'
import { t, tp } from '../i18n'
import { modeName } from '../modes'
import { vFocusTrap } from '../utils/focusTrap'
import { askConfirm, pendingConfirm } from '../utils/confirm'

const store = useCardBackStore()
const session = useSessionStore()

watch(
  () => store.open,
  (open) => {
    if (open) send({ type: 'get_card_backs' })
  },
)

function close() {
  store.open = false
}
function onKey(e: KeyboardEvent) {
  // Esc schließt zuerst den Kauf-Dialog, nicht gleich den Shop
  if (e.key === 'Escape' && store.open && !pendingConfirm.value) close()
}
onMounted(() => window.addEventListener('keydown', onKey))
onUnmounted(() => window.removeEventListener('keydown', onKey))

const mode = (id: string) => modeName(id, session.modes.find((m) => m.id === id)?.name)

/** Wie man die Rückseite bekommt, in Worten */
function howTo(b: CardBackView): string {
  const u = b.unlock
  switch (u.kind) {
    case 'default':
      return t('cardbacks.default')
    case 'shop':
      return tp('cardbacks.price', u.price)
    case 'manual':
      return t('cardbacks.manual')
    case 'milestone': {
      if (u.metric === 'top_rank') return t('cardbacks.topRank')
      if (u.metric === 'win_streak') return tp('cardbacks.winStreak', u.count)
      const what = tp(u.metric === 'wins' ? 'cardbacks.wins' : 'cardbacks.games', u.count)
      const where = u.mode ? ' ' + t('cardbacks.inMode', { mode: mode(u.mode) }) : ''
      return what + where + (u.pvp_only ? ' ' + t('cardbacks.pvpOnly') : '')
    }
  }
}

function select(b: CardBackView) {
  if (b.selected || store.busy) return
  if (send({ type: 'select_card_back', id: b.id })) store.busy = true
}

async function buy(b: CardBackView) {
  if (b.unlock.kind !== 'shop' || store.busy) return
  if (!(await askConfirm(t('cardbacks.buyConfirm', { name: b.name, price: b.unlock.price }), { ok: t('cardbacks.buy') }))) return
  if (send({ type: 'buy_card_back', id: b.id })) store.busy = true
}

const price = (b: CardBackView) => (b.unlock.kind === 'shop' ? b.unlock.price : 0)
</script>

<template>
  <div v-if="store.open" class="modal pop-in" @click.self="close">
    <div v-focus-trap class="box panel" role="dialog" aria-modal="true" :aria-label="t('cardbacks.title')">
      <div class="box-head">
        <h2>{{ t('cardbacks.title') }}</h2>
        <span class="coins" :title="t('cardbacks.coins')">🪙 {{ store.coins }}</span>
        <button class="ghost" :aria-label="t('common.close')" @click="close">✕</button>
      </div>
      <p v-if="store.rules" class="muted small">
        {{ t('cardbacks.earn', { game: store.rules.per_game, win: store.rules.per_win, rounds: store.rules.min_rounds }) }}
      </p>
      <p v-if="store.backs === null" class="muted">{{ t('common.loading') }}</p>
      <ul v-else class="grid">
        <li v-for="b in store.backs" :key="b.id" :class="{ locked: !b.owned, selected: b.selected }">
          <button
            class="pick"
            :disabled="!b.owned || store.busy"
            :aria-pressed="b.selected"
            :aria-label="b.owned ? t('cardbacks.choose', { name: b.name }) : b.name"
            @click="select(b)"
          >
            <img :src="b.image" alt="" loading="lazy" />
            <span v-if="!b.owned" class="lock" aria-hidden="true">🔒</span>
            <span v-if="b.selected" class="badge">{{ t('cardbacks.selected') }}</span>
          </button>
          <div class="name">{{ b.name }}</div>
          <div v-if="!b.owned" class="how muted small">{{ howTo(b) }}</div>
          <div v-if="b.progress" class="progress" role="progressbar" :aria-valuenow="b.progress.current" :aria-valuemax="b.progress.target">
            <span :style="{ width: (100 * b.progress.current) / b.progress.target + '%' }" />
            <em>{{ b.progress.current }} / {{ b.progress.target }}</em>
          </div>
          <button
            v-if="!b.owned && b.unlock.kind === 'shop'"
            class="primary buy"
            :disabled="store.busy || store.coins < price(b)"
            @click="buy(b)"
          >
            {{ t('cardbacks.buy') }} · 🪙 {{ price(b) }}
          </button>
        </li>
      </ul>
      <p class="muted small">{{ t('cardbacks.hint') }}</p>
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
  width: min(760px, 94vw);
  max-height: 90vh;
  overflow-y: auto;
  padding: 22px;
  display: flex;
  flex-direction: column;
  gap: 14px;
  background: rgba(10, 12, 22, 0.97);
}
.box-head {
  display: flex;
  align-items: center;
  gap: 12px;
}
.box-head h2 {
  font-size: 1.1rem;
  font-weight: 600;
  flex: 1;
}
.coins {
  font-variant-numeric: tabular-nums;
  font-weight: 600;
}
.grid {
  list-style: none;
  padding: 0;
  margin: 0;
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(130px, 1fr));
  gap: 16px;
}
li {
  display: flex;
  flex-direction: column;
  gap: 6px;
  align-items: stretch;
}
.pick {
  position: relative;
  padding: 0;
  border: 2px solid transparent;
  background: none;
  aspect-ratio: 2 / 3;
  border-radius: 8px;
  overflow: hidden;
}
.pick:not(:disabled):hover {
  border-color: var(--line-strong);
}
.selected .pick {
  border-color: var(--accent);
  box-shadow: var(--accent-shadow);
}
.pick:disabled {
  opacity: 1;
  cursor: default;
}
.pick img {
  width: 100%;
  height: 100%;
  object-fit: contain;
  display: block;
}
.locked .pick img {
  filter: grayscale(0.85) brightness(0.55);
}
.lock {
  position: absolute;
  inset: 0;
  display: grid;
  place-items: center;
  font-size: 1.6rem;
}
.badge {
  position: absolute;
  left: 50%;
  bottom: 8px;
  transform: translateX(-50%);
  background: var(--accent);
  color: var(--accent-ink);
  font-size: 0.75rem;
  font-weight: 600;
  padding: 1px 8px;
  white-space: nowrap;
}
.name {
  font-weight: 600;
  font-size: 0.9rem;
}
.progress {
  position: relative;
  height: 18px;
  display: flex;
  align-items: center;
  background: var(--line);
  overflow: hidden;
}
.progress span {
  position: absolute;
  inset: 0 auto 0 0;
  background: var(--accent-soft);
  border-right: 2px solid var(--accent);
}
.progress em {
  position: relative;
  font-style: normal;
  font-size: 0.72rem;
  padding-left: 6px;
  font-variant-numeric: tabular-nums;
}
.buy {
  font-size: 0.85rem;
  padding: 4px 8px;
}
</style>
