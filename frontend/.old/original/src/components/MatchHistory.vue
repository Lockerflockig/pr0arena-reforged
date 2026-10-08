<script setup lang="ts">
import { ref, computed } from 'vue'
import { useGameStore } from '../stores/gameStore'
import type { GameResult, RoundLog } from '../types/game'
import { playClickSound } from '../utils/sounds'

const store = useGameStore()

// Track which matches are expanded
const expandedMatches = ref<Set<number>>(new Set())

// Get current player ID (as number)
const playerId = computed(() => {
  const id = store.playerId
  if (!id) return 0
  return parseInt(id, 10)
})

// Reverse match history so newest matches are at the top
const reversedMatchHistory = computed(() => [...store.matchHistory].slice().reverse())

// Check if player won this match
function isWinner(match: GameResult): boolean {
  return match.winner_id === playerId.value
}

// Get opponent name for this match
function getOpponentName(match: GameResult): string {
  if (isWinner(match)) {
    return match.loser_username || 'Unbekannt'
  }
  return match.winner_username || 'Unbekannt'
}

// Get player's score in this match
function getPlayerScore(match: GameResult): number {
  if (isWinner(match)) {
    return match.winner_points
  }
  return match.loser_points
}

// Get opponent's score in this match
function getOpponentScore(match: GameResult): number {
  if (isWinner(match)) {
    return match.loser_points
  }
  return match.winner_points
}

// Toggle match expansion
function toggleMatch(index: number) {
  playClickSound()
  if (expandedMatches.value.has(index)) {
    expandedMatches.value.delete(index)
  } else {
    expandedMatches.value.add(index)
  }
}

// Check if match is expanded
function isExpanded(index: number): boolean {
  return expandedMatches.value.has(index)
}

// Format date
function formatDate(dateStr?: string): string {
  if (!dateStr) return ''
  const date = new Date(dateStr)
  return date.toLocaleDateString('de-DE', {
    day: '2-digit',
    month: '2-digit',
    year: 'numeric',
    hour: '2-digit',
    minute: '2-digit'
  })
}

// Get game mode display name
function getGameModeDisplay(mode: string): string {
  switch (mode) {
    case 'classic': return 'Klassisch'
    case 'chaos': return 'Chaos'
    case 'ranked': return 'Ranked'
    default: return mode
  }
}

// Determine if player won the round
function playerWonRound(round: RoundLog, matchWon: boolean): boolean {
  // winner_player refers to the match winner
  // If we won the match, 'winner' means we won the round
  // If we lost the match, 'loser' means we won the round
  if (matchWon) {
    return round.winner_player === 'winner'
  }
  return round.winner_player === 'loser'
}

// Get round winner card info for display
function getRoundWinnerCard(round: RoundLog, matchWon: boolean): { name: string, value: number } {
  const playerWon = playerWonRound(round, matchWon)
  if (playerWon) {
    return { name: round.winner_card_name, value: round.winner_value }
  }
  return { name: round.loser_card_name, value: round.loser_value }
}

// Get round loser card info for display
function getRoundLoserCard(round: RoundLog, matchWon: boolean): { name: string, value: number } {
  const playerWon = playerWonRound(round, matchWon)
  if (playerWon) {
    return { name: round.loser_card_name, value: round.loser_value }
  }
  return { name: round.winner_card_name, value: round.winner_value }
}

// Close the modal
function close() {
  playClickSound()
  store.closeMatchHistory()
}
</script>

