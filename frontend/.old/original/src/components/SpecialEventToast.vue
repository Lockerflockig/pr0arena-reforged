<script setup lang="ts">
import { computed } from 'vue'
import type { ServerSpecialUsed, ServerSpectateSpecialUsed } from '../types/game'

const props = defineProps<{
  event: ServerSpecialUsed | ServerSpectateSpecialUsed
}>()

// Unterstützt sowohl normale ('player'/'opponent') als auch Spectator ('player1'/'player2') Events
const isPlayerOrPlayer1 = computed(() =>
  props.event.player === 'player' || props.event.player === 'player1'
)

const message = computed(() => {
  // Für Spectator: Spielername statt "Du"/"Gegner"
  const who = props.event.player === 'player1'
    ? 'Spieler 1 nutzt'
    : props.event.player === 'player2'
      ? 'Spieler 2 nutzt'
      : isPlayerOrPlayer1.value ? 'Du nutzt' : 'Gegner nutzt'

  switch (props.event.special) {
    case 'chaos_counter': {
      // Spectator: 'card', Normal: 'random_card'
      const card = 'card' in props.event
        ? props.event.card
        : ('random_card' in props.event ? props.event.random_card : undefined)
      if (card && props.event.bonus !== undefined) {
        return `${who} Chaos Counter! ${card.card_name} + ${props.event.bonus} Bonus`
      }
      return `${who} Chaos Counter!`
    }

    case 'sabotage':
      if (props.event.destroyed_card) {
        return `${who} Sabotage! ${props.event.destroyed_card.card_name} zerstört!`
      }
      return `${who} Sabotage!`

    case 'mind_swap': {
      // Spectator hat keine Karten-Details
      const isSpectator = props.event.player === 'player1' || props.event.player === 'player2'
      if (isSpectator) {
        return `${who} Mind Swap!`
      }
      // Normale Spieler-Ansicht
      if (isPlayerOrPlayer1.value && 'new_card' in props.event && props.event.new_card) {
        return `${who} Mind Swap! Du erhältst: ${props.event.new_card.card_name}`
      } else if (!isPlayerOrPlayer1.value && 'received_card' in props.event && props.event.received_card) {
        return `${who} Mind Swap! Du erhältst: ${props.event.received_card.card_name}`
      }
      return `${who} Mind Swap!`
    }

    default:
      return 'Special aktiviert!'
  }
})

const icon = computed(() => {
  switch (props.event.special) {
    case 'chaos_counter': return '🎲'
    case 'sabotage': return '💣'
    case 'mind_swap': return '🔄'
    default: return '✨'
  }
})

const colorClass = computed(() => props.event.special)
</script>

<template>
  <div class="special-event-toast" :class="colorClass">
    <span class="toast-icon">{{ icon }}</span>
    <span class="toast-message">{{ message }}</span>
  </div>
</template>

<style scoped>
.special-event-toast {
  position: fixed;
  top: 100px;
  left: 50%;
  transform: translateX(-50%);
  padding: 15px 25px;
  border-radius: 12px;
  display: flex;
  align-items: center;
  gap: 12px;
  font-weight: bold;
  font-size: 1.1rem;
  color: white;
  z-index: 1000;
  animation: slideIn 0.3s ease-out, fadeOut 0.5s ease-in 2.5s forwards;
  box-shadow: 0 4px 20px rgba(0, 0, 0, 0.5);
}

.special-event-toast.chaos_counter {
  background: linear-gradient(135deg, #ff6b6b, #c73838);
  border: 2px solid #ff8888;
}

.special-event-toast.sabotage {
  background: linear-gradient(135deg, #ff9632, #c86414);
  border: 2px solid #ffaa55;
}

.special-event-toast.mind_swap {
  background: linear-gradient(135deg, #6496ff, #3264c8);
  border: 2px solid #88aaff;
}

.toast-icon {
  font-size: 1.5rem;
}

.toast-message {
  text-shadow: 1px 1px 2px rgba(0, 0, 0, 0.3);
}

@keyframes slideIn {
  from {
    transform: translateX(-50%) translateY(-30px);
    opacity: 0;
  }
  to {
    transform: translateX(-50%) translateY(0);
    opacity: 1;
  }
}

@keyframes fadeOut {
  from {
    opacity: 1;
  }
  to {
    opacity: 0;
  }
}

/* Mobile */
@media (max-width: 600px) {
  .special-event-toast {
    top: 80px;
    padding: 12px 18px;
    font-size: 0.95rem;
    max-width: 90vw;
  }

  .toast-icon {
    font-size: 1.3rem;
  }
}
</style>
