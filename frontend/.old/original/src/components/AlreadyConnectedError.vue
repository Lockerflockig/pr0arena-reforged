<script setup lang="ts">
import { computed } from 'vue'
import { useGameStore } from '../stores/gameStore'

const store = useGameStore()

const showError = computed(() => {
  return store.connectionStatus === 'error' &&
         store.lastError?.includes('bereits') || store.lastError?.includes('verbunden')
})

function reload() {
  window.location.reload()
}
</script>

<template>
  <div v-if="showError" class="error-screen">
    <div class="error-modal">
      <div class="error-icon">X</div>
      <h2 class="error-title">Bereits verbunden</h2>
      <p class="error-text">Du bist bereits in einem anderen Browser oder Tab verbunden.</p>
      <p class="error-hint">Schließe den anderen Tab und lade diese Seite neu.</p>
      <button @click="reload" class="reload-btn">Seite neu laden</button>
    </div>
  </div>
</template>

<style scoped>
.error-screen {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  bottom: 0;
  background: rgba(0, 0, 0, 0.9);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 2000;
}

.error-modal {
  background: linear-gradient(135deg, #1a1a2e 0%, #16213e 100%);
  border: 3px solid #e74c3c;
  border-radius: 20px;
  padding: 50px 70px;
  text-align: center;
  box-shadow: 0 20px 60px rgba(231, 76, 60, 0.3);
  max-width: 90%;
  animation: shakeIn 0.5s ease-out;
}

@keyframes shakeIn {
  0% {
    opacity: 0;
    transform: scale(0.8);
  }
  50% {
    transform: scale(1.02);
  }
  100% {
    opacity: 1;
    transform: scale(1);
  }
}

.error-icon {
  font-size: 4rem;
  color: #e74c3c;
  margin-bottom: 20px;
}

.error-title {
  color: #e74c3c;
  font-size: 2rem;
  margin: 0 0 20px 0;
  font-weight: bold;
}

.error-text {
  color: #ddd;
  font-size: 1.2rem;
  margin: 0 0 10px 0;
  line-height: 1.6;
}

.error-hint {
  color: #888;
  font-size: 1rem;
  margin: 0 0 30px 0;
}

.reload-btn {
  padding: 15px 50px;
  font-size: 1.2rem;
  font-weight: bold;
  color: white;
  background: linear-gradient(135deg, #3498db 0%, #2980b9 100%);
  border: 2px solid #3498db;
  border-radius: 12px;
  cursor: pointer;
  transition: all 0.3s ease;
  text-transform: uppercase;
  letter-spacing: 1px;
}

.reload-btn:hover {
  transform: translateY(-3px);
  box-shadow: 0 10px 30px rgba(52, 152, 219, 0.4);
  background: linear-gradient(135deg, #2980b9 0%, #3498db 100%);
}

.reload-btn:active {
  transform: translateY(-1px);
}

/* Mobile */
@media (max-width: 480px) {
  .error-modal {
    padding: 35px 45px;
  }

  .error-icon {
    font-size: 3rem;
  }

  .error-title {
    font-size: 1.5rem;
  }

  .error-text {
    font-size: 1rem;
  }

  .error-hint {
    font-size: 0.9rem;
  }

  .reload-btn {
    padding: 12px 35px;
    font-size: 1rem;
  }
}
</style>
