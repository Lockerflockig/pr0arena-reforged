// „Problem melden“: Dialog-Zustand. Die Meldung selbst prüft und speichert der Server
// (Spieler, Zeit und laufendes Spiel trägt er selbst ein).

import { defineStore } from 'pinia'
import { ref } from 'vue'

export const useReportStore = defineStore('report', () => {
  const open = ref(false)
  /** Gesendet, Antwort steht aus */
  const busy = ref(false)
  /** Vorschlag für „Spieler melden“ (z.B. der aktuelle Gegner) */
  const suggestedPlayer = ref('')

  function show(player = '') {
    suggestedPlayer.value = player
    busy.value = false
    open.value = true
  }

  return { open, busy, suggestedPlayer, show }
})
