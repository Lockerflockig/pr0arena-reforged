import { defineStore } from 'pinia'
import { ref } from 'vue'
import type { DeckInfo, ModeInfo, ServerMsg, UserInfo } from '../protocol'
import { applyLiveAssets } from '../utils/liveAssets'

export type Status = 'connecting' | 'reconnecting' | 'online' | 'login_required' | 'replaced'

export interface Toast {
  id: number
  text: string
  kind: 'info' | 'error'
}

const DECK_KEY = 'pr0arena.deck'
const MODE_KEY = 'pr0arena.mode'

function remembered(key: string): string | null {
  try {
    return localStorage.getItem(key)
  } catch {
    return null
  }
}

function remember(key: string, value: string) {
  try {
    localStorage.setItem(key, value)
  } catch {
    /* egal */
  }
}

/** Verbindung, angemeldeter User und dessen Auswahl (Deck, Modus). */
export const useSessionStore = defineStore('session', () => {
  const status = ref<Status>('connecting')
  const loginError = ref<string | null>(null)
  const user = ref<UserInfo | null>(null)
  const decks = ref<DeckInfo[]>([])
  const modes = ref<ModeInfo[]>([])
  const botsEnabled = ref(false)
  /** Funktionen für alle (Dev-Panel); nicht genannt = an */
  const features = ref<Record<string, boolean>>({})
  const feature = (name: string) => features.value[name] !== false
  const deckId = ref<number | null>(null)
  const modeId = ref<string | null>(null)
  const toasts = ref<Toast[]>([])
  let toastSeq = 0

  function setDecks(list: DeckInfo[]) {
    decks.value = list
    const saved = Number(remembered(DECK_KEY))
    if (!list.some((d) => d.id === deckId.value)) {
      deckId.value = list.find((d) => d.id === saved)?.id ?? list[0]?.id ?? null
    }
  }

  function onSession(msg: Extract<ServerMsg, { type: 'session' }>) {
    status.value = 'online'
    loginError.value = null
    user.value = msg.user
    setDecks(msg.decks)
    onConfig({
      type: 'config',
      modes: msg.modes,
      bots_enabled: msg.bots_enabled,
      features: msg.features ?? {},
      assets: msg.assets,
    })
  }

  /** Modi, KI und Funktionen – beim Login und wenn sie im Dev-Panel geändert werden */
  function onConfig(msg: Extract<ServerMsg, { type: 'config' }>) {
    modes.value = msg.modes
    botsEnabled.value = msg.bots_enabled
    features.value = msg.features
    applyLiveAssets(msg.assets)
    const savedMode = remembered(MODE_KEY)
    if (!msg.modes.some((m) => m.id === modeId.value)) {
      modeId.value = msg.modes.find((m) => m.id === savedMode)?.id ?? msg.modes[0]?.id ?? null
    }
  }

  function selectDeck(id: number) {
    deckId.value = id
    remember(DECK_KEY, String(id))
  }

  function selectMode(id: string) {
    modeId.value = id
    remember(MODE_KEY, id)
  }

  function notify(text: string, kind: Toast['kind'] = 'info') {
    const id = ++toastSeq
    // Höchstens 4 gleichzeitig, sonst verdecken Meldungen das Spiel
    toasts.value = [...toasts.value.slice(-3), { id, text, kind }]
    setTimeout(() => dismiss(id), kind === 'error' ? 6000 : 3500)
  }

  function dismiss(id: number) {
    toasts.value = toasts.value.filter((t) => t.id !== id)
  }

  return {
    status,
    loginError,
    user,
    decks,
    modes,
    botsEnabled,
    features,
    feature,
    deckId,
    modeId,
    toasts,
    setDecks,
    onSession,
    onConfig,
    selectDeck,
    selectMode,
    notify,
    dismiss,
  }
})
