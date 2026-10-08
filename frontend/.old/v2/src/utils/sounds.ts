import { logger } from './logger'

// Sound configuration with volume levels
const SOUNDS = {
  cardSelect: { path: '/sounds/cardSelect.mp3', volume: 0.6 },
  battle: { path: '/sounds/battle.mp3', volume: 0.5 },
  win: { path: '/sounds/win.mp3', volume: 0.5 },
  loss: { path: '/sounds/loss.mp3', volume: 0.5 },
  click: { path: '/sounds/click.mp3', volume: 0.4 },
  matchFound: { path: '/sounds/match_found.mp3', volume: 0.3 },
  laser: { path: '/sounds/laser.mp3', volume: 0.5 },
  explosion: { path: '/sounds/explosion.mp3', volume: 0.6 },
} as const

type SoundName = keyof typeof SOUNDS

// Cache for preloaded audio elements
const audioCache = new Map<SoundName, HTMLAudioElement>()

/**
 * Preload a sound into the cache
 */
function preloadSound(name: SoundName): Promise<void> {
  if (audioCache.has(name)) return Promise.resolve()

  return new Promise((resolve) => {
    const config = SOUNDS[name]
    const audio = new Audio(config.path)
    audio.preload = 'auto'
    audio.volume = config.volume

    // Warten bis Sound geladen ist
    audio.addEventListener('canplaythrough', () => resolve(), { once: true })
    audio.addEventListener('error', () => resolve(), { once: true })

    // Explizit laden
    audio.load()
    audioCache.set(name, audio)
  })
}

/**
 * Preload all sounds
 */
export function preloadAllSounds(): Promise<void[]> {
  const promises = Object.keys(SOUNDS).map((name) => preloadSound(name as SoundName))
  return Promise.all(promises)
}

/**
 * Play a sound by name (uses cached audio for faster playback)
 */
let muted = false

/** Sounds an/aus (Spieler-Einstellung) */
export function setMuted(value: boolean): void {
  muted = value
}

export function playSound(name: SoundName): void {
  if (muted) return
  const config = SOUNDS[name]
  const cached = audioCache.get(name)

  if (cached) {
    // Clone des gecachten Audio für overlapping sounds
    const audio = cached.cloneNode() as HTMLAudioElement
    audio.volume = config.volume
    audio.play().catch((err) => {
      logger.warn(`Sound '${name}' konnte nicht abgespielt werden:`, err)
    })
  } else {
    // Fallback: Neues Audio erstellen
    const audio = new Audio(config.path)
    audio.volume = config.volume
    audio.play().catch((err) => {
      logger.warn(`Sound '${name}' konnte nicht abgespielt werden:`, err)
    })
  }
}

// Convenience functions for each sound
export const playCardSelectSound = () => playSound('cardSelect')
export const playBattleSound = () => playSound('battle')
export const playWinSound = () => playSound('win')
export const playLossSound = () => playSound('loss')
export const playClickSound = () => playSound('click')
export const playMatchFoundSound = () => playSound('matchFound')
export const playLaserSound = () => playSound('laser')
export const playExplosionSound = () => playSound('explosion')
