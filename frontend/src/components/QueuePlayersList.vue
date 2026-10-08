<script setup lang="ts">
import { computed } from 'vue'
import type { QueuePlayer } from '../types/game'

const props = defineProps<{
  players: QueuePlayer[]
}>()

// Gruppiere Spieler nach Spielmodus
const playersByMode = computed(() => {
  const grouped: Record<string, QueuePlayer[]> = {}
  for (const player of props.players) {
    const mode = player.game_mode
    if (!grouped[mode]) {
      grouped[mode] = []
    }
    grouped[mode]!.push(player)
  }
  return grouped
})

function getGameModeLabel(mode: string): string {
  switch (mode) {
    case 'classic': return 'PvP'
    case 'ai': return 'vs KI'
    default: return mode
  }
}
</script>

<template>
  <div class="queue-players">
    <h3 class="queue-title">
      <span class="queue-icon">👀</span>
      In der Warteschlange
      <span class="player-count">({{ players.length }})</span>
    </h3>

    <div v-if="players.length === 0" class="no-players">
      <p>Niemand wartet gerade</p>
    </div>

    <div v-else class="players-list">
      <div
        v-for="(modePlayers, mode) in playersByMode"
        :key="mode"
        class="mode-group"
      >
        <div class="mode-header">
          <span class="mode-label">{{ getGameModeLabel(mode) }}</span>
          <span class="mode-count">{{ modePlayers.length }} Spieler</span>
        </div>

        <div class="players-row">
          <div
            v-for="player in modePlayers"
            :key="player.player_id"
            class="player-item"
          >
            <img
              v-if="player.avatar"
              :src="player.avatar"
              :alt="player.username"
              class="player-avatar"
            />
            <div v-else class="player-avatar placeholder">
              {{ player.username.charAt(0).toUpperCase() }}
            </div>
            <span class="player-name">{{ player.username }}</span>
          </div>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.queue-players {
  background: rgba(26, 26, 46, 0.9);
  border: 2px solid rgba(102, 126, 234, 0.4);
  border-radius: 15px;
  padding: 20px;
  margin-top: 20px;
}

.queue-title {
  color: #667eea;
  font-size: 1.2rem;
  margin: 0 0 15px 0;
  text-align: center;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
}

.queue-icon {
  font-size: 1.3rem;
}

.player-count {
  color: #888;
  font-size: 1rem;
  font-weight: normal;
}

.no-players {
  text-align: center;
  color: #888;
  padding: 15px;
}

.players-list {
  display: flex;
  flex-direction: column;
  gap: 15px;
}

.mode-group {
  background: rgba(0, 0, 0, 0.2);
  border-radius: 10px;
  padding: 12px;
}

.mode-header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  margin-bottom: 10px;
  padding-bottom: 8px;
  border-bottom: 1px solid rgba(255, 255, 255, 0.1);
}

.mode-label {
  color: gold;
  font-weight: bold;
  font-size: 0.9rem;
}

.mode-count {
  color: #888;
  font-size: 0.8rem;
}

.players-row {
  display: flex;
  flex-wrap: wrap;
  gap: 12px;
}

.player-item {
  display: flex;
  align-items: center;
  gap: 8px;
  background: rgba(102, 126, 234, 0.15);
  padding: 6px 12px;
  border-radius: 20px;
  border: 1px solid rgba(102, 126, 234, 0.3);
}

.player-avatar {
  width: 28px;
  height: 28px;
  border-radius: 50%;
  object-fit: cover;
  border: 2px solid rgba(102, 126, 234, 0.5);
}

.player-avatar.placeholder {
  background: linear-gradient(135deg, #667eea 0%, #764ba2 100%);
  display: flex;
  align-items: center;
  justify-content: center;
  color: white;
  font-weight: bold;
  font-size: 0.8rem;
}

.player-name {
  color: #fff;
  font-size: 0.9rem;
  max-width: 100px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* Mobile */
@media (max-width: 600px) {
  .queue-players {
    padding: 15px;
  }

  .queue-title {
    font-size: 1.1rem;
  }

  .player-item {
    padding: 5px 10px;
  }

  .player-avatar {
    width: 24px;
    height: 24px;
  }

  .player-name {
    max-width: 70px;
    font-size: 0.85rem;
  }
}
</style>
