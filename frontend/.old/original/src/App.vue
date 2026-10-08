<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useGameStore } from './stores/gameStore'
import { connect } from './services/websocket'

import LobbyView from './views/LobbyView.vue'
import GameView from './views/GameView.vue'
import ResultView from './views/ResultView.vue'
import SpectatorView from './views/SpectatorView.vue'
import DeckEditorView from './views/DeckEditorView.vue'
import AlreadyConnectedError from './components/AlreadyConnectedError.vue'

const store = useGameStore()

const viewComponents = {
  lobby: LobbyView,
  game: GameView,
  result: ResultView,
  spectator: SpectatorView,
  deck_editor: DeckEditorView
}

const currentComponent = computed(() => viewComponents[store.currentView])

// Connect WebSocket on app mount to use URL token if present
onMounted(() => {
  connect()
})
</script>

<template>
  <component :is="currentComponent" />
  <!-- Already Connected Error - shows globally -->
  <Teleport to="body">
    <AlreadyConnectedError />
  </Teleport>
</template>
