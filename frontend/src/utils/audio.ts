// Sounds und Musik. Eigene Dateien einfach ablegen – fehlende Dateien werden still übersprungen:
//
//   public/audio/sfx/<name>.mp3    Effekte (Namen siehe SFX unten)
//   public/audio/music/            Musik-Playlists, siehe unten (playlist.json)
//
// Solange es keine neuen Dateien gibt, greifen die alten Sounds aus public/sounds/ (`fallback`).

import { logger } from './logger'

interface Sfx {
  file: string
  fallback?: string
  /** relative Lautstärke 0..1 */
  gain: number
}

const SFX = {
  click: { file: 'click', fallback: '/sounds/click.mp3', gain: 0.4 },
  select: { file: 'select', fallback: '/sounds/cardSelect.mp3', gain: 0.6 },
  match: { file: 'match', fallback: '/sounds/match_found.mp3', gain: 0.4 },
  turn: { file: 'turn', gain: 0.4 },
  battle: { file: 'battle', fallback: '/sounds/battle.mp3', gain: 0.5 },
  win: { file: 'win', fallback: '/sounds/win.mp3', gain: 0.5 },
  loss: { file: 'loss', fallback: '/sounds/loss.mp3', gain: 0.5 },
  scan: { file: 'scan', fallback: '/sounds/laser.mp3', gain: 0.45 },
  overload: { file: 'overload', fallback: '/sounds/explosion.mp3', gain: 0.45 },
  shield: { file: 'shield', fallback: '/sounds/swap.mp3', gain: 0.5 },
  expedition: { file: 'expedition', gain: 0.5 },
} satisfies Record<string, Sfx>

export type SfxName = keyof typeof SFX
export type MusicTrack = 'lobby' | 'game'

let sfxVolume = 0.8
let musicVolume = 0.4

/** Gefundene Datei je Effekt (`null` = keine vorhanden) */
const resolved = new Map<SfxName, string | null>()
/** Laufende Prüfungen – jede Datei wird nur einmal geprüft */
const pending = new Map<SfxName, Promise<string | null>>()

/** Gibt es die Datei? (HEAD-Anfrage – zuverlässig auch auf Mobilgeräten ohne Interaktion) */
async function exists(url: string): Promise<boolean> {
  try {
    const res = await fetch(url, { method: 'HEAD' })
    return res.ok && (res.headers.get('content-type') ?? '').startsWith('audio')
  } catch {
    return false
  }
}

function resolve(name: SfxName): Promise<string | null> {
  if (resolved.has(name)) return Promise.resolve(resolved.get(name)!)
  let p = pending.get(name)
  if (!p) {
    p = (async () => {
      const s: Sfx = SFX[name]
      let url: string | null = `/audio/sfx/${s.file}.mp3`
      if (!(await exists(url))) url = s.fallback && (await exists(s.fallback)) ? s.fallback : null
      resolved.set(name, url)
      return url
    })()
    pending.set(name, p)
  }
  return p
}

/** Alle Effekte im Hintergrund vorladen */
export function preloadSfx() {
  for (const name of Object.keys(SFX) as SfxName[]) void resolve(name)
}

export function playSfx(name: SfxName) {
  if (sfxVolume <= 0) return
  const url = resolved.get(name)
  if (url === null) return
  const play = (u: string) => {
    const a = new Audio(u)
    a.volume = Math.min(1, sfxVolume * SFX[name].gain)
    a.play().catch(() => {
      /* Autoplay vor der ersten Interaktion blockiert – egal */
    })
  }
  if (url) play(url)
  else void resolve(name).then((u) => u && play(u))
}

// ---------- Musik (Playlists) ----------
//
// public/audio/music/playlist.json, z.B.:
//   { "lobby": ["space-ambient.mp3", "nebula.mp3"], "game": ["battle-1.mp3", "battle-2.mp3"] }
// Titel liegen im selben Ordner. Ohne playlist.json: lobby.mp3 / game.mp3.
// Die Titel laufen nacheinander (Start bei einem zufälligen), danach wieder von vorn.

const MUSIC_DIR = '/audio/music/'
type Playlists = Record<MusicTrack, string[]>

let playlists: Playlists | null = null
let music: HTMLAudioElement | null = null
let wanted: MusicTrack | null = null
let playing: MusicTrack | null = null
let index = 0
let unlocked = false
/** fehlgeschlagene Titel in Folge – verhindert endloses Weiterspringen */
let failures = 0

async function loadPlaylists(): Promise<Playlists> {
  if (playlists) return playlists
  const fallback: Playlists = { lobby: ['lobby.mp3'], game: ['game.mp3'] }
  try {
    const res = await fetch(`${MUSIC_DIR}playlist.json`, { cache: 'no-cache' })
    const data = res.ok ? ((await res.json()) as Partial<Playlists>) : {}
    playlists = {
      lobby: Array.isArray(data.lobby) && data.lobby.length ? data.lobby : fallback.lobby,
      game: Array.isArray(data.game) && data.game.length ? data.game : fallback.game,
    }
  } catch {
    playlists = fallback
  }
  return playlists
}

function playIndex(list: string[]) {
  music?.pause()
  const file = list[index % list.length]!
  const a = new Audio(MUSIC_DIR + file)
  a.volume = musicVolume
  // Titel zu Ende → nächster; fehlt eine Datei, wird sie übersprungen (aber nicht endlos)
  a.addEventListener('ended', () => void nextTrack())
  a.addEventListener('playing', () => (failures = 0))
  a.addEventListener(
    'error',
    () => {
      logger.debug(`Musik nicht gefunden: ${file}`)
      failures++
      if (failures < list.length) void nextTrack()
    },
    { once: true },
  )
  a.play().catch(() => {})
  music = a
}

async function startWanted() {
  if (!wanted || !unlocked || musicVolume <= 0) {
    music?.pause()
    return
  }
  if (music && playing === wanted) {
    music.volume = musicVolume
    if (music.paused) music.play().catch(() => {})
    return
  }
  const list = (await loadPlaylists())[wanted]
  playing = wanted
  failures = 0
  index = Math.floor(Math.random() * list.length)
  playIndex(list)
}

/** Nächster Titel der aktuellen Playlist */
export async function nextTrack() {
  if (!playing) return
  const list = (await loadPlaylists())[playing]
  index = (index + 1) % list.length
  playIndex(list)
}

/** Welche Musik gerade laufen soll (startet erst nach der ersten Interaktion – Browser-Regel) */
export function setMusic(track: MusicTrack | null) {
  wanted = track
  void startWanted()
}

export function setVolumes(sfx: number, mus: number) {
  sfxVolume = sfx
  musicVolume = mus
  void startWanted()
}

/** Browser erlauben Audio erst nach einer Nutzeraktion */
export function installAudioUnlock() {
  const unlock = () => {
    unlocked = true
    void startWanted()
    window.removeEventListener('pointerdown', unlock)
    window.removeEventListener('keydown', unlock)
  }
  window.addEventListener('pointerdown', unlock)
  window.addEventListener('keydown', unlock)
}
