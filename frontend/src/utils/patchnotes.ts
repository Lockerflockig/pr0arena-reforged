// Patchnotes: im Dev-Panel veröffentlichte (/live/patchnotes.json), neueste zuerst. Es gibt keine eingebauten mehr –
// alles lässt sich im Dev-Panel bearbeiten und entfernen.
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

async function fetchList(url: string): Promise<PatchNote[]> {
  try {
    const res = await fetch(url, { cache: 'no-cache' })
    const list: unknown = res.ok ? await res.json() : []
    return Array.isArray(list) ? (list as PatchNote[]) : []
  } catch {
    return []
  }
}

export async function loadPatchnotes() {
  const live = await fetchList('/live/patchnotes.json')
  patchnotes.value = [...live].sort((a, b) => b.date.localeCompare(a.date))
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
