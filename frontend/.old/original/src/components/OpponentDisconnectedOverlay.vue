<script setup lang="ts">
import { computed } from 'vue'
import { useGameStore } from '../stores/gameStore'
import { claimVictory } from '../services/websocket'

const store = useGameStore()

const claimAvailableIn = computed(() => {
  if (store.canClaimVictory) return 0
  // Wenn reconnect_countdown bei 60 startet und claim nach 30s verfügbar ist,
  // dann ist claimAvailableIn = countdown - (60 - 30) = countdown - 30
  // Aber wir bekommen claim_victory_available vom Server, daher hier nur Fallback
  return Math.max(0, (store.opponentReconnectCountdown ?? 0) - 30)
})

function onClaimVictory() {
  claimVictory()
}
</script>

<template>
  <div v-if="store.opponentDisconnected" class="disconnect-overlay">
    <div class="disconnect-modal">
      <h3 class="disconnect-title">Gegner hat Verbindung verloren</h3>
      <p class="disconnect-text">Warte auf Reconnect...</p>
      <p class="countdown">{{ store.opponentReconnectCountdown }}s</p>

      <button
        v-if="store.canClaimVictory"
        @click="onClaimVictory"
        class="claim-victory-btn"
      >
        Sieg einfordern
      </button>
      <p v-else class="claim-hint">
        Sieg einfordern in {{ claimAvailableIn }}s verfügbar
      </p>
    </div>
  </div>
</template>

<style scoped>
.disconnect-overlay {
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

.disconnect-modal {
  background: linear-gradient(135deg, #1a1a2e 0%, #16213e 100%);
  border: 3px solid #ee5a24;
  border-radius: 20px;
  padding: 40px 60px;
  text-align: center;
  box-shadow: 0 20px 60px rgba(238, 90, 36, 0.3);
  max-width: 90%;
  animation: slideIn 0.3s ease-out;
}

@keyframes slideIn {
  from {
    opacity: 0;
    transform: translateY(-20px) scale(0.95);
  }
  to {
    opacity: 1;
    transform: translateY(0) scale(1);
  }
}

.disconnect-title {
  color: #ee5a24;
  font-size: 1.8rem;
  margin: 0 0 15px 0;
  font-weight: bold;
}

.disconnect-text {
  color: #ddd;
  font-size: 1.2rem;
  margin: 0 0 20px 0;
}

.countdown {
  color: gold;
  font-size: 3rem;
  font-weight: bold;
  margin: 0 0 30px 0;
  font-family: 'Courier New', monospace;
  text-shadow: 0 0 20px rgba(255, 215, 0, 0.5);
}

.claim-victory-btn {
  padding: 15px 40px;
  font-size: 1.3rem;
  font-weight: bold;
  color: white;
  background: linear-gradient(135deg, #27ae60 0%, #2ecc71 100%);
  border: 2px solid gold;
  border-radius: 12px;
  cursor: pointer;
  transition: all 0.3s ease;
  text-transform: uppercase;
  letter-spacing: 1px;
}

.claim-victory-btn:hover {
  transform: translateY(-3px);
  box-shadow: 0 10px 30px rgba(46, 204, 113, 0.4);
  background: linear-gradient(135deg, #2ecc71 0%, #27ae60 100%);
}

.claim-victory-btn:active {
  transform: translateY(-1px);
}

.claim-hint {
  color: #888;
  font-size: 1rem;
  margin: 0;
}

/* Mobile */
@media (max-width: 480px) {
  .disconnect-modal {
    padding: 30px 40px;
  }

  .disconnect-title {
    font-size: 1.4rem;
  }

  .disconnect-text {
    font-size: 1rem;
  }

  .countdown {
    font-size: 2.5rem;
  }

  .claim-victory-btn {
    padding: 12px 30px;
    font-size: 1.1rem;
  }
}
</style>
