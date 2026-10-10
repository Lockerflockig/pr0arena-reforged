<script setup lang="ts">
import { computed } from 'vue'
import type { Card } from '../types/game'

const props = defineProps<{
  hand: Card[]
  selectedCards: number[]
  confirmed: boolean
}>()

const emit = defineEmits<{
  toggle: [cardId: number]
  confirm: []
  skip: []
}>()

// Defensive: Stelle sicher dass hand und selectedCards immer Arrays sind
const safeHand = computed(() => props.hand || [])
const safeSelectedCards = computed(() => props.selectedCards || [])
const selectedCount = computed(() => safeSelectedCards.value.length)

function isSelected(cardId: number): boolean {
  return safeSelectedCards.value.includes(cardId)
}

function onCardClick(cardId: number) {
  if (!props.confirmed && cardId != null) {
    emit('toggle', cardId)
  }
}
</script>

<template>
  <div class="redraw-overlay">
    <div class="redraw-container">
      <div class="redraw-header">
        <h2>Karten tauschen</h2>
        <p class="redraw-hint">
          Wähle Karten aus, die du abwerfen und neu ziehen möchtest.
        </p>
      </div>

      <div class="redraw-cards">
        <div
          v-for="card in safeHand"
          :key="card?.id ?? Math.random()"
          class="redraw-card"
          :class="{ 'selected': card && isSelected(card.id), 'disabled': confirmed }"
          @click="card && onCardClick(card.id)"
        >
          <img v-if="card" :src="card.image_url" :alt="card.card_name" />
          <div v-if="card && isSelected(card.id)" class="selected-overlay">
            <span class="check-mark">✓</span>
          </div>
        </div>
      </div>

      <div class="redraw-info" v-if="!confirmed">
        <span v-if="selectedCount > 0">
          {{ selectedCount }} {{ selectedCount === 1 ? 'Karte' : 'Karten' }} zum Tauschen ausgewählt
        </span>
        <span v-else>
          Keine Karten ausgewählt
        </span>
      </div>

      <div class="redraw-actions" v-if="!confirmed">
        <button class="skip-button" @click="emit('skip')">
          Behalten
        </button>
        <button
          class="confirm-button"
          :disabled="selectedCount === 0"
          @click="emit('confirm')"
        >
          {{ selectedCount > 0 ? `${selectedCount} Karte${selectedCount > 1 ? 'n' : ''} tauschen` : 'Tauschen' }}
        </button>
      </div>

      <div class="waiting-state" v-else>
        <div class="spinner"></div>
        <p>Warte auf Server...</p>
      </div>
    </div>
  </div>
</template>

<style scoped>
.redraw-overlay {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  bottom: 0;
  background: rgba(0, 0, 0, 0.85);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 1000;
  padding: 20px;
}

.redraw-container {
  background: linear-gradient(135deg, #1a1a2e 0%, #16213e 100%);
  border: 3px solid gold;
  border-radius: 20px;
  padding: 30px;
  max-width: 900px;
  width: 100%;
  text-align: center;
  box-shadow: 0 0 50px rgba(255, 215, 0, 0.3);
}

.redraw-header h2 {
  color: gold;
  font-size: 2rem;
  margin: 0 0 10px 0;
  text-shadow: 0 0 15px rgba(255, 215, 0, 0.5);
}

.redraw-hint {
  color: #aaa;
  font-size: 1.1rem;
  margin: 0 0 25px 0;
}

.redraw-cards {
  display: flex;
  justify-content: center;
  flex-wrap: wrap;
  gap: 15px;
  margin-bottom: 20px;
}

.redraw-card {
  width: 140px;
  cursor: pointer;
  transition: transform 0.3s ease, box-shadow 0.3s ease;
  border-radius: 12px;
  overflow: hidden;
  position: relative;
  border: 3px solid transparent;
}

.redraw-card:hover:not(.disabled) {
  transform: translateY(-10px) scale(1.05);
}

.redraw-card.selected {
  border-color: #00ff00;
  box-shadow: 0 0 25px rgba(0, 255, 0, 0.6);
  transform: scale(1.05);
}

.redraw-card.disabled {
  opacity: 0.6;
  cursor: not-allowed;
}

.redraw-card img {
  width: 100%;
  display: block;
}

.selected-overlay {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  bottom: 0;
  background: rgba(0, 255, 0, 0.3);
  display: flex;
  align-items: center;
  justify-content: center;
}

.check-mark {
  font-size: 4rem;
  color: #00ff00;
  text-shadow: 0 0 10px rgba(0, 255, 0, 0.8);
}

.redraw-info {
  color: #ccc;
  font-size: 1.1rem;
  margin-bottom: 20px;
  min-height: 1.5em;
}

.redraw-actions {
  display: flex;
  justify-content: center;
  gap: 20px;
}

.skip-button,
.confirm-button {
  padding: 15px 40px;
  font-size: 1.2rem;
  font-weight: bold;
  border-radius: 12px;
  cursor: pointer;
  transition: all 0.3s ease;
  text-transform: uppercase;
  letter-spacing: 1px;
}

.skip-button {
  background: rgba(100, 100, 100, 0.5);
  color: #ccc;
  border: 2px solid #666;
}

.skip-button:hover {
  background: rgba(100, 100, 100, 0.8);
  border-color: #888;
}

.confirm-button {
  background: linear-gradient(135deg, #667eea 0%, #764ba2 100%);
  color: white;
  border: 2px solid gold;
}

.confirm-button:hover:not(:disabled) {
  transform: translateY(-3px);
  box-shadow: 0 8px 25px rgba(102, 126, 234, 0.5);
}

.confirm-button:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.waiting-state {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 15px;
  padding: 20px;
}

.waiting-state p {
  color: gold;
  font-size: 1.2rem;
}

.spinner {
  width: 40px;
  height: 40px;
  border: 4px solid rgba(255, 215, 0, 0.2);
  border-top-color: gold;
  border-radius: 50%;
  animation: spin 1s linear infinite;
}

@keyframes spin {
  to { transform: rotate(360deg); }
}

/* Tablet */
@media (max-width: 768px) {
  .redraw-container {
    padding: 20px;
  }

  .redraw-header h2 {
    font-size: 1.6rem;
  }

  .redraw-hint {
    font-size: 1rem;
  }

  .redraw-card {
    width: 110px;
  }

  .check-mark {
    font-size: 3rem;
  }

  .skip-button,
  .confirm-button {
    padding: 12px 25px;
    font-size: 1rem;
  }
}

/* Mobile */
@media (max-width: 480px) {
  .redraw-overlay {
    padding: 10px;
  }

  .redraw-container {
    padding: 15px;
    border-radius: 15px;
  }

  .redraw-header h2 {
    font-size: 1.3rem;
  }

  .redraw-hint {
    font-size: 0.9rem;
    margin-bottom: 15px;
  }

  .redraw-cards {
    gap: 8px;
  }

  .redraw-card {
    width: 60px;
    border-width: 2px;
  }

  .check-mark {
    font-size: 2rem;
  }

  .redraw-info {
    font-size: 0.95rem;
    margin-bottom: 15px;
  }

  .redraw-actions {
    flex-direction: column;
    gap: 10px;
  }

  .skip-button,
  .confirm-button {
    padding: 12px 20px;
    font-size: 0.95rem;
    width: 100%;
  }
}
</style>
