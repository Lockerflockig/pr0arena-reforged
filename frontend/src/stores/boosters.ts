// Booster-Packs (Funktion `boosters`): Packs im Shop, ungeöffnete Packs, Ergebnis des letzten Öffnens.
import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import type { PackView, PulledCard, PullView, ServerMsg } from '../protocol'
import { t, tMaybe } from '../i18n'
import { useCardBackStore } from './cardbacks'
import { useSessionStore } from './session'

export const useBoosterStore = defineStore('boosters', () => {
  const packs = ref<PackView[] | null>(null)
  /** Zuletzt geöffnet: je Pack eine Liste gezogener Karten */
  const opened = ref<{ packId: string; packs: PulledCard[][]; key: number } | null>(null)
  const busy = ref(false)
  /** Seite „Sammlung“: gezogene Karten; `null` = lädt */
  const pulls = ref<PullView[] | null>(null)
  /** Shop beim nächsten Öffnen gleich bei den Boostern zeigen (Knopf in der Sammlung) */
  const showInShop = ref(false)
  /** Nur wenn der Server die Funktion ausdrücklich an hat – sonst keine Spur davon */
  const enabled = computed(() => useSessionStore().features.boosters === true)

  function onBoosters(msg: Extract<ServerMsg, { type: 'boosters' }>) {
    packs.value = msg.packs
    useCardBackStore().coins = msg.coins
    busy.value = false
  }

  function onOpened(msg: Extract<ServerMsg, { type: 'boosters_opened' }>) {
    opened.value = { packId: msg.pack_id, packs: msg.packs, key: Date.now() }
    busy.value = false
  }

  function onPulls(msg: Extract<ServerMsg, { type: 'pulls' }>) {
    pulls.value = msg.cards
    busy.value = false
  }

  /** Ergebnis einer Aufwertung als kurzer Hinweis */
  function onUpgraded(msg: Extract<ServerMsg, { type: 'upgraded' }>) {
    busy.value = false
    const name = (v: string) => tMaybe(`boosters.rarity.${v}`, v)
    if (!msg.steps.length) return useSessionStore().notify(t('collection.nothing'))
    const lines = msg.steps.map((s) => `${s.count}× ${s.name}: ${name(s.from)} → ${name(s.to)}`)
    const shown = lines.slice(0, 4).join(' · ') + (lines.length > 4 ? ` · +${lines.length - 4}` : '')
    useSessionStore().notify(t('collection.done', { list: shown }))
  }

  return { packs, opened, busy, enabled, pulls, showInShop, onBoosters, onOpened, onPulls, onUpgraded }
})
