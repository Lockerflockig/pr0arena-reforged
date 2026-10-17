<script setup lang="ts">
// Karte, minimalistisch: nur das Kartenbild (der Rahmen ist Teil des Bildes).
// Die alten, aufwendigen Effekte liegen in .old/v2.
// Größe: `--card-w` / `--card-w-small` vom Elternelement (Spielbrett), sonst feste Werte.
import { computed, onMounted, onUnmounted, ref } from 'vue'
import type { Card } from '../protocol'
import { hidePreview, preview, previewAt, previewTargets, showPreview } from '../utils/cardPreview'
import { useSessionStore } from '../stores/session'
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
   *  Touch: halten → große Vorschau daneben, wischen wechselt die Karte (CardPreview) */
  zoom?: 'up' | 'down' | 'center'
}>()

/** `enter`: Enter auf der Karte (bestätigen statt nur wählen – entscheidet die Spielansicht) */
const emit = defineEmits<{ click: []; enter: [] }>()
const session = useSessionStore()

// ---------- Touch: halten / wischen = Vorschau, kurz tippen = wählen ----------
const HOLD_MS = 180
const MOVE_TOLERANCE_PX = 10
const root = ref<HTMLElement | null>(null)
let holdTimer: ReturnType<typeof setTimeout> | undefined
let pressStart: { x: number; y: number } | null = null
/** Nach einer Vorschau den folgenden Klick verschlucken (sonst würde die Karte zusätzlich gewählt) */
let swallowClick = false

const previewing = computed(() => !!props.zoom && preview.value?.card.id === props.card.id)

onMounted(() => {
  if (root.value) previewTargets.set(root.value, () => ({ card: props.card, dir: props.zoom ?? 'center' }))
})

function startPreview() {
  swallowClick = true
  if (root.value) showPreview(root.value)
}
function onPointerDown(e: PointerEvent) {
  if (!props.zoom || e.pointerType === 'mouse' || !session.feature('touch_preview')) return
  swallowClick = false
  pressStart = { x: e.clientX, y: e.clientY }
  // Bewegungen weiter hierher melden, auch wenn der Finger über andere Karten wischt
  root.value?.setPointerCapture(e.pointerId)
  clearTimeout(holdTimer)
  holdTimer = setTimeout(startPreview, HOLD_MS)
}
function onPointerMove(e: PointerEvent) {
  if (!pressStart) return
  if (!swallowClick) {
    if (Math.hypot(e.clientX - pressStart.x, e.clientY - pressStart.y) <= MOVE_TOLERANCE_PX) return
    clearTimeout(holdTimer)
    startPreview()
  }
  previewAt(e.clientX, e.clientY)
}
function endPress() {
  clearTimeout(holdTimer)
  if (pressStart && swallowClick) hidePreview()
  pressStart = null
}
function onClick() {
  if (swallowClick) {
    swallowClick = false
    return
  }
  if (props.interactive) emit('click')
}
onUnmounted(endPress)

const base = computed(() => {
  if (!props.highlightedStat) return null
  return props.card.stats.find((s) => s.name === props.highlightedStat)?.value ?? null
})
const value = computed(() => (base.value !== null && props.bonus ? Math.min(99, base.value + props.bonus) : base.value))

</script>

<template>
  <div
    ref="root"
    class="card"
    :class="[zoom && `zoom-${zoom}`, { interactive, selected, dimmed, small, previewing }]"
    :role="interactive ? 'button' : undefined"
    :tabindex="interactive ? 0 : undefined"
    :aria-label="card.name"
    :aria-pressed="interactive ? !!selected : undefined"
    @click="onClick"
    @keydown.enter.prevent="interactive && emit('enter')"
    @keydown.space.prevent="interactive && emit('click')"
    @pointerdown="onPointerDown"
    @pointermove="onPointerMove"
    @pointerup="endPress"
    @pointercancel="endPress"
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
/* nur mit Maus: auf Touch-Geräten bleibt :hover nach dem Antippen an der Karte hängen
   und überdeckte dort den Rahmen der Auswahl */
@media (hover: hover) and (pointer: fine) {
  .card.interactive:hover {
    --lift: -6px;
    transform: translateY(var(--lift));
    box-shadow: 0 14px 30px rgba(0, 0, 0, 0.55);
  }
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

/* Touch: Wischen über die Karten gehört der Vorschau, nicht dem Scrollen */
@media (pointer: coarse) {
  .card.zoom-up,
  .card.zoom-down,
  .card.zoom-center {
    touch-action: none;
  }
}
/* Karte unter dem Finger hebt sich leicht – zeigt, welche gerade groß zu sehen ist */
.card.previewing {
  transform: translateY(calc(var(--lift, 0px) - 8px));
  box-shadow:
    0 0 0 1px rgba(94, 231, 255, 0.6),
    0 14px 30px rgba(0, 0, 0, 0.55);
}
.card.zoom-down.previewing {
  transform: translateY(calc(var(--lift, 0px) + 8px));
}
.card.zoom-center.previewing {
  transform: none;
}
</style>
