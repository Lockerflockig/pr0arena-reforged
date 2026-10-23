import { describe, expect, it } from 'vitest'
import { packImage } from '../sets'

describe('packImage', () => {
  it('nimmt das gesetzte Bild, sonst das mitgelieferte der einen Serie', () => {
    expect(packImage('/assets/eigenes.webp', ['classic'])).toBe('/assets/eigenes.webp')
    expect(packImage('', ['classic'])).toBe('/boosters/classic.webp')
    expect(packImage('', ['unbreakable_bonds'])).toBe('/boosters/unbreakable_bonds.webp')
  })

  it('gemischte und unbekannte Packs bleiben gezeichnet', () => {
    expect(packImage('', [])).toBe('')
    expect(packImage('', ['classic', 'u1l'])).toBe('')
    expect(packImage('', ['promo'])).toBe('')
  })
})
