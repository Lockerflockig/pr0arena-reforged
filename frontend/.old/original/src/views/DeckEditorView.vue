<script setup lang="ts">
import { ref, computed, onMounted, watch } from 'vue'
import { useGameStore } from '../stores/gameStore'
import { getUserCards, saveDeck, deleteDeck, getDeckCards } from '../services/websocket'
import { playClickSound } from '../utils/sounds'
import { useSeason } from '../composables/useSeason'
import type { Deck, UserCard } from '../types/game'

const store = useGameStore()
const { background } = useSeason()

// Bestätigungs-Dialog State
const showDeleteConfirm = ref(false)
const deckToDelete = ref<Deck | null>(null)

// Varianten-Auswahl State
const showVariantSelector = ref(false)
const variantCards = ref<UserCard[]>([])
const selectedBaseCardName = ref('')

// Computed
const userCards = computed(() => store.deckEditorUserCards)
const availableDecks = computed(() => store.availableDecks)
const selectedCardIds = computed(() => store.deckEditorSelectedCardIds)
const loadedDeckCards = computed(() => store.deckEditorDeckCards)
const deckName = computed({
  get: () => store.deckEditorDeckName,
  set: (value: string) => store.setDeckName(value)
})
const isLoading = computed(() => store.deckEditorLoading)
const isSaving = computed(() => store.deckEditorSaving)
const error = computed(() => store.deckEditorError)
const editingDeckId = computed(() => store.deckEditorDeckId)
const isDirty = computed(() => store.deckEditorIsDirty)

// Prüft ob gerade ein Deck bearbeitet oder erstellt wird
const isEditing = computed(() => editingDeckId.value !== null || deckName.value.trim() !== '')

// Karten die nicht im Deck sind (verfügbar zum Hinzufügen)
const availableCards = computed(() => {
  return userCards.value.filter(card => !selectedCardIds.value.includes(card.id))
})

// Karten die im Deck sind
// Versuche zuerst aus userCards zu finden, sonst aus loadedDeckCards
const deckCards = computed(() => {
  return selectedCardIds.value.map(cardId => {
    // Erst in userCards suchen
    const userCard = userCards.value.find(c => c.id === cardId)
    if (userCard) {
      return {
        id: userCard.id,
        name: userCard.name,
        base_card_id: userCard.base_card_id,
        image_url: userCard.thumbnail_url
      }
    }
    // Fallback: In loadedDeckCards suchen
    const deckCard = loadedDeckCards.value.find(c => c.id === cardId)
    if (deckCard) {
      return deckCard
    }
    // Nicht gefunden - sollte nicht passieren
    return null
  }).filter(c => c !== null)
})

// Prüft ob eine base_card_id bereits im Deck ist
function isBaseCardInDeck(baseCardId: number): boolean {
  return deckCards.value.some(card => card.base_card_id === baseCardId)
}

// Gruppierte Karten nach base_card_id (zeigt nur eine Karte pro Base)
interface CardGroup {
  baseCardId: number
  displayCard: UserCard
  variants: UserCard[]
  variantCount: number
  isInDeck: boolean
  selectedVariantId: number | null
}

const groupedCards = computed<CardGroup[]>(() => {
  const groups = new Map<number, UserCard[]>()

  // Gruppiere alle Karten nach base_card_id
  for (const card of userCards.value) {
    const existing = groups.get(card.base_card_id) || []
    existing.push(card)
    groups.set(card.base_card_id, existing)
  }

  // Erstelle CardGroup Array
  return Array.from(groups.entries())
    .filter(([, variants]) => variants.length > 0)
    .map(([baseCardId, variants]) => {
      // Finde die ausgewählte Variante (falls im Deck)
      const selectedVariant = variants.find(v => selectedCardIds.value.includes(v.id))
      // Finde die Base-Karte (internal_name endet mit "Common") für das Thumbnail
      const baseCard = variants.find(v => /Common$/i.test(v.internal_name ?? '')) ?? variants[0]!

      return {
        baseCardId,
        displayCard: baseCard,
        variants,
        variantCount: variants.length,
        isInDeck: selectedVariant !== undefined,
        selectedVariantId: selectedVariant?.id ?? null
      }
    })
})

