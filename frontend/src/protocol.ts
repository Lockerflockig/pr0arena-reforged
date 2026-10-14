// Protokoll zum Arena-Server. Spiegelt backend/src/net/protocol.rs und backend/src/engine/*.
// Änderungen am Server-Protokoll müssen hier nachgezogen werden.

export type Seat = 0 | 1
export type CardId = number

export interface Stat {
  name: string
  value: number
}

export interface Card {
  id: CardId
  base_card_id: number
  name: string
  image_url: string
  stats: Stat[]
}

export type Phase = 'mulligan' | 'attack' | 'defend' | 'finished'

export type EndReason =
  | 'score_reached'
  | 'out_of_cards'
  | 'round_limit'
  | 'forfeit'
  | 'disconnect'
  | 'inactivity'
  | 'aborted'
  | 'admin'

export interface Outcome {
  winner: Seat | null
  reason: EndReason
}

export interface PlayerView {
  /** null = verdeckt (Gegner) */
  hand: Card[] | null
  hand_count: number
  deck_count: number
  score: number
  played: Card | null
  done: boolean
}

export interface RoundRecord {
  round: number
  attacker: Seat
  stat: string
  base_card_ids: [number, number]
  values: [number, number]
  winner: Seat | null
  /** Gewinner bekam keinen Punkt (Chaos-Schild) */
  blocked?: boolean
}

/** Chaos-Fähigkeiten (andere Modi haben keine) */
export type Ability = 'scan' | 'overload' | 'shield'

export type AllowedAction =
  | { kind: 'mulligan'; card_ids: CardId[] }
  | { kind: 'attack'; card_ids: CardId[]; abilities?: Ability[] }
  | { kind: 'defend'; card_ids: CardId[]; abilities?: Ability[] }
  | { kind: 'choose_stat'; stats: string[] }
  | { kind: 'special'; name: Ability }

export type Action =
  | { kind: 'mulligan'; card_ids: CardId[] }
  | { kind: 'attack'; card_id: CardId; stat: string; ability?: Ability }
  | { kind: 'defend'; card_id: CardId; ability?: Ability }
  | { kind: 'choose_stat'; stat: string }
  | { kind: 'special'; name: Ability }

export interface GameView {
  mode: string
  phase: Phase
  round: number
  turn: Seat
  /** null = Zuschauer */
  you: Seat | null
  players: [PlayerView, PlayerView]
  stat: string | null
  allowed: AllowedAction[]
  log: RoundRecord[]
  outcome: Outcome | null
  /** modusspezifisch, z.B. { max_score } oder { pot, max_rounds } */
  extra: Record<string, unknown>
}

export type GameEvent =
  | { kind: 'mulliganed'; seat: Seat; count: number }
  | { kind: 'turn_started'; seat: Seat; round: number }
  | { kind: 'attacked'; seat: Seat; card: Card; stat: string }
  | {
      kind: 'battle'
      attacker: Seat
      stat: string
      cards: [Card, Card]
      values: [number, number]
      winner: Seat | null
      blocked?: boolean
    }
  | { kind: 'ability_used'; seat: Seat; ability: Ability }
  | { kind: 'cards_drawn'; seat: Seat; count: number }
  | { kind: 'game_over'; outcome: Outcome }

export interface UserInfo {
  id: number
  name: string
  avatar: string
}

export interface DeckInfo {
  id: number
  name: string
}

export interface ModeInfo {
  id: string
  name: string
  description: string
}

export interface PlayerInfo {
  name: string
  avatar: string
  bot: boolean
  /** Bei KI: wessen Deck sie spielt */
  deck_owner?: string
  /** Name des gespielten Decks (leer, falls unbekannt) */
  deck_name: string
  connected: boolean
  /** Sekunden, bis ein getrennter Spieler verliert */
  forfeits_in?: number
  /** Rundentimer, solange dieser Spieler handeln muss */
  turn_timer?: TurnTimer
}

export interface TurnTimer {
  /** Restzeit beim Senden */
  remaining_ms: number
  /** Gesamtzeit dieses Zugs */
  total_ms: number
  /** Letzter Zug wurde verpasst und von der KI gespielt → verkürzte Zeit */
  missed: boolean
}

export interface QueueEntry {
  name: string
  avatar: string
  mode: string
}

export interface GameSummary {
  game_id: string
  mode: string
  players: [PlayerInfo, PlayerInfo]
  spectators: number
}

