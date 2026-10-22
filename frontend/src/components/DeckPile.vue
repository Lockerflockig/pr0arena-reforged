<script setup lang="ts">
// Nachziehstapel neben der Hand: ein paar versetzte Rückseiten und die Anzahl. Gezogene Karten fliegen von hier
// in die Hand (GameView sucht den Stapel über `.deck-pile`).
import { computed } from 'vue'
import CardBack from './CardBack.vue'
import { t } from '../i18n'

/** `mirrored`: Gegner – Stapel links von seiner Hand (sitzt gegenüber) */
const props = defineProps<{ count: number; image?: string | null; mirrored?: boolean }>()
const layers = computed(() => Math.min(3, props.count))
</script>

<template>
  <div class="deck-pile" :class="{ empty: !count, mirrored }" :title="t('player.deck') + ' · ' + count">
    <div class="stack">
      <CardBack v-for="i in Math.max(1, layers)" :key="i" :image="image" :style="{ '--i': i - 1 }" />
    </div>
    <span class="count num">{{ count }}</span>
  </div>
</template>

<style scoped>
.deck-pile {
  /* hinter den Handkarten in derselben Reihe */
  order: 99;
  margin-left: 12px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 4px;
  pointer-events: none;
  --card-back-w: calc(var(--card-base, 150px) * 0.32);
}
.deck-pile.mirrored {
  order: -1;
  margin-left: 0;
  margin-right: 12px;
}
.deck-pile.empty .stack {
  opacity: 0.25;
}
.stack {
  position: relative;
  width: var(--card-back-w);
  aspect-ratio: 2 / 3;
}
.stack > :deep(.back) {
  position: absolute;
  inset: 0;
  /* jede weitere Karte etwas versetzt: sieht nach Stapel aus */
  transform: translate(calc(var(--i) * -2px), calc(var(--i) * -2px));
}
.count {
  font-size: 0.75rem;
  color: var(--muted);
}
/* Handy: die Hand füllt die Breite – Stapel klein außerhalb der Reihe: der eigene unter der Hand links neben der
   Spielerleiste (darüber liegen Knöpfe und Fähigkeiten), der des Gegners unter seiner Hand links */
@media (max-width: 760px) {
  .deck-pile {
    position: absolute;
    z-index: 2;
    left: 4px;
    top: 100%;
    margin: 6px 0 0;
    gap: 2px;
    --card-back-w: 22px;
  }
  .deck-pile.mirrored {
    flex-direction: row;
    gap: 6px;
  }
}
</style>
