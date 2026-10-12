// Live-Assets aus dem Dev-Panel: Zuordnung kommt mit `session`/`config`, Dateien liegen unter /live/files/.
import { ref } from 'vue'
import type { LiveAssets } from '../protocol'
import { setLiveAudio } from './audio'

export const LIVE_DIR = '/live/files/'

/** Eigenes Hintergrundbild (`null` = eingebauter Sternenhimmel allein) */
export const liveBackground = ref<{ url: string; dim: number } | null>(null)

export function applyLiveAssets(assets: LiveAssets | undefined) {
  const a = assets ?? {}
  setLiveAudio(a.sfx ?? {}, a.music ?? {})
  liveBackground.value = a.background
    ? { url: LIVE_DIR + a.background.file, dim: a.background.dim }
    : null
}
