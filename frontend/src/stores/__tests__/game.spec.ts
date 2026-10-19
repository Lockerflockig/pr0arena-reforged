import { beforeEach, describe, expect, it, vi } from 'vitest'
import { createPinia, setActivePinia } from 'pinia'
import { useGameStore } from '../game'
import { playSfx } from '../../utils/audio'
import type { Card, GameEvent, GameMsg, PlayerInfo } from '../../protocol'

// Kein Ton in Tests
vi.mock('../../utils/audio', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../utils/audio')>()),
  playSfx: vi.fn(() => ({ fadeOut: () => {} })),
}))

const player = (name: string): PlayerInfo => ({ name, avatar: '', bot: false, deck_name: '', connected: true })
const card = (id: number): Card => ({ id, base_card_id: id * 10, name: `K${id}`, image_url: '', stats: [] })

function msg(version: number, events: GameEvent[] = [], gameId = 'g1'): GameMsg {
  return {
    type: 'game',
    game_id: gameId,
    version,
    players: [player('Anna'), player('Bert')],
    view: {
      mode: 'chaos',
      phase: 'attack',
      round: version,
      turn: 0,
      you: 0,
      players: [
        { hand: [], hand_count: 0, deck_count: 0, score: 0, played: null, done: false },
        { hand: null, hand_count: 0, deck_count: 0, score: 0, played: null, done: false },
      ],
      stat: null,
      allowed: [],
      log: [],
      outcome: null,
      extra: {},
    },
    events,
  }
}

const battle: GameEvent = {
  kind: 'battle',
  attacker: 0,
  stat: 'Angriff',
  cards: [card(1), card(2)],
  values: [50, 40],
  winner: 0,
}

beforeEach(() => setActivePinia(createPinia()))

describe('Spielstand', () => {
  it('Niederlage: Sound sofort (mit dem Glitch), Sieg: erst mit dem Ergebnis-Overlay', () => {
    const g = useGameStore()
    g.apply(msg(1))
    vi.mocked(playSfx).mockClear()
    g.apply(msg(2, [{ kind: 'game_over', outcome: { winner: 1, reason: 'score_reached' } }]))
    expect(playSfx).toHaveBeenCalledWith('loss')
    expect(g.endSfx).toBeNull()

    g.apply(msg(1, [], 'g2'))
    vi.mocked(playSfx).mockClear()
    g.apply(msg(2, [{ kind: 'game_over', outcome: { winner: 0, reason: 'score_reached' } }], 'g2'))
    expect(playSfx).not.toHaveBeenCalledWith('win')
    expect(g.endSfx).toBe('win')
  })

  it('Kampf-Sound am Ende der Animation; entscheidet der Kampf das Spiel, nur der Sieg-/Niederlagen-Sound', () => {
    vi.useFakeTimers()
    try {
      const g = useGameStore()
      g.apply(msg(1))
      vi.mocked(playSfx).mockClear()
      g.apply(msg(2, [battle]))
      expect(playSfx).not.toHaveBeenCalledWith('battle')
      vi.advanceTimersByTime(2000)
      expect(playSfx).toHaveBeenCalledWith('battle')

      vi.mocked(playSfx).mockClear()
      g.apply(msg(3, [battle, { kind: 'game_over', outcome: { winner: 1, reason: 'score_reached' } }]))
      vi.advanceTimersByTime(2000)
      expect(playSfx).not.toHaveBeenCalledWith('battle')
      expect(playSfx).toHaveBeenCalledWith('loss')
    } finally {
      vi.useRealTimers()
    }
  })

  it('verwirft ältere Versionen desselben Spiels', () => {
    const g = useGameStore()
    g.apply(msg(3))
    g.apply(msg(2))
    expect(g.current?.version).toBe(3)
    g.apply(msg(1, [], 'g2'))
    expect(g.current?.game_id).toBe('g2')
  })

  it('ordnet Fähigkeiten dem nächsten Kampf zu und zählt sie', () => {
    const g = useGameStore()
    g.apply(msg(1))
    g.apply(msg(2, [{ kind: 'ability_used', seat: 1, ability: 'shield' }]))
    g.apply(msg(3, [battle]))
    expect(g.lastBattle?.abilities).toEqual([[], ['shield']])
    expect(g.abilityCounts[1].shield).toBe(1)
    // nächster Kampf ohne Fähigkeiten
    g.apply(msg(4, [battle]))
    expect(g.lastBattle?.abilities).toEqual([[], []])
  })

  it('überspringt unbekannte Fähigkeiten (z.B. aus einem neueren Modus)', () => {
    const g = useGameStore()
    g.apply(msg(1))
    g.apply(msg(2, [{ kind: 'ability_used', seat: 0, ability: 'teleport' }]))
    g.apply(msg(3, [battle]))
    expect(g.lastBattle?.abilities).toEqual([[], []])
    expect(g.abilityCounts[0]).toEqual({})
  })

  it('setzt beim neuen Spiel alles zurück', () => {
    const g = useGameStore()
    g.apply(msg(1))
    g.apply(msg(2, [battle]))
    expect(g.lastBattle).not.toBeNull()
    g.apply(msg(1, [], 'g2'))
    expect(g.lastBattle).toBeNull()
    expect(g.closed).toBe(false)
  })
})
