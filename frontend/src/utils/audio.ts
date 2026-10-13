// Sounds und Musik. Eigene Dateien einfach ablegen – fehlende Dateien werden still übersprungen:
//
//   public/audio/sfx/<name>.mp3    Effekte (Namen siehe SFX unten)
//   public/audio/music/            Musik-Playlists, siehe unten (playlist.json)
//
// Solange es keine neuen Dateien gibt, greifen die alten Sounds aus public/sounds/ (`fallback`).
// Im Dev-Panel hochgeladene Dateien (`setLiveAudio`) haben Vorrang vor beidem.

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
  shield: { file: 'shield', fallback: '/sounds/swap.mp3', gain: 0.5 },
} satisfies Record<string, Sfx>

export type SfxName = keyof typeof SFX
export type MusicTrack = 'lobby' | 'game'

let sfxVolume = 0.8
let musicVolume = 0.4
/** Musik vorübergehend leiser (z.B. während des Ergebnis-Bildschirms), 1 = normal */
let musicDuck = 1
/** Tatsächliche Musiklautstärke */
const musicLevel = () => musicVolume * musicDuck

/** Live-Assets aus dem Dev-Panel (Dateien unter /live/files/) */
const LIVE_DIR = '/live/files/'
let liveSfx: Partial<Record<string, string>> = {}
let liveMusic: Partial<Record<MusicTrack, unknown[]>> = {}
let liveSfxKey = '{}'
let liveMusicKey = '{}'
/** Wurden die Effekte schon einmal vorgeladen? Dann neue Live-Effekte gleich mitladen */
let sfxPreloaded = false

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
      const live = liveSfx[name]
      if (live) {
        resolved.set(name, LIVE_DIR + live)
        return LIVE_DIR + live
      }
      let url: string | null = `/audio/sfx/${s.file}.mp3`
      if (!(await exists(url))) url = s.fallback && (await exists(s.fallback)) ? s.fallback : null
      resolved.set(name, url)
      return url
    })()
    pending.set(name, p)
  }
  return p
}

// ---------- Effekte abspielen ----------
// Effekte werden einmal geladen und dekodiert (Web Audio) und dann ohne Verzögerung abgespielt.
// Ein <audio>-Element pro Sound müsste die Datei jedes Mal neu holen/dekodieren – auf einem
// entfernten Server hörbar zu spät. Ohne Web Audio (sehr alte Browser) bleibt das als Rückfall.

let ctx: AudioContext | null = null
function audioContext(): AudioContext | null {
  if (!ctx && typeof AudioContext !== 'undefined') {
    try {
      // vor der ersten Interaktion „suspended“ – dekodieren geht trotzdem, Abspielen nach `resume`
      ctx = new AudioContext()
    } catch {
      ctx = null
    }
  }
  return ctx
}

/** Dekodierte Effekte (`null` = nicht ladbar → Rückfall auf <audio>) */
const buffers = new Map<SfxName, AudioBuffer | null>()
const loading = new Map<SfxName, Promise<AudioBuffer | null>>()

function loadBuffer(name: SfxName): Promise<AudioBuffer | null> {
  let p = loading.get(name)
  if (!p) {
    p = (async () => {
      const url = await resolve(name)
      const c = audioContext()
      let buf: AudioBuffer | null = null
      if (url && c) {
        try {
          buf = await c.decodeAudioData(await (await fetch(url)).arrayBuffer())
        } catch (e) {
          logger.debug(`Effekt ${name} nicht dekodierbar: ${e}`)
        }
      }
      buffers.set(name, buf)
      return buf
    })()
    loading.set(name, p)
  }
  return p
}

/** Alle Effekte im Hintergrund vorladen und dekodieren */
export function preloadSfx(): Promise<unknown>[] {
  sfxPreloaded = true
  return (Object.keys(SFX) as SfxName[]).map((name) => loadBuffer(name))
}