// Lifecycle
onMounted(() => {
  // Lade User-Karten wenn View geöffnet wird
  getUserCards()
})

// Functions
function goBack() {
  playClickSound()
  store.leaveDeckEditor()
}

function selectDeck(deck: Deck) {
  playClickSound()
  store.editDeck(deck.id)
  getDeckCards(deck.id)
}

function createNew() {
  playClickSound()
  store.createNewDeck()
}

function toggleCard(cardId: number) {
  // Nur erlauben wenn ein Deck bearbeitet/erstellt wird
  if (!isEditing.value) return
  playClickSound()
  store.toggleCardSelection(cardId)
}

// Klick auf eine gruppierte Karte
function handleCardGroupClick(group: CardGroup) {
  if (!isEditing.value) return
  playClickSound()

  if (group.isInDeck) {
    // Karte aus dem Deck entfernen
    if (group.selectedVariantId) {
      store.toggleCardSelection(group.selectedVariantId)
    }
  } else if (group.variantCount === 1 && group.variants[0]) {
    // Nur eine Variante - direkt hinzufügen
    store.toggleCardSelection(group.variants[0].id)
  } else {
    // Mehrere Varianten - Modal öffnen
    openVariantSelector(group)
  }
}

// Varianten-Auswahl Modal öffnen
function openVariantSelector(group: CardGroup) {
  variantCards.value = group.variants
  selectedBaseCardName.value = group.displayCard.name
  showVariantSelector.value = true
}

// Variante auswählen
function selectVariant(cardId: number) {
  playClickSound()
  store.toggleCardSelection(cardId)
  closeVariantSelector()
}

// Varianten-Selector schließen
function closeVariantSelector() {
  showVariantSelector.value = false
  variantCards.value = []
  selectedBaseCardName.value = ''
}

// Fallback für fehlgeschlagene Bilder
function handleImageError(event: Event) {
  const img = event.target as HTMLImageElement
  if (img && !img.dataset.fallback) {
    img.dataset.fallback = 'true'
    img.src = '/images/card_back.png'
  }
}

function saveCurrentDeck() {
  playClickSound()
  if (store.saveDeckStart()) {
    saveDeck(
      store.deckEditorDeckName,
      store.deckEditorSelectedCardIds,
      store.deckEditorDeckId ?? undefined
    )
  }
}

function confirmDeleteDeck(deck: Deck) {
  playClickSound()
  deckToDelete.value = deck
  showDeleteConfirm.value = true
}

function cancelDelete() {
  playClickSound()
  showDeleteConfirm.value = false
  deckToDelete.value = null
}

function executeDelete() {
  playClickSound()
  if (deckToDelete.value) {
    store.deleteDeckStart(deckToDelete.value.id)
    deleteDeck(deckToDelete.value.id)
  }
  showDeleteConfirm.value = false
  deckToDelete.value = null
}

// Watch für Fehler vom Server (kommt als error message)
watch(() => store.lastError, (newError) => {
  if (newError && store.currentView === 'deck_editor') {
    store.setDeckEditorError(newError)
    store.deckEditorSaving = false
  }
})
</script>

