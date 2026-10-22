<script setup lang="ts">
import { computed, onMounted, onUnmounted, reactive, ref } from 'vue'
import type { OwnedCard } from '../protocol'
import { send } from '../services/connection'
import { MAX_NAME_CHARS, deckRuleText, useDeckStore } from '../stores/decks'
import { useLobbyStore } from '../stores/lobby'
import { useSessionStore } from '../stores/session'
import { setLabel, setOrder } from '../sets'
import StatOverlay from '../components/StatOverlay.vue'
import { t, tp } from '../i18n'
import { askConfirm } from '../utils/confirm'
import { vFocusTrap } from '../utils/focusTrap'
import { useBackButton } from '../utils/backButton'
import { vZoomFit } from '../utils/zoomFit'
import { useCardBackStore } from '../stores/cardbacks'

const session = useSessionStore()
const lobby = useLobbyStore()
const deck = useDeckStore()
const cardBacks = useCardBackStore()

const filter = ref('')
/** Werte-Overlay erst für geladene (sichtbare) Bilder – das Overlay lädt das Bild für die Farbprobe erneut */
const loaded = reactive(new Set<string>())
/** Set-Filter: '' = alle */
const setFilter = ref('')
const sortBy = ref<'name' | 'set'>('set')

/** Touch-Geräte: Antippen öffnet die Karte groß (ohne Hover sind die Werte zu klein zum Lesen) */
const touch = typeof matchMedia === 'function' && matchMedia('(hover: none), (pointer: coarse)').matches
/** Groß geöffnete Karte (Basiskarte) */
const detailId = ref<number | null>(null)
const detail = computed(() => (detailId.value === null ? null : (groups.value.find((g) => g.baseId === detailId.value) ?? null)))

function onTileClick(g: Group) {
  if (touch) detailId.value = g.baseId
  else deck.toggle(shown(g))
}

function toggleFromDetail() {
  const g = detail.value
  if (!g) return
  deck.toggle(shown(g))
  detailId.value = null
}

function onKey(e: KeyboardEvent) {
  if (e.key === 'Escape' && detailId.value !== null) detailId.value = null
}
window.addEventListener('keydown', onKey)
onUnmounted(() => window.removeEventListener('keydown', onKey))

onMounted(() => {
  // bei jedem Öffnen neu: Kartenwerte können sich im Dev-Panel geändert haben (bis dahin bleibt die alte Liste stehen)
  send({ type: 'get_collection' })
  send({ type: 'get_card_backs' })
  // aus der Lobby („Deck bearbeiten“): dieses Deck öffnen
  const wanted = lobby.editDeckId
  lobby.editDeckId = null
  if (wanted !== null && wanted !== deck.deckId && !deck.dirty) {
    deck.busy = true
    // Der Server drosselt teure Anfragen (EXPENSIVE_COOLDOWN_MS, Standard 800 ms) – direkt nach
    // get_collection käme sonst „Bitte kurz warten“
    openTimer = setTimeout(() => send({ type: 'get_deck', deck_id: wanted }), 1000)
  } else if (deck.deckId === null && !deck.dirty) deck.startNew()
})
let openTimer: ReturnType<typeof setTimeout> | undefined
onUnmounted(() => clearTimeout(openTimer))

/** „Im Deck“ aus dem Blick (beim Scrollen durch die Sammlung) → unten eine Leiste mit dem Deck */
const inDeckEl = ref<HTMLElement | null>(null)
const inDeckVisible = ref(true)
let inDeckObserver: IntersectionObserver | null = null
onMounted(() => {
  if (typeof IntersectionObserver !== 'function' || !inDeckEl.value) return
  inDeckObserver = new IntersectionObserver(([e]) => (inDeckVisible.value = !!e?.isIntersecting))
  inDeckObserver.observe(inDeckEl.value)
})
onUnmounted(() => inDeckObserver?.disconnect())

const ruleText = computed(() => deckRuleText(session.deckRules))

/** Sammlung gruppiert nach Basiskarte – jede Basiskarte darf nur einmal ins Deck */
interface Group {
  baseId: number
  name: string
  set: string | null
  /** Set oder Karte ausgeschaltet → kann nicht ins Deck */
  off: boolean
  /** nur diese Karte ist aus (nicht das ganze Set) */
  cardOff: boolean
  variants: OwnedCard[]
  /** Variante, die im Deck ist (falls) */
  chosen: OwnedCard | null
}

