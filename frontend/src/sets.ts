// Kartensets: Anzeigenamen, Reihenfolge und Booster-Packbild. Unbekannte Sets erscheinen mit ihrer Kennung am Ende.

import { t } from './i18n'

/** `pack`: mitgeliefertes Packbild (public/boosters) – gilt, solange im Dev-Panel keins gesetzt ist */
const SETS: { id: string; label: string; pack?: string }[] = [
  { id: 'classic', label: 'Classic', pack: '/boosters/classic.webp' },
  { id: 'allstars', label: 'Allstars', pack: '/boosters/allstars.webp' },
  { id: 'u1l', label: 'Uni1 Legends', pack: '/boosters/u1l.webp' },
  { id: 'u6heroes', label: 'Heroes of Uni 6', pack: '/boosters/u6heroes.webp' },
  { id: 'unbreakable_bonds', label: 'Unbreakable Bonds', pack: '/boosters/unbreakable_bonds.webp' },
]

/** Karten ohne Set-Angabe (z.B. wenn pr0data keins liefert) */
export const NO_SET = ''

export function setLabel(id: string | null | undefined): string {
  if (!id) return t('editor.noSet')
  return SETS.find((s) => s.id === id)?.label ?? id
}

/** Packbild: das gesetzte (Dev-Panel), sonst das mitgelieferte, wenn das Pack genau eine Serie hat; leer = gezeichnet */
export function packImage(image: string, sets: string[]): string {
  if (image) return image
  return sets.length === 1 ? (SETS.find((s) => s.id === sets[0])?.pack ?? '') : ''
}

/** Sortierschlüssel: bekannte Sets in fester Reihenfolge, dann unbekannte, „ohne Set“ zuletzt */
export function setOrder(id: string | null | undefined): number {
  if (!id) return SETS.length + 1
  const i = SETS.findIndex((s) => s.id === id)
  return i === -1 ? SETS.length : i
}
