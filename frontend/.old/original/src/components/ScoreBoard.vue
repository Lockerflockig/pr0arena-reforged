<script setup lang="ts">
defineProps<{
  playerScore: number
  opponentScore: number
  playerName?: string
  opponentName?: string
  playerAvatar?: string | null
  opponentAvatar?: string | null
}>()
</script>

<template>
  <div class="scoreboard">
    <div class="player-score">
      <img v-if="playerAvatar" :src="playerAvatar" class="avatar" alt="Player Avatar" />
      <div v-else class="avatar-placeholder">👤</div>
      <span class="name">{{ playerName ?? 'Du' }}</span>
      <span class="score">{{ playerScore }}</span>
    </div>
    <div class="divider">:</div>
    <div class="opponent-score">
      <span class="score">{{ opponentScore }}</span>
      <span class="name">{{ opponentName ?? 'Gegner' }}</span>
      <img v-if="opponentAvatar" :src="opponentAvatar" class="avatar" alt="Opponent Avatar" />
      <div v-else class="avatar-placeholder">👤</div>
    </div>
  </div>
</template>

<style scoped>
.scoreboard {
  display: flex;
  align-items: center;
  gap: 15px;
  background: rgba(0, 0, 0, 0.8);
  padding: 10px 25px;
  border-radius: 10px;
  border: 2px solid gold;
}

.player-score, .opponent-score {
  display: flex;
  align-items: center;
  gap: 10px;
}

.avatar {
  width: 40px;
  height: 40px;
  border-radius: 50%;
  object-fit: cover;
  border: 2px solid gold;
}

.avatar-placeholder {
  width: 40px;
  height: 40px;
  border-radius: 50%;
  background: rgba(255, 215, 0, 0.2);
  border: 2px solid gold;
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 1.5rem;
}

.name {
  color: #aaa;
  font-size: 1rem;
}

.score {
  color: gold;
  font-size: 2rem;
  font-weight: bold;
}

.divider {
  color: white;
  font-size: 2rem;
  font-weight: bold;
}

/* Tablet */
@media (max-width: 768px) {
  .scoreboard {
    padding: 8px 15px;
    gap: 10px;
  }

  .avatar, .avatar-placeholder {
    width: 32px;
    height: 32px;
  }

  .avatar-placeholder {
    font-size: 1.2rem;
  }

  .name {
    font-size: 0.9rem;
  }

  .score {
    font-size: 1.5rem;
  }

  .divider {
    font-size: 1.5rem;
  }
}

/* Mobile - Kompakt */
@media (max-width: 480px) {
  .scoreboard {
    padding: 4px 10px;
    gap: 6px;
    border-radius: 8px;
  }

  .player-score, .opponent-score {
    gap: 4px;
  }

  .avatar, .avatar-placeholder {
    width: 22px;
    height: 22px;
  }

  .avatar-placeholder {
    font-size: 0.8rem;
  }

  /* Namen auf Mobile verstecken */
  .name {
    display: none;
  }

  .score {
    font-size: 1.1rem;
  }

  .divider {
    font-size: 1.1rem;
  }
}
</style>
