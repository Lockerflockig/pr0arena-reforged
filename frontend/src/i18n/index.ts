// Übersetzungen (Deutsch/Englisch). Texte stehen in de.ts und en.ts; en.ts muss jeden Schlüssel
// aus de.ts haben – fehlt einer, schlägt der Type-Check fehl.
//
//   t('lobby.play')                         einfacher Text
//   t('lobby.playMode', { mode: 'Classic' }) Platzhalter {mode}
//   tp('editor.cardCount', n)               Einzahl/Mehrzahl (Schlüssel .one / .other, {n} = Anzahl)
//
// Die Sprache ist reaktiv: Wer t() in Template oder computed benutzt, wird beim Umschalten neu gezeichnet.

import { computed, ref } from 'vue'
import de from './de'
import en from './en'

export type Locale = 'de' | 'en'
export const LOCALES: { id: Locale; label: string }[] = [
  { id: 'de', label: 'Deutsch' },
  { id: 'en', label: 'English' },
]

type Widen<T> = { [K in keyof T]: T[K] extends string ? string : Widen<T[K]> }
export type Messages = Widen<typeof de>

type Leaves<T, P extends string = ''> = {
  [K in keyof T & string]: T[K] extends string ? `${P}${K}` : Leaves<T[K], `${P}${K}.`>
}[keyof T & string]
export type Key = Leaves<Messages>
type PluralKey = { [K in Key]: K extends `${infer B}.one` ? B : never }[Key]

const DICTS: Record<Locale, Messages> = { de, en }
const STORAGE_KEY = 'pr0arena.lang'

function initial(): Locale {
  try {
    const saved = localStorage.getItem(STORAGE_KEY)
    if (saved === 'de' || saved === 'en') return saved
  } catch {
    // ohne Speicher: Browsersprache
  }
  return navigator.language?.toLowerCase().startsWith('de') ? 'de' : 'en'
}

export const locale = ref<Locale>(initial())
document.documentElement.lang = locale.value

/** Für Datum/Zahl: `toLocaleString(localeTag.value, …)` */
export const localeTag = computed(() => (locale.value === 'de' ? 'de-DE' : 'en-GB'))

export function setLocale(l: Locale) {
  locale.value = l
  document.documentElement.lang = l
  try {
    localStorage.setItem(STORAGE_KEY, l)
  } catch {
    // dann eben nur für diese Sitzung
  }
}

function lookup(key: string): string | undefined {
  let cur: unknown = DICTS[locale.value]
  for (const part of key.split('.')) {
    if (cur === null || typeof cur !== 'object') return undefined
    cur = (cur as Record<string, unknown>)[part]
  }
  return typeof cur === 'string' ? cur : undefined
}

function fill(text: string, params?: Record<string, string | number>): string {
  return params ? text.replace(/\{(\w+)\}/g, (m, p: string) => (p in params ? String(params[p]) : m)) : text
}

export function t(key: Key, params?: Record<string, string | number>): string {
  return fill(lookup(key) ?? key, params)
}

/** Einzahl/Mehrzahl; `{n}` wird zur Anzahl */
export function tp(key: PluralKey, n: number, params?: Record<string, string | number>): string {
  return t(`${key}.${n === 1 ? 'one' : 'other'}` as Key, { n, ...params })
}

/** Für Schlüssel, die erst zur Laufzeit feststehen (z.B. Fehlercodes vom Server): `fallback`, wenn unbekannt */
export function tMaybe(key: string, fallback: string, params?: Record<string, string | number>): string {
  const text = lookup(key)
  return text === undefined ? fallback : fill(text, params)
}
