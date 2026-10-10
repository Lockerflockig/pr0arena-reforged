<script setup lang="ts">
import { ref, computed } from 'vue'
import { useGameStore } from '../stores/gameStore'
import { useChaosCounter, useSabotage, send } from '../services/websocket'
import { playClickSound } from '../utils/sounds'

const store = useGameStore()

const emit = defineEmits<{
  mindSwap: []
}>()

// Mobile: Panel ein-/ausklappen
const isExpanded = ref(false)

function togglePanel() {
  playClickSound()
  isExpanded.value = !isExpanded.value
}

// Chaos Counter: Nur wenn Gegner am Zug ist und Karte+Trait gewählt hat
const chaosCounterDisabled = computed(() => {
  return store.chaosCounterUses === 0 ||
    store.chaosCounterActive ||  // Bereits aktiviert
    store.isMyTurn ||  // Nicht mein Zug (ich bin der Konterer)
    !store.opponentSelectedTrait  // Gegner hat noch keinen Trait gewählt
})

// Sabotage: Nur bei eigenem Zug, während Karten-/Trait-Auswahl, und wenn Gegner noch Karten im Deck hat
const sabotageDisabled = computed(() => {
  return store.sabotageUses === 0 ||
    store.chaosCounterActive ||  // Chaos Counter aktiv
    !store.isMyTurn ||
    store.opponentDeckCount === 0 ||
    // Nur während aktiver Spielphasen erlaubt (nicht während redraw, battle, game_end, etc.)
    (store.phase !== 'select_card' && store.phase !== 'select_trait')
})

// Mind Swap: Nur bei Karten- oder Trait-Auswahl und wenn Gegner Karten auf der Hand hat
// ABER: Wenn bereits im Auswahlmodus, immer erlauben (zum Abbrechen)
const mindSwapDisabled = computed(() => {
  // Wenn bereits im Auswahlmodus, nicht deaktivieren (damit man abbrechen kann)
  if (store.mindSwapSelecting) return false

  return store.mindSwapUses === 0 ||
    store.chaosCounterActive ||  // Chaos Counter aktiv
    store.opponentCardCount === 0 ||
    // Erlaubt während select_card und select_trait Phasen
    (store.phase !== 'select_card' && store.phase !== 'select_trait') ||
    !store.isMyTurn
})

function onChaosCounter() {
  console.log('[ChaosPanel] ========= CHAOS COUNTER CLICK =========')
  console.log('[ChaosPanel] chaosCounterDisabled:', chaosCounterDisabled.value)
  console.log('[ChaosPanel] hand.length:', store.hand.length)
  console.log('[ChaosPanel] opponentSelectedTrait:', store.opponentSelectedTrait)

  if (!chaosCounterDisabled.value) {
    playClickSound()
    // Wähle zufällige Handkarte aus
    const hand = store.hand
    if (hand.length === 0) {
      console.log('[ChaosPanel] ERROR: Keine Karten auf der Hand!')
      return
    }

    // Prüfe ob Gegner einen Trait gewählt hat (notwendig für Counter)
    const opponentTrait = store.opponentSelectedTrait
    if (!opponentTrait) {
      console.log('[ChaosPanel] ERROR: Gegner hat noch keinen Trait gewählt!')
      return
    }

    const randomIndex = Math.floor(Math.random() * hand.length)
    const randomCard = hand[randomIndex]

    if (!randomCard) {
      console.log('[ChaosPanel] ERROR: Zufällige Karte ist undefined!')
      return
    }

    console.log('[ChaosPanel] Zufällige Karte gewählt:', randomCard.card_name, 'ID:', randomCard.id)
    console.log('[ChaosPanel] Verwende Gegner-Trait:', opponentTrait)

    // 1. Blockiere weitere Aktionen
    store.chaosCounterActive = true
    store.chaosCounterCard = randomCard
    store.selectionLocked = true

    // 2. Setze die gewählte Karte und Trait im Store
    store.selectedCard = randomCard
    store.selectedTrait = opponentTrait

    console.log('[ChaosPanel] Store aktualisiert - selectedCard:', store.selectedCard?.card_name)
    console.log('[ChaosPanel] Store aktualisiert - selectedTrait:', store.selectedTrait)
    console.log('[ChaosPanel] Store aktualisiert - selectionLocked:', store.selectionLocked)

    // 3. Sende Chaos Counter Special an Server (Server verarbeitet die Karte automatisch)
    useChaosCounter(randomCard.id)
    console.log('[ChaosPanel] Chaos Counter an Server gesendet')

    // 4. Sende select_card und select_trait an Server - DIE KARTE WIRD GESPIELT!
    send({ type: 'select_card', card_id: randomCard.id })
    send({ type: 'select_trait', trait: opponentTrait })
    console.log('[ChaosPanel] select_card und select_trait an Server gesendet')
  }
}

