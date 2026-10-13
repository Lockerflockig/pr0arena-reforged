<script setup lang="ts">
import type { GameView } from '../protocol'
import { t } from '../i18n'

defineProps<{ view: GameView }>()
</script>

<template>
  <span>{{ t('game.round', { n: view.round }) }}</span>
</template>
