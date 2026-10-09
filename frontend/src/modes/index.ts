// Modusspezifische Anzeige. Neuer Modus im Backend → hier optional einen Eintrag ergänzen.
// Ohne Eintrag funktioniert ein Modus trotzdem (Standard-Anzeige).

import type { Component } from 'vue'
import type { Ability, ExpeditionResult } from '../protocol'
import ClassicInfo from './ClassicInfo.vue'
import SupertrumpfInfo from './SupertrumpfInfo.vue'

export interface ModeUi {
  /** Was `score` in diesem Modus bedeutet */
  scoreLabel: string
  /** Zusatzinfo im Spielkopf (bekommt `view` als Prop) */
  info?: Component
}

const modes: Record<string, ModeUi> = {
  classic: { scoreLabel: 'Punkte', info: ClassicInfo },
  chaos: { scoreLabel: 'Punkte', info: ClassicInfo },
  supertrumpf: { scoreLabel: 'Karten', info: SupertrumpfInfo },
}

const fallback: ModeUi = { scoreLabel: 'Punkte' }

export function modeUi(id: string | undefined): ModeUi {
  return (id && modes[id]) || fallback
}

/** Chaos-Fähigkeiten: Anzeige */
export const ABILITIES: Record<Ability, { label: string; icon: string; hint: string }> = {
  scan: { label: 'Scan', icon: '◎', hint: 'Gegnerhand für diese Runde ansehen' },
  overload: { label: 'Überladung', icon: '⚡', hint: 'Deine Karte +{bonus}' },
  shield: { label: 'Schild', icon: '⛉', hint: 'Verlierst du, bekommt der Gegner keinen Punkt' },
  expedition: { label: 'Expedition', icon: '🚀', hint: 'Einmal pro Spiel: zufälliges Ereignis' },
}

/** Expedition: Ereignisse. `{n}` wird durch den passenden Wert ersetzt. */
export const EXPEDITION_RESULTS: Record<ExpeditionResult, { label: string; effect: string; good: boolean | null }> = {
  nothing: { label: 'Nichts gefunden', effect: 'keine Wirkung', good: null },
  resources: { label: 'Ressourcenfund', effect: '+{n} Energie', good: true },
  ships: { label: 'Schiffsfund', effect: '+{n} Karte', good: true },
  pirates: { label: 'Piraten', effect: '−{n} Energie', good: false },
  aliens: { label: 'Aliens', effect: '1 Handkarte zerstört', good: false },
  black_hole: { label: 'Schwarzes Loch', effect: 'Totalverlust – ganze Hand weg, neu gezogen', good: false },
}
