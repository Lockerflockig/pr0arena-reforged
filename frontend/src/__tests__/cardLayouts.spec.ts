import { afterEach, describe, expect, it } from 'vitest'
import { globToRegExp, layoutFor, serverLayouts } from '../cardLayouts'

afterEach(() => (serverLayouts.value = []))

describe('Kartenlayouts', () => {
  it('Muster mit * passen auf den ganzen Pfad, Sonderzeichen zählen wörtlich', () => {
    const r = globToRegExp('*/artworks/fullart-41.PNG')
    expect(r.test('/images/card/artworks/fullart-41.png')).toBe(true)
    expect(r.test('/images/card/artworks/fullart-411.png')).toBe(false)
    expect(globToRegExp('*/u1l-holo/Tag-Team:_A_&_B_(x).gif').test('/c/u1l-holo/Tag-Team:_A_&_B_(x).gif')).toBe(true)
    expect(globToRegExp('*/promo/*_common.png').test('/c/promo/Cornag_common.png')).toBe(true)
  })

  it('eingebaute Vorlagen je Edition, Layouts aus dem Dev-Panel gehen vor', () => {
    expect(layoutFor('/images/card/rainbow/Folie5.PNG')?.id).toBe('classic-rainbow')
    expect(layoutFor('/images/card/semi-rare-holo/_Folie19.gif')?.id).toBe('classic-semi')
    expect(layoutFor('/images/card/u1l-holo/Belfy_rainbow_rare.gif')?.id).toBe('u1l-rainbow')
    expect(layoutFor('/images/card/u6heroes-gold/Anda_gold.png')?.id).toBe('u6-gold')
    expect(layoutFor('/images/card/artworks/fullart-41.PNG')).toBeNull()
    serverLayouts.value = [{ ...layoutFor('/x/common/Folie1.PNG')!, id: 'live:art', match: globToRegExp('*/artworks/fullart-41.PNG') }]
    expect(layoutFor('/images/card/artworks/fullart-41.PNG')?.id).toBe('live:art')
  })
})
