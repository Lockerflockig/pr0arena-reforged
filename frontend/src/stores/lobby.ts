import { defineStore } from 'pinia'
import { ref } from 'vue'
import type { GameSummary, LeaderboardEntry, MatchResult, QueueEntry, TournamentView } from '../protocol'

export const useLobbyStore = defineStore('lobby', () => {
  const queue = ref<QueueEntry[]>([])
  const games = ref<GameSummary[]>([])
  /** Playlist mit Nennung der Künstler offen */
  const playlistOpen = ref(false)
  /** Draft-Turniere (offen, laufend, gerade beendet) */
  const tournaments = ref<TournamentView[]>([])
  /** Modus, in dessen Warteschlange man steht */
  const queuedMode = ref<string | null>(null)
  /** Spiel gegen KI angefragt, wird gerade geladen */
  const startingGame = ref(false)
  const history = ref<MatchResult[] | null>(null)
  const leaderboard = ref<LeaderboardEntry[] | null>(null)
  /** Unterseite: Lobby, Deck-Editor oder Profil */
  const page = ref<'main' | 'decks' | 'profile'>('main')
  /** Dieses Deck beim Öffnen des Editors laden (Hinweis „Deck bearbeiten“ in der Lobby) */
  const editDeckId = ref<number | null>(null)

  return { queue, games, tournaments, playlistOpen, queuedMode, startingGame, history, leaderboard, page, editDeckId }
})
