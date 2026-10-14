import { beforeEach, describe, expect, it } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { deckRuleText, deckSizeProblem, useDeckStore } from '../decks'
import { useSessionStore } from '../session'
import { setLocale } from '../../i18n'
import type { OwnedCard } from '../../protocol'

const rules = (min_cards = 0, max_cards = 0, exact_cards = 0) => ({ min_cards, max_cards, exact_cards })

function card(id: number, base: number, set: string | null = null): OwnedCard {
  return { id, base_card_id: base, name: `K${base}`, variant: null, image_url: '', set, stats: [] }
}

beforeEach(() => {
  setActivePinia(createPinia())
  setLocale('de')
})

describe('Deckgröße', () => {
  it('beschreibt die Regel, „genau“ hat Vorrang', () => {
    expect(deckRuleText(rules())).toBeNull()
    expect(deckRuleText(rules(5, 15))).toBe('5–15 Karten')
    expect(deckRuleText(rules(5))).toBe('mind. 5 Karten')
    expect(deckRuleText(rules(0, 1))).toBe('höchstens 1 Karte')
    expect(deckRuleText(rules(5, 15, 10))).toBe('genau 10 Karten')
  })

  it('prüft wie der Server (DeckRules::check)', () => {
    expect(deckSizeProblem(rules(), 1)).toBeNull()
    expect(deckSizeProblem(rules(5, 15), 4)).toContain('mindestens 5')
    expect(deckSizeProblem(rules(5, 15), 5)).toBeNull()
    expect(deckSizeProblem(rules(5, 15), 16)).toContain('höchstens 15')
    expect(deckSizeProblem(rules(5, 15, 10), 12)).toContain('genau 10')
    expect(deckSizeProblem(rules(5, 15, 10), 10)).toBeNull()
  })
})

describe('Deck-Editor', () => {
  it('nennt das wichtigste Problem zuerst', () => {
    const deck = useDeckStore()
    const session = useSessionStore()
    session.deckRules = rules(2)
    deck.setCollection([card(1, 10, 'allstars'), card(2, 20, 'classic'), card(3, 30)], ['allstars'])

    expect(deck.problem).toBe('Name fehlt')
    deck.name = 'Mein Deck'
    expect(deck.problem).toBe('Noch keine Karten')
    deck.cardIds = [1]
    expect(deck.problem).toContain('ausgeschalteten Sets')
    deck.cardIds = [2]
    expect(deck.problem).toContain('mindestens 2')
    deck.cardIds = [2, 3]
    expect(deck.problem).toBeNull()
  })

  it('tauscht Varianten derselben Karte und nimmt keine Karten aus ausgeschalteten Sets', () => {
    const deck = useDeckStore()
    const holo = card(4, 20, 'classic')
    deck.setCollection([card(1, 10, 'allstars'), card(2, 20, 'classic'), holo], ['allstars'])

    deck.toggle(card(2, 20, 'classic'))
    expect(deck.cardIds).toEqual([2])
    deck.toggle(holo)
    expect(deck.cardIds).toEqual([4])
    deck.toggle(holo)
    expect(deck.cardIds).toEqual([])
    deck.toggle(card(1, 10, 'allstars'))
    expect(deck.cardIds).toEqual([])
  })

  it('erkennt ungespeicherte Änderungen', () => {
    const deck = useDeckStore()
    deck.loaded({ deck_id: 7, name: 'A', card_ids: [1, 2] })
    expect(deck.dirty).toBe(false)
    deck.remove(2)
    expect(deck.dirty).toBe(true)
    deck.saved(7)
    expect(deck.dirty).toBe(false)
  })
})
