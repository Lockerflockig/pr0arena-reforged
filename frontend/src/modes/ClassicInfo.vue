<script setup lang="ts">
import { computed } from 'vue'
import type { GameView } from '../protocol'

const props = defineProps<{ view: GameView }>()
const target = computed(() => Number(props.view.extra.max_score ?? 0))
</script>

<template>
  <span>Runde {{ view.round }} · Ziel: {{ target }} Punkte</span>
</template>
