<script setup lang="ts">
import { computed } from 'vue'
import type { ActiveGameInfo } from '../types/game'

const props = withDefaults(defineProps<{
  games: ActiveGameInfo[]
  spectateEnabled?: boolean  // Ob Zuschauen möglich ist
}>(), {
  spectateEnabled: true
})

const emit = defineEmits<{
  spectate: [gameId: string]
}>()

const sortedGames = computed(() => {
  // Sortiere nach Spielerzahl (mehr Zuschauer = interessanter)
  return [...props.games].sort((a, b) => b.spectator_count - a.spectator_count)
})

function getGameModeLabel(mode: string): string {
  switch (mode) {
    case 'classic': return 'PvP'
    case 'ai': return 'vs KI'
    default: return mode
  }
}

function onSpectateClick(gameId: string) {
  if (props.spectateEnabled) {
    emit('spectate', gameId)
  }
}
</script>

<template>
  <div class="active-games">
    <h3 class="games-title">Laufende Spiele</h3>

    <div v-if="sortedGames.length === 0" class="no-games">
      <p>Keine laufenden Spiele</p>
    </div>

    <div v-else class="games-list">
      <div
        v-for="game in sortedGames"
        :key="game.game_id"
        class="game-item"
        :class="{ clickable: spectateEnabled }"
        @click="onSpectateClick(game.game_id)"
      >
        <div class="players">
          <div class="player">
            <img
              v-if="game.player1_avatar"
              :src="game.player1_avatar"
              :alt="game.player1_name"
              class="player-avatar"
            />
            <div v-else class="player-avatar placeholder">?</div>
            <span class="player-name">{{ game.player1_name }}</span>
          </div>

          <span class="vs">vs</span>

          <div class="player">
            <img
              v-if="game.player2_avatar"
              :src="game.player2_avatar"
              :alt="game.player2_name"
              class="player-avatar"
            />
            <div v-else class="player-avatar placeholder">?</div>
            <span class="player-name">{{ game.player2_name }}</span>
          </div>
        </div>

        <div class="game-info">
          <span class="game-mode">{{ getGameModeLabel(game.game_mode) }}</span>
          <span v-if="spectateEnabled && game.spectator_count > 0" class="spectator-count">
            {{ game.spectator_count }} Zuschauer
          </span>
        </div>

        <button v-if="spectateEnabled" class="spectate-button">Zuschauen</button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.active-games {
  background: rgba(26, 26, 46, 0.9);
  border: 2px solid rgba(255, 215, 0, 0.3);
  border-radius: 15px;
  padding: 20px;
  margin-top: 20px;
}

.games-title {
  color: gold;
  font-size: 1.3rem;
  margin: 0 0 15px 0;
  text-align: center;
}

.no-games {
  text-align: center;
  color: #888;
  padding: 20px;
}

.games-list {
  display: flex;
  flex-direction: column;
  gap: 10px;
  max-height: 300px;
  overflow-y: auto;
}

.game-item {
  display: flex;
  align-items: center;
  justify-content: space-between;
  background: rgba(0, 0, 0, 0.3);
  border: 1px solid rgba(255, 215, 0, 0.2);
  border-radius: 10px;
  padding: 12px 15px;
  transition: all 0.2s ease;
}

.game-item.clickable {
  cursor: pointer;
}

.game-item.clickable:hover {
  background: rgba(255, 215, 0, 0.1);
  border-color: rgba(255, 215, 0, 0.5);
  transform: translateX(5px);
}

.players {
  display: flex;
  align-items: center;
  gap: 10px;
  flex: 1;
}

.player {
  display: flex;
  align-items: center;
  gap: 8px;
}

.player-avatar {
  width: 32px;
  height: 32px;
  border-radius: 50%;
  object-fit: cover;
  border: 2px solid rgba(255, 215, 0, 0.5);
}

.player-avatar.placeholder {
  background: rgba(255, 215, 0, 0.2);
  display: flex;
  align-items: center;
  justify-content: center;
  color: gold;
  font-weight: bold;
}

.player-name {
  color: #fff;
  font-size: 0.95rem;
  max-width: 100px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.vs {
  color: #ff6b6b;
  font-weight: bold;
  font-size: 0.9rem;
}

.game-info {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 4px;
  margin: 0 15px;
}

.game-mode {
  color: #aaa;
  font-size: 0.8rem;
  background: rgba(255, 255, 255, 0.1);
  padding: 2px 8px;
  border-radius: 10px;
}

.spectator-count {
  color: #888;
  font-size: 0.75rem;
}

.spectate-button {
  background: linear-gradient(135deg, #667eea 0%, #764ba2 100%);
  color: white;
  border: none;
  padding: 8px 16px;
  border-radius: 8px;
  cursor: pointer;
  font-weight: bold;
  font-size: 0.85rem;
  transition: all 0.2s ease;
}

.spectate-button:hover {
  transform: scale(1.05);
  box-shadow: 0 4px 15px rgba(102, 126, 234, 0.4);
}

/* Scrollbar Styling */
.games-list::-webkit-scrollbar {
  width: 6px;
}

.games-list::-webkit-scrollbar-track {
  background: rgba(0, 0, 0, 0.2);
  border-radius: 3px;
}

.games-list::-webkit-scrollbar-thumb {
  background: rgba(255, 215, 0, 0.3);
  border-radius: 3px;
}

/* Mobile */
@media (max-width: 600px) {
  .game-item {
    flex-direction: column;
    gap: 10px;
    align-items: stretch;
  }

  .players {
    justify-content: center;
  }

  .player-name {
    max-width: 80px;
    font-size: 0.85rem;
  }

  .game-info {
    flex-direction: row;
    margin: 0;
  }

  .spectate-button {
    width: 100%;
  }
}
</style>