/** Laufender Effekt – kann vorzeitig ausgeblendet werden (z.B. wenn der nächste Sound folgt) */
export interface SfxHandle {
  fadeOut(ms?: number): void
}

const NO_SOUND: SfxHandle = { fadeOut() {} }

export function playSfx(name: SfxName): SfxHandle {
  if (sfxVolume <= 0) return NO_SOUND
  const volume = Math.min(1, sfxVolume * SFX[name].gain)
  const c = audioContext()
  const buf = buffers.get(name)
  if (c && buf) {
    if (c.state === 'suspended') void c.resume().catch(() => {})
    const src = c.createBufferSource()
    const gain = c.createGain()
    src.buffer = buf
    gain.gain.value = volume
    src.connect(gain).connect(c.destination)
    src.start()
    return {
      fadeOut(ms = 250) {
        const now = c.currentTime
        gain.gain.cancelScheduledValues(now)
        gain.gain.setValueAtTime(gain.gain.value, now)
        gain.gain.linearRampToValueAtTime(0, now + ms / 1000)
        try {
          src.stop(now + ms / 1000)
        } catch {
          /* schon zu Ende */
        }
      },
    }
  }
  // Noch nicht dekodiert (gleich nach dem Laden) oder kein Web Audio: <audio>-Element
  if (buf === undefined) void loadBuffer(name)
  return playWithElement(name, volume)
}

function playWithElement(name: SfxName, volume: number): SfxHandle {
  let el: HTMLAudioElement | null = null
  let stopped = false
  const play = (u: string) => {
    if (stopped) return
    const a = new Audio(u)
    a.volume = volume
    a.play().catch(() => {
      /* Autoplay vor der ersten Interaktion blockiert – egal */
    })
    el = a
  }
  const url = resolved.get(name)
  if (url) play(url)
  else if (url === undefined) void resolve(name).then((u) => u && play(u))
  return {
    fadeOut(ms = 250) {
      stopped = true
      const a = el
      if (!a || a.paused) return
      const from = a.volume
      const begin = performance.now()
      const step = (now: number) => {
        const t = Math.min(1, (now - begin) / ms)
        a.volume = from * (1 - t)
        if (t < 1) requestAnimationFrame(step)
        else a.pause()
      }
      requestAnimationFrame(step)
    },
  }
}

// ---------- Musik (Playlists) ----------
// Format von public/audio/music/playlist.json: siehe public/audio/README.md

const MUSIC_DIR = '/audio/music/'
const DEFAULT_FADE_S = 2
/** Beim Wechsel (Lobby → Spiel, nächster Titel): alter Titel blendet so lange aus, während der neue schon lädt */
const SWITCH_FADE_OUT_MS = 1500
/** Titel laufen ineinander: so viele Sekunden vor dem Ende startet der nächste, der alte blendet aus */
const CROSSFADE_S = 3
/** So viele Sekunden vor dem Ende wird der nächste Titel schon geladen (sonst entsteht eine Lücke) */
const PREFETCH_S = 25

interface Track {
  file: string
  /** volle Adresse (eingebaut: /audio/music/…, Dev-Panel: /live/files/…) */
  url: string
  /** Einstiegspunkt in Sekunden */
  start: number
  /** Einblenden in Sekunden */
  fade: number
}
type Playlists = Record<MusicTrack, Track[]>

let playlists: Playlists | null = null
let music: HTMLAudioElement | null = null
let wanted: MusicTrack | null = null
let playing: MusicTrack | null = null
let index = 0
let unlocked = false
/** fehlgeschlagene Titel in Folge – verhindert endloses Weiterspringen */
let failures = 0
/** Titel, der gerade eingeblendet wird (dessen Lautstärke steuert die Einblendung) */
let fading: HTMLAudioElement | null = null