/** Alle Sets der Sammlung (für den Filter) */
const sets = computed(() =>
  [...new Set((deck.collection ?? []).map((c) => c.set ?? ''))].sort((a, b) => setOrder(a) - setOrder(b)),
)

const groups = computed<Group[]>(() => {
  const map = new Map<number, OwnedCard[]>()
  for (const c of deck.collection ?? []) {
    map.set(c.base_card_id, [...(map.get(c.base_card_id) ?? []), c])
  }
  const q = filter.value.trim().toLowerCase()
  const byName = (a: Group, b: Group) => a.name.localeCompare(b.name, 'de')
  return [...map.entries()]
    .map(([baseId, variants]) => ({
      baseId,
      name: variants[0]!.name,
      set: variants[0]!.set,
      off: deck.isDisabled(variants[0]!),
      cardOff: !deck.isSetOff(variants[0]!) && deck.isDisabled(variants[0]!),
      variants,
      chosen: deck.cards.find((c) => c.base_card_id === baseId) ?? null,
    }))
    .filter((g) => !q || g.name.toLowerCase().includes(q))
    .filter((g) => !setFilter.value || (g.set ?? '') === setFilter.value)
    .sort(sortBy.value === 'set' ? (a, b) => setOrder(a.set) - setOrder(b.set) || byName(a, b) : byName)
})

/** Bei Sortierung nach Set: Abschnitte mit Überschrift, sonst ein Abschnitt */
const sections = computed(() => {
  if (sortBy.value !== 'set') return [{ key: 'alle', title: '', off: false, groups: groups.value }]
  const out: { key: string; title: string; off: boolean; groups: Group[] }[] = []
  for (const g of groups.value) {
    const key = g.set ?? ''
    let s = out[out.length - 1]
    if (!s || s.key !== key) {
      s = { key, title: setLabel(g.set), off: !!g.set && deck.disabledSets.has(g.set), groups: [] }
      out.push(s)
    }
    s.groups.push(g)
  }
  return out
})

/** Pro Gruppe gemerkte Variante, solange sie noch nicht im Deck ist */
const pickedVariant = ref<Record<number, number>>({})
function shown(g: Group): OwnedCard {
  const id = g.chosen?.id ?? pickedVariant.value[g.baseId]
  return g.variants.find((v) => v.id === id) ?? g.variants[0]!
}
function variantLabel(c: OwnedCard, i: number) {
  return c.variant || t('editor.variantN', { n: i + 1 })
}
function chooseVariant(g: Group, id: number) {
  pickedVariant.value = { ...pickedVariant.value, [g.baseId]: id }
  const card = g.variants.find((v) => v.id === id)
  // Ist die Karte schon im Deck, Variante direkt tauschen
  if (card && g.chosen && g.chosen.id !== id) deck.toggle(card)
}

async function leaveAllowed(): Promise<boolean> {
  return !deck.dirty || (await askConfirm(t('editor.discardChanges'), { ok: t('editor.discard'), danger: true }))
}

/** Rückseite des geöffneten Decks */
const currentBack = computed(() => (deck.deckId === null ? null : cardBacks.backFor(deck.deckId)))
function pickBack(id: string) {
  if (deck.deckId === null || cardBacks.busy || currentBack.value?.id === id) return
  if (send({ type: 'set_deck_card_back', deck_id: deck.deckId, id })) cardBacks.busy = true
}

async function openDeck(id: number) {
  if (id === deck.deckId || !(await leaveAllowed())) return
  deck.busy = true
  send({ type: 'get_deck', deck_id: id })
}

async function newDeck() {
  if (!(await leaveAllowed())) return
  deck.startNew()
}

function save() {
  if (deck.problem || deck.busy) return
  deck.busy = true
  send({ type: 'save_deck', deck_id: deck.deckId, name: deck.name.trim(), card_ids: deck.cardIds })
}

async function remove() {
  if (deck.deckId === null) return
  const ok = await askConfirm(t('editor.deleteConfirm', { name: deck.name.trim() || '–' }), { ok: t('common.delete'), danger: true })
  if (!ok || deck.deckId === null) return
  deck.busy = true
  send({ type: 'delete_deck', deck_id: deck.deckId })
}

