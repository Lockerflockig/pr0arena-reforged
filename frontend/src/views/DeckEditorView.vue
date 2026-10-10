<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import type { OwnedCard } from '../protocol'
import { send } from '../services/connection'
import { MAX_NAME_CHARS, useDeckStore } from '../stores/decks'
import { useLobbyStore } from '../stores/lobby'
import { useSessionStore } from '../stores/session'

const session = useSessionStore()
const lobby = useLobbyStore()
const deck = useDeckStore()

const filter = ref('')
const confirmDelete = ref(false)

onMounted(() => {
  if (deck.collection === null) send({ type: 'get_collection' })
  if (deck.deckId === null && !deck.dirty) deck.startNew()
})

/** Sammlung gruppiert nach Basiskarte – jede Basiskarte darf nur einmal ins Deck */
interface Group {
  baseId: number
  name: string
  variants: OwnedCard[]
  /** Variante, die im Deck ist (falls) */
  chosen: OwnedCard | null
}

const groups = computed<Group[]>(() => {
  const map = new Map<number, OwnedCard[]>()
  for (const c of deck.collection ?? []) {
    map.set(c.base_card_id, [...(map.get(c.base_card_id) ?? []), c])
  }
  const q = filter.value.trim().toLowerCase()
  return [...map.entries()]
    .map(([baseId, variants]) => ({
      baseId,
      name: variants[0]!.name,
      variants,
      chosen: deck.cards.find((c) => c.base_card_id === baseId) ?? null,
    }))
    .filter((g) => !q || g.name.toLowerCase().includes(q))
    .sort((a, b) => a.name.localeCompare(b.name, 'de'))
})

/** Pro Gruppe gemerkte Variante, solange sie noch nicht im Deck ist */
const pickedVariant = ref<Record<number, number>>({})
function shown(g: Group): OwnedCard {
  const id = g.chosen?.id ?? pickedVariant.value[g.baseId]
  return g.variants.find((v) => v.id === id) ?? g.variants[0]!
}
function variantLabel(c: OwnedCard, i: number) {
  return c.variant || `Variante ${i + 1}`
}
function chooseVariant(g: Group, id: number) {
  pickedVariant.value = { ...pickedVariant.value, [g.baseId]: id }
  const card = g.variants.find((v) => v.id === id)
  // Ist die Karte schon im Deck, Variante direkt tauschen
  if (card && g.chosen && g.chosen.id !== id) deck.toggle(card)
}

function leaveAllowed(): boolean {
  return !deck.dirty || window.confirm('Ungespeicherte Änderungen verwerfen?')
}

function openDeck(id: number) {
  if (id === deck.deckId || !leaveAllowed()) return
  confirmDelete.value = false
  deck.busy = true
  send({ type: 'get_deck', deck_id: id })
}

function newDeck() {
  if (!leaveAllowed()) return
  confirmDelete.value = false
  deck.startNew()
}

function save() {
  if (deck.problem || deck.busy) return
  deck.busy = true
  send({ type: 'save_deck', deck_id: deck.deckId, name: deck.name.trim(), card_ids: deck.cardIds })
}

function remove() {
  if (deck.deckId === null) return
  confirmDelete.value = false
  deck.busy = true
  send({ type: 'delete_deck', deck_id: deck.deckId })
}

function back() {
  if (!leaveAllowed()) return
  deck.startNew()
  lobby.page = 'main'
}
</script>

<template>
  <div class="editor">
    <header>
      <h1>Decks</h1>
      <button class="ghost" @click="back">← Lobby</button>
    </header>

    <div class="layout">
      <aside>
        <button class="primary new" @click="newDeck">+ Neues Deck</button>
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
            placeholder="Name des Decks"
            aria-label="Name des Decks"
          />
          <div class="actions">
            <span class="hint">{{ deck.cardIds.length }} Karten</span>
            <span v-if="deck.dirty && deck.problem" class="hint warn">{{ deck.problem }}</span>
            <button class="primary" :disabled="!deck.dirty || !!deck.problem || deck.busy" @click="save">Speichern</button>
            <template v-if="deck.deckId !== null">
              <button v-if="!confirmDelete" class="danger" :disabled="deck.busy" @click="confirmDelete = true">Löschen</button>
              <span v-else class="confirm">
                Wirklich löschen?
                <button class="danger" @click="remove">Ja</button>
                <button @click="confirmDelete = false">Nein</button>
              </span>
            </template>
          </div>
        </section>

        <section>
          <h2>Im Deck</h2>
          <p v-if="deck.cards.length === 0" class="hint">leer – klicke unten auf Karten, um sie hinzuzufügen</p>
          <div class="strip">
            <button v-for="c in deck.cards" :key="c.id" class="mini" :title="`${c.name} entfernen`" @click="deck.remove(c.id)">
              <img :src="c.image_url" :alt="c.name" />
              <span>{{ c.name }}</span>
            </button>
          </div>
        </section>

        <section>
          <div class="collection-head">
            <h2>Sammlung</h2>
            <input v-model="filter" class="filter" placeholder="Suchen…" aria-label="Karten suchen" />
          </div>
          <p v-if="deck.collection === null" class="hint">
            Lädt…
            <button class="ghost" @click="send({ type: 'get_collection' })">erneut versuchen</button>
          </p>
          <p v-else-if="groups.length === 0" class="hint">leer</p>
          <div class="grid">
            <div v-for="g in groups" :key="g.baseId" class="tile" :class="{ in: !!g.chosen }">
              <button class="pick" :aria-pressed="!!g.chosen" @click="deck.toggle(shown(g))">
                <img :src="shown(g).image_url" :alt="g.name" loading="lazy" />
                <span class="badge" v-if="g.chosen">✓</span>
              </button>
              <div class="label">{{ g.name }}</div>
              <select
                v-if="g.variants.length > 1"
                :value="shown(g).id"
                aria-label="Variante"
                @change="chooseVariant(g, Number(($event.target as HTMLSelectElement).value))"
              >
                <option v-for="(v, i) in g.variants" :key="v.id" :value="v.id">{{ variantLabel(v, i) }}</option>
              </select>
            </div>
          </div>
        </section>
      </main>
    </div>
  </div>
</template>

<style scoped>
.editor {
  max-width: 1200px;
  margin: 0 auto;
  padding: 24px 16px 48px;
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
  background: var(--surface);
  border: 1px solid var(--line);
  backdrop-filter: blur(6px);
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
.actions,
.confirm {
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
.mini:hover {
  border-color: var(--bad);
  text-decoration: line-through;
}
.collection-head {
  display: flex;
  justify-content: space-between;
  align-items: center;
  margin-bottom: 10px;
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
  aspect-ratio: 5 / 7;
  object-fit: cover;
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
.label {
  font-size: 0.8rem;
  text-align: center;
}
select {
  font: inherit;
  font-size: 0.8rem;
  padding: 4px;
  border-radius: var(--radius-sm);
  background: rgba(0, 0, 0, 0.35);
  color: inherit;
  border: 1px solid var(--line);
}
@media (max-width: 760px) {
  .layout {
    grid-template-columns: 1fr;
  }
}
</style>