<template>
  <div class="deck-editor" :style="{ backgroundImage: `url('${background}')` }">
    <div class="deck-editor-header">
      <button class="back-btn" @click="goBack">
        <svg viewBox="0 0 24 24" width="24" height="24">
          <path fill="currentColor" d="M20 11H7.83l5.59-5.59L12 4l-8 8 8 8 1.41-1.41L7.83 13H20v-2z"/>
        </svg>
        Zurück
      </button>
      <h1>Deck-Editor</h1>
    </div>

    <!-- Loading State -->
    <div v-if="isLoading" class="loading-state">
      <div class="spinner"></div>
      <p>Lade Karten...</p>
    </div>

    <div v-else class="deck-editor-content">
      <!-- Linke Seite: Deck-Liste -->
      <div class="deck-list-panel">
        <h2>Meine Decks</h2>
        <button class="new-deck-btn" @click="createNew">
          <svg viewBox="0 0 24 24" width="20" height="20">
            <path fill="currentColor" d="M19 13h-6v6h-2v-6H5v-2h6V5h2v6h6v2z"/>
          </svg>
          Neues Deck
        </button>

        <div class="deck-items">
          <div
            v-for="deck in availableDecks"
            :key="deck.id"
            class="deck-item"
            :class="{ active: editingDeckId === deck.id }"
            @click="selectDeck(deck)"
          >
            <div class="deck-item-info">
              <img v-if="deck.image" :src="deck.image" :alt="deck.name" class="deck-thumb" />
              <img v-else src="/images/card_back.png" alt="Deck" class="deck-thumb" />
              <span class="deck-item-name">{{ deck.name }}</span>
            </div>
            <button
              class="delete-btn"
              @click.stop="confirmDeleteDeck(deck)"
              title="Deck löschen"
            >
              <svg viewBox="0 0 24 24" width="18" height="18">
                <path fill="currentColor" d="M6 19c0 1.1.9 2 2 2h8c1.1 0 2-.9 2-2V7H6v12zM19 4h-3.5l-1-1h-5l-1 1H5v2h14V4z"/>
              </svg>
            </button>
          </div>

          <div v-if="availableDecks.length === 0" class="no-decks">
            <p>Noch keine Decks vorhanden</p>
          </div>
        </div>
      </div>

      <!-- Mitte: Deck-Bearbeitung -->
      <div class="deck-edit-panel">
        <div v-if="editingDeckId !== null || deckName" class="deck-form">
          <h2>{{ editingDeckId ? 'Deck bearbeiten' : 'Neues Deck' }}</h2>

          <div class="form-group">
            <label for="deckName">Deck-Name:</label>
            <input
              id="deckName"
              type="text"
              v-model="deckName"
              placeholder="Deck-Name eingeben..."
              maxlength="50"
            />
          </div>

          <div class="deck-cards-section">
            <h3>Karten im Deck ({{ selectedCardIds.length }})</h3>
            <div class="deck-cards-grid">
              <div
                v-for="card in deckCards"
                :key="card.id"
                class="card-item in-deck"
                @click="toggleCard(card.id)"
                :title="`${card.name} - Klicken zum Entfernen`"
              >
                <img :src="card.image_url" :alt="card.name" @error="handleImageError" />
                <div class="card-overlay remove">
                  <svg viewBox="0 0 24 24" width="24" height="24">
                    <path fill="currentColor" d="M19 13H5v-2h14v2z"/>
                  </svg>
                </div>
                <span class="card-name">{{ card.name }}</span>
              </div>
            </div>
            <p v-if="deckCards.length === 0" class="empty-hint">
              Wähle Karten aus der rechten Seite aus
            </p>
          </div>

          <!-- Error Message -->
          <div v-if="error" class="error-message">
            {{ error }}
          </div>

          <!-- Save Button -->
          <button
            class="save-btn"
            :class="{ saved: !isDirty && editingDeckId }"
            @click="saveCurrentDeck"
            :disabled="isSaving || selectedCardIds.length === 0 || (!isDirty && editingDeckId !== null)"
          >
            <span v-if="isSaving" class="spinner-small"></span>
            <template v-else>
              <span v-if="!isDirty && editingDeckId">✓ Gespeichert</span>
              <span v-else-if="editingDeckId">Speichern</span>
              <span v-else>Deck erstellen</span>
            </template>
          </button>
        </div>

        <div v-else class="no-deck-selected">
          <img src="/images/card_back.png" alt="Kartenrücken" class="placeholder-card" />
          <p>Wähle ein Deck aus oder erstelle ein neues</p>
        </div>
      </div>

      <!-- Rechte Seite: Verfügbare Karten (gruppiert) -->
      <div class="available-cards-panel">
        <h2>Verfügbare Karten ({{ groupedCards.length }})</h2>
        <div class="available-cards-grid">
          <div
            v-for="group in groupedCards"
            :key="group.baseCardId"
            class="card-item"
            :class="{
              selected: group.isInDeck,
              disabled: !isEditing
            }"
            @click="handleCardGroupClick(group)"
            :title="!isEditing ? `${group.displayCard.name} - Wähle erst ein Deck aus` : group.isInDeck ? `${group.displayCard.name} - Im Deck (klicken zum Entfernen)` : group.variantCount > 1 ? `${group.displayCard.name} - ${group.variantCount} Varianten verfügbar` : `${group.displayCard.name} - Klicken zum Hinzufügen`"
          >
            <img :src="group.displayCard.thumbnail_url" :alt="group.displayCard.name" @error="handleImageError" />
            <div v-if="group.isInDeck" class="card-overlay selected">
              <svg viewBox="0 0 24 24" width="24" height="24">
                <path fill="currentColor" d="M9 16.17L4.83 12l-1.42 1.41L9 19 21 7l-1.41-1.41z"/>
              </svg>
            </div>
            <!-- Varianten-Badge -->
            <div v-if="group.variantCount > 1 && !group.isInDeck" class="variant-badge">
              {{ group.variantCount }}
            </div>
            <span class="card-name">{{ group.displayCard.name }}</span>
          </div>
        </div>
        <p v-if="groupedCards.length === 0" class="empty-hint">
          Du hast noch keine Karten
        </p>
      </div>
    </div>

    <!-- Delete Confirmation Modal -->
    <Teleport to="body">
      <div v-if="showDeleteConfirm" class="modal-overlay" @click="cancelDelete">
        <div class="modal-content" @click.stop>
          <h3>Deck löschen?</h3>
          <p>Möchtest du das Deck "{{ deckToDelete?.name }}" wirklich löschen?</p>
          <div class="modal-actions">
            <button class="cancel-btn" @click="cancelDelete">Abbrechen</button>
            <button class="confirm-delete-btn" @click="executeDelete">Löschen</button>
          </div>
        </div>
      </div>
    </Teleport>

    <!-- Varianten-Auswahl Modal -->
    <Teleport to="body">
      <div v-if="showVariantSelector" class="modal-overlay" @click="closeVariantSelector">
        <div class="variant-modal" @click.stop>
          <h3>Variante wählen: {{ selectedBaseCardName }}</h3>
          <p class="variant-hint">Wähle eine der {{ variantCards.length }} verfügbaren Varianten:</p>
          <div class="variant-grid">
            <div
              v-for="card in variantCards"
              :key="card.id"
              class="variant-card"
              @click="selectVariant(card.id)"
            >
              <img :src="card.thumbnail_url" :alt="card.name" @error="handleImageError" />
              <span class="variant-name">{{ card.name }}</span>
            </div>
          </div>
          <button class="cancel-btn variant-cancel" @click="closeVariantSelector">Abbrechen</button>
        </div>
      </div>
    </Teleport>
  </div>