/** Zur Lobby; `false` = bleibt (ungespeicherte Änderungen nicht verworfen) */
async function back(): Promise<boolean> {
  if (!(await leaveAllowed())) return false
  deck.startNew()
  lobby.page = 'main'
  return true
}
// Zurück-Taste: zuerst die groß geöffnete Karte schließen, dann zur Lobby
useBackButton(() => true, back)
useBackButton(
  () => detailId.value !== null,
  () => {
    detailId.value = null
    return true
  },
)
</script>

<template>
  <div class="editor">
    <header>
      <h1>{{ t('editor.title') }}</h1>
      <button class="ghost" @click="back">{{ t('common.toLobby') }}</button>
    </header>

    <div class="layout">
      <aside>
        <button class="primary new" @click="newDeck">{{ t('editor.newDeck') }}</button>
        <ul>
          <li v-for="d in session.decks" :key="d.id">
            <button class="deck" :class="{ active: d.id === deck.deckId }" @click="openDeck(d.id)">{{ d.name }}</button>
          </li>
        </ul>
      </aside>

      <main>
        <section class="head">
          <input
            v-model="deck.name"
            class="name"
            :maxlength="MAX_NAME_CHARS"
            :placeholder="t('editor.namePlaceholder')"
            :aria-label="t('editor.namePlaceholder')"
          />
          <div class="actions">
            <span class="hint" :class="{ warn: deck.sizeProblem && deck.cardIds.length > 0 }">
              {{ tp('editor.cardCount', deck.cardIds.length) }}<template v-if="ruleText"> · {{ ruleText }}</template>
            </span>
            <span v-if="(deck.dirty || deck.disabledCount || (deck.deckId !== null && deck.sizeProblem)) && deck.problem" class="hint warn">{{ deck.problem }}</span>
            <button class="primary" :disabled="!deck.dirty || !!deck.problem || deck.busy" @click="save">{{ t('common.save') }}</button>
            <template v-if="deck.deckId !== null">
              <button class="danger" :disabled="deck.busy" @click="remove">{{ t('common.delete') }}</button>
            </template>
          </div>
        </section>

        <section v-if="cardBacks.backs" class="backs">
          <h2>{{ t('cardbacks.pickTitle') }}</h2>
          <p v-if="deck.deckId === null" class="hint">{{ t('cardbacks.saveFirst') }}</p>
          <template v-else>
            <div class="back-row">
              <button
                v-for="b in cardBacks.owned"
                :key="b.id"
                class="back-pick"
                :class="{ on: currentBack?.id === b.id }"
                :aria-pressed="currentBack?.id === b.id"
                :aria-label="t('cardbacks.choose', { name: b.name })"
                :title="b.name"
                :disabled="cardBacks.busy"
                @click="pickBack(b.id)"
              >
                <img :src="b.image" alt="" loading="lazy" />
                <span v-if="currentBack?.id === b.id" class="back-check" aria-hidden="true">✓</span>
              </button>
              <button class="ghost link-accent" @click="cardBacks.open = true">{{ t('cardbacks.more') }}</button>
            </div>
            <p class="hint">{{ currentBack?.name }} · {{ t('cardbacks.pickHint') }}</p>
          </template>
        </section>

        <section ref="inDeckEl">
          <h2>{{ t('editor.inDeck') }}</h2>
          <p v-if="deck.cards.length === 0" class="hint">{{ t('editor.emptyHint') }}</p>
          <div class="strip">
            <button
              v-for="c in deck.cards"
              :key="c.id"
              class="mini"
              :class="{ off: deck.isDisabled(c) }"
              :title="deck.isDisabled(c) ? t('editor.removeDisabled', { card: c.name }) : t('editor.remove', { card: c.name })"
              @click="deck.remove(c.id)"
            >
              <img :src="c.image_url" :alt="c.name" />
              <span>{{ c.name }}</span>
            </button>
          </div>
        </section>

        <section>
          <div class="collection-head">
            <h2>{{ t('editor.collection') }}</h2>
            <div class="tools">
              <input v-model="filter" class="filter" :placeholder="t('editor.search')" :aria-label="t('editor.searchLabel')" />
              <select v-model="setFilter" :aria-label="t('editor.setFilter')">
                <option value="">{{ t('editor.allSets') }}</option>
                <option v-for="s in sets" :key="s" :value="s">
                  {{ setLabel(s) }}{{ deck.disabledSets.has(s) ? t('editor.setOff') : '' }}
                </option>
              </select>
              <select v-model="sortBy" :aria-label="t('editor.sort')">
                <option value="set">{{ t('editor.sortSet') }}</option>
                <option value="name">{{ t('editor.sortName') }}</option>
              </select>
            </div>
          </div>
          <p v-if="deck.collection === null" class="hint">
            {{ t('editor.loading') }}
            <button class="ghost" @click="send({ type: 'get_collection' })">{{ t('editor.retry') }}</button>
          </p>
          <p v-else-if="groups.length === 0" class="hint">{{ t('common.empty') }}</p>
          <div v-for="s in sections" :key="s.key" class="set-section">
            <h3 v-if="s.title" class="set-title">
              {{ s.title }} <span class="hint">· {{ s.groups.length }}</span>
              <span v-if="s.off" class="hint warn">· {{ t('editor.disabled') }}</span>
            </h3>
            <div class="grid">
              <div v-for="g in s.groups" :key="g.baseId" class="tile" :class="{ in: !!g.chosen, off: g.off }">
                <button
                  v-zoom-fit
                  class="pick"
                  :aria-pressed="!!g.chosen"
                  :disabled="!touch && g.off && !g.chosen"
                  :title="g.off ? t(g.cardOff ? 'editor.cardDisabled' : 'editor.setDisabled') : undefined"
                  @click="onTileClick(g)"
                >
                  <img :src="shown(g).image_url" :alt="g.name" loading="lazy" @load="loaded.add(shown(g).image_url)" />
                  <StatOverlay v-if="loaded.has(shown(g).image_url)" :card="shown(g)" />
                  <span class="badge" v-if="g.chosen">✓</span>
                </button>
                <div class="tile-name">{{ g.name }}</div>
                <!-- Touch: Edition wählt man in der großen Ansicht (Tippen auf die Karte) -->
                <select
                  v-if="g.variants.length > 1 && !touch"
                  :value="shown(g).id"
                  :aria-label="t('editor.variant')"
                  @change="chooseVariant(g, Number(($event.target as HTMLSelectElement).value))"
                >
                  <option v-for="(v, i) in g.variants" :key="v.id" :value="v.id">{{ variantLabel(v, i) }}</option>
                </select>
              </div>
            </div>
          </div>
        </section>
      </main>
    </div>

    <!-- Deck beim Scrollen durch die Sammlung: Anzahl, Karten (Klick nimmt raus), Speichern -->
    <div v-if="!inDeckVisible" class="deck-dock panel" role="region" :aria-label="t('editor.inDeck')">
      <span class="hint" :class="{ warn: deck.sizeProblem && deck.cardIds.length > 0 }">
        {{ tp('editor.cardCount', deck.cardIds.length) }}<template v-if="ruleText"> · {{ ruleText }}</template>
      </span>
      <div class="dock-strip">
        <button
          v-for="c in deck.cards"
          :key="c.id"
          class="dock-mini"
          :class="{ off: deck.isDisabled(c) }"
          :title="t('editor.remove', { card: c.name })"
          :aria-label="t('editor.remove', { card: c.name })"
          @click="deck.remove(c.id)"
        >
          <img :src="c.image_url" alt="" />
        </button>
      </div>
      <button class="primary" :disabled="!deck.dirty || !!deck.problem || deck.busy" @click="save">{{ t('common.save') }}</button>
    </div>

    <!-- Touch: Karte groß, darunter Edition und Ins Deck / Aus dem Deck -->
    <div v-if="detail" class="detail-modal pop-in" @click.self="detailId = null">
      <div v-focus-trap class="detail panel" role="dialog" aria-modal="true" :aria-label="detail.name">
        <div class="detail-card">
          <img :src="shown(detail).image_url" :alt="detail.name" />
          <StatOverlay :card="shown(detail)" />
        </div>
        <div class="detail-name">
          {{ detail.name }} <span class="hint">· {{ setLabel(detail.set) }}</span>
        </div>
        <div v-if="detail.variants.length > 1" class="editions" role="group" :aria-label="t('editor.edition')">
          <span class="hint">{{ t('editor.edition') }}</span>
          <button
            v-for="(v, i) in detail.variants"
            :key="v.id"
            class="chip"
            :class="{ on: shown(detail).id === v.id }"
            :aria-pressed="shown(detail).id === v.id"
            @click="chooseVariant(detail, v.id)"
          >
            {{ variantLabel(v, i) }}
          </button>
        </div>
        <p v-if="detail.off && !detail.chosen" class="hint warn">{{ t(detail.cardOff ? 'editor.cardDisabled' : 'editor.setDisabled') }}</p>
        <div class="detail-buttons">
          <button class="ghost" @click="detailId = null">{{ t('common.back') }}</button>
          <button
            :class="detail.chosen ? 'danger' : 'primary'"
            :disabled="detail.off && !detail.chosen"
            @click="toggleFromDetail"
          >
            {{ detail.chosen ? t('editor.removeFromDeck') : t('editor.addToDeck') }}
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.back-row {
  display: flex;
  gap: 10px;
  flex-wrap: wrap;
  align-items: center;
  margin-bottom: 6px;
}
.back-pick {
  position: relative;
  padding: 0;
  width: 60px;
  aspect-ratio: 2 / 3;
  border: 2px solid transparent;
  background: none;
  border-radius: 6px;
  overflow: hidden;
}
.back-pick:not(:disabled):hover {
  border-color: var(--line-strong);
}
.back-pick.on {
  border-color: var(--accent);
}
.back-check {
  position: absolute;
  right: 3px;
  bottom: 3px;
  width: 18px;
  height: 18px;
  display: grid;
  place-items: center;
  font-size: 0.75rem;
  font-weight: 700;
  background: var(--accent);
  color: var(--accent-ink);
}
.back-pick:disabled {
  opacity: 1;
}
.back-pick img {
  width: 100%;
  height: 100%;
  object-fit: contain;
  display: block;
}
.editor {
  max-width: 1200px;
  margin: 0 auto;
  /* unten Platz für die Deck-Leiste */
  padding: 24px 16px 96px;
}
header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  margin-bottom: 20px;
}
.layout {
  display: grid;
  grid-template-columns: 240px 1fr;
  gap: 20px;
}
aside,
section {
  background: var(--panel-bg);
  border: 1px solid var(--line);
  backdrop-filter: blur(10px);
  border-radius: var(--radius);
  padding: 16px;
}
aside {
  align-self: start;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
aside ul {
  list-style: none;
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.deck {
  width: 100%;
  text-align: left;
  background: transparent;
  border-color: transparent;
}
.deck.active {
  border-color: var(--accent);
  background: var(--accent-soft);
}
main {
  display: flex;
  flex-direction: column;
  gap: 16px;
}
h2 {
  font-size: 0.85rem;
  text-transform: uppercase;
  letter-spacing: 0.06em;
  color: var(--muted);
  margin-bottom: 10px;
}
.head {
  display: flex;
  gap: 12px;
  align-items: center;
  flex-wrap: wrap;
}
input {
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  background: rgba(0, 0, 0, 0.35);
  color: inherit;
  border: 1px solid var(--line);
  font: inherit;
}
.name {
  flex: 1;
  min-width: 220px;
  font-size: 1.1rem;
}
.actions {
  display: flex;
  gap: 8px;
  align-items: center;
}
.hint {
  color: var(--muted);
  font-size: 0.85rem;
}
.warn {
  color: var(--warn);
}
.strip {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}
.mini {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 4px 8px 4px 4px;
  font-size: 0.85rem;
}
.mini img {
  width: 28px;
  height: 38px;
  object-fit: cover;
  border-radius: var(--radius-sm);
}
@media (hover: hover) and (pointer: fine) {
  .mini:hover {
    border-color: var(--bad);
    text-decoration: line-through;
  }
}
.mini.off {
  border-color: var(--warn);
  color: var(--warn);
}
.collection-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
  margin-bottom: 10px;
}
.tools {
  display: flex;
  gap: 6px;
  flex-wrap: wrap;
}
.set-section + .set-section {
  margin-top: 18px;
}
.set-title {
  font-size: 0.95rem;
  font-weight: 600;
  margin-bottom: 8px;
}
.collection-head h2 {
  margin: 0;
}
.filter {
  padding: 6px 10px;
}
.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(120px, 1fr));
  gap: 12px;
}
.tile {
  display: flex;
  flex-direction: column;
  gap: 4px;
  opacity: 0.8;
}
.tile.in {
  opacity: 1;
}
.tile.off {
  opacity: 0.35;
  filter: grayscale(0.8);
}
.tile.off.in {
  opacity: 0.7;
}
.pick {
  position: relative;
  padding: 0;
  border: 2px solid transparent;
  border-radius: var(--card-radius);
  overflow: hidden;
  background: none;
}
.tile.in .pick {
  border-color: var(--accent);
}
.pick img {
  width: 100%;
  display: block;
  aspect-ratio: 2 / 3;
  object-fit: contain;
}
.pick:disabled {
  cursor: not-allowed;
}
/* Hover-Zoom wie im Spiel (nur mit Maus): Karte wächst und liegt vorn.
   Die Ebene sinkt beim Verlassen schrittweise mit – die verlassene Karte schrumpft unter der neuen weiter.
   Nur über dem Bild und nach oben wachsend: Die Versionsauswahl darunter bleibt frei bedienbar. */
