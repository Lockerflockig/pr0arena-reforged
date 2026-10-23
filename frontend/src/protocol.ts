// Protokoll zum Arena-Server. Die Typen werden aus dem Rust-Code erzeugt (ts-rs):
//   cd backend && cargo test   → schreibt src/generated/*.ts
// Nicht von Hand in src/generated ändern – die CI prüft, dass die Dateien zum Rust-Code passen.
// Hier stehen nur Re-Exporte (teils unter den bisherigen Namen) und reine Frontend-Ergänzungen.

import type { ServerMsg } from './generated/ServerMsg'

export type { Action } from './generated/Action'
export type { AllowedAction } from './generated/AllowedAction'
export type { Card } from './generated/Card'
export type { CardBackView } from './generated/CardBackView'
export type { CardId } from './generated/CardId'
export type { ClientMsg } from './generated/ClientMsg'
export type { CoinRules } from './generated/CoinRules'
export type { EquippedBackground } from './generated/EquippedBackground'
export type { ItemKind } from './generated/ItemKind'
export type { DeckDetail } from './generated/DeckDetail'
export type { DraftCard } from './generated/DraftCard'
export type { DraftState } from './generated/DraftState'
export type { DraftBanOption } from './generated/DraftBanOption'
export type { TournamentView } from './generated/TournamentView'
export type { TournamentRecord } from './generated/TournamentRecord'
export type { PackView } from './generated/PackView'
export type { PulledCard } from './generated/PulledCard'
export type { PullView } from './generated/PullView'
export type { UpgradeStep } from './generated/UpgradeStep'
export type { SetTotal } from './generated/SetTotal'
export type { DeckInfo } from './generated/DeckInfo'
export type { DeckRules } from './generated/DeckRules'
export type { EndReason } from './generated/EndReason'
export type { Event as GameEvent } from './generated/Event'
export type { GameResult as MatchResult } from './generated/GameResult'
export type { GameSummary } from './generated/GameSummary'
export type { GameView } from './generated/GameView'
export type { LeaderboardEntry } from './generated/LeaderboardEntry'
export type { ModeInfo } from './generated/ModeInfo'
export type { Outcome } from './generated/Outcome'
export type { OwnedCard } from './generated/OwnedCard'
export type { Phase } from './generated/Phase'
export type { PlayerInfo } from './generated/PlayerInfo'
export type { PlayerPrefs } from './generated/PlayerPrefs'
export type { UiPrefs } from './generated/UiPrefs'
export type { PlayerView } from './generated/PlayerView'
export type { QueueEntry } from './generated/QueueEntry'
export type { RoundRecord } from './generated/RoundRecord'
export type { Seat } from './generated/Seat'
export type { ServerMsg } from './generated/ServerMsg'
export type { Stat } from './generated/Stat'
export type { TurnTimer } from './generated/TurnTimer'
export type { UserError as ServerText } from './generated/UserError'
export type { UserInfo } from './generated/UserInfo'

/** Nachricht mit neuem Spielstand */
export type GameMsg = Extract<ServerMsg, { type: 'game' }>

/** Chaos-/Adventure-Fähigkeiten (der Server schickt sie als Text) */
export type Ability = 'scan' | 'overload' | 'shield'
const ABILITIES: readonly string[] = ['scan', 'overload', 'shield'] satisfies Ability[]
/** Bekannte Fähigkeit? Unbekannte (z.B. aus einem neueren Modus) werden übersprungen */
export const isAbility = (name: string): name is Ability => ABILITIES.includes(name)

/** Zuordnung der Live-Assets (Dateinamen unter /live/files/); im Protokoll als JSON (`assets`) */
export interface LiveAssets {
  sfx?: Partial<Record<string, string>>
  music?: Partial<Record<'lobby' | 'game', { file: string; start: number; fade: number }[]>>
  background?: { file: string; dim: number } | null
}
