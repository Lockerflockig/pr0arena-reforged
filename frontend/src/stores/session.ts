import { defineStore } from 'pinia'
import type { UiSettings } from '../generated/UiSettings'
import { setWarpDuration } from '../utils/warp'
import { computed, ref } from 'vue'
import type { DeckInfo, DeckRules, LiveAssets, ModeInfo, PlayerPrefs, ServerMsg, ServerText, UserInfo } from '../protocol'
import { applyLiveAssets } from '../utils/liveAssets'

/** `nick`: eigenes Konto ohne Anzeigenamen – erst einen wählen */
export type Status = 'connecting' | 'reconnecting' | 'online' | 'login_required' | 'replaced' | 'nick'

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
  /** Anzeigename wählen: Fehler vom Server bzw. Hinweis, Anfrage läuft */
  const nickError = ref<string | null>(null)
  const nickBusy = ref(false)
  const user = ref<UserInfo | null>(null)
  /** Warp-Dauer, Turnierkarte (Dev-Panel) */
  const ui = ref<UiSettings>({ warp_ms: 1300, tournament_map_ms: 5000, battle_animation: 'clash', battle_sound_at: 100 })
  /** Draft-Turniere möglich (Dev-Panel) */
  const tournamentsEnabled = ref(false)
  const decks = ref<DeckInfo[]>([])
  const modes = ref<ModeInfo[]>([])
  const botsEnabled = ref(false)
  /** Funktionen für alle (Dev-Panel); nicht genannt = an */
  const features = ref<Record<string, boolean>>({})
  const feature = (name: string) => features.value[name] !== false
  const deckId = ref<number | null>(null)
  const modeId = ref<string | null>(null)
  /** Konto-Einstellungen (gespeichert auf dem Server) */
  const prefs = ref<PlayerPrefs>({ hide_hand_from_spectators: false })
  /** Erlaubte Deckgröße (Dev-Panel) */
  const deckRules = ref<DeckRules>({ min_cards: 0, max_cards: 0, exact_cards: 0 })
  /** Ergebnis von `check_deck` je Deck: `null` = spielbar, fehlt = noch nicht geprüft */
  const deckChecks = ref<Record<number, ServerText | null>>({})
  /** Warum das gewählte Deck gerade nicht spielen darf (`null` = darf bzw. noch unbekannt) */
  const deckProblem = computed(() => (deckId.value === null ? null : (deckChecks.value[deckId.value] ?? null)))
  const toasts = ref<Toast[]>([])
  let toastSeq = 0

  function setDecks(list: DeckInfo[]) {
    decks.value = list
    // nach Speichern/Löschen im Editor neu prüfen
    deckChecks.value = {}
    const saved = Number(remembered(DECK_KEY))
    if (!list.some((d) => d.id === deckId.value)) {
      deckId.value = list.find((d) => d.id === saved)?.id ?? list[0]?.id ?? null
    }
  }

  function onSession(msg: Extract<ServerMsg, { type: 'session' }>) {
    status.value = 'online'
    loginError.value = null
    user.value = msg.user
    prefs.value = msg.prefs
    setDecks(msg.decks)
    onConfig({
      type: 'config',
      modes: msg.modes,
      bots_enabled: msg.bots_enabled,
      deck_rules: msg.deck_rules,
      features: msg.features ?? {},
      ui: msg.ui,
      tournaments: msg.tournaments,
      assets: msg.assets,
    })
  }

  /** Modi, KI und Funktionen – beim Login und wenn sie im Dev-Panel geändert werden */
  function onConfig(msg: Extract<ServerMsg, { type: 'config' }>) {
    modes.value = msg.modes
    botsEnabled.value = msg.bots_enabled
    if (msg.deck_rules) deckRules.value = msg.deck_rules
    // Sets oder Deckgröße können sich geändert haben → Decks neu prüfen
    deckChecks.value = {}
    features.value = msg.features
    ui.value = msg.ui
    tournamentsEnabled.value = msg.tournaments
    setWarpDuration(msg.ui.warp_ms)
    applyLiveAssets(msg.assets as LiveAssets | undefined)
    const savedMode = remembered(MODE_KEY)
    if (!msg.modes.some((m) => m.id === modeId.value)) {
      modeId.value = msg.modes.find((m) => m.id === savedMode)?.id ?? msg.modes[0]?.id ?? null
    }
  }

  function selectDeck(id: number) {
    deckId.value = id
    remember(DECK_KEY, String(id))
  }

  function deckChecked(id: number, problem: ServerText | null) {
    deckChecks.value = { ...deckChecks.value, [id]: problem }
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
    ui,
    tournamentsEnabled,
    status,
    nickError,
    nickBusy,
    loginError,
    user,
    decks,
    modes,
    botsEnabled,
    features,
    feature,
    deckId,
    modeId,
    deckRules,
    prefs,
    deckChecks,
    deckProblem,
    deckChecked,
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
