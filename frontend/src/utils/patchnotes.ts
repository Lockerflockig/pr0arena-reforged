// Patchnotes aus public/patchnotes.json (neueste zuerst). Neue Einträge: Datei ergänzen, kein Code nötig.
import { ref } from 'vue'

export interface PatchNote {
  date: string
  title: string
  items: string[]
}

const SEEN_KEY = 'pr0arena.patchnotesSeen'

export const patchnotes = ref<PatchNote[] | null>(null)
/** Gibt es Einträge, die dieser Browser noch nicht gesehen hat? */
export const unseen = ref(false)

const keyOf = (n: PatchNote) => `${n.date}|${n.title}`

export async function loadPatchnotes() {
  try {
    const res = await fetch('/patchnotes.json', { cache: 'no-cache' })
    const list = res.ok ? ((await res.json()) as PatchNote[]) : []
    patchnotes.value = Array.isArray(list) ? list : []
  } catch {
    patchnotes.value = []
  }
  const newest = patchnotes.value[0]
  let seen: string | null = null
  try {
    seen = localStorage.getItem(SEEN_KEY)
  } catch {
    // ohne Speicher: einfach nicht als neu markieren
    seen = newest ? keyOf(newest) : null
  }
  unseen.value = !!newest && seen !== keyOf(newest)
}

export function markPatchnotesSeen() {
  const newest = patchnotes.value?.[0]
  unseen.value = false
  if (!newest) return
  try {
    localStorage.setItem(SEEN_KEY, keyOf(newest))
  } catch {
    // egal – dann erscheint der Hinweis beim nächsten Mal wieder
  }
}