function onSabotage() {
  if (!sabotageDisabled.value) {
    playClickSound()
    useSabotage()
  }
}

function onMindSwap() {
  console.log('[ChaosPanel] ========= MIND SWAP CLICK =========')
  console.log('[ChaosPanel] mindSwapDisabled:', mindSwapDisabled.value)
  console.log('[ChaosPanel] mindSwapSelecting:', store.mindSwapSelecting)
  console.log('[ChaosPanel] mindSwapUses:', store.mindSwapUses)
  console.log('[ChaosPanel] chaosCounterActive:', store.chaosCounterActive)
  console.log('[ChaosPanel] opponentCardCount:', store.opponentCardCount)
  console.log('[ChaosPanel] phase:', store.phase)
  console.log('[ChaosPanel] isMyTurn:', store.isMyTurn)

  // IMMER emittieren - die Überprüfung ist bereits im :disabled Attribut
  // Das emit togglet den Auswahl-Modus
  console.log('[ChaosPanel] Emitting mindSwap event NOW')
  emit('mindSwap')
}
</script>

<template>
  <div class="chaos-panel" :class="{ expanded: isExpanded }">
    <!-- Mobile Toggle Button -->
    <button class="chaos-toggle" @click="togglePanel">
      <span class="chaos-icon">🎲</span>
      <span class="toggle-text">Chaos!</span>
      <span class="toggle-arrow" :class="{ rotated: isExpanded }">▼</span>
    </button>

    <!-- Desktop Title (hidden on mobile) -->
    <div class="chaos-title desktop-only">
      <span class="chaos-icon">🎲</span>
      Chaos!
    </div>

    <div class="special-buttons" :class="{ 'mobile-hidden': !isExpanded }">
      <!-- Chaos Counter -->
      <button
        class="special-button chaos-counter"
        :class="{ disabled: chaosCounterDisabled }"
        :disabled="chaosCounterDisabled"
        @click="onChaosCounter"
      >
        <span class="special-icon">🎲</span>
        <span class="special-name">Chaos Counter</span>
        <span class="special-uses">({{ store.chaosCounterUses }})</span>
      </button>

      <!-- Sabotage -->
      <button
        class="special-button sabotage"
        :class="{ disabled: sabotageDisabled }"
        :disabled="sabotageDisabled"
        @click="onSabotage"
      >
        <span class="special-icon">💣</span>
        <span class="special-name">Sabotage</span>
        <span class="special-uses">({{ store.sabotageUses }})</span>
      </button>

      <!-- Mind Swap -->
      <button
        class="special-button mind-swap"
        :class="{ disabled: mindSwapDisabled, active: store.mindSwapSelecting }"
        :disabled="mindSwapDisabled"
        @click="onMindSwap"
      >
        <span class="special-icon">🔄</span>
        <span class="special-name">Mind Swap</span>
        <span class="special-uses">({{ store.mindSwapUses }})</span>
      </button>
    </div>
  </div>
</template>

