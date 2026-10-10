// Deck-Editor: nur Bearbeitungszustand. Regeln prüft der Server beim Speichern;
// hier werden sie nur gespiegelt, damit der Button rechtzeitig deaktiviert ist.

import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import type { DeckDetail, OwnedCard } from '../protocol'

export const MAX_NAME_CHARS = 40

export const useDeckStore = defineStore('decks', () => {
  const collection = ref<OwnedCard[] | null>(null)
  /** Ausgeschaltete Kartensets (vom Server) */
  const disabledSets = ref<Set<string>>(new Set())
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

  const isDisabled = (c: OwnedCard) => !!c.set && disabledSets.value.has(c.set)

  function setCollection(cards: OwnedCard[], disabled: string[]) {
    collection.value = cards
    disabledSets.value = new Set(disabled)
  }

  /** Karten im Deck aus ausgeschalteten Sets */
  const disabledCount = computed(() => cards.value.filter(isDisabled).length)

  const dirty = computed(
    () =>
      name.value !== original.value.name ||
      cardIds.value.length !== original.value.cardIds.length ||
      cardIds.value.some((id, i) => id !== original.value.cardIds[i]),
  )

  const problem = computed<string | null>(() => {
    if (!name.value.trim()) return 'Name fehlt'
    if (name.value.trim().length > MAX_NAME_CHARS) return `Name zu lang (max. ${MAX_NAME_CHARS})`
    if (cardIds.value.length === 0) return 'Noch keine Karten'
    const off = disabledCount.value
    if (off) return `${off} Karte${off === 1 ? '' : 'n'} aus ausgeschalteten Sets – bitte entfernen`
    return null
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
    isDisabled,
    disabledCount,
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
