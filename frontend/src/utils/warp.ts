// Test: „Hyperspace/Warp“-Übergang (Lobby → Spiel, rückwärts Spiel → Lobby), Aufbau der Elemente
// aus der Bildmitte und „Supernova“ beim Sieg.
//
// Nichts hier wartet auf das Ende einer CSS-Animation (siehe AUDIT F10: in Hintergrund-Tabs
// laufen Animationen nicht weiter). Aufgeräumt wird immer zusätzlich per Zeitgeber.

import { playSfx } from './audio'

/** Dauer des Warps (Dev-Panel „Übergänge“) */
let WARP_MS = 1300

export function setWarpDuration(ms: number) {
  if (Number.isFinite(ms) && ms > 0) WARP_MS = ms
}
/** Ab hier blitzt es weiß auf; danach blendet die Fläche aus */
const FLASH_AT = 0.78
const STAR_COUNT = 700

/** Animationen überspringen? (Hintergrund-Tab oder Systemeinstellung „Bewegung reduzieren“) */
export function motionAllowed(): boolean {
  return !document.hidden && !(typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches)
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
 * Spielt den Warp über dem ganzen Bildschirm ab. Das Promise erfüllt sich, sobald darunter der
 * neue Bildschirm erscheinen darf: vorwärts beim weißen Blitz, rückwärts, wenn alles dunkel ist.
 * `reverse`: Rücksprung aus dem Hyperraum – die Streifen laufen bremsend in die Mitte zusammen.
 */
export function playWarp({ reverse = false }: { reverse?: boolean } = {}): Promise<void> {
  playSfx(reverse ? 'warp_out' : 'warp_in')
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
    /** Promise schon erfüllt (neuer Bildschirm darf erscheinen) */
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
      const t = Math.max(0, Math.min(1, (now - begin) / WARP_MS))
      // Vorwärts: kräftig beschleunigen (ease-in). Rückwärts: von voller Fahrt abbremsen.
      const speed = reverse ? 4 + 120 * (1 - t) ** 3 : 4 + 120 * t * t * t
      const darken = Math.min(1, t / (reverse ? 0.18 : 0.12))

      g.fillStyle = `rgba(2, 3, 8, ${0.35 + 0.65 * darken})`
      g.fillRect(0, 0, w, h)

      g.lineCap = 'round'
      for (const s of stars) {
        s.z += reverse ? speed : -speed
        if (s.z <= 1 || s.z > 1000) {
          Object.assign(s, spawn(), { z: reverse ? 40 + Math.random() * 200 : 1000 })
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

      if (reverse) {
        // Rückwärts: kein Blitz. Lange dunkel lassen, erst kurz vor dem Ausblenden den Bildschirm
        // tauschen – sonst ist die Lobby schon fertig, bevor der Warp vorbei ist.
        if (!flashed && t >= 0.72) {
          flashed = true
          done()
        }
        if (t >= 0.8) canvas.style.opacity = String(1 - ((t - 0.8) / 0.2) ** 2)
      } else if (t >= FLASH_AT) {
        // Weißer Blitz am Ende, danach die ganze Fläche ausblenden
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
export function assembleFromCenter(root: Element, staggerMs = 70, startDelayMs = 0) {
  const cx = window.innerWidth / 2
  const cy = window.innerHeight / 2
  const parts = [...root.children].filter((el): el is HTMLElement => el instanceof HTMLElement)
  parts.forEach((el, i) => {
    const r = el.getBoundingClientRect()
    if (r.width === 0 && r.height === 0) return
    el.style.setProperty('--from-x', `${cx - (r.left + r.width / 2)}px`)
    el.style.setProperty('--from-y', `${cy - (r.top + r.height / 2)}px`)
    el.style.setProperty('--assemble-delay', `${startDelayMs + i * staggerMs}ms`)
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
    startDelayMs + parts.length * staggerMs + 900,
  )
}

/**
 * Sieg: Explosion aus der Bildmitte – Funken fliegen nach außen, dazu zwei Schockwellen-Ringe.
 * Zeichnet in die übergebene Fläche (liegt im Ergebnis-Overlay) und leert sie am Ende wieder.
 */
export function playSupernova(canvas: HTMLCanvasElement, rgb = '255, 238, 190') {
  const g = canvas.getContext('2d')
  if (!g || !motionAllowed()) return
  const dpr = Math.min(window.devicePixelRatio || 1, 2)
  const w = window.innerWidth
  const h = window.innerHeight
  canvas.width = w * dpr
  canvas.height = h * dpr
  g.scale(dpr, dpr)
  const cx = w / 2
  const cy = h / 2
  const reach = Math.hypot(w, h) / 2

  const sparks = Array.from({ length: 260 }, () => {
    const a = Math.random() * Math.PI * 2
    const v = 0.25 + Math.random() * 0.9
    return { dx: Math.cos(a) * v, dy: Math.sin(a) * v, white: Math.random() < 0.35 }
  })
  const DURATION = 2600
  const begin = performance.now()

  const frame = (now: number) => {
    const t = Math.max(0, Math.min(1, (now - begin) / DURATION))
    g.clearRect(0, 0, w, h)
    // Funken: schnell raus, dann ausrollen (ease-out), am Ende verglühen
    const travel = 1 - (1 - t) ** 3
    const fade = 1 - t
    g.lineCap = 'round'
    for (const s of sparks) {
      const d = travel * reach * s.dx
      const e = travel * reach * s.dy
      const tail = 0.08 * (1 - t)
      g.strokeStyle = s.white ? `rgba(255, 255, 255, ${fade})` : `rgba(${rgb}, ${fade})`
      g.lineWidth = 1 + 2 * (1 - t)
      g.beginPath()
      g.moveTo(cx + d * (1 - tail * 4), cy + e * (1 - tail * 4))
      g.lineTo(cx + d, cy + e)
      g.stroke()
    }
    // Zwei Schockwellen, leicht versetzt
    for (const [delay, width] of [
      [0, 6],
      [0.12, 3],
    ] as const) {
      const rt = Math.max(0, (t - delay) / (1 - delay))
      if (rt <= 0) continue
      g.strokeStyle = `rgba(${rgb}, ${0.6 * (1 - rt)})`
      g.lineWidth = width * (1 - rt) + 1
      g.beginPath()
      g.arc(cx, cy, (1 - (1 - rt) ** 2) * reach, 0, Math.PI * 2)
      g.stroke()
    }
    // Kurzer Lichtblitz in der Mitte
    if (t < 0.25) {
      const glow = g.createRadialGradient(cx, cy, 0, cx, cy, reach * 0.5)
      glow.addColorStop(0, `rgba(255, 255, 255, ${0.5 * (1 - t / 0.25)})`)
      glow.addColorStop(1, 'rgba(255, 255, 255, 0)')
      g.fillStyle = glow
      g.fillRect(0, 0, w, h)
    }
    if (t < 1) requestAnimationFrame(frame)
    else g.clearRect(0, 0, w, h)
  }
  requestAnimationFrame(frame)
}

/** Ganzes Element klein aus der Bildmitte nach oben an seinen Platz fliegen lassen (Lobby nach dem Rückwärts-Warp) */
export function riseFromCenter(el: HTMLElement, startDelayMs = 0) {
  el.style.setProperty('--rise-delay', `${startDelayMs}ms`)
  el.classList.add('rise-in')
  setTimeout(() => {
    el.classList.remove('rise-in')
    el.style.removeProperty('--rise-delay')
  }, startDelayMs + 1000)
}
