import { defineStore } from 'pinia'
import { ref } from 'vue'
import type { GameSummary, LeaderboardEntry, MatchResult, QueueEntry, TournamentRecord, TournamentView } from '../protocol'

export const useLobbyStore = defineStore('lobby', () => {
  const queue = ref<QueueEntry[]>([])
  const games = ref<GameSummary[]>([])
  /** Playlist mit Nennung der Künstler offen */
  const playlistOpen = ref(false)
  /** Turniere (offen, laufend, gerade beendet), neueste zuerst */
  const tournaments = ref<TournamentView[]>([])
  /** Beendete Turniere; `null` = nicht geladen */
  const tournamentHistory = ref<TournamentRecord[] | null>(null)
  /** Turnierverlauf im Dev-Panel neu begonnen: seit (UTC); `null` = alle */
  const tournamentHistorySince = ref<string | null>(null)
  const tournamentHistoryOpen = ref(false)
  /** Modus, in dessen Warteschlange man steht */
  const queuedMode = ref<string | null>(null)
  /** Spiel gegen KI angefragt, wird gerade geladen */
  const startingGame = ref(false)
  const history = ref<MatchResult[] | null>(null)
  /** Zwei Ranglisten: gegen Menschen und gegen die KI; `null` = lädt */
  const leaderboard = ref<{ pvp: LeaderboardEntry[]; ai: LeaderboardEntry[] } | null>(null)
  /** Bestenliste im Dev-Panel neu begonnen: seit (UTC); `null` = alle Spiele */
  const leaderboardSince = ref<string | null>(null)
  /** Unterseite: Lobby, Deck-Editor oder Profil */
  const page = ref<'main' | 'decks' | 'profile' | 'collection'>('main')
  /** Dieses Deck beim Öffnen des Editors laden (Hinweis „Deck bearbeiten“ in der Lobby) */
  const editDeckId = ref<number | null>(null)

  return { queue, games, tournaments, tournamentHistory, tournamentHistorySince, tournamentHistoryOpen, playlistOpen, queuedMode, startingGame, history, leaderboard, leaderboardSince, page, editDeckId }
})
