import { describe, expect, it } from 'vitest'
import { rarityName, rarityTier } from '../rarity'

describe('Seltenheit', () => {
  it('Stufen wie beim Öffnen von Packs', () => {
    expect([0, 1, 2, 3, 4, 5, 6, 8].map(rarityTier)).toEqual([0, 0, 1, 1, 2, 2, 3, 3])
  })

  it('Name aus den Texten, unbekannte Versionen roh', () => {
    expect(rarityName('common_holo')).toBe('Common Holo')
    expect(rarityName('neu_xyz')).toBe('neu_xyz')
  })
})
