// Kartenrückseiten und Arena-Münzen. Besitz, Preise und Freischaltregeln kennt nur der Server
// (Dev-Panel „Kartenrückseiten“); hier liegt nur die letzte Antwort.
// Gewählt wird pro Deck (Deck-Editor); ohne eigene Wahl gilt `defaultBack`.

import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import type { CardBackView, CoinRules, ServerMsg } from '../protocol'

/** Eingebaute Standard-Rückseite, wenn der Server keine nennt (z.B. KI) */
export const DEFAULT_CARD_BACK = '/cardbacks/standard.webp'

export const useCardBackStore = defineStore('cardbacks', () => {
  const coins = ref(0)
  /** `null` = noch nicht geladen */
  const backs = ref<CardBackView[] | null>(null)
  const rules = ref<CoinRules | null>(null)
  /** Eigene Wahl je Deck (Deck-ID → Rückseiten-ID) */
  const deckBacks = ref<Record<number, string>>({})
  /** Gilt für Decks ohne eigene Wahl */
  const defaultBack = ref('')
  const open = ref(false)
  /** Kauf/Auswahl gesendet, Antwort steht aus */
  const busy = ref(false)

  const owned = computed(() => (backs.value ?? []).filter((b) => b.owned))

  /** Rückseite, mit der ein Deck spielt (nur besessene zählen – wie im Server) */
  function backFor(deckId: number | null): CardBackView | null {
    const list = backs.value ?? []
    const find = (id: string | undefined) => list.find((b) => b.id === id && b.owned) ?? null
    return (deckId !== null ? find(deckBacks.value[deckId]) : null) ?? find(defaultBack.value) ?? list.find((b) => b.unlock.kind === 'default') ?? null
  }

  function onCardBacks(msg: Extract<ServerMsg, { type: 'card_backs' }>) {
    backs.value = msg.backs
    coins.value = msg.coins
    rules.value = msg.coin_rules
    deckBacks.value = msg.deck_backs
    defaultBack.value = msg.default_back
    busy.value = false
  }

  /** Nach einem Spiel (oder einer Buchung im Dev-Panel); gibt zurück, was neu ist */
  function onRewards(msg: Extract<ServerMsg, { type: 'rewards' }>) {
    coins.value = msg.coins
    // freigeschaltete Rückseiten sind beim nächsten Öffnen aktuell
    if (msg.unlocked.length) backs.value = null
    return { earned: msg.earned, unlocked: msg.unlocked }
  }

  return { coins, backs, rules, deckBacks, defaultBack, open, busy, owned, backFor, onCardBacks, onRewards }
})