/** "1:23" → 83, "1:02:03" → 3723, 83 → 83; Ungültiges → `fallback` */
function seconds(v: unknown, fallback: number): number {
  const n =
    typeof v === 'number'
      ? v
      : typeof v === 'string'
        ? v
            .trim()
            .split(':')
            .reduce((acc, part) => acc * 60 + Number(part), 0)
        : NaN
  return Number.isFinite(n) && n >= 0 ? n : fallback
}

/** Eintrag aus playlist.json: "datei.mp3" oder { "file": "datei.mp3", "start": "1:23", "fade": 4 } */
function toTrack(entry: unknown, dir: string): Track | null {
  if (typeof entry === 'string' && entry) return { file: entry, url: dir + entry, start: 0, fade: DEFAULT_FADE_S }
  if (entry && typeof entry === 'object') {
    const { file, start, fade } = entry as { file?: unknown; start?: unknown; fade?: unknown }
    if (typeof file === 'string' && file) {
      return { file, url: dir + file, start: seconds(start, 0), fade: seconds(fade, DEFAULT_FADE_S) }
    }
  }
  logger.debug(`Ungültiger Playlist-Eintrag: ${JSON.stringify(entry)}`)
  return null
}

function toTracks(list: unknown, dir = MUSIC_DIR): Track[] {
  return Array.isArray(list) ? list.map((e) => toTrack(e, dir)).filter((t): t is Track => t !== null) : []
}

async function loadPlaylists(): Promise<Playlists> {
  if (playlists) return playlists
  const fallback: Playlists = {
    lobby: [{ file: 'lobby.mp3', url: MUSIC_DIR + 'lobby.mp3', start: 0, fade: DEFAULT_FADE_S }],
    game: [{ file: 'game.mp3', url: MUSIC_DIR + 'game.mp3', start: 0, fade: DEFAULT_FADE_S }],
  }
  let builtIn: Playlists = fallback
  try {
    const res = await fetch(`${MUSIC_DIR}playlist.json`, { cache: 'no-cache' })
    const data = res.ok ? ((await res.json()) as Record<string, unknown>) : {}
    const lobby = toTracks(data.lobby)
    const game = toTracks(data.game)
    builtIn = { lobby: lobby.length ? lobby : fallback.lobby, game: game.length ? game : fallback.game }
  } catch {
    // eingebaute Rückfall-Titel
  }
  // Playlists aus dem Dev-Panel ersetzen die eingebauten (je Lobby/Spiel)
  const liveLobby = toTracks(liveMusic.lobby, LIVE_DIR)
  const liveGame = toTracks(liveMusic.game, LIVE_DIR)
  playlists = {
    lobby: liveLobby.length ? liveLobby : builtIn.lobby,
    game: liveGame.length ? liveGame : builtIn.game,
  }
  return playlists
}

/** Lautstärke von 0 auf die eingestellte Musiklautstärke hochziehen (folgt Änderungen in den Einstellungen) */
function fadeIn(a: HTMLAudioElement, secs: number) {
  // im Hintergrund-Tab läuft requestAnimationFrame nicht – dann gleich auf volle Lautstärke
  if (secs <= 0 || document.hidden) {
    a.volume = musicLevel()
    return
  }
  fading = a
  const begin = performance.now()
  const step = (now: number) => {
    if (fading !== a || music !== a) return
    const t = Math.min(1, (now - begin) / (secs * 1000))
    // leicht beschleunigt einblenden – klingt natürlicher als linear
    a.volume = musicLevel() * t * t
    if (t < 1) requestAnimationFrame(step)
    else fading = null
  }
  requestAnimationFrame(step)
}

/** Titel ausblenden und danach anhalten (Lautstärke ab dem aktuellen Stand) */
/** Titel, die gerade ausblenden (werden beim Wechsel in den Hintergrund mit angehalten) */
const fadingOut = new Set<HTMLAudioElement>()

