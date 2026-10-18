<script setup lang="ts">
// Einblendung beim Titelwechsel: „♪ Titel · Künstler“, gleitet unten links herein und nach ein paar
// Sekunden wieder hinaus. Antippen öffnet die Playlist. Nur für Titel mit Nennung.
import { onUnmounted, ref, watch } from 'vue'
import { nowPlaying } from '../utils/audio'
import { useLobbyStore } from '../stores/lobby'
import { t } from '../i18n'

/** So lange bleibt die Einblendung stehen */
const SHOW_MS = 6000

const lobby = useLobbyStore()
const shown = ref<{ title: string; artist?: string } | null>(null)
let timer: ReturnType<typeof setTimeout> | null = null

watch(
  () => nowPlaying.value?.key,
  () => {
    const info = nowPlaying.value?.info
    if (!info?.title) return
    shown.value = { title: info.title, artist: info.artist }
    if (timer) clearTimeout(timer)
    timer = setTimeout(() => (shown.value = null), SHOW_MS)
  },
)
onUnmounted(() => {
  if (timer) clearTimeout(timer)
})

function open() {
  shown.value = null
  lobby.playlistOpen = true
}
</script>

<template>
  <Transition name="slide">
    <button v-if="shown" class="now-playing panel" :title="t('music.open')" @click="open">
      <span class="note" aria-hidden="true">♪</span>
      <span class="text">
        <span class="title">{{ shown.title }}</span>
        <span v-if="shown.artist" class="artist muted">{{ shown.artist }}</span>
      </span>
    </button>
  </Transition>
</template>

<style scoped>
.now-playing {
  position: fixed;
  left: 16px;
  bottom: 16px;
  z-index: 60;
  display: flex;
  align-items: center;
  gap: 10px;
  max-width: min(360px, calc(100vw - 32px));
  padding: 8px 14px 8px 10px;
  border-radius: 10px;
  background: rgba(10, 12, 22, 0.92);
  text-align: left;
  font-size: 0.85rem;
  cursor: pointer;
}
.note {
  color: var(--accent);
  font-size: 1.2rem;
}
.text {
  display: flex;
  flex-direction: column;
  min-width: 0;
}
.title,
.artist {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.title {
  font-weight: 600;
}
.artist {
  font-size: 0.78rem;
}
.slide-enter-active,
.slide-leave-active {
  transition:
    transform 0.45s cubic-bezier(0.2, 0.8, 0.2, 1),
    opacity 0.45s;
}
.slide-enter-from,
.slide-leave-to {
  transform: translateX(-120%);
  opacity: 0;
}
@media (prefers-reduced-motion: reduce) {
  .slide-enter-active,
  .slide-leave-active {
    transition: opacity 0.2s;
  }
  .slide-enter-from,
  .slide-leave-to {
    transform: none;
  }
}
</style>
