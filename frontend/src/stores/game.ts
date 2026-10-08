// Aktuelles Spiel. Enthält KEINE Spiellogik: Der Stand ist immer die letzte View vom Server.
// Ältere Versionen werden verworfen; Events werden nur für Animationen/Sounds genutzt.

import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import type { GameEvent, GameMsg, Seat } from '../protocol'
import { playSound } from '../utils/sounds'

export type BattleEvent = Extract<GameEvent, { kind: 'battle' }>

export const useGameStore = defineStore('game', () => {
  const current = ref<GameMsg | null>(null)
  /** Server hat das Spiel abgeschlossen (Ergebnis steht, Rückkehr zur Lobby möglich) */
  const closed = ref(false)
  /** Kampf-Animationen, werden nacheinander angezeigt */
  const battles = ref<BattleEvent[]>([])

  const view = computed(() => current.value?.view ?? null)
  const players = computed(() => current.value?.players ?? null)
  /** Eigener Platz; Zuschauer sehen Platz 0 unten */
  const me = computed<Seat>(() => view.value?.you ?? 0)
  const opp = computed<Seat>(() => (me.value === 0 ? 1 : 0))
  const isSpectator = computed(() => !!view.value && view.value.you === null)

  function apply(msg: GameMsg) {
    const prev = current.value
    const sameGame = prev?.game_id === msg.game_id
    if (sameGame && msg.version < prev.version) return

    if (!sameGame) {
      battles.value = []
      closed.value = false
      if (msg.view.you !== null) playSound('matchFound')
    }
    current.value = msg

    for (const ev of msg.events) {
      if (ev.kind === 'battle') {
        battles.value.push(ev)
        playSound('battle')
      } else if (ev.kind === 'game_over' && msg.view.you !== null) {
        const w = ev.outcome.winner
        if (w === msg.view.you) playSound('win')
        else if (w !== null) playSound('loss')
      }
    }
  }

  function markClosed(gameId: string) {
    if (current.value?.game_id === gameId) closed.value = true
  }

  function nextBattle() {
    battles.value.shift()
  }

  function clear() {
    current.value = null
    closed.value = false
    battles.value = []
  }

  return { current, closed, battles, view, players, me, opp, isSpectator, apply, markClosed, nextBattle, clear }
})