function fadeOutAndStop(a: HTMLAudioElement, ms: number) {
  // im Hintergrund-Tab läuft requestAnimationFrame nicht – sonst liefe der alte Titel endlos weiter
  if (a.paused || a.volume <= 0 || document.hidden) {
    a.pause()
    return
  }
  fadingOut.add(a)
  const from = a.volume
  const begin = performance.now()
  const step = (now: number) => {
    const t = Math.min(1, (now - begin) / ms)
    a.volume = from * (1 - t)
    if (t < 1) requestAnimationFrame(step)
    else {
      a.pause()
      fadingOut.delete(a)
    }
  }
  requestAnimationFrame(step)
}

/** Vorab geladener nächster Titel */
let prefetched: HTMLAudioElement | null = null

function prefetch(url: string) {
  if (prefetched?.dataset.url === url) return
  const p = new Audio()
  p.preload = 'auto'
  p.dataset.url = url
  p.src = url
  p.load()
  prefetched = p
}

/** Vorab geladenen Titel übernehmen (spielt dann ohne Ladepause), sonst neu anlegen */
function audioFor(url: string): HTMLAudioElement {
  if (prefetched?.dataset.url === url) {
    const p = prefetched
    prefetched = null
    return p
  }
  return new Audio(url)
}

/** `crossfade`: automatischer Übergang am Titelende – der alte läuft noch `fadeOutMs` aus */
function playIndex(list: Track[], fadeOutMs = SWITCH_FADE_OUT_MS, crossfade = false) {
  // alten Titel nicht hart abbrechen, sondern ausblenden – der neue lädt währenddessen und blendet sich ein
  if (music) fadeOutAndStop(music, fadeOutMs)
  const track = list[index % list.length]!
  const a = audioFor(track.url)
  // beim Übergang immer kurz einblenden, sonst setzt der neue Titel über dem ausklingenden hart ein
  const fade = crossfade ? Math.max(track.fade, 1) : track.fade
  a.volume = fade > 0 ? 0 : musicLevel()
  // Einstiegspunkt setzen, sobald die Länge bekannt ist (liegt er hinter dem Ende: von vorn)
  if (track.start > 0) {
    a.addEventListener(
      'loadedmetadata',
      () => {
        if (!Number.isFinite(a.duration) || track.start < a.duration) a.currentTime = track.start
      },
      { once: true },
    )
  }
  // Kurz vor dem Ende: nächsten Titel laden und überblenden. `ended` bleibt als Rückfall
  // (z.B. wenn timeupdate im Hintergrund-Tab gedrosselt war).
  // Nur der aktuelle Titel darf weiterschalten (ein ausblendender alter nicht).
  let handedOver = false
  a.addEventListener('timeupdate', () => {
    if (music !== a || handedOver || !Number.isFinite(a.duration)) return
    const left = a.duration - a.currentTime
    if (left <= PREFETCH_S) prefetch(list[(index + 1) % list.length]!.url)
    if (left <= CROSSFADE_S) {
      handedOver = true
      void advance(Math.max(300, left * 1000), true)
    }
  })
  a.addEventListener('ended', () => music === a && !handedOver && void advance())
  a.addEventListener('playing', () => (failures = 0))
  // erst einblenden, wenn wirklich Ton kommt (nicht während des Ladens)
  a.addEventListener('playing', () => fadeIn(a, fade), { once: true })
  a.addEventListener(
    'error',
    () => {
      logger.debug(`Musik nicht gefunden: ${track.file}`)
      if (music !== a) return
      failures++
      if (failures < list.length) void advance()
    },
    { once: true },
  )
  a.play().catch(() => {})
  music = a
}

/** Vorab gewählter erster Titel je Playlist (wird beim Vorladen schon geladen) */
const firstIndex: Partial<Record<MusicTrack, number>> = {}

/** Playlist laden und den ersten Lobby-Titel anpuffern lassen. Wartet nicht auf den ganzen Titel –
 *  Musik lädt beim Abspielen weiter, der Ladebildschirm soll nicht an einem großen Song hängen. */
export async function preloadMusic() {
  const list = (await loadPlaylists()).lobby
  const i = Math.floor(Math.random() * list.length)
  firstIndex.lobby = i
  prefetch(list[i]!.url)
}

