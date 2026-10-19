<script setup lang="ts">
// Letzte Runde eines Spiels mit Eigenschaft und Werten. „Siegkarte“ nur, wenn der Spielsieger diese Runde
// gewonnen hat (bei Rundenlimit oder leeren Decks kann die letzte Runde an den Verlierer gehen).
import { computed } from 'vue'
import type { Seat } from '../protocol'
import type { BattleEvent } from '../stores/game'
import { useGameStore } from '../stores/game'
import { playerName } from '../utils/players'
import GameCard from './GameCard.vue'
import { t } from '../i18n'

const props = defineProps<{ battle: BattleEvent; gameWinner: Seat | null }>()
const game = useGameStore()

/** Sieger links; ohne Sieger: eigene Karte links */
const order = computed<[Seat, Seat]>(() => {
  const first = props.battle.winner ?? game.me
  return [first, first === 0 ? 1 : 0]
})
const decisive = computed(() => props.battle.winner !== null && props.battle.winner === props.gameWinner)
const name = (s: Seat) => (game.players ? playerName(game.players[s]!) : '')
</script>

<template>
  <div class="deciding">
    <div class="label">{{ decisive ? t('result.winningCard') : t('result.lastRound') }} · {{ battle.stat }}</div>
    <div class="duel">
      <div v-for="(s, i) in order" :key="s" class="side" :class="{ win: i === 0 && battle.winner !== null }">
        <GameCard :card="battle.cards[s]" small />
        <div class="value num">{{ battle.values[s] }}</div>
        <div class="who muted">{{ name(s) }}</div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.deciding {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
  padding: 8px 12px;
  border: 1px solid var(--line);
  background: var(--surface);
}
.duel {
  display: flex;
  gap: 18px;
  align-items: flex-end;
}
.side {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 2px;
  width: 84px;
  /* fester Wert: im Spiel setzt das Brett die Kartengrößen sehr groß */
  --card-w-small: 84px;
  opacity: 0.55;
}
.side.win {
  opacity: 1;
}
.side.win .value {
  color: var(--accent);
}
.value {
  font-size: 1.1rem;
  font-weight: 700;
}
.who {
  font-size: 0.75rem;
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
</style>
