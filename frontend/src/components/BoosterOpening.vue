<script setup lang="ts">
// Geöffnete Booster. Ein Pack: Karten liegen verdeckt, seltene leuchten schon beim Darüberfahren, Klick deckt auf.
// Mehrere Packs: Übersicht wie im Deck-Editor, gleiche Karten zusammengefasst („Aalmann (Common) ×3“).
// „Alle aufwerten“ in der Sammlung zeigt die neuen Versionen in derselben Übersicht.
import { computed, ref, watch } from 'vue'
import type { PulledCard } from '../protocol'
import { send } from '../services/connection'
import { useBoosterStore } from '../stores/boosters'
import { DEFAULT_CARD_BACK, useCardBackStore } from '../stores/cardbacks'
import { setOrder } from '../sets'
import StatOverlay from './StatOverlay.vue'
import { vFocusTrap } from '../utils/focusTrap'
import { vZoomFit } from '../utils/zoomFit'
import { useBackButton } from '../utils/backButton'
import { t, tp, tMaybe } from '../i18n'

const store = useBoosterStore()
const cardBacks = useCardBackStore()

const result = computed(() => store.opened)
const upgrades = computed(() => result.value?.upgrades ?? null)
const single = computed(() => !upgrades.value && result.value?.packs.length === 1)
const pack = computed(() => store.packs?.find((p) => p.id === result.value?.packId) ?? null)
const title = computed(() => (upgrades.value ? t('collection.upgradedTitle') : (pack.value?.name ?? t('boosters.openedTitle'))))
const backImage = computed(() => cardBacks.backFor(null)?.image ?? DEFAULT_CARD_BACK)

/** Name der Seltenheit (Version) */
const rarityName = (version: string) => tMaybe(`boosters.rarity.${version}`, version)
/** Stufe für Effekte: 0 gewöhnlich, 1 selten, 2 Rainbow, 3 Artwork/Gold und besser */
const tier = (c: PulledCard) => (c.rarity >= 6 ? 3 : c.rarity >= 4 ? 2 : c.rarity >= 2 ? 1 : 0)

// ---- ein Pack: aufdecken ----
const revealed = ref<Set<number>>(new Set())
watch(
  () => result.value?.key,
  () => (revealed.value = new Set()),
)
const cards = computed(() => (single.value ? result.value!.packs[0]! : []))
const allRevealed = computed(() => cards.value.length > 0 && revealed.value.size === cards.value.length)
function reveal(i: number) {
  revealed.value = new Set([...revealed.value, i])
}
function revealAll() {
  revealed.value = new Set(cards.value.map((_, i) => i))
}

// ---- mehrere Packs: zusammenfassen ----
type Entry = { c: PulledCard; count: number; isNew: boolean; from?: string }
const byRarity = (a: Entry, b: Entry) =>
  b.c.rarity - a.c.rarity || setOrder(a.c.card.set) - setOrder(b.c.card.set) || a.c.card.name.localeCompare(b.c.card.name)
const summary = computed((): Entry[] => {
  if (!result.value || single.value) return []
  if (upgrades.value) {
    return upgrades.value
      .map((s) => ({ c: { card: s.card, version: s.to, rarity: s.rarity, new: s.new }, count: s.count, isNew: s.new, from: s.from }))
      .sort(byRarity)
  }
  const byCard = new Map<number, Entry>()
  for (const c of result.value.packs.flat()) {
    const e = byCard.get(c.card.id)
    if (e) {
      e.count++
      e.isNew ||= c.new
    } else byCard.set(c.card.id, { c, count: 1, isNew: c.new })
  }
  return [...byCard.values()].sort(byRarity)
})
/** Darübergefahren: Karte nicht mehr als „neu“ markieren */
const looked = ref(new Set<number>())
function look(id: number) {
  if (!looked.value.has(id)) looked.value = new Set([...looked.value, id])
}
watch(
  () => result.value?.key,
  () => (looked.value = new Set()),
)

const totals = computed(() => {
  const cards = summary.value.reduce((n, e) => n + e.count, 0)
  return { packs: result.value?.packs.length ?? 0, cards, fresh: summary.value.filter((e) => e.isNew).length }
})

function close() {
  store.opened = null
}
useBackButton(
  () => !!store.opened,
  () => {
    close()
    return true
  },
)
function openNext() {
  const p = pack.value
  if (!p || !p.owned || store.busy) return
  if (send({ type: 'open_boosters', id: p.id, count: 1 })) store.busy = true
}
</script>

