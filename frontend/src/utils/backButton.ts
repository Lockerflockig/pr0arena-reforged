// Zurück-Taste (Handy, Browser) schließt offene Dialoge bzw. führt aus dem Deck-Editor zur Lobby,
// statt die Seite zu verlassen. Beim Öffnen wird ein Verlaufseintrag angelegt; „Zurück“ entfernt
// ihn und ruft `close` auf. Wird anders geschlossen (✕, Esc), wird der eigene Eintrag wieder entfernt.
//   useBackButton(() => settings.open, () => { discard(); return true })

import { onUnmounted, watch, type WatchSource } from 'vue'

interface Entry {
  /** `true` = schließt sich gerade über „Zurück“ (Eintrag ist schon weg) */
  popped: boolean
  /** `false` = bleibt offen (z.B. „Änderungen verwerfen?“ abgelehnt) */
  close: () => boolean | Promise<boolean>
}

const stack: Entry[] = []
/** So viele `popstate` stammen von uns selbst (history.back beim Schließen per ✕) */
let ownPops = 0

if (typeof window !== 'undefined') {
  window.addEventListener('popstate', async () => {
    if (ownPops > 0) {
      ownPops--
      return
    }
    const top = stack.pop()
    if (!top) return
    top.popped = true
    if (!(await top.close())) {
      // bleibt offen → Eintrag wiederherstellen, damit „Zurück“ weiter funktioniert
      top.popped = false
      stack.push(top)
      history.pushState({ pr0arenaOverlay: true }, '')
    }
  })
}

function remove(entry: Entry) {
  const i = stack.indexOf(entry)
  if (i < 0) return
  const wasTop = i === stack.length - 1
  stack.splice(i, 1)
  // nur der oberste Eintrag lässt sich sauber zurücknehmen; sonst bleibt ein leerer Eintrag (harmlos)
  if (wasTop && !entry.popped) {
    ownPops++
    history.back()
  }
}

export function useBackButton(open: WatchSource<boolean>, close: () => boolean | Promise<boolean>) {
  let entry: Entry | null = null
  const stop = watch(
    open,
    (isOpen) => {
      if (isOpen && !entry) {
        entry = { popped: false, close }
        stack.push(entry)
        history.pushState({ pr0arenaOverlay: true }, '')
      } else if (!isOpen && entry) {
        remove(entry)
        entry = null
      }
    },
    { immediate: true },
  )
  onUnmounted(() => {
    stop()
    if (entry) remove(entry)
    entry = null
  })
}
