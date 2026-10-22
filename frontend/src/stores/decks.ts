// Deck-Editor: nur Bearbeitungszustand. Regeln prüft der Server beim Speichern;
// hier werden sie nur gespiegelt, damit der Button rechtzeitig deaktiviert ist.

import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import type { DeckDetail, DeckRules, OwnedCard } from '../protocol'
import { t, tp } from '../i18n'
import { useSessionStore } from './session'

export const MAX_NAME_CHARS = 40

/** Deckgröße als Text, z.B. „genau 15 Karten“; `null` = keine Grenze */
export function deckRuleText(r: DeckRules): string | null {
  if (r.exact_cards > 0) return tp('editor.ruleExact', r.exact_cards)
  if (r.min_cards > 0 && r.max_cards > 0) return t('editor.ruleRange', { min: r.min_cards, max: r.max_cards })
  if (r.min_cards > 0) return tp('editor.ruleMin', r.min_cards)
  if (r.max_cards > 0) return tp('editor.ruleMax', r.max_cards)
  return null
}

/** Verstößt die Anzahl gegen die Deckgröße? (wie `DeckRules::check` im Server) */
export function deckSizeProblem(r: DeckRules, n: number): string | null {
  if (r.exact_cards > 0) return n === r.exact_cards ? null : t('editor.problemExact', { exact: r.exact_cards, n })
  if (r.min_cards > 0 && n < r.min_cards) return t('editor.problemMin', { min: r.min_cards, n })
  if (r.max_cards > 0 && n > r.max_cards) return t('editor.problemMax', { max: r.max_cards, n })
  return null
}

export const useDeckStore = defineStore('decks', () => {
  const collection = ref<OwnedCard[] | null>(null)
  /** Ausgeschaltete Kartensets (vom Server) */
  const disabledSets = ref<Set<string>>(new Set())
  /** Einzeln ausgeschaltete Karten (Basis-IDs, vom Server) */
  const disabledCards = ref<Set<number>>(new Set())
  /** `null` = neues Deck */
  const deckId = ref<number | null>(null)
  const name = ref('')
  const cardIds = ref<number[]>([])
  /** Stand beim Laden/Speichern – für „ungespeicherte Änderungen“ */
  const original = ref({ name: '', cardIds: [] as number[] })
  /** Warten auf Server (Laden/Speichern/Löschen) */
  const busy = ref(false)

  const byId = computed(() => new Map((collection.value ?? []).map((c) => [c.id, c])))
  const cards = computed(() => cardIds.value.map((id) => byId.value.get(id)).filter((c): c is OwnedCard => !!c))

  const isSetOff = (c: OwnedCard) => !!c.set && disabledSets.value.has(c.set)
  /** Kann nicht ins Deck: Set aus oder die Karte einzeln ausgeschaltet */
  const isDisabled = (c: OwnedCard) => isSetOff(c) || disabledCards.value.has(Number(c.base_card_id))

  function setCollection(cards: OwnedCard[], disabled: string[], cardsOff: number[] = []) {
    collection.value = cards
    disabledSets.value = new Set(disabled)
    disabledCards.value = new Set(cardsOff.map(Number))
  }

  /** Karten im Deck, die gerade aus sind (Set oder einzeln) */
  const disabledCount = computed(() => cards.value.filter(isDisabled).length)

  const session = useSessionStore()
  const sizeProblem = computed(() => deckSizeProblem(session.deckRules, cardIds.value.length))

  const dirty = computed(
    () =>
      name.value !== original.value.name ||
      cardIds.value.length !== original.value.cardIds.length ||
      cardIds.value.some((id, i) => id !== original.value.cardIds[i]),
  )

  const problem = computed<string | null>(() => {
    if (!name.value.trim()) return t('editor.problemName')
    if (name.value.trim().length > MAX_NAME_CHARS) return t('editor.problemNameLong', { max: MAX_NAME_CHARS })
    if (cardIds.value.length === 0) return t('editor.problemNoCards')
    const off = disabledCount.value
    if (off) return tp('editor.problemDisabled', off)
    return sizeProblem.value
  })

  function startNew() {
    deckId.value = null
    name.value = ''
    cardIds.value = []
    original.value = { name: '', cardIds: [] }
    busy.value = false
  }

  function loaded(deck: DeckDetail) {
    deckId.value = deck.deck_id
    name.value = deck.name
    cardIds.value = [...deck.card_ids]
    original.value = { name: deck.name, cardIds: [...deck.card_ids] }
    busy.value = false
  }

  function saved(id: number) {
    deckId.value = id
    name.value = name.value.trim()
    original.value = { name: name.value, cardIds: [...cardIds.value] }
    busy.value = false
  }

  function deleted(id: number) {
    if (deckId.value === id) startNew()
    busy.value = false
  }

  /** Basiskarte ins Deck (gewählte Variante) bzw. wieder heraus */
  function toggle(card: OwnedCard) {
    if (isDisabled(card) && !cardIds.value.includes(card.id)) return
    const inDeck = cards.value.find((c) => c.base_card_id === card.base_card_id)
    if (inDeck?.id === card.id) {
      cardIds.value = cardIds.value.filter((id) => id !== card.id)
    } else if (inDeck) {
      // andere Variante derselben Karte → austauschen
      cardIds.value = cardIds.value.map((id) => (id === inDeck.id ? card.id : id))
    } else {
      cardIds.value = [...cardIds.value, card.id]
    }
  }

  function remove(id: number) {
    cardIds.value = cardIds.value.filter((c) => c !== id)
  }

  return {
    collection,
    disabledSets,
    disabledCards,
    isSetOff,
    isDisabled,
    disabledCount,
    sizeProblem,
    setCollection,
    deckId,
    name,
    cardIds,
    busy,
    cards,
    dirty,
    problem,
    startNew,
    loaded,
    saved,
    deleted,
    toggle,
    remove,
  }
})
