import { afterEach, describe, expect, it } from 'vitest'
import { setLocale, t, tp } from '..'
import de from '../de'
import en from '../en'

afterEach(() => setLocale('de'))

/** Alle Schlüssel als Pfade, z.B. „lobby.play“ */
function keys(obj: object, prefix = ''): string[] {
  return Object.entries(obj).flatMap(([k, v]) =>
    typeof v === 'string' ? [prefix + k] : keys(v as object, `${prefix}${k}.`),
  )
}

describe('Übersetzungen', () => {
  it('Englisch hat genau die Schlüssel von Deutsch', () => {
    expect(keys(en).sort()).toEqual(keys(de).sort())
  })

  it('setzt Platzhalter und Einzahl/Mehrzahl ein', () => {
    setLocale('de')
    expect(t('lobby.playMode', { mode: 'Classic' })).toBe('Classic spielen')
    expect(tp('editor.cardCount', 1)).toBe('1 Karte')
    expect(tp('editor.cardCount', 3)).toBe('3 Karten')
    setLocale('en')
    expect(tp('editor.cardCount', 1)).toBe('1 card')
    expect(t('server.deck_size_exact', { exact: 15, count: 12 })).toBe('A deck must have exactly 15 cards (now 12)')
  })
})
