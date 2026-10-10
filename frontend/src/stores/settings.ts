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
  /** Test: Warp-Übergang Lobby → Spiel */
  warp?: boolean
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

const clamp = (v: unknown, d: number) => (typeof v === 'number' && v >= 0 && v <= 1 ? v : d)

export const useSettingsStore = defineStore('settings', () => {
  const saved = load()
  const battleDisplay = ref<BattleDisplay>(saved.battleDisplay ?? 'auto')
  const sfxVolume = ref(saved.sound === false ? 0 : clamp(saved.sfxVolume, 0.8))
  const musicVolume = ref(clamp(saved.musicVolume, 0.4))
  const sfxOn = ref(saved.sfxOn !== false)
  const musicOn = ref(saved.musicOn !== false)
  const warp = ref(saved.warp !== false)
  const open = ref(false)

  /** Lautstärken, die tatsächlich gelten (ausgeschaltet = 0) */
  const applyVolumes = () => setVolumes(sfxOn.value ? sfxVolume.value : 0, musicOn.value ? musicVolume.value : 0)
  applyVolumes()

  watch([battleDisplay, sfxVolume, musicVolume, sfxOn, musicOn, warp], () => {
    applyVolumes()
    try {
      localStorage.setItem(
        KEY,
        JSON.stringify({
          battleDisplay: battleDisplay.value,
          sfxVolume: sfxVolume.value,
          musicVolume: musicVolume.value,
          sfxOn: sfxOn.value,
          musicOn: musicOn.value,
          warp: warp.value,
        }),
      )
    } catch {
      /* nicht speicherbar – gilt dann nur bis zum Neuladen */
    }
  })

  return { battleDisplay, sfxVolume, musicVolume, sfxOn, musicOn, warp, open, applyVolumes }
})