async function startWanted() {
  if (!wanted || !unlocked || musicVolume <= 0) {
    music?.pause()
    return
  }
  if (music && playing === wanted) {
    // während des Einblendens übernimmt fadeIn die Lautstärke
    if (fading !== music) music.volume = musicLevel()
    if (music.paused) music.play().catch(() => {})
    return
  }
  const list = (await loadPlaylists())[wanted]
  playing = wanted
  failures = 0
  index = firstIndex[wanted] ?? Math.floor(Math.random() * list.length)
  delete firstIndex[wanted]
  playIndex(list)
}

async function advance(fadeOutMs = SWITCH_FADE_OUT_MS, crossfade = false) {
  if (!playing) return
  const list = (await loadPlaylists())[playing]
  index = (index + 1) % list.length
  playIndex(list, fadeOutMs, crossfade)
}

/** Nächster Titel der aktuellen Playlist (Button in den Einstellungen) */
export function nextTrack() {
  return advance()
}

/** Zuordnung aus dem Dev-Panel übernehmen. Neue Effekte gelten sofort, neue Musik blendet über. */
export function setLiveAudio(sfx: Partial<Record<string, string>>, music: Partial<Record<MusicTrack, unknown[]>>) {
  const sfxKey = JSON.stringify(sfx)
  if (sfxKey !== liveSfxKey) {
    liveSfxKey = sfxKey
    liveSfx = sfx
    resolved.clear()
    pending.clear()
    buffers.clear()
    loading.clear()
    if (sfxPreloaded) preloadSfx()
  }
  const musicKey = JSON.stringify(music)
  if (musicKey !== liveMusicKey) {
    liveMusicKey = musicKey
    liveMusic = music
    playlists = null
    // läuft gerade Musik: mit der neuen Playlist neu starten (alter Titel blendet aus)
    if (playing) {
      playing = null
      void startWanted()
    }
  }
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

/** Musik weich leiser/lauter stellen (Faktor 0..1 auf die eingestellte Lautstärke) */
export function duckMusic(factor: number, ms = 600) {
  const from = musicDuck
  const to = Math.min(1, Math.max(0, factor))
  const begin = performance.now()
  const step = (now: number) => {
    const t = Math.min(1, (now - begin) / ms)
    musicDuck = from + (to - from) * t
    if (music && fading !== music) music.volume = musicLevel()
    if (t < 1) requestAnimationFrame(step)
  }
  // Im Hintergrund-Tab läuft requestAnimationFrame nicht – dann direkt setzen
  if (document.hidden) {
    musicDuck = to
    if (music && fading !== music) music.volume = musicLevel()
  } else requestAnimationFrame(step)
}

/** Touch-Geräte: Musik und Effekte pausieren, wenn die Seite in den Hintergrund geht
 *  (App gewechselt, Bildschirm aus) und laufen beim Zurückkommen weiter. Am Desktop läuft Musik weiter. */
const pauseInBackground = typeof matchMedia === 'function' && matchMedia('(pointer: coarse)').matches

function onVisibilityChange() {
  if (document.hidden) {
    if (!pauseInBackground) return
    music?.pause()
    for (const a of fadingOut) a.pause()
    fadingOut.clear()
    void ctx?.suspend().catch(() => {})
  } else {
    if (unlocked) void ctx?.resume().catch(() => {})
    void startWanted()
  }
}

/** Browser erlauben Audio erst nach einer Nutzeraktion */
export function installAudioUnlock() {
  document.addEventListener('visibilitychange', onVisibilityChange)
  const unlock = () => {
    unlocked = true
    void audioContext()?.resume().catch(() => {})
    void startWanted()
    window.removeEventListener('pointerdown', unlock)
    window.removeEventListener('keydown', unlock)
  }
  window.addEventListener('pointerdown', unlock)
  window.addEventListener('keydown', unlock)
}
