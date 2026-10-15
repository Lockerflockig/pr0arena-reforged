import { beforeEach, describe, expect, it } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { useCardBackStore } from '../cardbacks'
import type { CardBackView } from '../../protocol'

const back = (id: string, owned: boolean): CardBackView => ({
  id,
  name: id,
  image: `/cardbacks/${id}.webp`,
  unlock: owned ? { kind: 'default' } : { kind: 'shop', price: 300 },
  owned,
  selected: owned,
})
const rules = { per_game: 5, per_win: 10, min_rounds: 3, bot_games: true, daily_cap: 300 }

beforeEach(() => setActivePinia(createPinia()))

describe('Kartenrückseiten', () => {
  it('übernimmt Liste, Münzen und Regeln und gibt nach Kauf/Auswahl wieder frei', () => {
    const s = useCardBackStore()
    s.busy = true
    s.onCardBacks({ type: 'card_backs', backs: [back('standard', true), back('jupiter', false)], coins: 120, coin_rules: rules })
    expect(s.coins).toBe(120)
    expect(s.backs?.map((b) => b.id)).toEqual(['standard', 'jupiter'])
    expect(s.busy).toBe(false)
  })

  it('Belohnung: neuer Münzstand; bei Freischaltung wird die Liste neu geladen', () => {
    const s = useCardBackStore()
    s.onCardBacks({ type: 'card_backs', backs: [back('standard', true)], coins: 0, coin_rules: rules })
    expect(s.onRewards({ type: 'rewards', earned: 15, coins: 15, unlocked: [] })).toEqual({ earned: 15, unlocked: [] })
    expect(s.coins).toBe(15)
    expect(s.backs).not.toBeNull()
    const r = s.onRewards({ type: 'rewards', earned: 5, coins: 20, unlocked: [back('jupiter', true)] })
    expect(r.unlocked.map((b) => b.id)).toEqual(['jupiter'])
    expect(s.backs).toBeNull()
  })
})
