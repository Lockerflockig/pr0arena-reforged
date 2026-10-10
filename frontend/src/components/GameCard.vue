<script setup lang="ts">
// Karte, minimalistisch: Bild + feiner Rand. Seltenheit (aus dem Kartennamen, wie bisher)
// nur als Randfarbe/Glanz. Die alten, aufwendigen Effekte liegen in .old/v2.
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
}>()

defineEmits<{ click: [] }>()

const base = computed(() => {
  if (!props.highlightedStat) return null
  return props.card.stats.find((s) => s.name === props.highlightedStat)?.value ?? null
})
const value = computed(() => (base.value !== null && props.bonus ? Math.min(99, base.value + props.bonus) : base.value))

const rarity = computed(() => {
  const n = props.card.name
  if (/xmas/i.test(n)) return 'xmas'
  if (/rainbow[- ]?rare|\bholo\b|shiny/i.test(n)) return 'holo'
  if (/promo|gold|nero/i.test(n)) return 'gold'
  if (/semi[- ]?rare/i.test(n)) return 'rare'
  if (/\bartwork\b|signed\s+by/i.test(n)) return 'art'
  if (/saved the day|combat report|umode|catchup|bannhammer|banned|rip server|statistics/i.test(n)) return 'special'
  return 'common'
})
</script>

<template>
  <div
    class="card"
    :class="[rarity, { interactive, selected, dimmed, small }]"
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
  --w: 150px;
  --ring: rgba(255, 255, 255, 0.14);
  position: relative;
  width: var(--w);
  aspect-ratio: 5 / 7;
  border-radius: var(--card-radius);
  background: #0b0d16;
  box-shadow:
    0 0 0 1px var(--ring),
    0 8px 24px rgba(0, 0, 0, 0.45);
  transition:
    transform var(--fast) var(--ease),
    box-shadow var(--fast) var(--ease),
    filter var(--med);
  user-select: none;
}
.card.small {
  --w: 96px;
}
img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  border-radius: var(--card-radius);
  display: block;
}

/* Seltenheit */
.card.rare {
  --ring: rgba(94, 231, 255, 0.55);
}
.card.art {
  --ring: rgba(255, 120, 200, 0.6);
}
.card.gold,
.card.special {
  --ring: rgba(255, 200, 87, 0.75);
}
.card.xmas {
  --ring: rgba(190, 235, 255, 0.8);
}
.card.holo::after {
  content: '';
  position: absolute;
  inset: -1px;
  border-radius: var(--card-radius);
  padding: 1px;
  background: conic-gradient(from var(--a, 0deg), #5ee7ff, #a68bff, #ff7ac8, #ffc857, #5ee7ff);
  mask:
    linear-gradient(#000 0 0) content-box,
    linear-gradient(#000 0 0);
  mask-composite: exclude;
  animation: spin 6s linear infinite;
  pointer-events: none;
}
@property --a {
  syntax: '<angle>';
  initial-value: 0deg;
  inherits: false;
}
@keyframes spin {
  to {
    --a: 360deg;
  }
}

/* Zustände */
.card.interactive {
  cursor: pointer;
}
.card.interactive:hover {
  transform: translateY(-6px);
  box-shadow:
    0 0 0 1px var(--line-strong),
    0 14px 30px rgba(0, 0, 0, 0.55);
}
.card.selected {
  transform: translateY(-12px);
  box-shadow:
    0 0 0 2px var(--accent),
    0 0 24px rgba(94, 231, 255, 0.35),
    0 14px 30px rgba(0, 0, 0, 0.55);
}
.card.dimmed {
  filter: brightness(0.45) saturate(0.6);
}

.badge {
  position: absolute;
  left: 50%;
  top: -12px;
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
