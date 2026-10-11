// Touch-Vorschau im Hearthstone-Stil: Finger auf einer Karte halten → groß über der Hand,
// über die Hand wischen → Vorschau wechselt mit, loslassen → weg.
import { shallowRef } from 'vue'
import type { Card } from '../protocol'

export type ZoomDir = 'up' | 'down' | 'center'

export interface CardPreview {
  card: Card
  dir: ZoomDir
  /** Lage der Karte auf dem Brett – die Vorschau erscheint daneben */
  rect: DOMRect
}

export const preview = shallowRef<CardPreview | null>(null)

/** Karten-Element → aktuelle Karte, damit beim Wischen die Karte unter dem Finger gefunden wird */
export const previewTargets = new WeakMap<Element, () => { card: Card; dir: ZoomDir }>()

export function showPreview(el: Element) {
  const target = previewTargets.get(el)?.()
  if (!target || preview.value?.card.id === target.card.id) return
  preview.value = { ...target, rect: el.getBoundingClientRect() }
}

/** Vorschau auf die Karte unter dem Finger umschalten; zwischen zwei Karten bleibt die letzte stehen */
export function previewAt(x: number, y: number) {
  const el = document.elementFromPoint(x, y)?.closest('.card')
  if (el) showPreview(el)
}

export function hidePreview() {
  preview.value = null
}
