// Modusspezifische Anzeige. Neuer Modus im Backend → hier optional einen Eintrag ergänzen.
// Ohne Eintrag funktioniert ein Modus trotzdem (Standard-Anzeige).

import type { Component } from 'vue'
import type { Ability } from '../protocol'
import { t, tMaybe, type Key } from '../i18n'
import ClassicInfo from './ClassicInfo.vue'
import SupertrumpfInfo from './SupertrumpfInfo.vue'
import DraftInfo from './DraftInfo.vue'

export interface ModeUi {
  /** Was `score` in diesem Modus bedeutet (Übersetzungsschlüssel) */
  scoreLabel: Key
  /** Zusatzinfo im Spielkopf (bekommt `view` als Prop) */
  info?: Component
}

const modes: Record<string, ModeUi> = {
  classic: { scoreLabel: 'common.points', info: ClassicInfo },
  chaos: { scoreLabel: 'common.points', info: ClassicInfo },
  supertrumpf: { scoreLabel: 'common.cards', info: SupertrumpfInfo },
  draft: { scoreLabel: 'common.points', info: DraftInfo },
}

const fallback: ModeUi = { scoreLabel: 'common.points' }

export function modeUi(id: string | undefined): ModeUi {
  return (id && modes[id]) || fallback
}

/** Chaos-Fähigkeiten: Anzeige (Texte als Getter – folgen der eingestellten Sprache) */
export const ABILITIES: Record<Ability, { readonly label: string; icon: string; readonly hint: string }> = {
  scan: {
    get label() {
      return t('abilities.scan')
    },
    icon: '◎',
    get hint() {
      return t('abilities.hintScan')
    },
  },
  // Textzeichen statt Emoji (⚡ wird farbig gezeichnet und passt nicht zu den anderen Icons)
  overload: {
    get label() {
      return t('abilities.overload')
    },
    icon: '↯',
    get hint() {
      return t('abilities.hintOverload')
    },
  },
  shield: {
    get label() {
      return t('abilities.shield')
    },
    icon: '⛉',
    get hint() {
      return t('abilities.hintShield')
    },
  },
}

/** Anzeigename eines Modus (übersetzt; unbekannte Modi mit dem Namen vom Server) */
export function modeName(id: string, serverName?: string): string {
  return tMaybe(`modes.${id}`, serverName ?? id)
}