@media (hover: hover) and (pointer: fine) {
  .tile {
    position: relative;
    z-index: 1;
    transition:
      opacity var(--fast),
      z-index 220ms linear;
  }
  .tile .pick {
    transform-origin: 50% 100%;
    transition:
      transform 220ms var(--ease),
      box-shadow 220ms var(--ease);
  }
  .tile:has(.pick:hover) {
    z-index: 30;
    opacity: 1;
    transition:
      opacity var(--fast),
      z-index 0s;
  }
  .tile .pick:hover {
    transform: scale(var(--card-zoom, 1.6));
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.7);
  }
}
.badge {
  position: absolute;
  top: 4px;
  right: 6px;
  background: var(--accent);
  color: var(--accent-ink);
  border-radius: 50%;
  width: 22px;
  height: 22px;
  display: grid;
  place-items: center;
  font-weight: bold;
}
/* Kartenname: lange Namen ohne Leerzeichen umbrechen statt in die Nachbarkarte zu laufen */
.tile-name {
  font-size: 0.8rem;
  text-align: center;
  line-height: 1.25;
  overflow-wrap: anywhere;
}
.tile {
  min-width: 0;
}
.deck-dock {
  position: fixed;
  left: 0;
  right: 0;
  bottom: 0;
  z-index: 30;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 8px 14px;
  border-radius: 0;
  background: rgba(10, 12, 22, 0.96);
}
.dock-strip {
  flex: 1;
  min-width: 0;
  display: flex;
  gap: 4px;
  overflow-x: auto;
}
.dock-mini {
  flex-shrink: 0;
  padding: 0;
  border-radius: var(--radius-sm);
}
.dock-mini img {
  width: 32px;
  height: 48px;
  object-fit: cover;
  display: block;
  border-radius: var(--radius-sm);
}
.dock-mini.off {
  opacity: 0.4;
}
@media (max-width: 760px) {
  .deck-dock {
    flex-wrap: wrap;
    gap: 6px 10px;
    padding: 6px 8px;
  }
  .deck-dock > .hint {
    flex: 1;
  }
  .dock-strip {
    order: 3;
    flex-basis: 100%;
  }
}
select {
  font: inherit;
  font-size: 0.8rem;
  padding: 6px;
  border-radius: var(--radius-sm);
  background: rgba(0, 0, 0, 0.35);
  color: inherit;
  border: 1px solid var(--line);
}
@media (max-width: 760px) {
  .editor {
    padding: 12px 10px 32px;
  }
  .layout {
    grid-template-columns: 1fr;
  }
  /* Deckliste als waagrechte Leiste statt Spalte */
  aside ul {
    flex-direction: row;
    overflow-x: auto;
    gap: 6px;
  }
  .deck {
    white-space: nowrap;
  }
  .name {
    flex: 1 1 100%;
    min-width: 0;
  }
  .actions {
    flex-wrap: wrap;
  }
  .grid {
    grid-template-columns: repeat(auto-fill, minmax(96px, 1fr));
    gap: 8px;
  }
}
.detail-modal {
  position: fixed;
  inset: 0;
  z-index: 50;
  background: rgba(2, 3, 8, 0.75);
  backdrop-filter: blur(3px);
  display: grid;
  place-items: center;
  padding: 12px;
}
.detail {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  padding: 14px;
  width: min(420px, 100%);
  max-height: 100%;
  overflow: auto;
  background: rgba(10, 12, 22, 0.97);
}
.detail-card {
  position: relative;
  width: min(80vw, calc(58svh * 2 / 3), 340px);
  aspect-ratio: 2 / 3;
}
.detail-card img {
  width: 100%;
  height: 100%;
  object-fit: contain;
  border-radius: var(--card-radius);
  display: block;
}
.detail-name {
  font-weight: 600;
}
.editions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  align-items: center;
  justify-content: center;
}
.detail-buttons {
  display: flex;
  gap: 8px;
  width: 100%;
}
.detail-buttons button {
  flex: 1;
  padding: 10px;
}
</style>
