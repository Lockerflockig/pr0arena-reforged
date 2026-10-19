<script setup lang="ts">
// KO-Baum eines Turniers: Runden als Spalten, je zwei Matches führen ins nächste Match (Linien),
// Ergebnis (gewonnene Spiele) je Match, laufende Matches pulsieren. Lobby und Turnierkarte.
import type { TournamentView } from '../protocol'
import { t } from '../i18n'

const props = defineProps<{
  tournament: TournamentView
  me?: number
  /** „Zuschauen“-Knopf an laufenden Matches */
  canWatch?: boolean
  /** hervorgehobenes Match (Runde, Index) */
  current?: [number, number] | null
}>()
const emit = defineEmits<{ watch: [gameId: string] }>()

const name = (i: number | null) => (i === null ? '–' : (props.tournament.players[i]?.name ?? '?'))
/** Matches einer Runde paarweise (das Paar führt ins selbe Match der nächsten Runde) */
const pairs = <T,>(round: T[]): T[][] =>
  round.length === 1 ? [round] : Array.from({ length: round.length / 2 }, (_, k) => round.slice(2 * k, 2 * k + 2))
const roundName = (r: number) => {
  const left = props.tournament.rounds.length - r
  return left === 1 ? t('tournament.final') : left === 2 ? t('tournament.semis') : t('tournament.round', { n: r + 1 })
}
const isCurrent = (r: number, pair: number, i: number) =>
  !!props.current && props.current[0] === r && props.current[1] === (props.tournament.rounds[r]!.length === 1 ? 0 : pair * 2 + i)
</script>

<template>
      <!-- Turnierbaum: Runden als Spalten, je zwei Matches führen ins nächste -->
      <div class="bracket" :style="{ '--rows': tournament.rounds[0]?.length ?? 1 }">
        <div v-for="(round, r) in tournament.rounds" :key="r" class="round" :class="{ last: r === tournament.rounds.length - 1 }">
          <div class="round-head muted small">{{ roundName(r) }} · {{ t('tournament.bestOf', { n: round[0]?.best_of ?? 1 }) }}</div>
          <div class="column">
            <div v-for="(pair, k) in pairs(round)" :key="k" class="pair">
              <div
                v-for="(m, i) in pair"
                :key="i"
                class="match"
                :class="{ live: m.live, mine: m.players.some((p) => p !== null && tournament.players[p]?.user_id === me), current: isCurrent(r, k, i) }"
              >
                <div
                  v-for="(p, s) in m.players"
                  :key="s"
                  class="slot"
                  :class="{ won: m.winner !== null && m.winner === p, lost: m.winner !== null && p !== null && m.winner !== p }"
                >
                  <span class="who">{{ name(p) }}</span>
                  <span v-if="m.score" class="score">{{ m.score[s] }}</span>
                </div>
                <div v-if="m.live" class="match-foot">
                  <span class="live-tag"><span class="pulse" /> {{ t('tournament.live') }}</span>
                  <button v-if="m.game_id && canWatch" class="link small" @click="emit('watch', m.game_id)">{{ t('lobby.watch') }}</button>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
</template>

<style scoped>
.bracket {
  --match-h: 58px;
  --gap: 26px;
  display: flex;
  gap: var(--gap);
  overflow-x: auto;
  padding: 2px 2px 6px;
}
.round {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 150px;
}
.round-head {
  white-space: nowrap;
}
/* alle Spalten gleich hoch → Paare und Matches liegen auf der Mitte ihrer Vorgänger */
.column {
  display: flex;
  flex-direction: column;
  min-height: calc(var(--rows) * (var(--match-h) + 12px));
  flex: 1;
}
.pair {
  position: relative;
  flex: 1;
  display: flex;
  flex-direction: column;
  justify-content: space-around;
}
.match {
  position: relative;
  min-height: var(--match-h);
  border: 1px solid var(--line);
  border-radius: 8px;
  padding: 5px 8px;
  display: flex;
  flex-direction: column;
  justify-content: center;
  gap: 2px;
  font-size: 0.85rem;
  background: var(--surface-1, rgba(255, 255, 255, 0.02));
}
.match.live {
  border-color: var(--accent);
  box-shadow: 0 0 12px rgba(94, 231, 255, 0.18);
}
.match.mine {
  outline: 1px dashed var(--accent);
  outline-offset: 2px;
}
/* Linien: Match → senkrechter Strich des Paares → nächste Runde */
.round:not(.last) .match::after {
  content: '';
  position: absolute;
  top: 50%;
  right: calc(var(--gap) / -2);
  width: calc(var(--gap) / 2);
  border-top: 1px solid var(--line-strong);
}
.round:not(.last) .pair::before {
  content: '';
  position: absolute;
  top: 25%;
  bottom: 25%;
  right: calc(var(--gap) / -2);
  border-right: 1px solid var(--line-strong);
}
.round:not(.last) .pair::after {
  content: '';
  position: absolute;
  top: 50%;
  right: calc(var(--gap) * -1);
  width: calc(var(--gap) / 2);
  border-top: 1px solid var(--line-strong);
}
.slot {
  display: flex;
  justify-content: space-between;
  gap: 8px;
}
.who {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.score {
  font-variant-numeric: tabular-nums;
  font-weight: 700;
}
.slot.won {
  font-weight: 700;
  color: var(--accent);
}
.slot.lost {
  opacity: 0.5;
}
.match-foot {
  display: flex;
  justify-content: space-between;
  align-items: center;
}
.live-tag {
  font-size: 0.7rem;
  color: var(--accent);
  display: inline-flex;
  align-items: center;
  gap: 4px;
}
.pulse {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--accent);
  animation: pulse 1.2s ease-in-out infinite;
}
@keyframes pulse {
  50% {
    opacity: 0.3;
  }
}
.match.current {
  border-color: var(--accent);
  /* kein transform: sonst rutscht das Match aus der Flucht und die Linien passen nicht mehr */
  box-shadow: inset 0 0 0 1px var(--accent), 0 0 22px rgba(94, 231, 255, 0.35);
}
</style>
