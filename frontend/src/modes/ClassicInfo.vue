<script setup lang="ts">
import type { GameView } from '../protocol'

defineProps<{ view: GameView }>()
</script>

<template>
  <span>Runde {{ view.round }}</span>
</template>