</template>

<style scoped>
.deck-editor {
  height: 100dvh;
  width: 100vw;
  background-size: cover;
  background-position: center center;
  background-repeat: no-repeat;
  background-attachment: fixed;
  padding: 20px;
  padding-top: max(20px, env(safe-area-inset-top, 20px));
  display: flex;
  flex-direction: column;
  overflow: hidden;
  box-sizing: border-box;
}

.deck-editor-header {
  display: flex;
  align-items: center;
  gap: 20px;
  margin-bottom: 20px;
  flex-shrink: 0;
}

.back-btn {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 10px 20px;
  background: rgba(26, 26, 46, 0.9);
  border: 2px solid #666;
  border-radius: 8px;
  color: #fff;
  cursor: pointer;
  transition: all 0.2s ease;
}

.back-btn:hover {
  border-color: gold;
  background: rgba(255, 215, 0, 0.1);
}

h1 {
  color: gold;
  font-size: 2rem;
  margin: 0;
  text-shadow: 0 0 20px rgba(255, 215, 0, 0.5), 2px 2px 4px rgba(0, 0, 0, 0.8);
}

.loading-state {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  flex: 1;
  gap: 20px;
}

.loading-state p {
  color: #aaa;
  font-size: 1.2rem;
}

.spinner {
  width: 50px;
  height: 50px;
  border: 4px solid rgba(255, 215, 0, 0.2);
  border-top-color: gold;
  border-radius: 50%;
  animation: spin 1s linear infinite;
}

@keyframes spin {
  to { transform: rotate(360deg); }
}

