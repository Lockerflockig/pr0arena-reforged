<script setup lang="ts">
import { playClickSound } from '../utils/sounds'

export interface Deck {
  id: number
  name: string
  image?: string
}

defineProps<{
  decks: Deck[]
  selectedDeck: Deck | null
}>()

const emit = defineEmits<{
  select: [deck: Deck]
}>()

function onDeckSelect(deck: Deck) {
  playClickSound()
  emit('select', deck)
}
</script>

<template>
  <div class="deck-selector">
    <h2>Deck auswählen</h2>
    <!-- Kein Deck vorhanden -->
    <div v-if="decks.length === 0" class="no-decks-state">
      <div class="no-decks-icon">🎴</div>
      <p>Kein Deck vorhanden</p>
      <p class="no-decks-hint">Gehe zur Deck-Verwaltung, um dein erstes Deck zu erstellen.</p>
    </div>
    <!-- Deck Liste -->
    <div v-else class="deck-list">
      <div
        v-for="deck in decks"
        :key="deck.id"
        class="deck-item"
        :class="{ selected: selectedDeck?.id === deck.id }"
        @click="onDeckSelect(deck)"
      >
        <div class="deck-image">
          <img v-if="deck.image" :src="deck.image" :alt="deck.name" />
          <img v-else src="/images/card_back.png" alt="Deck" />
        </div>
        <div class="deck-info">
          <span class="deck-name">{{ deck.name }}</span>
          <span class="deck-count">20 Karten</span>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.deck-selector {
  background: rgba(0, 0, 0, 0.7);
  border: 2px solid #333;
  border-radius: 15px;
  padding: 20px;
  backdrop-filter: blur(5px);
}

h2 {
  color: gold;
  margin: 0 0 20px 0;
  text-align: center;
}

.deck-list {
  display: flex;
  gap: 15px;
  flex-wrap: wrap;
  justify-content: center;
}

.deck-item {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  padding: 15px;
  background: rgba(26, 26, 46, 0.8);
  border: 2px solid #444;
  border-radius: 10px;
  cursor: pointer;
  transition: all 0.3s ease;
}

.deck-item:hover {
  border-color: gold;
  transform: translateY(-5px);
}

.deck-item.selected {
  border-color: #00ff00;
  box-shadow: 0 0 20px rgba(0, 255, 0, 0.4);
}

.deck-image {
  width: 80px;
  height: 120px;
  border-radius: 8px;
  overflow: hidden;
}

.deck-image img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.deck-info {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 5px;
}

.deck-name {
  color: white;
  font-weight: bold;
}

.deck-count {
  color: #888;
  font-size: 0.9rem;
}

.no-decks-state {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  padding: 20px;
  text-align: center;
}

.no-decks-icon {
  font-size: 3rem;
}

.no-decks-state p {
  color: #ccc;
  margin: 0;
  font-size: 1rem;
}

.no-decks-hint {
  color: #888 !important;
  font-size: 0.9rem !important;
  font-style: italic;
}
</style>
