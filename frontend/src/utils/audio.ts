// Sounds und Musik. Eigene Dateien einfach ablegen – fehlende Dateien werden still übersprungen:
//
//   public/audio/sfx/<name>.mp3    Effekte (Namen siehe SFX unten)
//   public/audio/music/            Musik-Playlists, siehe unten (playlist.json)
//
// Solange es keine neuen Dateien gibt, greifen die alten Sounds aus public/sounds/ (`fallback`).
// Im Dev-Panel hochgeladene Dateien (`setLiveAudio`) haben Vorrang vor beidem.

import { ref } from 'vue'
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
  rapidfire: { file: 'rapidfire', fallback: '/sounds/explosion.mp3', gain: 0.45 },
  shield: { file: 'shield', fallback: '/sounds/swap.mp3', gain: 0.5 },
  warp_in: { file: 'warp_in', fallback: '/sounds/warp.wav', gain: 0.45 },
  warp_out: { file: 'warp_out', fallback: '/sounds/warp_out.wav', gain: 0.45 },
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
        const t = Math.max(0, Math.min(1, (now - begin) / ms))
        a.volume = Math.max(0, Math.min(1, from * (1 - t)))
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
  /** Nennung der Künstler (Dev-Panel bzw. playlist.json) */
  title?: string
  artist?: string
  link?: string
}
type Playlists = Record<MusicTrack, Track[]>

/** Titel mit Nennung, wie er in der Playlist-Ansicht erscheint */
export interface TrackInfo {
  title?: string
  artist?: string
  link?: string
  file: string
}

/** Titel, der gerade läuft (für die Einblendung „♪ Titel – Künstler“); wechselt bei jedem Titelstart */
export const nowPlaying = ref<{ list: MusicTrack; index: number; info: TrackInfo; key: number } | null>(null)
let nowPlayingKey = 0

const info = (t: Track): TrackInfo => ({ title: t.title, artist: t.artist, link: t.link, file: t.file })

/** Beide Playlists mit Nennung (Playlist-Ansicht in Lobby und Einstellungen) */
export async function playlistInfo(): Promise<Record<MusicTrack, TrackInfo[]>> {
  const p = await loadPlaylists()
  return { lobby: p.lobby.map(info), game: p.game.map(info) }
}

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

// ---------- Mobilgeräte ----------
// iOS/Android erlauben Ton nur nach einer echten Nutzeraktion:
// - `play()` muss synchron im Handler laufen (nicht erst nach einem `await`)
// - als Aktion zählen touchend/click/keydown – ein Touch-`pointerdown` NICHT
// - iOS gibt nur das Element frei, das dabei gestartet wurde
// Deshalb gibt es wenige Musik-Elemente, die alle beim ersten Antippen freigeschaltet und dann
// immer wieder verwendet werden (aktueller Titel, ausblendender Titel, vorgeladener Titel).
// iOS ignoriert außerdem `audio.volume` – dort regelt ein Web-Audio-Gain je Element die Lautstärke.

const POOL_SIZE = 3
const pool: HTMLAudioElement[] = []
/** Ereignis-Listener des aktuellen Titels je Element (beim Wiederverwenden entfernt) */
const listeners = new WeakMap<HTMLAudioElement, AbortController>()
/** iOS: Gain je Element */
const gains = new WeakMap<HTMLAudioElement, GainNode>()
let volumeIgnored: boolean | null = null

/** Wirkt `audio.volume`? (auf iOS bleibt es immer 1) */
function volumeWorks(a: HTMLAudioElement): boolean {
  if (volumeIgnored === null) {
    const before = a.volume
    a.volume = 0.5
    volumeIgnored = a.volume !== 0.5
    a.volume = before
  }
  return !volumeIgnored
}

/** Lautstärke 0..1 – außerhalb wirft der Browser, und eine abgebrochene Ausblendung ließe den Titel ewig weiterlaufen */
function setVolume(a: HTMLAudioElement, v: number) {
  const clamped = Math.max(0, Math.min(1, Number.isFinite(v) ? v : 0))
  const g = gains.get(a)
  if (g) g.gain.value = clamped
  else a.volume = clamped
}

function getVolume(a: HTMLAudioElement): number {
  return gains.get(a)?.gain.value ?? a.volume
}