<template>
  <Teleport to="body">
    <div v-if="store.showMatchHistory" class="history-overlay" @click.self="close">
      <div class="history-container">
        <!-- Header -->
        <div class="history-header">
          <h2>Match-Historie</h2>
          <button class="close-btn" @click="close">&times;</button>
        </div>

        <!-- Loading -->
        <div v-if="store.matchHistoryLoading" class="loading-state">
          <div class="spinner"></div>
          <p>Lade Match-Historie...</p>
        </div>

        <!-- Empty State -->
        <div v-else-if="reversedMatchHistory.length === 0" class="empty-state">
          <p>Keine Matches gefunden</p>
        </div>

        <!-- Match List -->
        <div v-else class="match-list">
          <div
            v-for="(match, index) in reversedMatchHistory"
            :key="match.id || index"
            class="match-item"
            :class="{ 'won': isWinner(match), 'lost': !isWinner(match), 'expanded': isExpanded(index) }"
          >
            <!-- Match Summary (always visible) -->
            <div class="match-summary" @click="toggleMatch(index)">
              <div class="match-result-indicator">
                <span class="result-badge">{{ isWinner(match) ? 'SIEG' : 'NIEDERLAGE' }}</span>
              </div>

              <div class="match-players">
                <span class="player-name own">{{ store.playerName }}</span>
                <span class="vs">VS</span>
                <span class="player-name opponent">{{ getOpponentName(match) }}</span>
              </div>

              <div class="match-score">
                <span class="score own" :class="{ winner: isWinner(match) }">{{ getPlayerScore(match) }}</span>
                <span class="score-separator">:</span>
                <span class="score opponent" :class="{ winner: !isWinner(match) }">{{ getOpponentScore(match) }}</span>
              </div>

              <div class="expand-icon" :class="{ rotated: isExpanded(index) }">
                <svg viewBox="0 0 24 24" width="24" height="24">
                  <path fill="currentColor" d="M7.41 8.59L12 13.17l4.59-4.58L18 10l-6 6-6-6 1.41-1.41z"/>
                </svg>
              </div>
            </div>

            <!-- Match Details (collapsible) -->
            <div v-if="isExpanded(index)" class="match-details">
              <div class="match-meta">
                <span class="meta-item">
                  <span class="meta-label">Modus:</span>
                  <span class="meta-value">{{ getGameModeDisplay(match.gamemode) }}</span>
                </span>
                <span v-if="match.fought_at" class="meta-item">
                  <span class="meta-label">Datum:</span>
                  <span class="meta-value">{{ formatDate(match.fought_at) }}</span>
                </span>
              </div>

              <!-- Round History -->
              <div v-if="match.data && match.data.length > 0" class="rounds-container">
                <h4>Rundenverlauf</h4>
                <div class="rounds-list">
                  <div
                    v-for="round in match.data"
                    :key="round.round"
                    class="round-item"
                    :class="{ 'round-won': playerWonRound(round, isWinner(match)), 'round-lost': !playerWonRound(round, isWinner(match)) }"
                  >
                    <span class="round-number">R{{ round.round }}</span>
                    <div class="round-battle">
                      <div class="round-player own" :class="{ 'round-winner': playerWonRound(round, isWinner(match)) }">
                        <span class="card-name">{{ getRoundWinnerCard(round, isWinner(match)).name }}</span>
                        <span class="card-value">{{ getRoundWinnerCard(round, isWinner(match)).value }}</span>
                      </div>
                      <div class="round-trait">
                        <span class="trait-name">{{ round.winner_trait }}</span>
                      </div>
                      <div class="round-player opponent" :class="{ 'round-winner': !playerWonRound(round, isWinner(match)) }">
                        <span class="card-name">{{ getRoundLoserCard(round, isWinner(match)).name }}</span>
                        <span class="card-value">{{ getRoundLoserCard(round, isWinner(match)).value }}</span>
                      </div>
                    </div>
                  </div>
                </div>
              </div>

              <!-- No round data -->
              <div v-else class="no-rounds">
                <p>Keine Rundendaten verfügbar</p>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.history-overlay {
  position: fixed;
  top: 0;
  left: 0;
  right: 0;
  bottom: 0;
  background: rgba(0, 0, 0, 0.85);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 2000;
  padding: 20px;
}

