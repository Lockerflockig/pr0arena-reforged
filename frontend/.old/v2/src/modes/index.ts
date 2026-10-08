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
}

const modes: Record<string, ModeUi> = {
  classic: {
    scoreLabel: 'Punkte',
    info: ClassicInfo,
  },
  supertrumpf: {
    scoreLabel: 'Karten',
    info: SupertrumpfInfo,
  },
}

const fallback: ModeUi = { scoreLabel: 'Punkte' }

export function modeUi(id: string | undefined): ModeUi {
  return (id && modes[id]) || fallback
}
