// Kartenrückseiten und Arena-Münzen. Besitz, Preise und Freischaltregeln kennt nur der Server
// (Dev-Panel „Kartenrückseiten“); hier liegt nur die letzte Antwort.

import { defineStore } from 'pinia'
import { ref } from 'vue'
import type { CardBackView, CoinRules, ServerMsg } from '../protocol'

/** Eingebaute Standard-Rückseite, wenn der Server keine nennt (z.B. KI) */
export const DEFAULT_CARD_BACK = '/cardbacks/standard.webp'

export const useCardBackStore = defineStore('cardbacks', () => {
  const coins = ref(0)
  /** `null` = noch nicht geladen */
  const backs = ref<CardBackView[] | null>(null)
  const rules = ref<CoinRules | null>(null)
  const open = ref(false)
  /** Kauf/Auswahl gesendet, Antwort steht aus */
  const busy = ref(false)

  function onCardBacks(msg: Extract<ServerMsg, { type: 'card_backs' }>) {
    backs.value = msg.backs
    coins.value = msg.coins
    rules.value = msg.coin_rules
    busy.value = false
  }

  /** Nach einem Spiel (oder einer Buchung im Dev-Panel); gibt zurück, was neu ist */
  function onRewards(msg: Extract<ServerMsg, { type: 'rewards' }>) {
    coins.value = msg.coins
    // freigeschaltete Rückseiten sind beim nächsten Öffnen aktuell
    if (msg.unlocked.length) backs.value = null
    return { earned: msg.earned, unlocked: msg.unlocked }
  }

  return { coins, backs, rules, open, busy, onCardBacks, onRewards }
})
