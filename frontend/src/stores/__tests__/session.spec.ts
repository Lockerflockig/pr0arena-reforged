import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { useSessionStore } from '../session'

// Live-Assets greifen auf Audio/DOM zu – hier unwichtig
vi.mock('../../utils/liveAssets', () => ({ applyLiveAssets: () => {} }))

const problem = { code: 'deck_too_small', message: 'zu klein', params: { min: '5', count: '3' } }

beforeEach(() => {
  setActivePinia(createPinia())
  localStorage.clear()
})

describe('Session', () => {
  it('merkt sich das gewählte Deck und nimmt sonst das erste', () => {
    const s = useSessionStore()
    localStorage.setItem('pr0arena.deck', '2')
    s.setDecks([
      { id: 1, name: 'A' },
      { id: 2, name: 'B' },
    ])
    expect(s.deckId).toBe(2)
    s.setDecks([{ id: 3, name: 'C' }])
    expect(s.deckId).toBe(3)
  })

  it('zeigt das Prüfergebnis nur für das gewählte Deck', () => {
    const s = useSessionStore()
    s.setDecks([
      { id: 1, name: 'A' },
      { id: 2, name: 'B' },
    ])
    s.selectDeck(1)
    s.deckChecked(2, problem)
    expect(s.deckProblem).toBeNull()
    s.selectDeck(2)
    expect(s.deckProblem?.code).toBe('deck_too_small')
    s.deckChecked(2, null)
    expect(s.deckProblem).toBeNull()
  })

  it('verwirft Prüfergebnisse, wenn sich Einstellungen oder Decks ändern', () => {
    const s = useSessionStore()
    s.setDecks([{ id: 1, name: 'A' }])
    s.deckChecked(1, problem)
    s.onConfig({
      type: 'config',
      modes: [{ id: 'classic', name: 'Classic', description: '' }],
      bots_enabled: true,
      ui: { warp_ms: 1300, tournament_map_ms: 5000, battle_animation: 'clash', battle_sound_at: 100 },
      tournaments: true,
      deck_rules: { min_cards: 0, max_cards: 0, exact_cards: 12 },
      features: {},
      assets: {},
    })
    expect(s.deckChecks).toEqual({})
    expect(s.deckRules.exact_cards).toBe(12)
    expect(s.modeId).toBe('classic')

    s.deckChecked(1, problem)
    s.setDecks([{ id: 1, name: 'A' }])
    expect(s.deckChecks).toEqual({})
  })
})
