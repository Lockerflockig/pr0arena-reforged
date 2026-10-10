<script setup lang="ts">
// Karte, minimalistisch: nur das Kartenbild (der Rahmen ist Teil des Bildes).
// Die alten, aufwendigen Effekte liegen in .old/v2.
// Größe: `--card-w` / `--card-w-small` vom Elternelement (Spielbrett), sonst feste Werte.
import { computed, onUnmounted, ref } from 'vue'
import type { Card } from '../protocol'
import StatOverlay from './StatOverlay.vue'

const props = defineProps<{
  card: Card
  /** anklickbar (Hover-Effekt, per Tastatur bedienbar) */
  interactive?: boolean
  selected?: boolean
  /** gerade nicht wählbar, während eine Auswahl läuft */
  dimmed?: boolean
  small?: boolean
  /** Wert dieser Eigenschaft als Badge zeigen */
  highlightedStat?: string | null
  /** zusätzlicher Bonus auf den Badge-Wert (z.B. Rapidfire) */
  bonus?: number
  /** Maus: beim Überfahren an Ort und Stelle vergrößern, in diese Richtung wachsen.
   *  Touch: lange drücken → Karte bildschirmfüllend */
  zoom?: 'up' | 'down' | 'center'
}>()

const emit = defineEmits<{ click: [] }>()

// ---------- Touch: lange drücken = groß ansehen ----------
const LONG_PRESS_MS = 350
const MOVE_TOLERANCE_PX = 10
const enlarged = ref(false)
let pressTimer: ReturnType<typeof setTimeout> | undefined
let pressStart: { x: number; y: number } | null = null
/** Nach einem langen Druck den folgenden Klick verschlucken (sonst würde die Karte zusätzlich gewählt) */
let swallowClick = false

function onPointerDown(e: PointerEvent) {
  if (!props.zoom || e.pointerType === 'mouse') return
  swallowClick = false
  pressStart = { x: e.clientX, y: e.clientY }
  clearTimeout(pressTimer)
  pressTimer = setTimeout(() => {
    swallowClick = true
    enlarged.value = true
  }, LONG_PRESS_MS)
}
function onPointerMove(e: PointerEvent) {
  if (pressStart && Math.hypot(e.clientX - pressStart.x, e.clientY - pressStart.y) > MOVE_TOLERANCE_PX) cancelPress()
}
function cancelPress() {
  clearTimeout(pressTimer)
  pressStart = null
}
function onClick() {
  if (swallowClick) {
    swallowClick = false
    return
  }
  if (props.interactive) emit('click')
}
onUnmounted(() => clearTimeout(pressTimer))

const base = computed(() => {
  if (!props.highlightedStat) return null
  return props.card.stats.find((s) => s.name === props.highlightedStat)?.value ?? null
})
const value = computed(() => (base.value !== null && props.bonus ? Math.min(99, base.value + props.bonus) : base.value))

</script>

<template>
  <div
    class="card"
    :class="[zoom && `zoom-${zoom}`, { interactive, selected, dimmed, small }]"
    :role="interactive ? 'button' : undefined"
    :tabindex="interactive ? 0 : undefined"
    :aria-label="card.name"
    :aria-pressed="interactive ? !!selected : undefined"
    @click="onClick"
    @keydown.enter.prevent="interactive && emit('click')"
    @keydown.space.prevent="interactive && emit('click')"
    @pointerdown="onPointerDown"
    @pointermove="onPointerMove"
    @pointerup="cancelPress"
    @pointercancel="cancelPress"
    @pointerleave="cancelPress"
    @contextmenu="zoom && $event.preventDefault()"
  >
    <img :src="card.image_url" :alt="card.name" draggable="false" loading="lazy" />
    <StatOverlay :card="card" />
    <div v-if="value !== null" class="badge num">
      <span>{{ highlightedStat }}</span>
      <template v-if="bonus">
        <span class="was">{{ base }}</span>
        <strong class="boosted">↯{{ value }}</strong>
      </template>
      <strong v-else>{{ value }}</strong>
    </div>
    <Teleport to="body">
      <div v-if="enlarged" class="enlarged" role="dialog" :aria-label="card.name" @click="enlarged = false">
        <div class="enlarged-card">
          <img :src="card.image_url" :alt="card.name" draggable="false" />
          <StatOverlay :card="card" />
        </div>
        <span class="close-hint">Tippen zum Schließen</span>
      </div>
    </Teleport>
  </div>
</template>

