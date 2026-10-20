<script setup lang="ts">
// Sammlung (Funktion `boosters`): gezogene Karten mit Anzahl, neue hervorgehoben, Aufwerten einzeln oder alles.
// Reiter je Set mit Fortschritt (gesammelte Versionen / ziehbare Versionen).
// „Neu“ bleibt während des Besuchs stehen und gilt beim Verlassen als gesehen.
import { computed, onMounted, onUnmounted, ref, watch } from 'vue'
import type { PullView } from '../protocol'
import { send } from '../services/connection'
import { useBoosterStore } from '../stores/boosters'
import { useLobbyStore } from '../stores/lobby'
import { useCardBackStore } from '../stores/cardbacks'
import { setLabel, setOrder } from '../sets'
import StatOverlay from '../components/StatOverlay.vue'
import { askConfirm } from '../utils/confirm'
import { useBackButton } from '../utils/backButton'
import { vZoomFit } from '../utils/zoomFit'
import { t, tp, tMaybe } from '../i18n'

const store = useBoosterStore()
const lobby = useLobbyStore()
const shop = useCardBackStore()

onMounted(() => {
  store.pulls = null
  send({ type: 'get_pulls' })
  send({ type: 'get_boosters' })
})
// nach dem Öffnen gleich die neuen Karten zeigen
watch(
  () => store.opened?.key,
  (key) => key && send({ type: 'get_pulls' }),
)

/** Ungeöffnete Packs: hier öffnen, ohne in den Shop zu müssen */
const unopened = computed(() => (store.packs ?? []).filter((p) => p.owned > 0))
function openPacks(id: string, count: number) {
  if (store.busy) return
  if (send({ type: 'open_boosters', id, count })) store.busy = true
}
function buyPacks() {
  store.showInShop = true
  shop.open = true
}
onUnmounted(() => send({ type: 'mark_pulls_seen' }))

const back = () => (lobby.page = 'main')
useBackButton(
  () => true,
  () => {
    back()
    return true
  },
)
// Funktion ausgeschaltet, während man hier ist
watch(
  () => store.enabled,
  (on) => !on && back(),
)

const rarityName = (version: string) => tMaybe(`boosters.rarity.${version}`, version)
const tier = (p: PullView) => (p.rarity >= 6 ? 3 : p.rarity >= 4 ? 2 : p.rarity >= 2 ? 1 : 0)

type Filter = 'all' | 'new' | 'upgrade'
const filter = ref<Filter>('all')
/** Darübergefahren: nicht mehr „neu“ (der Server merkt sich das beim Verlassen der Seite für alle) */
const looked = ref(new Set<number>())
const isNew = (p: PullView) => p.new && !looked.value.has(p.card.id)
function look(p: PullView) {
  if (p.new && !looked.value.has(p.card.id)) looked.value = new Set([...looked.value, p.card.id])
}
const canUpgrade = (p: PullView) => !!p.upgrade && p.count >= p.upgrade.cost
/** „Alle aufwerten“ lohnt sich: irgendwo mehr Kopien als Kosten (eine bleibt) */
const autoPossible = computed(() => (store.pulls ?? []).some((p) => p.upgrade && p.count - 1 >= p.upgrade.cost))

/** Set-Reiter: '' = alle */
const setTab = ref('')
const setOf = (p: PullView) => p.card.set ?? ''
/** Alle Sets mit Fortschritt: gesammelte Versionen / ziehbare Versionen */
const sets = computed(() => {
  const owned = new Map<string, number>()
  for (const p of store.pulls ?? []) owned.set(setOf(p), (owned.get(setOf(p)) ?? 0) + 1)
  const total = new Map(store.setTotals.map((s) => [s.set, s.total]))
  return [...new Set([...total.keys(), ...owned.keys()])]
    .sort((a, b) => setOrder(a) - setOrder(b))
    .map((set) => ({ set, title: setLabel(set), owned: owned.get(set) ?? 0, total: Math.max(total.get(set) ?? 0, owned.get(set) ?? 0) }))
})
// Set verschwunden (z.B. Karten-Repo geändert) → wieder alle
watch(sets, (list) => setTab.value && !list.some((s) => s.set === setTab.value) && (setTab.value = ''))

const shown = computed(() =>
  (store.pulls ?? []).filter(
    (p) =>
      (!setTab.value || setOf(p) === setTab.value) && (filter.value === 'all' || (filter.value === 'new' ? p.new : canUpgrade(p))),
  ),
)
/** Nach Set gruppiert wie im Deck-Editor; im Set: Name, dann Seltenheit */
const sections = computed(() => {
  const bySet = new Map<string, PullView[]>()
  for (const p of shown.value) {
    const key = p.card.set ?? ''
    bySet.set(key, [...(bySet.get(key) ?? []), p])
  }
  return [...bySet.entries()]
    .sort(([a], [b]) => setOrder(a) - setOrder(b))
    .map(([set, cards]) => ({
      set,
      title: setLabel(set),
      progress: sets.value.find((s) => s.set === set),
      cards: cards.sort((a, b) => a.card.name.localeCompare(b.card.name) || a.rarity - b.rarity),
    }))
})
const totals = computed(() => {
  const all = store.pulls ?? []
  return { kinds: all.length, cards: all.reduce((n, p) => n + p.count, 0), fresh: all.filter((p) => p.new).length }
})

