// Aktuelles Spiel. Enthält KEINE Spiellogik: Der Stand ist immer die letzte View vom Server.
// Ältere Versionen werden verworfen; Events werden nur für Kampf-Anzeige und Sounds genutzt.

import { defineStore } from 'pinia'
import { computed, ref } from 'vue'
import type { Ability, GameEvent, GameMsg, Seat } from '../protocol'
import { playSfx, type SfxName } from '../utils/audio'
import { useSessionStore } from './session'
import { EXPEDITION_RESULTS } from '../modes'

export type BattleEvent = Extract<GameEvent, { kind: 'battle' }> & {
  /** In dieser Runde eingesetzte Fähigkeiten je Sitzplatz (Chaos) */
  abilities?: [Ability[], Ability[]]
}

const ABILITY_SFX: Record<string, SfxName> = { scan: 'scan', overload: 'overload', shield: 'shield', expedition: 'expedition' }

export const useGameStore = defineStore('game', () => {
  const current = ref<GameMsg | null>(null)
  /** Server hat das Spiel abgeschlossen (Ergebnis steht, Rückkehr zur Lobby möglich) */
  const closed = ref(false)
  /** Zuletzt aufgelöster Kampf (für das Kampf-Panel) */
  const lastBattle = ref<BattleEvent | null>(null)
  /** Zählt Kämpfe hoch – damit die Anzeige auch bei gleichem Inhalt neu aufleuchtet */
  const battleSeq = ref(0)
  /** Aktion gesendet, Antwort steht aus (Schutz vor Doppel-Klicks). Jede Spiel- oder
   *  Fehlernachricht vom Server hebt das wieder auf. */
  const waiting = ref(false)
  /** Fähigkeiten seit dem letzten Kampf – werden dem nächsten Kampf zugeordnet */
  let roundAbilities: [Ability[], Ability[]] = [[], []]

  const view = computed(() => current.value?.view ?? null)
  const players = computed(() => current.value?.players ?? null)
  /** Eigener Platz; Zuschauer sehen Platz 0 unten */
  const me = computed<Seat>(() => view.value?.you ?? 0)
  const opp = computed<Seat>(() => (me.value === 0 ? 1 : 0))
  const isSpectator = computed(() => !!view.value && view.value.you === null)

  function apply(msg: GameMsg) {
    const prev = current.value
    const sameGame = prev?.game_id === msg.game_id
    waiting.value = false
    if (sameGame && msg.version < prev.version) return

    if (!sameGame) {
      lastBattle.value = null
      roundAbilities = [[], []]
      closed.value = false
      if (msg.view.you !== null) playSfx('match')
    }
    current.value = msg

    const you = msg.view.you
    for (const ev of msg.events) {
      switch (ev.kind) {
        case 'battle':
          lastBattle.value = { ...ev, abilities: roundAbilities }
          roundAbilities = [[], []]
          battleSeq.value++
          playSfx('battle')
          break
        case 'ability_used':
          roundAbilities[ev.seat].push(ev.ability)
          if (ABILITY_SFX[ev.ability]) playSfx(ABILITY_SFX[ev.ability]!)
          break
        case 'expedition': {
          // Für alle sichtbar: wer hat was gefunden
          const r = EXPEDITION_RESULTS[ev.result]
          const exp = (msg.view.extra.expedition ?? {}) as Record<string, number>
          const n = ev.result === 'resources' ? exp.resources_energy : ev.result === 'pirates' ? exp.pirates_energy : exp.ships_cards
          const who = ev.seat === you ? 'Deine Expedition' : `Expedition von ${msg.players[ev.seat].name}`
          useSessionStore().notify(`🚀 ${who}: ${r.label} – ${r.effect.replace('{n}', String(n ?? ''))}`, r.good === false ? 'error' : 'info')
          break
        }
        case 'turn_started':
          if (you !== null && ev.seat === you) playSfx('turn')
          break
        case 'game_over':
          if (you !== null && ev.outcome.winner !== null) playSfx(ev.outcome.winner === you ? 'win' : 'loss')
          break
      }
    }
  }

  function markClosed(gameId: string) {
    if (current.value?.game_id === gameId) closed.value = true
  }

  function clear() {
    waiting.value = false
    current.value = null
    closed.value = false
    lastBattle.value = null
  }

  return { current, closed, lastBattle, battleSeq, waiting, view, players, me, opp, isSpectator, apply, markClosed, clear }
})
