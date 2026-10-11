<script setup lang="ts">
// Große Kartenansicht beim Halten auf dem Touchscreen (siehe utils/cardPreview.ts).
// Liegt über dem Brett, fängt keine Berührungen ab – der Finger wischt darunter weiter über die Hand.
import { computed } from 'vue'
import { preview } from '../utils/cardPreview'
import StatOverlay from './StatOverlay.vue'

const GAP = 12
const MARGIN = 8
const clamp = (v: number, min: number, max: number) => Math.max(min, Math.min(v, max))

const style = computed(() => {
  const p = preview.value
  if (!p) return {}
  const vw = window.innerWidth
  const vh = window.innerHeight
  // Kartenbilder ca. 2:3
  const w = Math.min(vw * 0.62, 300, (vh - 2 * MARGIN) / 1.5)
  const h = w * 1.5
  const left = clamp(p.rect.left + p.rect.width / 2 - w / 2, MARGIN, vw - w - MARGIN)
  const top =
    p.dir === 'up' ? p.rect.top - GAP - h : p.dir === 'down' ? p.rect.bottom + GAP : (vh - h) / 2
  return {
    left: `${left}px`,
    top: `${clamp(top, MARGIN, vh - h - MARGIN)}px`,
    width: `${w}px`,
  }
})
</script>

<template>
  <Teleport to="body">
    <Transition name="pop">
      <div v-if="preview" class="card-preview" :style="style" aria-hidden="true">
        <img :src="preview.card.image_url" alt="" draggable="false" />
        <StatOverlay :card="preview.card" />
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.card-preview {
  position: fixed;
  z-index: 1000;
  aspect-ratio: 2 / 3;
  pointer-events: none;
  border-radius: var(--card-radius);
  box-shadow:
    0 0 0 1px rgba(94, 231, 255, 0.25),
    0 24px 60px rgba(0, 0, 0, 0.75);
  transition:
    left 90ms var(--ease),
    top 90ms var(--ease);
}
img {
  width: 100%;
  height: 100%;
  object-fit: contain;
  border-radius: var(--card-radius);
  display: block;
}
.pop-enter-active {
  transition:
    opacity 120ms var(--ease),
    transform 120ms var(--ease);
}
.pop-leave-active {
  transition: opacity 80ms var(--ease);
}
.pop-enter-from {
  opacity: 0;
  transform: scale(0.9);
}
.pop-leave-to {
  opacity: 0;
}
</style>
