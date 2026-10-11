import { defineStore } from 'pinia'
import { ref } from 'vue'
import type { GameSummary, LeaderboardEntry, MatchResult, QueueEntry } from '../protocol'

export const useLobbyStore = defineStore('lobby', () => {
  const queue = ref<QueueEntry[]>([])
  const games = ref<GameSummary[]>([])
  /** Modus, in dessen Warteschlange man steht */
  const queuedMode = ref<string | null>(null)
  /** Spiel gegen KI angefragt, wird gerade geladen */
  const startingGame = ref(false)
  const history = ref<MatchResult[] | null>(null)
  const leaderboard = ref<LeaderboardEntry[] | null>(null)
  /** Unterseite: Lobby oder Deck-Editor */
  const page = ref<'main' | 'decks'>('main')

  return { queue, games, queuedMode, startingGame, history, leaderboard, page }
})
