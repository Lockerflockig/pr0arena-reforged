<script setup lang="ts">
import { computed } from 'vue'
import type { GameView } from '../protocol'
import { t } from '../i18n'

const props = defineProps<{ view: GameView }>()
const pot = computed(() => Number(props.view.extra.pot ?? 0))
const maxRounds = computed(() => Number(props.view.extra.max_rounds ?? 0))
</script>

<template>
  <span>
    {{ t('game.roundOf', { n: Math.min(view.round, maxRounds), max: maxRounds }) }}
    <template v-if="pot > 0"> · {{ t('game.pot', { n: pot }) }}</template>
  </span>
</template>
