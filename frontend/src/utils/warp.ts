// Test: „Hyperspace/Warp“-Übergang (Lobby → Spiel) und Aufbau der Elemente aus der Bildmitte.
//
// Nichts hier wartet auf das Ende einer CSS-Animation (siehe AUDIT F10: in Hintergrund-Tabs
// laufen Animationen nicht weiter). Aufgeräumt wird immer zusätzlich per Zeitgeber.

const WARP_MS = 1300
/** Ab hier blitzt es weiß auf; danach blendet die Fläche aus */
const FLASH_AT = 0.78
const STAR_COUNT = 700

/** Animationen überspringen? (Hintergrund-Tab oder Systemeinstellung „Bewegung reduzieren“) */
export function motionAllowed(): boolean {
  return !document.hidden && !window.matchMedia('(prefers-reduced-motion: reduce)').matches
}

interface Star {
  x: number
  y: number
  z: number
  /** Projektion im letzten Bild – Startpunkt des Streifens */
  px: number | null
  py: number | null
}

/**
 * Spielt den Warp über dem ganzen Bildschirm ab. Das Promise erfüllt sich, wenn der weiße
 * Blitz beginnt – ab dann darf darunter der neue Bildschirm erscheinen.
 */
export function playWarp(): Promise<void> {
  return new Promise((done) => {
    const canvas = document.createElement('canvas')
    canvas.className = 'warp-canvas'
    canvas.setAttribute('aria-hidden', 'true')
    document.body.appendChild(canvas)
    const g = canvas.getContext('2d')
    if (!g) {
      canvas.remove()
      done()
      return
    }

    const dpr = Math.min(window.devicePixelRatio || 1, 2)
    const w = window.innerWidth
    const h = window.innerHeight
    canvas.width = w * dpr
    canvas.height = h * dpr
    g.scale(dpr, dpr)
    const cx = w / 2
    const cy = h / 2
    const focal = Math.max(w, h) * 0.6

    const spawn = (): Star => ({
      x: (Math.random() - 0.5) * w * 2.2,
      y: (Math.random() - 0.5) * h * 2.2,
      z: Math.random() * 1000 + 50,
      px: null,
      py: null,
    })
    const stars = Array.from({ length: STAR_COUNT }, spawn)

    const begin = performance.now()
    let flashed = false
    let finished = false
    const finish = () => {
      if (finished) return
      finished = true
      if (!flashed) done()
      canvas.remove()
    }
    // Sicherheitsnetz: auch wenn requestAnimationFrame pausiert (Hintergrund-Tab), verschwindet die Fläche
    setTimeout(finish, WARP_MS + 400)

    const frame = (now: number) => {
      if (finished) return
      const t = Math.min(1, (now - begin) / WARP_MS)
      // Hintergrund: schnell abdunkeln, Sterne beschleunigen kräftig (ease-in)
      const speed = 4 + 120 * t * t * t
      const darken = Math.min(1, t / 0.12)

      g.fillStyle = `rgba(2, 3, 8, ${0.35 + 0.65 * darken})`
      g.fillRect(0, 0, w, h)

      g.lineCap = 'round'
      for (const s of stars) {
        s.z -= speed
        if (s.z <= 1) {
          Object.assign(s, spawn(), { z: 1000 })
          continue
        }
        const sx = cx + (s.x / s.z) * focal
        const sy = cy + (s.y / s.z) * focal
        if (sx < -50 || sx > w + 50 || sy < -50 || sy > h + 50) {
          Object.assign(s, spawn(), { z: 1000 })
          continue
        }
        if (s.px !== null && s.py !== null) {
          const near = 1 - s.z / 1000
          g.strokeStyle = `rgba(${190 + 65 * near}, ${225 + 30 * near}, 255, ${0.25 + 0.75 * near})`
          g.lineWidth = 0.6 + 2.2 * near
          g.beginPath()
          g.moveTo(s.px, s.py)
          g.lineTo(sx, sy)
          g.stroke()
        }
        s.px = sx
        s.py = sy
      }

      // Weißer Blitz am Ende, danach die ganze Fläche ausblenden
      if (t >= FLASH_AT) {
        if (!flashed) {
          flashed = true
          done()
        }
        const f = (t - FLASH_AT) / (1 - FLASH_AT)
        g.fillStyle = `rgba(235, 248, 255, ${Math.sin(f * Math.PI) * 0.9})`
        g.fillRect(0, 0, w, h)
        canvas.style.opacity = String(1 - f * f)
      }

      if (t < 1) requestAnimationFrame(frame)
      else finish()
    }
    requestAnimationFrame(frame)
  })
}

/**
 * Lässt die direkten Kinder von `root` aus der Bildmitte klein auftauchen und an ihren Platz wachsen.
 * Versatz zur Mitte wird pro Element gemessen und als CSS-Variable übergeben.
 */
export function assembleFromCenter(root: Element, staggerMs = 70) {
  const cx = window.innerWidth / 2
  const cy = window.innerHeight / 2
  const parts = [...root.children].filter((el): el is HTMLElement => el instanceof HTMLElement)
  parts.forEach((el, i) => {
    const r = el.getBoundingClientRect()
    if (r.width === 0 && r.height === 0) return
    el.style.setProperty('--from-x', `${cx - (r.left + r.width / 2)}px`)
    el.style.setProperty('--from-y', `${cy - (r.top + r.height / 2)}px`)
    el.style.setProperty('--assemble-delay', `${i * staggerMs}ms`)
    el.classList.add('assemble')
  })
  // Aufräumen per Zeitgeber, nicht per animationend
  setTimeout(
    () => {
      for (const el of parts) {
        el.classList.remove('assemble')
        el.style.removeProperty('--from-x')
        el.style.removeProperty('--from-y')
        el.style.removeProperty('--assemble-delay')
      }
    },
    parts.length * staggerMs + 900,
  )
}
