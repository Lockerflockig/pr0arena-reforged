// Booster-Packs (Funktion `boosters`): Packs im Shop, ungeöffnete Packs, Ergebnis des letzten Öffnens.
import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import type { PackView, PulledCard, ServerMsg } from '../protocol'
import { useCardBackStore } from './cardbacks'
import { useSessionStore } from './session'

export const useBoosterStore = defineStore('boosters', () => {
  const packs = ref<PackView[] | null>(null)
  /** Zuletzt geöffnet: je Pack eine Liste gezogener Karten */
  const opened = ref<{ packId: string; packs: PulledCard[][]; key: number } | null>(null)
  const busy = ref(false)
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

  return { packs, opened, busy, enabled, onBoosters, onOpened }
})
