<script setup lang="ts">
import { computed } from 'vue'
import type { Card, Trait } from '../types/game'
import { getTraitLabel } from '../utils/cardHelpers'

const props = defineProps<{
  card: Card
  selectedTrait?: Trait | null
}>()

const emit = defineEmits<{
  select: [trait: Trait]
}>()

// Server sendet Traits in Reihenfolge: [Col1-Row1, Col1-Row2, Col1-Row3, Col2-Row1, Col2-Row2, Col2-Row3]
// Also z.B.: Rep(0), Dip(1), Agg(2), End(3), Tac(4), Act(5)
// Für 2-Spalten Grid (zeilenweise gefüllt) brauchen wir: Rep, End, Dip, Tac, Agg, Act
// Das entspricht Index-Reihenfolge: [0, 3, 1, 4, 2, 5]
const reorderIndices = [0, 3, 1, 4, 2, 5]

// Traits dynamisch vom Server, aber für 2-Spalten Layout umsortiert
const traits = computed(() => {
  const cvs = props.card.combat_values

  // Umsortieren für 2-Spalten Grid Layout
  return reorderIndices
    .filter(i => i < cvs.length && cvs[i] !== undefined)
    .map(i => {
      const cv = cvs[i]!
      return {
        key: cv.unit,
        label: getTraitLabel(cv.unit),
        value: cv.value
      }
    })
})
</script>

<template>
  <div class="trait-selector">
    <h3>Wähle einen Trait:</h3>
    <div class="traits">
      <button
        v-for="trait in traits"
        :key="trait.key"
        @click="emit('select', trait.key)"
        class="trait-btn"
        :class="{ selected: selectedTrait === trait.key }"
      >
        {{ trait.label }}: {{ trait.value }}
      </button>
    </div>
  </div>
</template>

<style scoped>
.trait-selector {
  background: rgba(0, 0, 0, 0.9);
  padding: 20px;
  border-radius: 10px;
  border: 2px solid gold;
  text-align: center;
  max-width: 300px;
}

h3 {
  color: white;
  margin: 0 0 15px 0;
}

.traits {
  display: grid;
  grid-template-columns: repeat(2, 1fr);
  gap: 10px;
}

.trait-btn {
  padding: 10px 20px;
  background: linear-gradient(145deg, #1a1a2e, #16213e);
  border: 2px solid gold;
  color: white;
  border-radius: 5px;
  cursor: pointer;
  transition: all 0.3s;
}

.trait-btn:hover {
  background: linear-gradient(145deg, #2a2a4e, #26315e);
  transform: scale(1.05);
}

.trait-btn.selected {
  background: linear-gradient(145deg, gold, #ffdb4d);
  color: #1a1a2e;
  border-color: white;
  box-shadow: 0 0 20px rgba(255, 215, 0, 0.6);
  transform: scale(1.1);
  font-weight: bold;
}

/* Tablet */
@media (max-width: 768px) {
  .trait-selector {
    padding: 15px;
    max-width: 280px;
  }

  h3 {
    font-size: 1.1rem;
    margin: 0 0 12px 0;
  }

  .traits {
    gap: 8px;
  }

  .trait-btn {
    padding: 10px 15px;
    font-size: 0.9rem;
  }
}

/* Mobile - 2 Spalten beibehalten für konsistente Reihenfolge */
@media (max-width: 480px) {
  .trait-selector {
    padding: 12px;
    max-width: 90vw;
  }

  h3 {
    font-size: 1rem;
    margin: 0 0 10px 0;
  }

  .traits {
    grid-template-columns: repeat(2, 1fr);
    gap: 6px;
  }

  .trait-btn {
    padding: 8px 10px;
    font-size: 0.8rem;
  }

  .trait-btn:hover {
    transform: scale(1.02);
  }

  .trait-btn.selected {
    transform: scale(1.05);
  }
}
</style>
