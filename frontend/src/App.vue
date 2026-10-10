<script setup lang="ts">
import { computed, onMounted, watch } from 'vue'
import { connect, installReconnectTriggers } from './services/connection'
import { useSessionStore } from './stores/session'
import { useGameStore } from './stores/game'
import { useLobbyStore } from './stores/lobby'
import { useSettingsStore } from './stores/settings'
import { setMusic } from './utils/audio'
import LoginView from './views/LoginView.vue'
import LobbyView from './views/LobbyView.vue'
import GameView from './views/GameView.vue'
import DeckEditorView from './views/DeckEditorView.vue'
import ToastHost from './components/ToastHost.vue'
import SettingsDialog from './components/SettingsDialog.vue'

// Früh anlegen, damit die Lautstärken ab dem ersten Ton gelten
useSettingsStore()

const session = useSessionStore()
const game = useGameStore()
const lobby = useLobbyStore()

const screen = computed(() => {
  if (session.status === 'login_required' || session.status === 'replaced') return 'login'
  if (!session.user) return 'loading'
  if (game.current) return 'game'
  return lobby.page === 'decks' ? 'decks' : 'lobby'
})

watch(
  screen,
  (s) => setMusic(s === 'game' ? 'game' : s === 'lobby' || s === 'decks' ? 'lobby' : null),
  { immediate: true },
)

onMounted(() => {
  connect()
  installReconnectTriggers()
})
</script>

<template>
  <div class="starfield" aria-hidden="true" />

  <div class="app">
    <div v-if="session.status === 'reconnecting' && session.user" class="offline">
      <span class="dot" /> Verbindung unterbrochen – verbinde neu…
    </div>

    <!-- Reine Einblend-Animation per CSS: blockiert nie (auch nicht in Hintergrund-Tabs) -->
    <div :key="screen" class="screen">
      <LoginView v-if="screen === 'login'" />
      <main v-else-if="screen === 'loading'" class="loading">
        <span class="pulse" />
      </main>
      <GameView v-else-if="screen === 'game'" />
      <DeckEditorView v-else-if="screen === 'decks'" />
      <LobbyView v-else />
    </div>

    <SettingsDialog />
    <ToastHost />
  </div>
</template>

<style scoped>
.app {
  position: relative;
  z-index: 1;
  min-height: 100vh;
}
.loading {
  min-height: 100vh;
  display: grid;
  place-items: center;
}
.pulse {
  width: 10px;
  height: 10px;
  border-radius: 50%;
  background: var(--accent);
  box-shadow: 0 0 0 0 var(--accent-soft);
  animation: pulse 1.2s infinite;
}
@keyframes pulse {
  to {
    box-shadow: 0 0 0 18px transparent;
  }
}
.offline {
  position: fixed;
  top: 10px;
  left: 50%;
  transform: translateX(-50%);
  z-index: 90;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 14px;
  border-radius: var(--radius-sm);
  background: rgba(255, 200, 87, 0.12);
  border: 1px solid rgba(255, 200, 87, 0.4);
  color: var(--warn);
  font-size: 0.85rem;
}
.dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--warn);
}
.screen {
  animation: screen-in 160ms var(--ease) backwards;
}
@keyframes screen-in {
  from {
    opacity: 0;
    transform: translateY(6px);
  }
}
</style>