<style scoped>
.chaos-panel {
  background: rgba(26, 26, 46, 0.95);
  border: 2px solid rgba(255, 100, 100, 0.5);
  border-radius: 12px;
  padding: 12px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

/* Mobile Toggle Button - hidden on desktop */
.chaos-toggle {
  display: none;
}

.chaos-title {
  color: #ff6b6b;
  font-weight: bold;
  font-size: 1rem;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
}

.chaos-icon {
  font-size: 1.1rem;
}

.special-buttons {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.special-button {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 10px 14px;
  border-radius: 8px;
  border: 2px solid transparent;
  cursor: pointer;
  font-size: 0.9rem;
  font-weight: bold;
  transition: all 0.2s ease;
  text-align: left;
}

.special-icon {
  font-size: 1.2rem;
}

.special-name {
  flex: 1;
}

.special-uses {
  color: rgba(255, 255, 255, 0.6);
  font-size: 0.85rem;
}

/* Chaos Counter */
.special-button.chaos-counter {
  background: linear-gradient(135deg, rgba(255, 100, 100, 0.3), rgba(200, 50, 50, 0.3));
  border-color: rgba(255, 100, 100, 0.5);
  color: #fff;
}

.special-button.chaos-counter:hover:not(.disabled) {
  background: linear-gradient(135deg, rgba(255, 100, 100, 0.5), rgba(200, 50, 50, 0.5));
  border-color: #ff6b6b;
  transform: translateX(3px);
}

/* Sabotage */
.special-button.sabotage {
  background: linear-gradient(135deg, rgba(255, 150, 50, 0.3), rgba(200, 100, 20, 0.3));
  border-color: rgba(255, 150, 50, 0.5);
  color: #fff;
}

.special-button.sabotage:hover:not(.disabled) {
  background: linear-gradient(135deg, rgba(255, 150, 50, 0.5), rgba(200, 100, 20, 0.5));
  border-color: #ff9632;
  transform: translateX(3px);
}

/* Mind Swap */
.special-button.mind-swap {
  background: linear-gradient(135deg, rgba(100, 150, 255, 0.3), rgba(50, 100, 200, 0.3));
  border-color: rgba(100, 150, 255, 0.5);
  color: #fff;
}

.special-button.mind-swap:hover:not(.disabled) {
  background: linear-gradient(135deg, rgba(100, 150, 255, 0.5), rgba(50, 100, 200, 0.5));
  border-color: #6496ff;
  transform: translateX(3px);
}

.special-button.mind-swap.active {
  background: linear-gradient(135deg, rgba(100, 200, 100, 0.5), rgba(50, 150, 50, 0.5));
  border-color: #64c864;
  animation: pulse 1s ease-in-out infinite;
}

/* Disabled State */
.special-button.disabled {
  opacity: 0.4;
  cursor: not-allowed;
  filter: grayscale(0.5);
}

.special-button.disabled .special-uses {
  color: rgba(255, 255, 255, 0.3);
}

@keyframes pulse {
  0%, 100% {
    box-shadow: 0 0 10px rgba(100, 200, 100, 0.3);
  }
  50% {
    box-shadow: 0 0 20px rgba(100, 200, 100, 0.6);
  }
}

/* Mobile */
@media (max-width: 600px) {
  .chaos-panel {
    padding: 0;
    gap: 0;
  }

  .chaos-panel:not(.expanded) {
    border-radius: 25px;
  }

  /* Show toggle button on mobile */
  .chaos-toggle {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    width: 100%;
    padding: 10px 16px;
    background: transparent;
    border: none;
    color: #ff6b6b;
    font-weight: bold;
    font-size: 0.9rem;
    cursor: pointer;
    transition: all 0.2s ease;
  }

  .chaos-toggle:active {
    background: rgba(255, 100, 100, 0.2);
  }

  .toggle-arrow {
    font-size: 0.7rem;
    transition: transform 0.2s ease;
  }

  .toggle-arrow.rotated {
    transform: rotate(180deg);
  }

  /* Hide desktop title on mobile */
  .desktop-only {
    display: none !important;
  }

  /* Hide buttons by default on mobile */
  .special-buttons.mobile-hidden {
    display: none;
  }

  /* Show buttons when expanded */
  .chaos-panel.expanded .special-buttons {
    display: flex;
    padding: 0 8px 8px 8px;
  }

  .special-button {
    padding: 8px 10px;
    font-size: 0.8rem;
  }

  .special-icon {
    font-size: 1rem;
  }
}
</style>
