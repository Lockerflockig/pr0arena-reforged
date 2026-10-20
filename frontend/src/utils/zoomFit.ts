// Hover-Zoom der Kartenraster: Die Karte wächst von unten Mitte nach oben. Am Rand eines scrollenden
// Fensters (oder des Bildschirms) würde sie abgeschnitten – dann wächst sie zur freien Seite hin.
import type { Directive } from 'vue'

/** Nächster Vorfahr, der abschneidet (overflow nicht `visible`), sonst das Browserfenster */
function clipBox(el: HTMLElement): { left: number; right: number; top: number } {
  for (let p = el.parentElement; p && p !== document.body; p = p.parentElement) {
    const s = getComputedStyle(p)
    if (s.overflowX !== 'visible' || s.overflowY !== 'visible') return p.getBoundingClientRect()
  }
  return { left: 0, right: window.innerWidth, top: 0 }
}

function fit(el: HTMLElement) {
  const zoom = parseFloat(getComputedStyle(el).getPropertyValue('--card-zoom')) || 1.6
  if (zoom <= 1) return
  const r = el.getBoundingClientRect()
  const box = clipBox(el)
  const grow = (el.offsetWidth * (zoom - 1)) / 2
  const x = r.left - grow < box.left ? '0%' : r.right + grow > box.right ? '100%' : '50%'
  const y = r.bottom - el.offsetHeight * zoom < box.top ? '0%' : '100%'
  el.style.transformOrigin = `${x} ${y}`
}

/** `v-zoom-fit` auf das Element, das beim Darüberfahren skaliert wird */
export const vZoomFit: Directive<HTMLElement> = {
  mounted(el) {
    el.addEventListener('mouseenter', () => fit(el))
  },
}
