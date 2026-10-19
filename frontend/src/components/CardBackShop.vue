<script setup lang="ts">
// Shop nach Kategorie (Kartenrückseiten, Hintergründe): kaufen („Shop“) und Fortschritt zu Meilensteinen
// sehen („Erspielbar“). Rückseiten werden pro Deck im Deck-Editor gewählt, Hintergründe hier.
// Besitz und Preise prüft der Server.
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import type { CardBackView, ItemKind } from '../protocol'
import { useCardBackStore } from '../stores/cardbacks'
import { useSessionStore } from '../stores/session'
import { send } from '../services/connection'
import { t, tp, type Key } from '../i18n'
import { modeName } from '../modes'
import { vFocusTrap } from '../utils/focusTrap'
import { useBackButton } from '../utils/backButton'
import { askConfirm, pendingConfirm } from '../utils/confirm'
import { useBoosterStore } from '../stores/boosters'
import BoosterShop from './BoosterShop.vue'

const store = useCardBackStore()
const boosters = useBoosterStore()
const session = useSessionStore()

type Tab = 'shop' | 'earn'
const tab = ref<Tab>('shop')
/** `booster`: Booster-Packs (nur mit Funktion `boosters`) */
const category = ref<ItemKind | 'booster'>('card_back')
const categories = computed<{ kind: ItemKind | 'booster'; label: Key }[]>(() => [
  { kind: 'card_back', label: 'cardbacks.catBacks' },
  { kind: 'background', label: 'cardbacks.catBackgrounds' },
  { kind: 'emote', label: 'cardbacks.catEmotes' },
  ...(boosters.enabled ? [{ kind: 'booster' as const, label: 'boosters.cat' as Key }] : []),
])
// Funktion ausgeschaltet, während die Kategorie offen ist
watch(
  () => boosters.enabled,
  (on) => {
    if (!on && category.value === 'booster') category.value = 'card_back'
  },
)
watch(
  () => store.open,
  (open) => {
    if (open) send({ type: 'get_card_backs' })
    if (open && boosters.showInShop) category.value = 'booster'
    boosters.showInShop = false
  },
)
const list = computed(() =>
  (store.backs ?? []).filter(
    (b) =>
      b.kind === category.value &&
      (tab.value === 'shop' ? b.unlock.kind === 'shop' : b.unlock.kind === 'milestone' || b.unlock.kind === 'manual'),
  ),
)

function close() {
  store.open = false
}
useBackButton(
  () => store.open,
  () => {
    close()
    return true
  },
)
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

async function buy(b: CardBackView) {
  if (b.unlock.kind !== 'shop' || store.busy) return
  if (!(await askConfirm(t('cardbacks.buyConfirm', { name: b.name, price: b.unlock.price }), { ok: t('cardbacks.buy') }))) return
  if (send({ type: 'buy_card_back', id: b.id })) store.busy = true
}

const price = (b: CardBackView) => (b.unlock.kind === 'shop' ? b.unlock.price : 0)

/** Hintergrund wählen; `null` = wieder der aus „Assets“ */
function useBackground(id: string | null) {
  if (store.busy || (store.background?.id ?? null) === id) return
  if (send({ type: 'set_background', id })) store.busy = true
}
const activeBackground = computed(() => (store.backs ?? []).find((b) => b.id === store.background?.id) ?? null)
</script>

<template>
  <div v-if="store.open" class="modal pop-in" @click.self="close">
    <div v-focus-trap class="box panel" role="dialog" aria-modal="true" :aria-label="t('cardbacks.title')">
      <div class="box-head">
        <h2>{{ t('cardbacks.title') }}</h2>
        <span class="coins" :title="t('cardbacks.coins')">🌑 {{ store.coins }}</span>
        <button class="ghost" :aria-label="t('common.close')" @click="close">✕</button>
      </div>
      <div class="tabs categories" role="tablist" :aria-label="t('cardbacks.categories')">
        <button
          v-for="c in categories"
          :key="c.kind"
          role="tab"
          class="chip"
          :class="{ on: category === c.kind }"
          :aria-selected="category === c.kind"
          @click="category = c.kind"
        >
          {{ t(c.label) }}
        </button>
      </div>
      <BoosterShop v-if="category === 'booster'" />
      <template v-else>
      <div class="tabs" role="tablist">
        <button role="tab" class="chip" :class="{ on: tab === 'shop' }" :aria-selected="tab === 'shop'" @click="tab = 'shop'">
          {{ t('cardbacks.tabShop') }}
        </button>
        <button role="tab" class="chip" :class="{ on: tab === 'earn' }" :aria-selected="tab === 'earn'" @click="tab = 'earn'">
          {{ t('cardbacks.tabEarn') }}
        </button>
      </div>
      <p v-if="store.rules && tab === 'shop'" class="muted small">
        {{ t('cardbacks.earn', { game: store.rules.per_game, win: store.rules.per_win, rounds: store.rules.min_rounds }) }}
      </p>
      <p v-if="category === 'background'" class="current small">
        <span>{{ t('cardbacks.bgCurrent', { name: activeBackground?.name ?? t('cardbacks.bgNone') }) }}</span>
        <button v-if="store.background" class="ghost" :disabled="store.busy" @click="useBackground(null)">{{ t('cardbacks.bgReset') }}</button>
      </p>
      <p v-if="store.backs === null" class="muted">{{ t('common.loading') }}</p>
      <p v-else-if="list.length === 0" class="muted">{{ t('common.empty') }}</p>
      <ul v-else class="grid" :class="{ wide: category === 'background', square: category === 'emote' }" role="tabpanel">
        <li v-for="b in list" :key="b.id" :class="{ locked: !b.owned }">
          <div class="pick">
            <img :src="b.image" alt="" loading="lazy" />
            <span v-if="!b.owned" class="lock" aria-hidden="true">🔒</span>
            <span v-else class="badge">{{ t('cardbacks.owned') }}</span>
          </div>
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
            {{ t('cardbacks.buy') }} · 🌑 {{ price(b) }}
          </button>
          <button
            v-else-if="b.owned && b.kind === 'background'"
            class="buy"
            :class="store.background?.id === b.id ? 'ghost' : 'primary'"
            :disabled="store.busy || store.background?.id === b.id"
            @click="useBackground(b.id)"
          >
            {{ store.background?.id === b.id ? t('cardbacks.bgActive') : t('cardbacks.bgUse') }}
          </button>
        </li>
      </ul>
      <p class="muted small">
        {{ t(category === 'background' ? 'cardbacks.bgHint' : category === 'emote' ? 'cardbacks.emoteHint' : 'cardbacks.hint') }}
      </p>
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
.tabs {
  display: flex;
  gap: 8px;
}
.wide {
  grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
}
.wide .pick {
  aspect-ratio: 16 / 9;
}
.wide .pick img {
  object-fit: cover;
}
.square {
  grid-template-columns: repeat(auto-fill, minmax(96px, 1fr));
}
.square .pick {
  aspect-ratio: 1;
}
.current {
  display: flex;
  align-items: center;
  gap: 10px;
  margin: 0;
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
  /* unten bündig, auch wenn Name oder Bedingung zweizeilig sind */
  margin-top: auto;
}
</style>
