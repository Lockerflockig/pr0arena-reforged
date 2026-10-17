import { beforeEach, describe, expect, it } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { useCardBackStore } from '../cardbacks'
import type { CardBackView } from '../../protocol'

const back = (id: string, owned: boolean): CardBackView => ({
  id,
  kind: 'card_back',
  dim: 50,
  name: id,
  image: `/cardbacks/${id}.webp`,
  unlock: owned ? { kind: 'default' } : { kind: 'shop', price: 300 },
  owned,
})
const rules = { per_game: 5, per_win: 10, min_rounds: 3, bot_games: true, daily_cap: 300 }

beforeEach(() => setActivePinia(createPinia()))

describe('Kartenrückseiten', () => {
  it('übernimmt Liste, Münzen und Regeln und gibt nach Kauf/Auswahl wieder frei', () => {
    const s = useCardBackStore()
    s.busy = true
    s.onCardBacks({ type: 'card_backs', backs: [back('standard', true), back('jupiter', false)], coins: 120, coin_rules: rules, deck_backs: {}, default_back: 'standard', background: null, emote_slots: [], emote_slot_count: 6 })
    expect(s.coins).toBe(120)
    expect(s.backs?.map((b) => b.id)).toEqual(['standard', 'jupiter'])
    expect(s.busy).toBe(false)
  })

  it('Rückseite je Deck: eigene Wahl, sonst Standard-Wahl; nur besessene zählen', () => {
    const s = useCardBackStore()
    s.onCardBacks({
      type: 'card_backs',
      backs: [back('standard', true), back('keyhole_dark', true), back('jupiter', false)],
      coins: 0,
      coin_rules: rules,
      deck_backs: { 10: 'keyhole_dark', 11: 'jupiter' },
      default_back: 'standard',
      background: null,
      emote_slots: [],
      emote_slot_count: 6,
    })
    expect(s.backFor(10)?.id).toBe('keyhole_dark')
    expect(s.backFor(11)?.id).toBe('standard')
    expect(s.backFor(12)?.id).toBe('standard')
    expect(s.owned.map((b) => b.id)).toEqual(['standard', 'keyhole_dark'])
  })

  it('Hintergründe zählen nicht als Rückseiten; gewählter Hintergrund wird übernommen', () => {
    const s = useCardBackStore()
    const nebel: CardBackView = { ...back('nebel', true), kind: 'background', unlock: { kind: 'shop', price: 100 } }
    const background = { id: 'nebel', image: nebel.image, dim: 50 }
    s.onCardBacks({ type: 'card_backs', backs: [nebel, back('standard', true)], coins: 0, coin_rules: rules, deck_backs: { 10: 'nebel' }, default_back: 'nebel', background, emote_slots: [], emote_slot_count: 6 })
    expect(s.owned.map((b) => b.id)).toEqual(['standard'])
    expect(s.backFor(10)?.id).toBe('standard')
    expect(s.background).toEqual(background)
  })

  it('Belohnung: neuer Münzstand; bei Freischaltung wird die Liste neu geladen', () => {
    const s = useCardBackStore()
    s.onCardBacks({ type: 'card_backs', backs: [back('standard', true)], coins: 0, coin_rules: rules, deck_backs: {}, default_back: 'standard', background: null, emote_slots: [], emote_slot_count: 6 })
    expect(s.onRewards({ type: 'rewards', earned: 15, coins: 15, unlocked: [] })).toEqual({ earned: 15, unlocked: [] })
    expect(s.coins).toBe(15)
    expect(s.backs).not.toBeNull()
    const r = s.onRewards({ type: 'rewards', earned: 5, coins: 20, unlocked: [back('jupiter', true)] })
    expect(r.unlocked.map((b) => b.id)).toEqual(['jupiter'])
    expect(s.backs).toBeNull()
  })
})