/** Kurze Stille zum Freischalten der Elemente (0,05 s WAV) */
let silence: string | null = null
function silenceUrl(): string {
  if (silence) return silence
  const n = 400
  const v = new DataView(new ArrayBuffer(44 + n))
  const str = (at: number, text: string) => [...text].forEach((c, i) => v.setUint8(at + i, c.charCodeAt(0)))
  str(0, 'RIFF')
  v.setUint32(4, 36 + n, true)
  str(8, 'WAVEfmt ')
  v.setUint32(16, 16, true)
  v.setUint16(20, 1, true)
  v.setUint16(22, 1, true)
  v.setUint32(24, 8000, true)
  v.setUint32(28, 8000, true)
  v.setUint16(32, 1, true)
  v.setUint16(34, 8, true)
  str(36, 'data')
  v.setUint32(40, n, true)
  for (let i = 0; i < n; i++) v.setUint8(44 + i, 128)
  silence = URL.createObjectURL(new Blob([v], { type: 'audio/wav' }))
  return silence
}

function newElement(): HTMLAudioElement {
  const a = new Audio()
  a.preload = 'auto'
  pool.push(a)
  return a
}

/** Freies Musik-Element: spielt nicht, blendet nicht aus, ist nicht vorgeladen */
function freeElement(): HTMLAudioElement {
  const free = pool.find((a) => a !== music && a !== prefetched && !fadingOut.has(a) && a.paused)
  return free ?? newElement()
}

/** Element für einen neuen Titel vorbereiten: alte Listener weg, Quelle setzen */
function claim(a: HTMLAudioElement, url: string): AbortController {
  listeners.get(a)?.abort()
  const ctl = new AbortController()
  listeners.set(a, ctl)
  if (a.dataset.url !== url) {
    a.dataset.url = url
    a.src = url
  }
  return ctl
}

/** In einer Nutzeraktion: alle Musik-Elemente freischalten (iOS) und auf iOS an den Gain hängen */
function unlockPool() {
  while (pool.length < POOL_SIZE) newElement()
  const c = audioContext()
  for (const a of pool) {
    if (c && !gains.has(a) && !volumeWorks(a)) {
      try {
        const g = c.createGain()
        c.createMediaElementSource(a).connect(g).connect(c.destination)
        gains.set(a, g)
      } catch (e) {
        logger.debug('Web-Audio für Musiklautstärke nicht verfügbar', e)
      }
    }
    // Elemente ohne Aufgabe kurz mit Stille starten – danach darf iOS sie jederzeit abspielen
    if (a !== music && a !== prefetched && !fadingOut.has(a) && a.paused) {
      a.dataset.url = ''
      a.src = silenceUrl()
      a.play()
        .then(() => a.pause())
        .catch(() => {})
    }
  }
}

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
    const { file, start, fade, title, artist, link } = entry as Record<string, unknown>
    const text = (v: unknown) => (typeof v === 'string' && v.trim() ? v.trim() : undefined)
    // nur http(s)-Links übernehmen
    const href = text(link)
    if (typeof file === 'string' && file) {
      return {
        file,
        url: dir + file,
        start: seconds(start, 0),
        fade: seconds(fade, DEFAULT_FADE_S),
        title: text(title),
        artist: text(artist),
        link: href && /^https?:\/\//.test(href) ? href : undefined,
      }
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
    setVolume(a, musicLevel())
    return
  }
  fading = a
  const begin = performance.now()
  const step = (now: number) => {
    if (fading !== a || music !== a) return
    const t = Math.max(0, Math.min(1, (now - begin) / (secs * 1000)))
    // leicht beschleunigt einblenden – klingt natürlicher als linear
    setVolume(a, musicLevel() * t * t)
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
  if (ms <= 0 || a.paused || getVolume(a) <= 0 || document.hidden) {
    a.pause()
    return
  }
  fadingOut.add(a)
  const from = getVolume(a)
  const begin = performance.now()
  const stop = () => {
    a.pause()
    fadingOut.delete(a)
  }
  const step = (now: number) => {
    const t = Math.max(0, Math.min(1, (now - begin) / ms))
    try {
      setVolume(a, from * (1 - t))
    } catch {
      // nie einen Titel unkontrolliert weiterlaufen lassen
      return stop()
    }
    if (t < 1) requestAnimationFrame(step)
    else stop()
  }
  requestAnimationFrame(step)
}

/** Vorab geladener nächster Titel */
let prefetched: HTMLAudioElement | null = null

function prefetch(url: string) {
  if (prefetched?.dataset.url === url) return
  prefetched = null
  const p = freeElement()
  listeners.get(p)?.abort()
  if (p.dataset.url !== url) {
    p.dataset.url = url
    p.src = url
    p.load()
  }
  prefetched = p
}

