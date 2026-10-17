// `v-focus-trap` für Dialoge: Beim Öffnen springt der Fokus in den Dialog (Element mit
// `autofocus`, sonst das erste bedienbare), Tab/Umschalt+Tab bleiben im Dialog, und beim
// Schließen kommt der Fokus dorthin zurück, wo er vorher war (z.B. der Button, der ihn öffnete).
// Gedacht für Dialoge mit `v-if` – Einhängen = öffnen, Aushängen = schließen. `v-focus-trap="false"` = aus.
//
//   <div v-focus-trap class="box panel" role="dialog" aria-modal="true">…</div>

import type { Directive } from 'vue'

const FOCUSABLE = [
  'a[href]',
  'button:not([disabled])',
  'input:not([disabled]):not([type="hidden"])',
  'select:not([disabled])',
  'textarea:not([disabled])',
  'summary',
  '[tabindex]:not([tabindex="-1"])',
].join(',')

/** Bedienbare, sichtbare Elemente im Dialog in Tab-Reihenfolge */
export function focusables(root: HTMLElement): HTMLElement[] {
  return [...root.querySelectorAll<HTMLElement>(FOCUSABLE)].filter(
    (el) => !el.closest('[hidden], [inert]') && (typeof el.checkVisibility !== 'function' || el.checkVisibility()),
  )
}

interface TrapState {
  previous: Element | null
  onKey: (e: KeyboardEvent) => void
}
const traps = new WeakMap<HTMLElement, TrapState>()
/** Offene Dialoge, oberster zuletzt – nur der oberste fängt Tab ab (z.B. Bestätigung über den Einstellungen) */
const stack: HTMLElement[] = []

export const vFocusTrap: Directive<HTMLElement, boolean | undefined> = {
  mounted(el, binding) {
    // `v-focus-trap="false"`: aus (z.B. dieselbe Komponente eingebettet statt als Dialog)
    if (binding.value === false) return
    const previous = document.activeElement
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Tab' || stack[stack.length - 1] !== el) return
      const list = focusables(el)
      if (list.length === 0) {
        e.preventDefault()
        el.focus()
        return
      }
      const first = list[0]!
      const last = list[list.length - 1]!
      const active = document.activeElement
      if (e.shiftKey && (active === first || !el.contains(active))) {
        e.preventDefault()
        last.focus()
      } else if (!e.shiftKey && (active === last || !el.contains(active))) {
        e.preventDefault()
        first.focus()
      }
    }
    traps.set(el, { previous, onKey })
    stack.push(el)
    // Auf dem Dokument lauschen: auch wenn der Fokus (z.B. nach einem Klick daneben) draußen ist
    document.addEventListener('keydown', onKey)
    if (!el.hasAttribute('tabindex')) el.setAttribute('tabindex', '-1')
    // Inhalt kann gerade erst gerendert werden (v-if innerhalb) – im nächsten Frame fokussieren
    requestAnimationFrame(() => {
      if (el.contains(document.activeElement)) return
      const target = el.querySelector<HTMLElement>('[autofocus]') ?? focusables(el)[0] ?? el
      target.focus()
    })
  },
  unmounted(el) {
    const state = traps.get(el)
    if (!state) return
    document.removeEventListener('keydown', state.onKey)
    traps.delete(el)
    stack.splice(stack.indexOf(el), 1)
    // zurück zum auslösenden Element, falls es das noch gibt
    if (state.previous instanceof HTMLElement && state.previous.isConnected) state.previous.focus()
  },
}
