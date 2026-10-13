// Kartensets: Anzeigenamen und Reihenfolge. Unbekannte Sets erscheinen mit ihrer Kennung am Ende.

import { t } from './i18n'

const SETS: { id: string; label: string }[] = [
  { id: 'classic', label: 'Classic' },
  { id: 'allstars', label: 'Allstars' },
  { id: 'u1l', label: 'U1L' },
  { id: 'u6heroes', label: 'U6 Heroes' },
  { id: 'unbreakable_bonds', label: 'Unbreakable Bonds' },
]

/** Karten ohne Set-Angabe (z.B. wenn pr0data keins liefert) */
export const NO_SET = ''

export function setLabel(id: string | null | undefined): string {
  if (!id) return t('editor.noSet')
  return SETS.find((s) => s.id === id)?.label ?? id
}

/** Sortierschlüssel: bekannte Sets in fester Reihenfolge, dann unbekannte, „ohne Set“ zuletzt */
export function setOrder(id: string | null | undefined): number {
  if (!id) return SETS.length + 1
  const i = SETS.findIndex((s) => s.id === id)
  return i === -1 ? SETS.length : i
}
