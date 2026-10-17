// Freie Stelle für ein Emote: zufällig um die Mitte, aber nicht über dem, was man gerade braucht
// (gespielte Karte, Fähigkeiten, Hände, Spielerleisten).

export interface Box {
  left: number
  top: number
  width: number
  height: number
}

const TRIES = 40

function overlap(a: Box, b: Box): number {
  const w = Math.min(a.left + a.width, b.left + b.width) - Math.max(a.left, b.left)
  const h = Math.min(a.top + a.height, b.top + b.height) - Math.max(a.top, b.top)
  return w > 0 && h > 0 ? w * h : 0
}

/**
 * Mittelpunkt (relativ zu `area`) für ein Emote der Größe `size`.
 * `band`: senkrechter Bereich als Anteil der Höhe (Gegner oben, eigene unten); waagrecht 15–85 %.
 * Findet sich keine freie Stelle, gewinnt die mit der kleinsten Überdeckung (`cover` > 0).
 */
export function pickSpot(
  area: { width: number; height: number },
  band: [number, number],
  size: { width: number; height: number },
  obstacles: Box[],
  rand: () => number = Math.random,
): { x: number; y: number; cover: number } {
  const range = (from: number, to: number, half: number, total: number) => {
    const lo = Math.max(half, from * total)
    const hi = Math.min(total - half, to * total)
    return hi > lo ? lo + rand() * (hi - lo) : total / 2
  }
  let best = { x: area.width / 2, y: area.height / 2, cover: Infinity }
  for (let i = 0; i < TRIES; i++) {
    const x = range(0.15, 0.85, size.width / 2, area.width)
    const y = range(band[0], band[1], size.height / 2, area.height)
    const box = { left: x - size.width / 2, top: y - size.height / 2, width: size.width, height: size.height }
    const cover = obstacles.reduce((sum, o) => sum + overlap(box, o), 0)
    if (cover === 0) return { x, y, cover }
    if (cover < best.cover) best = { x, y, cover }
  }
  return best
}
