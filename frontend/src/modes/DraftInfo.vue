<script setup lang="ts">
// Draft: Stand der Serie im Spielkopf („Spiel 2 · 1:0 · Best of 3“)
import { computed } from 'vue'
import type { GameView } from '../protocol'
import { t } from '../i18n'

const props = defineProps<{ view: GameView }>()

interface Series {
  best_of: number
  wins: [number, number]
  game: number
  duel: boolean
}
const series = computed(() => (props.view.extra as { series?: Series }).series)
/** Eigene Siege zuerst (Zuschauer: Platz 1 zuerst) */
const score = computed<[number, number]>(() => {
  const s = series.value
  if (!s) return [0, 0]
  const me = props.view.you ?? 0
  return [s.wins[me] ?? 0, s.wins[me === 0 ? 1 : 0] ?? 0]
})
</script>

<template>
  <span v-if="series">
    {{
      series.duel
        ? t('game.seriesDuel', { a: score[0], b: score[1], best: series.best_of })
        : t('game.series', { n: series.game, a: score[0], b: score[1], best: series.best_of })
    }}
  </span>
  <span v-else>{{ t('game.round', { n: view.round }) }}</span>
</template>
