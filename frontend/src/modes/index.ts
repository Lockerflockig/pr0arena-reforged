// Modusspezifische Anzeige. Neuer Modus im Backend → hier optional einen Eintrag ergänzen.
// Ohne Eintrag funktioniert ein Modus trotzdem (Standard-Anzeige).

import type { Component } from 'vue'
import ClassicInfo from './ClassicInfo.vue'
import SupertrumpfInfo from './SupertrumpfInfo.vue'

export interface ModeUi {
  /** Was `score` in diesem Modus bedeutet */
  scoreLabel: string
  /** Zusatzinfo im Spielkopf (bekommt `view` als Prop) */
  info?: Component
  /** Kurzanleitung für die Lobby */
  howTo: string
}

const modes: Record<string, ModeUi> = {
  classic: {
    scoreLabel: 'Punkte',
    info: ClassicInfo,
    howTo: 'Wer am Zug ist, wählt Karte und Eigenschaft. Der Gegner sieht sie und kontert. Höherer Wert = 1 Punkt.',
  },
  supertrumpf: {
    scoreLabel: 'Karten',
    info: SupertrumpfInfo,
    howTo: 'Nur die oberste Karte zählt. Wähle ihre beste Eigenschaft – der Gewinner nimmt beide Karten und bleibt am Zug.',
  },
}

const fallback: ModeUi = { scoreLabel: 'Punkte', howTo: '' }

export function modeUi(id: string | undefined): ModeUi {
  return (id && modes[id]) || fallback
}
