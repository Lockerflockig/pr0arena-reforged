<script setup lang="ts">
import type { Card } from '../protocol'
import { t } from '../i18n'

defineProps<{
  card: Card
  /** nur diese Eigenschaften sind wählbar (leer = alle der Karte) */
  allowed?: string[]
  /** Rapidfire: Bonus auf alle Werte anzeigen */
  bonus?: number
  /** nur anzeigen, nichts wählbar (z.B. gescannte Gegnerkarte) */
  readonly?: boolean
}>()

defineEmits<{ pick: [stat: string] }>()
</script>

<template>
  <div v-if="readonly" class="picker panel readonly">
    <div v-for="s in card.stats" :key="s.name" class="stat">
      <span>{{ s.name }}</span>
      <strong class="num">{{ s.value }}</strong>
    </div>
  </div>
  <div v-else class="picker panel">
    <button
      v-for="(s, i) in card.stats"
      :key="s.name"
      class="stat"
      :disabled="allowed && allowed.length > 0 && !allowed.includes(s.name)"
      :title="t('game.key', { n: i + 1 })"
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
.readonly .stat {
  display: flex;
  align-items: center;
  border: 1px dashed rgba(166, 139, 255, 0.4);
}
.stat strong {
  font-size: 1.1rem;
}
.stat .base {
  color: var(--faint);
  font-size: 0.85rem;
}
.stat .boosted {
  color: var(--ability);
}
/* nur mit Maus (auf Touch-Geräten bleibt :hover nach dem Antippen hängen) */
@media (hover: hover) and (pointer: fine) {
  .stat:hover:not(:disabled) {
    border-color: var(--accent);
    background: var(--accent-soft);
  }
  .stat:hover:not(:disabled) .boosted {
    color: var(--ability);
  }
  .stat:hover:not(:disabled) > span {
    color: var(--text);
  }
}
</style>
