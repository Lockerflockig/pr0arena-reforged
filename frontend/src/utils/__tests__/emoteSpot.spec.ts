import { describe, expect, it } from 'vitest'
import { pickSpot } from '../emoteSpot'

const area = { width: 1000, height: 800 }
const size = { width: 140, height: 160 }

describe('pickSpot', () => {
  it('bleibt im Band und im Bereich', () => {
    for (let i = 0; i < 50; i++) {
      const { x, y } = pickSpot(area, [0.5, 0.9], size, [])
      expect(x).toBeGreaterThanOrEqual(150)
      expect(x).toBeLessThanOrEqual(850)
      expect(y).toBeGreaterThanOrEqual(400)
      expect(y).toBeLessThanOrEqual(800 - 80)
    }
  })

  it('weicht Hindernissen aus', () => {
    // gespielte Karte links, Fähigkeiten in der Mitte – frei bleibt nur rechts
    const obstacles = [
      { left: 0, top: 0, width: 600, height: 800 },
      { left: 600, top: 0, width: 100, height: 400 },
    ]
    for (let i = 0; i < 50; i++) {
      const { x } = pickSpot(area, [0.3, 0.7], size, obstacles)
      expect(x - size.width / 2).toBeGreaterThanOrEqual(600)
    }
  })

  it('nimmt ohne freie Stelle die mit der kleinsten Überdeckung', () => {
    const obstacles = [{ left: 0, top: 0, width: 1000, height: 800 }]
    const spot = pickSpot(area, [0.3, 0.7], size, obstacles)
    expect(spot.x).toBeGreaterThan(0)
    expect(spot.y).toBeGreaterThan(0)
  })
})
