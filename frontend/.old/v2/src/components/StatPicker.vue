<script setup lang="ts">
import type { Card } from '../protocol'

defineProps<{
  card: Card
  /** nur diese Eigenschaften sind wählbar (leer = alle der Karte) */
  allowed?: string[]
}>()

defineEmits<{ pick: [stat: string] }>()
</script>

<template>
  <div class="picker">
    <div class="title">Eigenschaft wählen</div>
    <div class="stats">
      <button
        v-for="s in card.stats"
        :key="s.name"
        :disabled="allowed && allowed.length > 0 && !allowed.includes(s.name)"
        @click="$emit('pick', s.name)"
      >
        <span>{{ s.name }}</span>
        <strong>{{ s.value }}</strong>
      </button>
    </div>
  </div>
</template>

<style scoped>
.picker {
  background: rgba(10, 10, 21, 0.92);
  border: 1px solid #333348;
  border-radius: 12px;
  padding: 12px;
  min-width: 240px;
}
.title {
  font-size: 0.85rem;
  color: var(--muted);
  margin-bottom: 8px;
  text-align: center;
}
.stats {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 6px;
}
button {
  display: flex;
  justify-content: space-between;
  gap: 10px;
  padding: 8px 12px;
  border-radius: 8px;
  border: 1px solid #44445c;
  background: #1c1c2b;
  color: inherit;
  font: inherit;
  cursor: pointer;
}
button:hover:not(:disabled) {
  border-color: var(--accent);
  background: #2a1d1d;
}
button:disabled {
  opacity: 0.4;
  cursor: default;
}
</style>
