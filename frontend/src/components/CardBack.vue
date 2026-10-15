<script setup lang="ts">
// Rückseite einer verdeckten Karte: Bild der gewählten Kartenrückseite des Spielers
// (fehlt → Standard). Lädt das Bild nicht, bleibt die gezeichnete Rückseite stehen.
import { ref, watch } from 'vue'
import { DEFAULT_CARD_BACK } from '../stores/cardbacks'

const props = defineProps<{ small?: boolean; image?: string | null }>()
const failed = ref(false)
watch(
  () => props.image,
  () => (failed.value = false),
)
</script>

<template>
  <div class="back" :class="{ small, drawn: failed }" aria-hidden="true">
    <img v-if="!failed" :src="image || DEFAULT_CARD_BACK" alt="" draggable="false" @error="failed = true" />
    <span v-else />
  </div>
</template>

<style scoped>
.back {
  --w: var(--card-back-w, 64px);
  width: var(--w);
  aspect-ratio: 2 / 3;
  display: grid;
  place-items: center;
  filter: drop-shadow(0 6px 10px rgba(0, 0, 0, 0.45));
}
.back img {
  width: 100%;
  height: 100%;
  object-fit: contain;
  user-select: none;
}
.back.drawn {
  border-radius: var(--card-radius);
  background:
    radial-gradient(circle at 30% 25%, rgba(94, 231, 255, 0.18), transparent 55%),
    radial-gradient(circle at 75% 80%, rgba(166, 139, 255, 0.2), transparent 55%),
    #0b0d16;
  box-shadow: 0 0 0 1px var(--line);
}
.back.small {
  --w: 44px;
}
span {
  width: 36%;
  aspect-ratio: 1;
  border-radius: 50%;
  border: 1px solid rgba(94, 231, 255, 0.4);
  box-shadow: inset 0 0 8px rgba(94, 231, 255, 0.25);
}
</style>
