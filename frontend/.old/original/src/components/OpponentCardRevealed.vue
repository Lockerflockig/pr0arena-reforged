<script setup lang="ts">
import type { Card, Trait } from '../types/game'
import { getTraitLabel } from '../utils/cardHelpers'
import GameCard from './GameCard.vue'

const props = defineProps<{
  card: Card
  trait: Trait
}>()

// Traits dynamisch aus combat_values lesen
const traits = props.card.combat_values
</script>

<template>
  <div class="opponent-card-revealed">
    <div class="reveal-header">
      <div class="icon">👁‍🗨</div>
      <h3>Gegner hat gewählt!</h3>
    </div>

    <div class="card-display">
      <GameCard :card="card" />

      <div class="traits">
        <div
          v-for="cv in traits"
          :key="cv.unit"
          class="trait-row"
          :class="{ selected: cv.unit === trait }"
        >
          <span class="trait-label">{{ getTraitLabel(cv.unit) }}</span>
          <span class="trait-value">{{ cv.value }}</span>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.opponent-card-revealed {
  background: rgba(26, 26, 46, 0.95);
  border: 3px solid #ff6b6b;
  border-radius: 20px;
  padding: 25px;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 20px;
  box-shadow: 0 0 40px rgba(255, 107, 107, 0.4);
  animation: revealPulse 2s ease-in-out infinite;
}

@keyframes revealPulse {
  0%, 100% {
    box-shadow: 0 0 40px rgba(255, 107, 107, 0.4);
  }
  50% {
    box-shadow: 0 0 60px rgba(255, 107, 107, 0.6);
  }
}

.reveal-header {
  display: flex;
  align-items: center;
  gap: 15px;
}

.icon {
  font-size: 2rem;
  animation: blink 1.5s ease-in-out infinite;
}

@keyframes blink {
  0%, 100% { opacity: 1; }
  50% { opacity: 0.3; }
}

.reveal-header h3 {
  color: #ff6b6b;
  font-size: 1.8rem;
  margin: 0;
  text-shadow: 0 0 10px rgba(255, 107, 107, 0.5);
}

.card-display {
  display: flex;
  gap: 25px;
  align-items: center;
}

.traits {
  display: flex;
  flex-direction: column;
  gap: 8px;
  background: rgba(0, 0, 0, 0.3);
  padding: 15px;
  border-radius: 10px;
}

.trait-row {
  display: flex;
  justify-content: space-between;
  gap: 20px;
  padding: 8px 12px;
  border-radius: 6px;
  transition: all 0.3s ease;
}

.trait-row.selected {
  background: rgba(255, 215, 0, 0.3);
  border: 2px solid gold;
  box-shadow: 0 0 20px rgba(255, 215, 0, 0.5);
  transform: scale(1.05);
}

.trait-label {
  color: #aaa;
  font-size: 0.9rem;
  font-weight: bold;
  text-transform: uppercase;
}

.trait-row.selected .trait-label {
  color: gold;
}

.trait-value {
  color: white;
  font-size: 1.2rem;
  font-weight: bold;
  min-width: 40px;
  text-align: right;
}

.trait-row.selected .trait-value {
  color: gold;
  font-size: 1.4rem;
}

/* Tablet */
@media (max-width: 768px) {
  .opponent-card-revealed {
    padding: 20px;
    gap: 15px;
  }

  .reveal-header h3 {
    font-size: 1.5rem;
  }

  .icon {
    font-size: 1.8rem;
  }

  .card-display {
    gap: 20px;
  }

  .traits {
    padding: 12px;
    gap: 6px;
  }

  .trait-label {
    font-size: 0.8rem;
  }

  .trait-value {
    font-size: 1.1rem;
  }

  .trait-row.selected .trait-value {
    font-size: 1.3rem;
  }

  .counter-hint p {
    font-size: 1rem;
  }
}

/* Mobile */
@media (max-width: 480px) {
  .opponent-card-revealed {
    padding: 15px;
    gap: 12px;
  }

  .reveal-header {
    gap: 10px;
  }

  .reveal-header h3 {
    font-size: 1.2rem;
  }

  .icon {
    font-size: 1.5rem;
  }

  .card-display {
    flex-direction: column;
    gap: 15px;
  }

  .traits {
    padding: 10px;
    gap: 5px;
    width: 100%;
  }

  .trait-row {
    padding: 6px 10px;
    gap: 10px;
  }

  .trait-label {
    font-size: 0.7rem;
  }

  .trait-value {
    font-size: 1rem;
    min-width: 30px;
  }

  .trait-row.selected .trait-value {
    font-size: 1.2rem;
  }

  .counter-hint {
    padding: 10px 15px;
  }

  .counter-hint p {
    font-size: 0.9rem;
  }
}
</style>
