<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { connect, installReconnectTriggers } from './services/connection'
import { useSessionStore } from './stores/session'
import { useGameStore } from './stores/game'
import { useSeason } from './composables/useSeason'
import LoginView from './views/LoginView.vue'
import LobbyView from './views/LobbyView.vue'
import GameView from './views/GameView.vue'
import ToastHost from './components/ToastHost.vue'
import SettingsDialog from './components/SettingsDialog.vue'
import { useSettingsStore } from './stores/settings'

// Früh anlegen, damit die Sound-Einstellung ab dem ersten Ton gilt
useSettingsStore()
import SeasonalAnimation from './components/SeasonalAnimation.vue'

const session = useSessionStore()
const game = useGameStore()
const { background } = useSeason()

const screen = computed(() => {
  if (session.status === 'login_required' || session.status === 'replaced') return 'login'
  if (!session.user) return 'loading'
  return game.current ? 'game' : 'lobby'
})

onMounted(() => {
  connect()
  installReconnectTriggers()
})
</script>

<template>
  <div class="app" :style="{ backgroundImage: `url('${background}')` }">
    <SeasonalAnimation :min-interval="45000" :max-interval="180000" />

    <div v-if="session.status === 'reconnecting' && session.user" class="offline">
      Verbindung unterbrochen – verbinde neu…
    </div>

    <LoginView v-if="screen === 'login'" />
    <main v-else-if="screen === 'loading'" class="loading">Verbinde…</main>
    <GameView v-else-if="screen === 'game'" />
    <LobbyView v-else />

    <SettingsDialog />
    <ToastHost />
  </div>
</template>

<style scoped>
.app {
  min-height: 100vh;
  background-size: cover;
  background-position: center;
  background-attachment: fixed;
}
.loading {
  min-height: 100vh;
  display: grid;
  place-items: center;
  color: var(--muted);
}
.offline {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  z-index: 90;
  text-align: center;
  padding: 6px;
  background: #8a5a00;
  color: #fff;
}
</style>
