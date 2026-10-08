<script setup lang="ts">
import type { Card } from '../protocol'

defineProps<{
  card: Card
  /** nur diese Eigenschaften sind wählbar (leer = alle der Karte) */
  allowed?: string[]
  /** Überladung: Bonus auf alle Werte anzeigen */
  bonus?: number
}>()

defineEmits<{ pick: [stat: string] }>()
</script>

<template>
  <div class="picker panel">
    <button
      v-for="(s, i) in card.stats"
      :key="s.name"
      class="stat"
      :disabled="allowed && allowed.length > 0 && !allowed.includes(s.name)"
      :title="`Taste ${i + 1}`"
      @click="$emit('pick', s.name)"
    >
      <span>{{ s.name }}</span>
      <strong class="num">
        <template v-if="bonus">
          <span class="base">{{ s.value }}</span> → <span class="boosted">{{ Math.min(99, s.value + bonus) }}</span>
        </template>
        <template v-else>{{ s.value }}</template>
      </strong>
    </button>
  </div>
</template>

<style scoped>
.picker {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
  gap: 6px;
  padding: 8px;
  width: min(560px, 92vw);
}
.stat {
  justify-content: space-between;
  padding: 10px 14px;
}
.stat > span {
  color: var(--muted);
}
.stat strong {
  font-size: 1.1rem;
}
.stat:hover:not(:disabled) {
  border-color: var(--accent);
  background: var(--accent-soft);
}
.stat .base {
  color: var(--faint);
  font-size: 0.85rem;
}
.stat .boosted,
.stat:hover:not(:disabled) .boosted {
  color: var(--ability);
}
.stat:hover:not(:disabled) > span {
  color: var(--text);
}
</style>
