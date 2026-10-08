<script setup lang="ts">
import { computed } from 'vue'
import type { GameView } from '../protocol'

const props = defineProps<{ view: GameView }>()
const pot = computed(() => Number(props.view.extra.pot ?? 0))
const maxRounds = computed(() => Number(props.view.extra.max_rounds ?? 0))
</script>

<template>
  <span>
    Runde {{ Math.min(view.round, maxRounds) }} / {{ maxRounds }}
    <template v-if="pot > 0"> · Mittelstapel: {{ pot }} Karten</template>
  </span>
</template>
