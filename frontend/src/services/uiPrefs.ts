// Oberflächen-Einstellungen mit dem Konto auf allen Geräten: Sprache, Ton, Anzeige (gewählter Modus und Deck
// bleiben je Gerät). Beim Anmelden gelten die des Kontos; Änderungen gehen kurz danach an den Server. Hat das Konto noch keine
// (oder wurde offline etwas geändert), lädt dieses Gerät seine hoch.
import { watch } from 'vue'
import type { UiPrefs } from '../protocol'
import { useSettingsStore, ZOOM_MAX, ZOOM_MIN, type BattleDisplay } from '../stores/settings'
import { useSessionStore } from '../stores/session'
import { locale, setLocale } from '../i18n'
import { sendQuiet } from './connection'

const UPLOAD_DELAY_MS = 800

/** Stand, den der Server zuletzt bekommen bzw. geschickt hat (JSON) */
let synced = ''
/** Geändert, aber noch nicht beim Server (z.B. offline) – gewinnt beim nächsten Anmelden */
let unsent = false
let timer: ReturnType<typeof setTimeout> | null = null
let started = false

function collect(): UiPrefs {
  const s = useSettingsStore()
  return {
    lang: locale.value,
    battle_display: s.battleDisplay,
    sfx_volume: s.sfxVolume,
    music_volume: s.musicVolume,
    sfx_on: s.sfxOn,
    music_on: s.musicOn,
    emotes: s.emotes,
    card_zoom: s.cardZoom,
    card_zoom_pct: s.cardZoomPct,
  }
}

const isVolume = (v: unknown): v is number => typeof v === 'number' && v >= 0 && v <= 1

function apply(p: UiPrefs) {
  const s = useSettingsStore()
  if (p.lang === 'de' || p.lang === 'en') setLocale(p.lang)
  if (p.battle_display === 'auto' || p.battle_display === 'panel' || p.battle_display === 'banner') {
    s.battleDisplay = p.battle_display as BattleDisplay
  }
  if (isVolume(p.sfx_volume)) s.sfxVolume = p.sfx_volume
  if (isVolume(p.music_volume)) s.musicVolume = p.music_volume
  if (typeof p.sfx_on === 'boolean') s.sfxOn = p.sfx_on
  if (typeof p.music_on === 'boolean') s.musicOn = p.music_on
  if (typeof p.emotes === 'boolean') s.emotes = p.emotes
  if (typeof p.card_zoom === 'boolean') s.cardZoom = p.card_zoom
  if (typeof p.card_zoom_pct === 'number' && p.card_zoom_pct >= ZOOM_MIN && p.card_zoom_pct <= ZOOM_MAX) s.cardZoomPct = p.card_zoom_pct
}

function upload() {
  timer = null
  const prefs = collect()
  const json = JSON.stringify(prefs)
  if (json === synced) {
    unsent = false
    return
  }
  if (sendQuiet({ type: 'set_ui_prefs', prefs })) {
    synced = json
    unsent = false
  }
}

/** Neue Sitzung: Einstellungen des Kontos übernehmen – oder die eigenen hochladen */
export function onSessionUiPrefs(server: UiPrefs | null | undefined) {
  if (!server || unsent) {
    upload()
    return
  }
  apply(server)
  synced = JSON.stringify(collect())
}

/** Änderungen beobachten (einmal beim Start der App) */
export function startUiPrefsSync() {
  if (started) return
  started = true
  watch(
    () => JSON.stringify(collect()),
    (json) => {
      if (json === synced) return
      // nur Änderungen angemeldet (auch kurz getrennt) gehören zum Konto – auf der Login-Seite gewählt (z.B. Sprache)
      // gewinnt sonst beim Anmelden über die gespeicherten Einstellungen des Kontos
      const session = useSessionStore()
      if (!session.user || (session.status !== 'online' && session.status !== 'reconnecting')) return
      unsent = true
      if (timer) clearTimeout(timer)
      timer = setTimeout(upload, UPLOAD_DELAY_MS)
    },
  )
}