/** Vorab geladenen Titel übernehmen (spielt dann ohne Ladepause), sonst ein freies Element */
function audioFor(url: string): { a: HTMLAudioElement; signal: AbortSignal } {
  let a: HTMLAudioElement
  if (prefetched?.dataset.url === url) {
    a = prefetched
    prefetched = null
  } else {
    a = freeElement()
  }
  return { a, signal: claim(a, url).signal }
}

/** `crossfade`: automatischer Übergang am Titelende – der alte läuft noch `fadeOutMs` aus */
function playIndex(list: Track[], fadeOutMs = SWITCH_FADE_OUT_MS, crossfade = false) {
  // alten Titel nicht hart abbrechen, sondern ausblenden – der neue lädt währenddessen und blendet sich ein
  if (music) fadeOutAndStop(music, fadeOutMs)
  const track = list[index % list.length]!
  const { a, signal } = audioFor(track.url)
  // beim Übergang immer kurz einblenden, sonst setzt der neue Titel über dem ausklingenden hart ein
  const fade = crossfade ? Math.max(track.fade, 1) : track.fade
  setVolume(a, fade > 0 ? 0 : musicLevel())
  // wiederverwendetes Element: von vorn (bzw. am Einstiegspunkt) beginnen
  if (a.readyState >= 1) a.currentTime = track.start > 0 && track.start < a.duration ? track.start : 0
  // Einstiegspunkt setzen, sobald die Länge bekannt ist (liegt er hinter dem Ende: von vorn)
  else if (track.start > 0) {
    a.addEventListener(
      'loadedmetadata',
      () => {
        if (!Number.isFinite(a.duration) || track.start < a.duration) a.currentTime = track.start
      },
      { once: true, signal },
    )
  }
  // Kurz vor dem Ende: nächsten Titel laden und überblenden. `ended` bleibt als Rückfall
  // (z.B. wenn timeupdate im Hintergrund-Tab gedrosselt war).
  // Nur der aktuelle Titel darf weiterschalten (ein ausblendender alter nicht).
  let handedOver = false
  a.addEventListener(
    'timeupdate',
    () => {
      if (music !== a || handedOver || !Number.isFinite(a.duration)) return
      const left = a.duration - a.currentTime
      if (left <= PREFETCH_S) prefetch(list[(index + 1) % list.length]!.url)
      if (left <= CROSSFADE_S) {
        handedOver = true
        advance(Math.max(300, left * 1000), true)
      }
    },
    { signal },
  )
  a.addEventListener('ended', () => music === a && !handedOver && advance(), { signal })
  a.addEventListener('playing', () => (failures = 0), { signal })
  // erst einblenden, wenn wirklich Ton kommt (nicht während des Ladens)
  a.addEventListener('playing', () => fadeIn(a, fade), { once: true, signal })
  // Nennung einblenden, sobald der Titel wirklich läuft
  const list_ = playing
  const at = index % list.length
  a.addEventListener(
    'playing',
    () => {
      if (music === a && list_) nowPlaying.value = { list: list_, index: at, info: info(track), key: ++nowPlayingKey }
    },
    { once: true, signal },
  )
  a.addEventListener(
    'error',
    () => {
      logger.debug(`Musik nicht gefunden: ${track.file}`)
      if (music !== a) return
      failures++
      if (failures < list.length) advance()
    },
    { once: true, signal },
  )
  music = a
  a.play().catch((e: unknown) => {
    // Nicht erlaubt (noch keine Nutzeraktion): beim nächsten Antippen erneut
    if (e instanceof DOMException && e.name === 'NotAllowedError') {
      unlocked = false
      listenForUnlock()
    }
  })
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

/** Läuft synchron, sobald die Playlists geladen sind – wichtig, damit `play()` in der Nutzeraktion bleibt */
function startWanted() {
  if (!wanted || !unlocked || musicVolume <= 0) {
    music?.pause()
    return
  }
  if (music && playing === wanted) {
    // während des Einblendens übernimmt fadeIn die Lautstärke
    if (fading !== music) setVolume(music, musicLevel())
    // Datei fehlt/kaputt → nicht bei jedem Antippen erneut versuchen
    if (music.paused && !music.error) music.play().catch(() => {})
    return
  }
  if (!playlists) {
    void loadPlaylists().then(() => startWanted())
    return
  }
  const list = playlists[wanted]
  playing = wanted
  failures = 0
  index = firstIndex[wanted] ?? Math.floor(Math.random() * list.length)
  delete firstIndex[wanted]
  playIndex(list)
}

function advance(fadeOutMs = SWITCH_FADE_OUT_MS, crossfade = false) {
  if (!playing) return
  if (!playlists) {
    void loadPlaylists().then(() => advance(fadeOutMs, crossfade))
    return
  }
  const list = playlists[playing]
  index = (index + 1) % list.length
  playIndex(list, fadeOutMs, crossfade)
}

/** Nächster Titel der aktuellen Playlist (Button in den Einstellungen) */
export function nextTrack() {
  return advance()
}

/** Ausblenden des alten Titels bei Auswahl in der Playlist; der neue startet erst danach */
const PICK_FADE_OUT_MS = 500
let pickTimer: ReturnType<typeof setTimeout> | null = null

/** Titel aus der Playlist-Ansicht wählen; nur in der Playlist, die gerade läuft */
export function playTrack(list: MusicTrack, i: number) {
  if (!playlists || playing !== list || !playlists[list][i] || musicVolume <= 0) return
  failures = 0
  index = i
  if (pickTimer) clearTimeout(pickTimer)
  if (music) fadeOutAndStop(music, PICK_FADE_OUT_MS)
  pickTimer = setTimeout(() => {
    pickTimer = null
    if (playlists && playing === list) playIndex(playlists[list], 0, true)
  }, PICK_FADE_OUT_MS)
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
      startWanted()
    }
  }
}