.history-container {
  background: linear-gradient(135deg, #1a1a2e 0%, #16213e 100%);
  border: 3px solid gold;
  border-radius: 20px;
  max-width: 700px;
  width: 100%;
  max-height: 80vh;
  display: flex;
  flex-direction: column;
  box-shadow: 0 0 50px rgba(255, 215, 0, 0.3);
  animation: slideIn 0.3s ease-out;
}

@keyframes slideIn {
  from {
    opacity: 0;
    transform: translateY(-30px);
  }
  to {
    opacity: 1;
    transform: translateY(0);
  }
}

.history-header {
  display: flex;
  justify-content: space-between;
  align-items: center;
  padding: 20px 25px;
  border-bottom: 2px solid rgba(255, 215, 0, 0.3);
}

.history-header h2 {
  color: gold;
  margin: 0;
  font-size: 1.6rem;
  text-shadow: 0 0 10px rgba(255, 215, 0, 0.5);
}

.close-btn {
  background: none;
  border: none;
  color: #888;
  font-size: 2rem;
  cursor: pointer;
  transition: color 0.2s;
  line-height: 1;
  padding: 0 5px;
}

.close-btn:hover {
  color: gold;
}

.loading-state,
.empty-state {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  padding: 60px 20px;
  gap: 20px;
}

.loading-state p,
.empty-state p {
  color: #888;
  font-size: 1.1rem;
  margin: 0;
}

.spinner {
  width: 40px;
  height: 40px;
  border: 3px solid rgba(255, 215, 0, 0.2);
  border-top-color: gold;
  border-radius: 50%;
  animation: spin 1s linear infinite;
}

@keyframes spin {
  to { transform: rotate(360deg); }
}

.match-list {
  overflow-y: auto;
  padding: 15px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.match-item {
  background: rgba(0, 0, 0, 0.3);
  border-radius: 12px;
  overflow: hidden;
  transition: all 0.2s ease;
}

.match-item.won {
  border-left: 4px solid #00ff00;
}

.match-item.lost {
  border-left: 4px solid #ff4444;
}

.match-summary {
  display: flex;
  align-items: center;
  gap: 15px;
  padding: 15px;
  cursor: pointer;
  transition: background 0.2s;
}

.match-summary:hover {
  background: rgba(255, 255, 255, 0.05);
}

.match-result-indicator {
  flex-shrink: 0;
}

.result-badge {
  padding: 4px 10px;
  border-radius: 4px;
  font-size: 0.75rem;
  font-weight: bold;
  text-transform: uppercase;
}

.match-item.won .result-badge {
  background: rgba(0, 255, 0, 0.2);
  color: #00ff00;
  border: 1px solid rgba(0, 255, 0, 0.4);
}

.match-item.lost .result-badge {
  background: rgba(255, 68, 68, 0.2);
  color: #ff4444;
  border: 1px solid rgba(255, 68, 68, 0.4);
}

.match-players {
  flex: 1;
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.player-name {
  font-weight: 500;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.player-name.own {
  color: gold;
}

.player-name.opponent {
  color: #ccc;
}

.vs {
  color: #666;
  font-size: 0.85rem;
  flex-shrink: 0;
}

.match-score {
  display: flex;
  align-items: center;
  gap: 5px;
  flex-shrink: 0;
}

.score {
  font-size: 1.2rem;
  font-weight: bold;
  min-width: 20px;
  text-align: center;
}

.score.own {
  color: gold;
}

.score.opponent {
  color: #888;
}

.score.winner {
  text-shadow: 0 0 10px currentColor;
}

.score-separator {
  color: #666;
}

.expand-icon {
  color: #666;
  transition: transform 0.2s ease;
  flex-shrink: 0;
}

.expand-icon.rotated {
  transform: rotate(180deg);
}

/* Match Details (expanded) */
.match-details {
  padding: 0 15px 15px;
  border-top: 1px solid rgba(255, 255, 255, 0.1);
  animation: expandIn 0.2s ease-out;
}

@keyframes expandIn {
  from {
    opacity: 0;
    max-height: 0;
  }
  to {
    opacity: 1;
    max-height: 500px;
  }
}

.match-meta {
  display: flex;
  flex-wrap: wrap;
  gap: 20px;
  padding: 12px 0;
  border-bottom: 1px solid rgba(255, 255, 255, 0.05);
}

.meta-item {
  display: flex;
  gap: 6px;
  font-size: 0.9rem;
}

.meta-label {
  color: #666;
}

.meta-value {
  color: #ccc;
}

.rounds-container {
  padding-top: 12px;
}

.rounds-container h4 {
  color: #888;
  font-size: 0.85rem;
  text-transform: uppercase;
  letter-spacing: 1px;
  margin: 0 0 10px 0;
}

.rounds-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.round-item {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 10px 12px;
  background: rgba(0, 0, 0, 0.3);
  border-radius: 8px;
  border-left: 3px solid transparent;
}

.round-item.round-won {
  border-left-color: #00ff00;
  background: rgba(0, 255, 0, 0.05);
}

.round-item.round-lost {
  border-left-color: #ff4444;
  background: rgba(255, 68, 68, 0.05);
}

.round-number {
  color: #666;
  font-size: 0.8rem;
  font-weight: bold;
  min-width: 25px;
}

.round-battle {
  flex: 1;
  display: flex;
  align-items: center;
  gap: 10px;
}

.round-player {
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.round-player.own {
  text-align: left;
}

.round-player.opponent {
  text-align: right;
}

.round-player .card-name {
  font-size: 0.9rem;
  color: #ccc;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.round-player .card-value {
  font-size: 0.85rem;
  font-weight: bold;
}

.round-player.own .card-value {
  color: gold;
}

.round-player.opponent .card-value {
  color: #888;
}

.round-player.round-winner .card-value {
  color: #00ff00;
}

.round-trait {
  flex-shrink: 0;
  padding: 4px 10px;
  background: rgba(255, 215, 0, 0.1);
  border: 1px solid rgba(255, 215, 0, 0.3);
  border-radius: 4px;
}

.round-trait .trait-name {
  font-size: 0.75rem;
  color: gold;
  text-transform: uppercase;
  letter-spacing: 0.5px;
}

.no-rounds {
  padding: 20px;
  text-align: center;
}

.no-rounds p {
  color: #666;
  font-size: 0.9rem;
  margin: 0;
}

/* Mobile Responsive */
@media (max-width: 600px) {
  .history-overlay {
    padding: 10px;
  }

  .history-container {
    max-height: 90vh;
    border-radius: 15px;
  }

  .history-header {
    padding: 15px 20px;
  }

  .history-header h2 {
    font-size: 1.3rem;
  }

  .match-summary {
    flex-wrap: wrap;
    gap: 10px;
    padding: 12px;
  }

  .match-result-indicator {
    order: 1;
  }

  .match-score {
    order: 2;
    margin-left: auto;
  }

  .match-players {
    order: 3;
    width: 100%;
    flex-basis: 100%;
  }

  .expand-icon {
    order: 4;
    position: absolute;
    right: 12px;
    top: 12px;
  }

  .match-item {
    position: relative;
  }

  .round-battle {
    flex-direction: column;
    gap: 8px;
  }

  .round-player {
    width: 100%;
    text-align: center !important;
    flex-direction: row;
    justify-content: space-between;
  }

  .round-trait {
    width: 100%;
    text-align: center;
  }
}
</style>
