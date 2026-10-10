// Test: Hintergrundfarbe hinter den aufgedruckten Werten ermitteln.
// Gemessen wird links und rechts neben jedem Wertfeld auf gleicher Höhe (oben/unten liegt oft ein
// leuchtender Kastenrand). Median statt Durchschnitt – einzelne helle Sterne fallen so nicht ins Gewicht.
// Braucht CORS (Bild mit `crossOrigin`), sonst ist die Zeichenfläche „verunreinigt“ → Rückfallfarbe.

import type { CardLayout } from '../cardLayouts'

const cache = new Map<string, Promise<Record<string, string> | null>>()

function loadImage(url: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image()
    img.crossOrigin = 'anonymous'
    img.onload = () => resolve(img)
    img.onerror = reject
    // Eigener Cache-Eintrag: Ein vorher ohne CORS geladenes (zwischengespeichertes) Bild wäre nicht auslesbar
    img.src = url + (url.includes('?') ? '&' : '?') + 'cors=1'
  })
}

const median = (v: number[]) => {
  const s = [...v].sort((a, b) => a - b)
  return s[Math.floor(s.length / 2)]!
}

/** Median-Farbe zweier schmaler Streifen links und rechts neben dem Feld */
function sideColor(data: Uint8ClampedArray, w: number, x0: number, y0: number, x1: number, y1: number) {
  const STRIP = 4
  const r: number[] = []
  const g: number[] = []
  const b: number[] = []
  const xs = [...Array(STRIP).keys()].flatMap((k) => [x0 - STRIP + k, x1 + k]).filter((x) => x >= 0 && x < w)
  for (let y = y0; y < y1; y++) {
    for (const x of xs) {
      const i = (y * w + x) * 4
      r.push(data[i]!)
      g.push(data[i + 1]!)
      b.push(data[i + 2]!)
    }
  }
  return r.length ? `rgb(${median(r)}, ${median(g)}, ${median(b)})` : null
}

/** Hintergrundfarbe je Wertfeld (oder `null`, wenn das Bild nicht auslesbar ist) */
export function sampleBackgrounds(url: string, layout: CardLayout): Promise<Record<string, string> | null> {
  const key = `${layout.id}|${url}`
  let p = cache.get(key)
  if (!p) {
    p = (async () => {
      try {
        const img = await loadImage(url)
        const w = img.naturalWidth
        const h = img.naturalHeight
        const canvas = document.createElement('canvas')
        canvas.width = w
        canvas.height = h
        const g = canvas.getContext('2d', { willReadFrequently: true })
        if (!g) return null
        g.drawImage(img, 0, 0)
        const data = g.getImageData(0, 0, w, h).data // wirft bei fehlendem CORS
        const out: Record<string, string> = {}
        for (const [stat, b] of Object.entries(layout.boxes)) {
          const x0 = Math.round((b.left / 100) * w)
          const y0 = Math.round((b.top / 100) * h)
          const x1 = Math.round(((b.left + b.width) / 100) * w)
          const y1 = Math.round(((b.top + b.height) / 100) * h)
          out[stat] = sideColor(data, w, x0, y0, x1, Math.min(h, y1)) ?? layout.background
        }
        return out
      } catch {
        return null
      }
    })()
    cache.set(key, p)
  }
  return p
}