async function upgrade(p: PullView) {
  if (!p.upgrade || store.busy) return
  // letzte Kopie(n): Version verschwindet aus der Sammlung
  if (p.count === p.upgrade.cost) {
    const ok = await askConfirm(
      t('collection.upgradeLast', { count: p.upgrade.cost, name: p.card.name, from: rarityName(p.version), to: rarityName(p.upgrade.version) }),
      { ok: t('collection.upgrade') },
    )
    if (!ok) return
  }
  if (send({ type: 'upgrade_card', card_id: Number(p.card.id) })) store.busy = true
}

async function autoUpgrade() {
  if (store.busy) return
  if (!(await askConfirm(t('collection.autoConfirm'), { ok: t('collection.auto') }))) return
  if (send({ type: 'auto_upgrade' })) store.busy = store.autoPending = true
}
</script>

<template>
  <div class="collection">
    <header>
      <h1>{{ t('collection.title') }}</h1>
      <button @click="back">{{ t('common.toLobby') }}</button>
    </header>

    <section class="packs-bar" :aria-label="t('collection.unopened')">
      <span class="label">{{ t('collection.unopened') }}</span>
      <template v-if="unopened.length">
        <span v-for="p in unopened" :key="p.id" class="pack">
          <strong>{{ p.name }}</strong> ×{{ p.owned }}
          <button class="primary small-btn" :disabled="store.busy" @click="openPacks(p.id, 1)">{{ t('boosters.openOne') }}</button>
          <button v-if="p.owned > 1" class="ghost small-btn" :disabled="store.busy" @click="openPacks(p.id, Math.min(p.owned, 100))">
            {{ t('boosters.openMany', { n: Math.min(p.owned, 100) }) }}
          </button>
        </span>
      </template>
      <span v-else-if="store.packs" class="muted">{{ t('collection.noPacks') }}</span>
      <button class="ghost small-btn buy" @click="buyPacks">{{ t('collection.buyPacks') }}</button>
    </section>

    <p v-if="store.pulls === null" class="muted">{{ t('common.loading') }}</p>
    <p v-else-if="!store.pulls.length" class="muted">{{ t('collection.empty') }}</p>
    <template v-else>
      <div class="bar">
        <span class="muted">
          {{ tp('collection.kinds', totals.kinds) }} · {{ tp('boosters.summaryCards', totals.cards) }}
          <template v-if="totals.fresh"> · {{ tp('boosters.summaryNew', totals.fresh) }}</template>
        </span>
        <div class="chips" role="tablist">
          <button
            v-for="f in ['all', 'new', 'upgrade'] as const"
            :key="f"
            role="tab"
            class="chip"
            :class="{ on: filter === f }"
            :aria-selected="filter === f"
            @click="filter = f"
          >
            {{ t(`collection.filter.${f}`) }}
          </button>
        </div>
        <button class="primary" :disabled="store.busy || !autoPossible" @click="autoUpgrade">{{ t('collection.auto') }}</button>
      </div>
      <div class="chips sets" role="tablist" :aria-label="t('collection.sets')">
        <button role="tab" class="chip" :class="{ on: !setTab }" :aria-selected="!setTab" @click="setTab = ''">
          {{ t('collection.allSets') }}
        </button>
        <button
          v-for="s in sets"
          :key="s.set"
          role="tab"
          class="chip"
          :class="{ on: setTab === s.set }"
          :aria-selected="setTab === s.set"
          :title="t('collection.progress', { owned: s.owned, total: s.total })"
          @click="setTab = s.set"
        >
          {{ s.title }} <span class="num">{{ s.owned }}/{{ s.total }}</span>
        </button>
      </div>
      <p class="muted small">{{ t('collection.hint') }}</p>

      <p v-if="!shown.length" class="muted">{{ t('common.empty') }}</p>
      <section v-for="s in sections" :key="s.set">
        <h3>
          {{ s.title }}
          <span v-if="s.progress" class="muted" :title="t('collection.progress', { owned: s.progress.owned, total: s.progress.total })">
            · {{ s.progress.owned }}/{{ s.progress.total }}
          </span>
        </h3>
        <div class="grid">
          <div v-for="p in s.cards" :key="p.card.id" class="tile" :class="[`tier-${tier(p)}`, { fresh: isNew(p) }]">
            <div v-zoom-fit class="pick" @mouseenter="look(p)" @focusin="look(p)">
              <img :src="p.card.image_url" :alt="p.card.name" loading="lazy" />
              <StatOverlay :card="p.card" />
              <span v-if="p.count > 1" class="count">×{{ p.count }}</span>
              <span v-if="isNew(p)" class="badge-new">{{ t('boosters.new') }}</span>
            </div>
            <div class="tile-name">{{ p.card.name }}</div>
            <div class="rarity" :class="`tier-${tier(p)}`">{{ rarityName(p.version) }}</div>
            <button
              v-if="p.upgrade"
              class="ghost up"
              :disabled="store.busy || !canUpgrade(p)"
              :title="t('collection.upgradeTitle', { count: p.upgrade.cost, to: rarityName(p.upgrade.version) })"
              @click="upgrade(p)"
            >
              ⬆ {{ p.count }}/{{ p.upgrade.cost }} → {{ rarityName(p.upgrade.version) }}
            </button>
            <span v-else class="muted small">{{ t('collection.top') }}</span>
          </div>
        </div>
      </section>
    </template>
  </div>