<template>
  <div v-if="result" class="opening pop-in" @click.self="close" @keydown.esc="close">
    <div v-focus-trap class="box panel" role="dialog" aria-modal="true" :aria-label="title">
      <div class="head">
        <h2>{{ title }}</h2>
        <button class="ghost" :aria-label="t('common.close')" @click="close">✕</button>
      </div>

      <!-- ein Pack (neue Elemente je Öffnung: sonst zeigen Umdrehen und Ausblenden kurz die neuen Karten) -->
      <template v-if="single">
        <ul class="row">
          <li
            v-for="(c, i) in cards"
            :key="`${result.key}-${i}`"
            class="slot"
            :class="[`tier-${tier(c)}`, { flipped: revealed.has(i) }]"
            @mouseenter="revealed.has(i) && look(c.card.id)"
          >
            <span class="glow">
            <button
              class="flip"
              :aria-label="revealed.has(i) ? c.card.name + ' (' + rarityName(c.version) + ')' : t('boosters.reveal')"
              :disabled="revealed.has(i)"
              @click="reveal(i)"
            >
              <span class="face back"><img :src="backImage" alt="" draggable="false" /></span>
              <span class="face front">
                <img :src="c.card.image_url" :alt="c.card.name" draggable="false" />
                <StatOverlay :card="c.card" />
              </span>
            </button>
            </span>
            <div class="caption" :class="{ shown: revealed.has(i) }">
              <span class="cname">{{ c.card.name }}</span>
              <span class="rarity" :class="`tier-${tier(c)}`">{{ rarityName(c.version) }}</span>
              <span v-if="c.new && !looked.has(c.card.id)" class="fresh">{{ t('boosters.new') }}</span>
            </div>
          </li>
        </ul>
        <div class="actions">
          <button v-if="!allRevealed" class="primary" @click="revealAll">{{ t('boosters.revealAll') }}</button>
          <template v-else>
            <button v-if="pack && pack.owned" class="primary" :disabled="store.busy" @click="openNext">
              {{ t('boosters.openNext', { n: pack.owned }) }}
            </button>
            <button :class="pack && pack.owned ? 'ghost' : 'primary'" @click="close">{{ t('common.close') }}</button>
          </template>
        </div>
      </template>

      <!-- mehrere Packs / Aufwertungen -->
      <template v-else>
        <p v-if="upgrades" class="muted">
          {{ tp('collection.upgradedCards', totals.cards) }} · {{ tp('boosters.summaryNew', totals.fresh) }}
        </p>
        <p v-else class="muted">
          {{ tp('boosters.summaryPacks', totals.packs) }} · {{ tp('boosters.summaryCards', totals.cards) }} ·
          {{ tp('boosters.summaryNew', totals.fresh) }}
        </p>
        <div class="grid">
          <div v-for="e in summary" :key="e.c.card.id" class="tile" :class="`tier-${tier(e.c)}`">
            <div v-zoom-fit class="pick" @mouseenter="look(e.c.card.id)">
              <img :src="e.c.card.image_url" :alt="e.c.card.name" loading="lazy" />
              <StatOverlay :card="e.c.card" />
              <span v-if="e.count > 1" class="count">×{{ e.count }}</span>
              <span v-if="e.isNew && !looked.has(e.c.card.id)" class="fresh">{{ t('boosters.new') }}</span>
            </div>
            <div class="tile-name">
              {{ e.c.card.name }} <span class="rarity" :class="`tier-${tier(e.c)}`">({{ rarityName(e.c.version) }})</span>
              <template v-if="e.count > 1"> ×{{ e.count }}</template>
              <div v-if="e.from" class="from muted">{{ t('collection.upgradedFrom', { from: rarityName(e.from) }) }}</div>
            </div>
          </div>
        </div>
        <div class="actions">
          <button class="primary" @click="close">{{ t('common.close') }}</button>
        </div>
      </template>
    </div>
  </div>
</template>

<style scoped>
.opening {
  position: fixed;
  inset: 0;
  z-index: 70;
  background: rgba(2, 3, 8, 0.78);
  backdrop-filter: blur(4px);
  display: grid;
  place-items: center;
}
.box {
  width: min(1100px, 96vw);
  max-height: 92vh;
  overflow-y: auto;
  padding: 22px;
  display: flex;
  flex-direction: column;
  gap: 16px;
  background: rgba(10, 12, 22, 0.97);
}
.head {
  display: flex;
  justify-content: space-between;
  align-items: center;
}
.head h2 {
  font-size: 1.15rem;
  font-weight: 600;
}
.actions {
  display: flex;
  justify-content: center;
  gap: 10px;
}