.deck-editor-content {
  display: grid;
  grid-template-columns: clamp(200px, 15vw, 280px) 1fr clamp(350px, 30vw, 600px);
  gap: 20px;
  flex: 1;
  min-height: 0;
}

/* Deck List Panel */
.deck-list-panel {
  background: rgba(0, 0, 0, 0.7);
  border: 2px solid #333;
  border-radius: 15px;
  padding: 20px;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.deck-list-panel h2 {
  color: gold;
  margin: 0 0 15px 0;
  font-size: 1.2rem;
  flex-shrink: 0;
}

.new-deck-btn {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 12px;
  background: linear-gradient(135deg, #2ecc71 0%, #27ae60 100%);
  border: none;
  border-radius: 8px;
  color: white;
  font-weight: bold;
  cursor: pointer;
  transition: all 0.2s ease;
  margin-bottom: 15px;
  flex-shrink: 0;
}

.new-deck-btn:hover {
  transform: translateY(-2px);
  box-shadow: 0 4px 15px rgba(46, 204, 113, 0.4);
}

.deck-items {
  flex: 1;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.deck-item {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 10px;
  background: rgba(26, 26, 46, 0.8);
  border: 2px solid #444;
  border-radius: 8px;
  cursor: pointer;
  transition: all 0.2s ease;
}

.deck-item:hover {
  border-color: gold;
}

.deck-item.active {
  border-color: #00ff00;
  box-shadow: 0 0 15px rgba(0, 255, 0, 0.3);
}

.deck-item-info {
  display: flex;
  align-items: center;
  gap: 10px;
}

.deck-thumb {
  width: 40px;
  height: 60px;
  object-fit: cover;
  border-radius: 4px;
}

.deck-item-name {
  color: white;
  font-weight: 500;
}

.delete-btn {
  padding: 6px;
  background: rgba(231, 76, 60, 0.2);
  border: 1px solid #e74c3c;
  border-radius: 4px;
  color: #e74c3c;
  cursor: pointer;
  transition: all 0.2s ease;
}

.delete-btn:hover {
  background: #e74c3c;
  color: white;
}

.no-decks {
  text-align: center;
  padding: 20px;
  color: #888;
}

/* Deck Edit Panel */
.deck-edit-panel {
  background: rgba(0, 0, 0, 0.7);
  border: 2px solid #333;
  border-radius: 15px;
  padding: 20px;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.deck-form {
  display: flex;
  flex-direction: column;
  height: 100%;
}

.deck-form h2 {
  color: gold;
  margin: 0 0 20px 0;
  flex-shrink: 0;
}

.form-group {
  margin-bottom: 20px;
  flex-shrink: 0;
}

.form-group label {
  display: block;
  color: #ccc;
  margin-bottom: 8px;
}

.form-group input {
  width: 100%;
  padding: 12px 15px;
  background: rgba(26, 26, 46, 0.8);
  border: 2px solid #444;
  border-radius: 8px;
  color: white;
  font-size: 1rem;
  transition: border-color 0.2s ease;
}

.form-group input:focus {
  outline: none;
  border-color: gold;
}

.deck-cards-section {
  flex: 1;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.deck-cards-section h3 {
  color: #ccc;
  margin: 0 0 15px 0;
  font-size: 1rem;
  flex-shrink: 0;
}

.deck-cards-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, 80px);
  gap: 10px;
  overflow-y: auto;
  flex: 1;
  padding: 5px;
  justify-content: start;
  align-content: start;
}

.error-message {
  background: rgba(231, 76, 60, 0.2);
  border: 1px solid #e74c3c;
  border-radius: 8px;
  padding: 12px;
  color: #e74c3c;
  margin: 15px 0;
}

.save-btn {
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 10px;
  padding: 15px;
  background: linear-gradient(135deg, gold 0%, #f39c12 100%);
  border: none;
  border-radius: 8px;
  color: #1a1a2e;
  font-weight: bold;
  font-size: 1.1rem;
  cursor: pointer;
  transition: all 0.2s ease;
  margin-top: 15px;
  flex-shrink: 0;
}

.save-btn:hover:not(:disabled) {
  transform: translateY(-2px);
  box-shadow: 0 4px 15px rgba(255, 215, 0, 0.4);
}

.save-btn:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.save-btn.saved {
  background: linear-gradient(135deg, #2ecc71 0%, #27ae60 100%);
  color: white;
  opacity: 1;
  cursor: default;
}

.save-btn.saved:hover {
  transform: none;
  box-shadow: none;
}

.spinner-small {
  width: 20px;
  height: 20px;
  border: 3px solid rgba(26, 26, 46, 0.3);
  border-top-color: #1a1a2e;
  border-radius: 50%;
  animation: spin 1s linear infinite;
}

.no-deck-selected {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  height: 100%;
  gap: 20px;
}

.placeholder-card {
  width: clamp(100px, 10vw, 150px);
  height: auto;
  border-radius: 8px;
  opacity: 0.6;
}

.no-deck-selected p {
  color: #888;
  font-size: 1.1rem;
}

/* Available Cards Panel */
.available-cards-panel {
  background: rgba(0, 0, 0, 0.7);
  border: 2px solid #333;
  border-radius: 15px;
  padding: 20px;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.available-cards-panel h2 {
  color: gold;
  margin: 0 0 15px 0;
  font-size: 1.2rem;
  flex-shrink: 0;
}

.available-cards-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, clamp(100px, 8vw, 180px));
  gap: clamp(8px, 0.5vw, 15px);
  overflow-y: auto;
  flex: 1;
  padding: 5px;
  justify-content: start;
  align-content: start;
}

.available-cards-grid .card-item {
  width: clamp(100px, 8vw, 180px);
  height: clamp(150px, 12vw, 270px);
}

/* Card Item */
.card-item {
  position: relative;
  cursor: pointer;
  border-radius: 8px;
  overflow: hidden;
  border: 2px solid transparent;
  transition: all 0.2s ease;
  width: 80px;
  height: 120px;
  background: rgba(26, 26, 46, 0.8);
}

.card-item img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
  background: url('/images/card_back.png') center/cover no-repeat;
}

.card-item:hover {
  transform: scale(1.05);
  border-color: gold;
}

.card-item.selected {
  border-color: #00ff00;
  box-shadow: 0 0 10px rgba(0, 255, 0, 0.4);
}

.card-item.in-deck {
  border-color: #3498db;
}

.card-item.in-deck:hover {
  border-color: #e74c3c;
}

.card-item.disabled {
  opacity: 0.4;
  cursor: not-allowed;
}

.card-item.disabled:hover {
  transform: none;
  border-color: transparent;
}

.card-item.same-base {
  border-color: #f39c12;
  opacity: 0.8;
}

.card-item.same-base:hover {
  border-color: #f1c40f;
  opacity: 1;
}

.card-overlay {
  position: absolute;
  top: 50%;
  left: 50%;
  transform: translate(-50%, -50%);
  width: 40px;
  height: 40px;
  border-radius: 50%;
  display: flex;
  align-items: center;
  justify-content: center;
}

.card-overlay.selected {
  background: rgba(0, 255, 0, 0.9);
  color: white;
}

.card-overlay.remove {
  background: rgba(231, 76, 60, 0.9);
  color: white;
  opacity: 0;
  transition: opacity 0.2s ease;
}

.card-item.in-deck:hover .card-overlay.remove {
  opacity: 1;
}

.card-overlay.swap {
  background: rgba(243, 156, 18, 0.9);
  color: white;
  opacity: 0;
  transition: opacity 0.2s ease;
}

.card-item.same-base:hover .card-overlay.swap {
  opacity: 1;
}

.card-name {
  position: absolute;
  bottom: 0;
  left: 0;
  right: 0;
  padding: 4px;
  background: rgba(0, 0, 0, 0.8);
  color: white;
  font-size: 0.7rem;
  text-align: center;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.empty-hint {
  color: #888;
  text-align: center;
  padding: 20px;
  font-style: italic;
}

/* Modal */
.modal-overlay {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  bottom: 0;
  background: rgba(0, 0, 0, 0.8);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 1000;
}

.modal-content {
  background: rgba(26, 26, 46, 0.98);
  border: 2px solid gold;
  border-radius: 15px;
  padding: 30px;
  max-width: 400px;
  width: 90%;
}

.modal-content h3 {
  color: gold;
  margin: 0 0 15px 0;
}

.modal-content p {
  color: #ccc;
  margin: 0 0 25px 0;
}

.modal-actions {
  display: flex;
  gap: 15px;
  justify-content: flex-end;
}

.cancel-btn {
  padding: 10px 20px;
  background: transparent;
  border: 2px solid #666;
  border-radius: 8px;
  color: #ccc;
  cursor: pointer;
  transition: all 0.2s ease;
}

.cancel-btn:hover {
  border-color: #999;
  color: white;
}

.confirm-delete-btn {
  padding: 10px 20px;
  background: #e74c3c;
  border: none;
  border-radius: 8px;
  color: white;
  font-weight: bold;
  cursor: pointer;
  transition: all 0.2s ease;
}

.confirm-delete-btn:hover {
  background: #c0392b;
}

/* Varianten-Badge */
.variant-badge {
  position: absolute;
  top: 4px;
  right: 4px;
  background: linear-gradient(135deg, #3498db 0%, #2980b9 100%);
  color: white;
  font-size: 0.7rem;
  font-weight: bold;
  min-width: 18px;
  height: 18px;
  border-radius: 9px;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 0 4px;
  box-shadow: 0 2px 4px rgba(0, 0, 0, 0.3);
}

/* Varianten-Selector Modal */
.variant-modal {
  background: rgba(26, 26, 46, 0.98);
  border: 2px solid gold;
  border-radius: 15px;
  padding: clamp(20px, 3vw, 40px);
  max-width: 1400px;
  width: 95%;
  height: 95vh;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
}

.variant-modal h3 {
  color: gold;
  margin: 0 0 10px 0;
  font-size: 1.4rem;
}

.variant-hint {
  color: #aaa;
  margin: 0 0 20px 0;
  font-size: 0.9rem;
}

.variant-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, clamp(140px, 12vw, 220px));
  gap: clamp(15px, 2vw, 30px);
  margin-bottom: 20px;
  justify-content: center;
  flex: 1;
  align-content: start;
}

.variant-card {
  position: relative;
  cursor: pointer;
  border-radius: 10px;
  overflow: hidden;
  border: 2px solid #444;
  transition: all 0.2s ease;
  background: rgba(26, 26, 46, 0.8);
  width: clamp(140px, 12vw, 220px);
}

.variant-card:hover {
  border-color: gold;
  transform: scale(1.05);
  box-shadow: 0 4px 15px rgba(255, 215, 0, 0.3);
}

.variant-card img {
  width: 100%;
  aspect-ratio: 2 / 3;
  object-fit: contain;
  display: block;
  background: url('/images/card_back.png') center/cover no-repeat;
}

.variant-name {
  display: block;
  padding: 10px 6px;
  background: rgba(0, 0, 0, 0.8);
  color: white;
  font-size: 0.9rem;
  text-align: center;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.variant-cancel {
  width: 100%;
  margin-top: 10px;
}

/* Responsive */
@media (max-width: 1024px) {
  .deck-editor-content {
    grid-template-columns: 1fr;
    grid-template-rows: auto auto 1fr;
  }

  .deck-list-panel {
    min-height: 140px;
    max-height: 200px;
  }

  .deck-items {
    flex-direction: row;
    flex-wrap: wrap;
  }

  .deck-item {
    flex: 0 0 auto;
  }
}

@media (max-width: 600px) {
  .deck-editor {
    padding: 10px;
    padding-top: max(10px, env(safe-area-inset-top, 10px));
  }

  .deck-editor-header {
    flex-direction: column;
    align-items: flex-start;
    gap: 10px;
  }

  h1 {
    font-size: 1.5rem;
  }

  .deck-cards-grid {
    grid-template-columns: repeat(auto-fill, 60px);
  }

  .deck-cards-grid .card-item {
    width: 60px;
    height: 90px;
  }

  .available-cards-grid {
    grid-template-columns: repeat(auto-fill, 60px);
  }

  .available-cards-grid .card-item {
    width: 60px;
    height: 90px;
  }
}
</style>
