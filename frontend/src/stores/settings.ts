// Spieler-Einstellungen (rein optisch/akustisch). Vorerst pro Gerät im Browser gespeichert –
// pr0data bietet dafür (noch) keinen Endpunkt. Umstellen auf den Server: nur diese Datei.

import { defineStore } from 'pinia'
import { ref, watch } from 'vue'
import { setVolumes } from '../utils/audio'

export type BattleDisplay = 'auto' | 'panel' | 'banner'

const KEY = 'pr0arena.settings'

interface Saved {
  battleDisplay?: BattleDisplay
  sfxVolume?: number
  musicVolume?: number
  /** an/aus unabhängig von der Lautstärke (die bleibt beim Ausschalten erhalten) */
  sfxOn?: boolean
  musicOn?: boolean
  /** Test: Animationen (Warp-Übergang, Effekte beim Spielende) */
  fx?: boolean
  /** alt: nur Warp */
  warp?: boolean
  /** Test: aktuelle Kartenwerte über die aufgedruckten legen */
  statOverlay?: boolean
  emotes?: boolean
  /** Deck-Editor, Sammlung, Pack-Übersicht: Karte beim Darüberfahren vergrößern */
  cardZoom?: boolean
  /** Vergrößerung in Prozent */
  cardZoomPct?: number
  /** alt: Sounds an/aus */
  sound?: boolean
}

function load(): Saved {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? '{}') as Saved
  } catch {
    return {}
  }
}

/** Karten-Zoom in Prozent */
export const ZOOM_MIN = 110
export const ZOOM_MAX = 250
export const ZOOM_DEFAULT = 160

const clamp = (v: unknown, d: number) => (typeof v === 'number' && v >= 0 && v <= 1 ? v : d)

export const useSettingsStore = defineStore('settings', () => {
  const saved = load()
  const battleDisplay = ref<BattleDisplay>(saved.battleDisplay ?? 'auto')
  const sfxVolume = ref(saved.sound === false ? 0 : clamp(saved.sfxVolume, 0.8))
  const musicVolume = ref(clamp(saved.musicVolume, 0.4))
  const sfxOn = ref(saved.sfxOn !== false)
  const musicOn = ref(saved.musicOn !== false)
  // Animationen und aktuelle Kartenwerte sind immer an (abschaltbar nur fürs Testen über die Funktionen im Dev-Panel)
  const fx = ref(true)
  const statOverlay = ref(true)
  /** Emotes im Spiel: aus = keine zeigen und keine schicken */
  const emotes = ref(saved.emotes !== false)
  const cardZoom = ref(saved.cardZoom !== false)
  const cardZoomPct = ref(
    typeof saved.cardZoomPct === 'number' && saved.cardZoomPct >= ZOOM_MIN && saved.cardZoomPct <= ZOOM_MAX ? saved.cardZoomPct : ZOOM_DEFAULT,
  )
  /** Als CSS-Variable für alle Kartenraster (1 = kein Zoom) */
  const applyZoom = () => document.documentElement.style.setProperty('--card-zoom', cardZoom.value ? String(cardZoomPct.value / 100) : '1')
  applyZoom()
  const open = ref(false)

  /** Lautstärken, die tatsächlich gelten (ausgeschaltet = 0) */
  const applyVolumes = () => setVolumes(sfxOn.value ? sfxVolume.value : 0, musicOn.value ? musicVolume.value : 0)
  applyVolumes()

  watch([battleDisplay, sfxVolume, musicVolume, sfxOn, musicOn, fx, statOverlay, emotes, cardZoom, cardZoomPct], () => {
    applyVolumes()
    applyZoom()
    try {
      localStorage.setItem(
        KEY,
        JSON.stringify({
          battleDisplay: battleDisplay.value,
          sfxVolume: sfxVolume.value,
          musicVolume: musicVolume.value,
          sfxOn: sfxOn.value,
          musicOn: musicOn.value,
          fx: fx.value,
          statOverlay: statOverlay.value,
          emotes: emotes.value,
          cardZoom: cardZoom.value,
          cardZoomPct: cardZoomPct.value,
        }),
      )
    } catch {
      /* nicht speicherbar – gilt dann nur bis zum Neuladen */
    }
  })

  return { battleDisplay, sfxVolume, musicVolume, sfxOn, musicOn, fx, statOverlay, emotes, cardZoom, cardZoomPct, open, applyVolumes }
})