</template>

<style scoped>
.collection {
  max-width: 1200px;
  margin: 16px auto;
  padding: 18px;
  /* lesbar auch auf hellen eigenen Hintergründen */
  background: var(--panel-bg);
  border: 1px solid var(--line);
  display: flex;
  flex-direction: column;
  gap: 14px;
}
header {
  display: flex;
  justify-content: space-between;
  align-items: center;
}
h1 {
  font-size: 1.3rem;
}
.packs-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px 16px;
  padding: 10px 14px;
  border: 1px solid var(--line);
  background: var(--surface);
}
.packs-bar .pack {
  display: inline-flex;
  align-items: center;
  gap: 8px;
}
.packs-bar .buy {
  margin-left: auto;
}
.small-btn {
  font-size: 0.8rem;
  padding: 4px 10px;
}
.bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 12px;
}
.bar > .muted {
  flex: 1;
}
.chips {
  display: flex;
  gap: 6px;
}
.chips.sets {
  flex-wrap: wrap;
  margin-top: 10px;
}
.chips.sets .num {
  margin-left: 4px;
  opacity: 0.7;
  font-variant-numeric: tabular-nums;
}
section h3 {
  font-size: 0.95rem;
  margin: 8px 0;
}
.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(130px, 1fr));
  gap: 14px;
}
.tile {
  display: flex;
  flex-direction: column;
  gap: 3px;
}
.pick {
  position: relative;
  border: 2px solid transparent;
  border-radius: var(--card-radius, 8px);
  overflow: hidden;
  /* vergrößert deckend, auch solange das Bild lädt */
  background: var(--bg);
}
.pick img {
  width: 100%;
  display: block;
  aspect-ratio: 2 / 3;
  object-fit: contain;
}
.tile.tier-1 .pick {
  border-color: rgba(94, 231, 255, 0.45);
}
.tile.tier-2 .pick {
  border-color: rgba(255, 138, 216, 0.6);
}
.tile.tier-3 .pick {
  border-color: rgba(255, 209, 102, 0.8);
}
/* neu: leuchtet, bis man die Sammlung verlässt */
.tile.fresh .pick {
  border-color: var(--accent);
  box-shadow: 0 0 16px rgba(94, 231, 255, 0.55);
  animation: fresh 1.8s ease-in-out infinite;
}
@keyframes fresh {
  50% {
    box-shadow: 0 0 26px rgba(94, 231, 255, 0.85);
  }
}
.count {
  position: absolute;
  right: 4px;
  bottom: 4px;
  background: rgba(0, 0, 0, 0.78);
  font-weight: 700;
  padding: 0 6px;
  font-variant-numeric: tabular-nums;
}
/* unten links – oben stehen auf den Karten Name und Nummer */
.badge-new {
  position: absolute;
  left: 4px;
  bottom: 4px;
  font-size: 0.7rem;
  font-weight: 700;
  color: var(--accent-ink);
  background: var(--accent);
  padding: 0 6px;
}
.tile-name {
  font-weight: 600;
  font-size: 0.85rem;
}
.rarity {
  font-size: 0.75rem;
  color: var(--muted);
}
.rarity.tier-1 {
  color: var(--accent);
}
.rarity.tier-2 {
  color: #ff8ad8;
}
.rarity.tier-3 {
  color: #ffd166;
}
.up {
  font-size: 0.75rem;
  padding: 3px 6px;
  text-align: left;
}
/* Hover-Zoom wie im Deck-Editor (nur mit Maus): Karte wächst nach oben und liegt vorn */
@media (hover: hover) and (pointer: fine) {
  .tile {
    position: relative;
    z-index: 1;
    transition: z-index 220ms linear;
  }
  .tile .pick {
    transform-origin: 50% 100%;
    transition:
      transform 220ms var(--ease),
      box-shadow 220ms var(--ease);
  }
  .tile:has(.pick:hover) {
    z-index: 30;
    transition: z-index 0s;
  }
  .tile .pick:hover {
    transform: scale(var(--card-zoom, 1.6));
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.7);
  }
}
@media (prefers-reduced-motion: reduce) {
  .tile.fresh .pick {
    animation: none;
  }
}
</style>
