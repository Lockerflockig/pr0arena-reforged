// Draft-Runde vor dem Spiel: Angebot, eigene Wahl, bisherige Karten. Kommt vom Server (`draft`),
// endet mit dem Spielstart (`game`) oder `draft_closed`.

import { defineStore } from 'pinia'
import { ref } from 'vue'
import type { DraftState } from '../protocol'

export const useDraftStore = defineStore('draft', () => {
  const state = ref<DraftState | null>(null)
  /** Empfangszeit (performance.now) – Basis für den Countdown */
  const receivedAt = ref(0)
  /** Wahl gesendet, Antwort steht aus */
  const busy = ref(false)

  function onDraft(d: DraftState) {
    state.value = d
    receivedAt.value = performance.now()
    busy.value = false
  }

  function clear(id?: string) {
    if (id && state.value && state.value.id !== id) return
    state.value = null
    busy.value = false
  }

  return { state, receivedAt, busy, onDraft, clear }
})
