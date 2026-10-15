// „Problem melden“: Dialog-Zustand. Die Meldung selbst prüft und speichert der Server
// (Spieler, Zeit und laufendes Spiel trägt er selbst ein).

import { defineStore } from 'pinia'
import { ref } from 'vue'
import type { PlayerTicket } from '../generated/PlayerTicket'

export const useReportStore = defineStore('report', () => {
  const open = ref(false)
  /** Gesendet, Antwort steht aus */
  const busy = ref(false)
  /** Vorschlag für „Spieler melden“ (z.B. der aktuelle Gegner) */
  const suggestedPlayer = ref('')
  /** Eigene Meldungen mit Status und Antwort; `null` = noch nicht geladen */
  const mine = ref<PlayerTicket[] | null>(null)
  /** Laden der eigenen Meldungen fehlgeschlagen → Hinweis mit „Erneut versuchen“ */
  const mineFailed = ref(false)
  /** Geöffneter Reiter */
  const tab = ref<'new' | 'mine'>('new')

  function show(player = '', which: 'new' | 'mine' = 'new') {
    suggestedPlayer.value = player
    busy.value = false
    tab.value = which
    open.value = true
  }

  return { open, busy, suggestedPlayer, mine, mineFailed, tab, show }
})