/** Karte in der eigenen Sammlung (Deck-Editor) */
export interface OwnedCard {
  /** Exemplar-ID (kommt ins Deck) */
  id: number
  base_card_id: number
  name: string
  variant: string | null
  image_url: string
  /** Kartenset (fehlt, wenn pr0data keins liefert) */
  set: string | null
  /** Aktuelle Werte (leer, wenn pr0data keine liefert) */
  stats?: Stat[]
}

export interface DeckDetail {
  deck_id: number
  name: string
  card_ids: number[]
}

export interface LeaderboardEntry {
  user_id: number
  name: string
  wins: number
  wins_vs_ai: number
  wins_vs_human: number
  games: number
}

export interface MatchResult {
  id?: number
  winner_id: number
  winner_username?: string
  loser_id: number
  loser_username?: string
  winner_points: number
  loser_points: number
  fought_at?: string
  gamemode: string
  pvp_flag: number
}

export type ClientMsg =
  | { type: 'authenticate'; token: string }
  | { type: 'resume'; session: string }
  | { type: 'queue_join'; mode: string; deck_id: number; vs_bot: boolean }
  | { type: 'queue_leave' }
  | { type: 'action'; action: Action }
  | { type: 'forfeit' }
  | { type: 'spectate'; game_id: string }
  | { type: 'spectate_leave' }
  | { type: 'refresh_decks' }
  | { type: 'get_history' }
  | { type: 'get_leaderboard' }
  | { type: 'get_collection' }
  | { type: 'get_deck'; deck_id: number }
  | { type: 'save_deck'; deck_id: number | null; name: string; card_ids: number[] }
  | { type: 'delete_deck'; deck_id: number }
  /** Darf mit dem Deck gerade gespielt werden? → `deck_check` */
  | { type: 'check_deck'; deck_id: number }

export interface GameMsg {
  type: 'game'
  game_id: string
  version: number
  players: [PlayerInfo, PlayerInfo]
  view: GameView
  events: GameEvent[]
}

/** Zuordnung der Live-Assets (Dateinamen unter /live/files/) */
export interface LiveAssets {
  sfx?: Partial<Record<string, string>>
  music?: Partial<Record<'lobby' | 'game', { file: string; start: number; fade: number }[]>>
  background?: { file: string; dim: number } | null
}

/** Karten pro Deck; 0 = keine Grenze, `exact_cards` hat Vorrang vor min/max */
export interface DeckRules {
  min_cards: number
  max_cards: number
  exact_cards: number
}

/** Fehler/Hinweis vom Server: `code` wird übersetzt, `message` ist der deutsche Rückfall */
export interface ServerText {
  code?: string
  message: string
  params?: Record<string, string>
  cause?: ServerText
}

export type ServerMsg =
  | {
      type: 'session'
      session: string
      user: UserInfo
      decks: DeckInfo[]
      modes: ModeInfo[]
      bots_enabled: boolean
      /** Erlaubte Deckgröße (Dev-Panel) */
      deck_rules?: DeckRules
      /** Funktionen für alle an/aus (Dev-Panel); fehlt = an */
      features?: Record<string, boolean>
      /** Musik, Soundeffekte, Hintergrund aus dem Dev-Panel */
      assets?: LiveAssets
      /** laufendes Spiel (nach Reconnect); null = keins */
      game_id: string | null
    }
  | {
      type: 'config'
      modes: ModeInfo[]
      bots_enabled: boolean
      deck_rules?: DeckRules
      features: Record<string, boolean>
      assets?: LiveAssets
    }
  | { type: 'lobby'; queue: QueueEntry[]; games: GameSummary[] }
  | { type: 'queued'; mode: string }
  | { type: 'queue_left' }
  | GameMsg
  | { type: 'game_closed'; game_id: string }
  | { type: 'spectate_left' }
  | { type: 'decks'; decks: DeckInfo[] }
  | { type: 'history'; matches: MatchResult[] }
  | { type: 'leaderboard'; entries: LeaderboardEntry[] }
  | { type: 'collection'; cards: OwnedCard[]; disabled_sets: string[] }
  /** Antwort auf `check_deck` (auch beim Anmelden): `problem` = warum das Deck nicht spielen darf */
  | { type: 'deck_check'; deck_id: number; problem?: ServerText }
  | { type: 'deck'; deck: DeckDetail }
  | { type: 'deck_saved'; deck_id: number }
  | { type: 'deck_deleted'; deck_id: number }
  | ({ type: 'error' } & ServerText)
  | ({ type: 'notice' } & ServerText)
  | { type: 'replaced' }
