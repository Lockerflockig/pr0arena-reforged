// Spieler-Einstellungen (rein optisch/akustisch). Vorerst pro Gerät im Browser gespeichert;
// später ggf. serverseitig zusammen mit z.B. „Karten vor Zuschauern verbergen“.

import { defineStore } from 'pinia'
import { ref, watch } from 'vue'
import { setMuted } from '../utils/sounds'

export type BattleDisplay = 'auto' | 'panel' | 'banner'

const KEY = 'pr0arena.settings'

interface Saved {
  battleDisplay?: BattleDisplay
  sound?: boolean
}

function load(): Saved {
  try {
    return JSON.parse(localStorage.getItem(KEY) ?? '{}') as Saved
  } catch {
    return {}
  }
}

export const useSettingsStore = defineStore('settings', () => {
  const saved = load()
  const battleDisplay = ref<BattleDisplay>(saved.battleDisplay ?? 'auto')
  const sound = ref(saved.sound ?? true)
  const open = ref(false)

  setMuted(!sound.value)

  watch([battleDisplay, sound], () => {
    setMuted(!sound.value)
    try {
      localStorage.setItem(KEY, JSON.stringify({ battleDisplay: battleDisplay.value, sound: sound.value }))
    } catch {
      /* nicht speicherbar – gilt dann nur bis zum Neuladen */
    }
  })

  return { battleDisplay, sound, open }
})