/** Welche Musik gerade laufen soll (startet erst nach der ersten Interaktion – Browser-Regel) */
export function setMusic(track: MusicTrack | null) {
  wanted = track
  startWanted()
}

export function setVolumes(sfx: number, mus: number) {
  sfxVolume = sfx
  musicVolume = mus
  startWanted()
}

/** Musik weich leiser/lauter stellen (Faktor 0..1 auf die eingestellte Lautstärke) */
export function duckMusic(factor: number, ms = 600) {
  const from = musicDuck
  const to = Math.min(1, Math.max(0, factor))
  const begin = performance.now()
  const step = (now: number) => {
    const t = Math.max(0, Math.min(1, (now - begin) / ms))
    musicDuck = from + (to - from) * t
    if (music && fading !== music) setVolume(music, musicLevel())
    if (t < 1) requestAnimationFrame(step)
  }
  // Im Hintergrund-Tab läuft requestAnimationFrame nicht – dann direkt setzen
  if (document.hidden) {
    musicDuck = to
    if (music && fading !== music) setVolume(music, musicLevel())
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
    startWanted()
  }
}

// ---------- Freischaltung durch Nutzeraktion ----------

/** Auf Mobilgeräten zählt nur touchend/click als Aktion, am Desktop auch pointerdown/keydown */
const UNLOCK_EVENTS = ['pointerdown', 'touchend', 'click', 'keydown'] as const
let listening = false

function unlock() {
  const c = audioContext()
  if (c && c.state !== 'running') void c.resume().catch(() => {})
  unlocked = true
  // zuerst den gewünschten Titel (nimmt den vorgeladenen), dann die übrigen Elemente freischalten
  startWanted()
  unlockPool()
  // erst aufhören zu lauschen, wenn wirklich Ton erlaubt ist
  const musicOk = !wanted || musicVolume <= 0 || (music !== null && !music.paused)
  if (musicOk && (!c || c.state === 'running')) stopListening()
  else if (c && c.state !== 'running') void c.resume().then(() => musicOk && stopListening()).catch(() => {})
}

function listenForUnlock() {
  if (listening) return
  listening = true
  for (const ev of UNLOCK_EVENTS) window.addEventListener(ev, unlock, { capture: true, passive: true })
}

function stopListening() {
  if (!listening) return
  listening = false
  for (const ev of UNLOCK_EVENTS) window.removeEventListener(ev, unlock, { capture: true })
}

/** Browser erlauben Audio erst nach einer Nutzeraktion */
export function installAudioUnlock() {
  document.addEventListener('visibilitychange', onVisibilityChange)
  listenForUnlock()
  // iOS hält Web Audio bei Unterbrechungen an (Anruf, Sperrbildschirm) – beim nächsten Antippen fortsetzen
  window.addEventListener(
    'touchend',
    () => {
      if (unlocked && ctx && ctx.state !== 'running') void ctx.resume().catch(() => {})
      if (unlocked && music?.paused && !document.hidden) startWanted()
    },
    { passive: true },
  )
}