<style scoped>
.card {
  --w: var(--card-w, 150px);
  position: relative;
  width: var(--w);
  /* Seitenverhältnis der Kartenbilder (pr0game-TCG: ca. 2:3) */
  aspect-ratio: 2 / 3;
  border-radius: var(--card-radius);
  background: #0b0d16;
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.45);
  transition:
    transform var(--fast) var(--ease),
    box-shadow var(--fast) var(--ease),
    filter var(--med);
  user-select: none;
  -webkit-user-select: none;
  /* kein Bild-Menü bei langem Druck (iOS) */
  -webkit-touch-callout: none;
}
.card.small {
  --w: var(--card-w-small, 96px);
}
img {
  width: 100%;
  height: 100%;
  /* nie beschneiden – die Sets haben leicht unterschiedliche Seitenverhältnisse */
  object-fit: contain;
  border-radius: var(--card-radius);
  display: block;
}

/* Zustände */
.card.interactive {
  cursor: pointer;
}
.card.interactive:hover {
  --lift: -6px;
  transform: translateY(var(--lift));
  box-shadow: 0 14px 30px rgba(0, 0, 0, 0.55);
}
.card.selected {
  --lift: -12px;
  transform: translateY(var(--lift));
  box-shadow:
    0 0 0 2px var(--accent),
    0 0 24px rgba(94, 231, 255, 0.35),
    0 14px 30px rgba(0, 0, 0, 0.55);
}

/* Hover-Zoom: Karte wächst an Ort und Stelle (nur mit Maus).
   Weich beim Wandern über die Hand: Vergrößern und Verkleinern gleich lang, ohne Verzögerung.
   Die Ebene (z-index) sinkt beim Verlassen schrittweise mit – so liegt die verlassene Karte
   sofort unter der neuen, schrumpft aber noch sichtbar darunter weiter, statt nach vorn zu springen. */
.card.zoom-up,
.card.zoom-down,
.card.zoom-center {
  --zoom-ms: 220ms;
  z-index: 1;
  transition:
    transform var(--zoom-ms) var(--ease),
    box-shadow var(--zoom-ms) var(--ease),
    filter var(--med),
    z-index var(--zoom-ms) linear;
}
.card.zoom-up {
  transform-origin: 50% 100%;
}
.card.zoom-down {
  transform-origin: 50% 0;
}
.card.zoom-center {
  transform-origin: 50% 50%;
}
@media (hover: hover) and (pointer: fine) {
  .card.zoom-up:hover,
  .card.zoom-down:hover,
  .card.zoom-center:hover {
    --zoom: 1.2;
    z-index: 30;
    transform: translateY(var(--lift, 0px)) scale(var(--zoom));
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.7);
    /* neue Karte sofort nach vorn */
    transition:
      transform var(--zoom-ms) var(--ease),
      box-shadow var(--zoom-ms) var(--ease),
      filter var(--med),
      z-index 0s;
  }
  .card.small.zoom-up:hover,
  .card.small.zoom-down:hover,
  .card.small.zoom-center:hover {
    --zoom: 1.6;
  }
  /* ausgewählte Karte behält ihren Akzentrand */
  .card.selected:hover {
    box-shadow:
      0 0 0 1px var(--accent),
      0 24px 60px rgba(0, 0, 0, 0.7);
  }
}
.card.dimmed {
  filter: brightness(0.45) saturate(0.6);
}

.badge {
  position: absolute;
  left: 50%;
  /* unten statt oben – oben steht auf den Karten der Name */
  bottom: -12px;
  transform: translateX(-50%);
  display: flex;
  align-items: baseline;
  gap: 6px;
  padding: 3px 10px;
  border-radius: var(--radius-sm);
  background: rgba(4, 5, 10, 0.9);
  border: 1px solid var(--accent);
  font-size: 0.72rem;
  white-space: nowrap;
  color: var(--muted);
}
.badge strong {
  font-size: 0.95rem;
  color: var(--accent);
}
.badge strong.boosted {
  color: var(--ability);
}
.badge .was {
  text-decoration: line-through;
  color: var(--faint);
}
.badge:has(.boosted) {
  border-color: var(--ability);
}

/* Touch: Karte groß über dem ganzen Bildschirm */
.enlarged {
  position: fixed;
  inset: 0;
  z-index: 1000;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 10px;
  padding: 16px;
  background: rgba(2, 3, 8, 0.88);
  backdrop-filter: blur(4px);
  animation: enlarge-in var(--fast) var(--ease);
}
.enlarged-card {
  position: relative;
  max-width: 100%;
}
.enlarged img {
  width: auto;
  height: auto;
  max-width: 100%;
  max-height: calc(100svh - 64px);
}
.close-hint {
  font-size: 0.75rem;
  color: var(--muted);
}
@keyframes enlarge-in {
  from {
    opacity: 0;
    transform: scale(0.96);
  }
}
</style>
