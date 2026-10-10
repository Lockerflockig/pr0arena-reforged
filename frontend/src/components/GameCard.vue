<script setup lang="ts">
// Karte, minimalistisch: nur das Kartenbild (der Rahmen ist Teil des Bildes).
// Die alten, aufwendigen Effekte liegen in .old/v2.
// Größe: `--card-w` / `--card-w-small` vom Elternelement (Spielbrett), sonst feste Werte.
import { computed } from 'vue'
import type { Card } from '../protocol'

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
  /** beim Überfahren mit der Maus an Ort und Stelle vergrößern (nur Desktop), in diese Richtung wachsen */
  zoom?: 'up' | 'down' | 'center'
}>()

defineEmits<{ click: [] }>()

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
    @click="interactive && $emit('click')"
    @keydown.enter.prevent="interactive && $emit('click')"
    @keydown.space.prevent="interactive && $emit('click')"
  >
    <img :src="card.image_url" :alt="card.name" draggable="false" loading="lazy" />
    <div v-if="value !== null" class="badge num">
      <span>{{ highlightedStat }}</span>
      <template v-if="bonus">
        <span class="was">{{ base }}</span>
        <strong class="boosted">⚡{{ value }}</strong>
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

/* Hover-Zoom: Karte wächst an Ort und Stelle (nur mit Maus), kurz verzögert gegen Flackern beim Drüberfahren */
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
    z-index: 20;
    transform: translateY(var(--lift, 0px)) scale(var(--zoom));
    transition-delay: 120ms;
    box-shadow: 0 24px 60px rgba(0, 0, 0, 0.7);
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

@media (max-width: 700px) {
  .card {
    --w: 110px;
  }
  .card.small {
    --w: 72px;
  }
}
</style>