/* ---- ein Pack ---- */
.row {
  list-style: none;
  margin: 0;
  padding: 8px 0;
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 18px;
}
.slot {
  width: clamp(110px, 16vw, 180px);
  perspective: 900px;
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.flip {
  all: unset;
  display: block;
  /* Buttons dehnen sich im Block nicht von selbst – der Inhalt liegt absolut */
  width: 100%;
  position: relative;
  aspect-ratio: 2 / 3;
  cursor: pointer;
  transform-style: preserve-3d;
  transition:
    transform 550ms var(--ease, ease),
    translate 200ms;
  border-radius: var(--card-radius, 8px);
}
.flip:focus-visible {
  outline: 2px solid var(--accent);
  outline-offset: 3px;
}
/* Leuchten auf einer eigenen Ebene: ein Filter auf .flip würde das 3D-Umdrehen flach machen */
.glow {
  display: block;
  border-radius: var(--card-radius, 8px);
  transition: filter 200ms;
  /* Klicks gehören der Karte darin (:hover greift trotzdem) */
  pointer-events: none;
}
.glow .flip {
  pointer-events: auto;
}
.slot:not(.flipped) .flip:hover,
.slot:not(.flipped) .flip:focus-visible {
  translate: 0 -6px;
}
.flipped .flip {
  transform: rotateY(180deg);
  cursor: default;
}
.face {
  position: absolute;
  inset: 0;
  backface-visibility: hidden;
  border-radius: inherit;
  overflow: hidden;
}
.face img {
  width: 100%;
  height: 100%;
  object-fit: contain;
  display: block;
}
.front {
  transform: rotateY(180deg);
}
/* verdeckt: seltene Karten verraten sich beim Darüberfahren */
.tier-1:not(.flipped) .glow:hover {
  filter: drop-shadow(0 0 12px rgba(94, 231, 255, 0.75));
}
.tier-2:not(.flipped) .glow:hover {
  animation: rainbow 1.4s linear infinite;
}
.tier-3:not(.flipped) .glow:hover {
  animation: legend 1.1s ease-in-out infinite;
}
@keyframes rainbow {
  0% {
    filter: drop-shadow(0 0 14px #ff5d73);
  }
  33% {
    filter: drop-shadow(0 0 14px #ffd166);
  }
  66% {
    filter: drop-shadow(0 0 14px #5ee7ff);
  }
  100% {
    filter: drop-shadow(0 0 14px #ff5d73);
  }
}
@keyframes legend {
  0%,
  100% {
    filter: drop-shadow(0 0 10px rgba(255, 209, 102, 0.6));
  }
  50% {
    filter: drop-shadow(0 0 26px rgba(255, 209, 102, 1)) brightness(1.15);
  }
}
/* aufgedeckt: kurzes Aufleuchten nach Seltenheit */
.flipped.tier-1 .glow {
  filter: drop-shadow(0 0 10px rgba(94, 231, 255, 0.55));
}
.flipped.tier-2 .glow {
  filter: drop-shadow(0 0 14px rgba(255, 120, 200, 0.6));
}
.flipped.tier-3 .glow {
  filter: drop-shadow(0 0 20px rgba(255, 209, 102, 0.85));
}
.caption {
  min-height: 3.2em;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 2px;
  text-align: center;
  opacity: 0;
  transition: opacity 300ms 300ms;
}
.caption.shown {
  opacity: 1;
}
.cname {
  font-weight: 600;
  font-size: 0.9rem;
}
.rarity {
  font-size: 0.78rem;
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
.fresh {
  font-size: 0.7rem;
  font-weight: 700;
  color: var(--accent-ink);
  background: var(--accent);
  padding: 0 6px;
}

/* ---- mehrere Packs: wie im Deck-Editor ---- */
.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(120px, 1fr));
  gap: 12px;
}
.tile {
  display: flex;
  flex-direction: column;
  gap: 4px;
}
.pick {
  position: relative;
  border: 2px solid transparent;
  border-radius: var(--card-radius, 8px);
  overflow: hidden;
  /* vergrößert deckend, auch solange das Bild lädt */
  background: var(--bg);
}
.tile.tier-1 .pick {
  border-color: rgba(94, 231, 255, 0.6);
}
.tile.tier-2 .pick {
  border-color: rgba(255, 138, 216, 0.7);
}
.tile.tier-3 .pick {
  border-color: rgba(255, 209, 102, 0.85);
}
.pick img {
  width: 100%;
  display: block;
  aspect-ratio: 2 / 3;
  object-fit: contain;
}
.count {
  position: absolute;
  top: 4px;
  right: 4px;
  background: rgba(0, 0, 0, 0.75);
  font-weight: 700;
  padding: 0 6px;
  font-variant-numeric: tabular-nums;
}
/* unten links – oben stehen auf den Karten Name und Nummer */
.pick .fresh {
  position: absolute;
  left: 4px;
  bottom: 4px;
}
.tile-name {
  font-size: 0.8rem;
}
.from {
  font-size: 0.72rem;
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
  .flip {
    transition: none;
  }
  .tier-2:not(.flipped) .glow:hover,
  .tier-3:not(.flipped) .glow:hover {
    animation: none;
    filter: drop-shadow(0 0 14px rgba(255, 209, 102, 0.8));
  }
}
</style>
