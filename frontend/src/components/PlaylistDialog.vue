<script setup lang="ts">
// Musik: beide Playlists mit Nennung der Künstler (Titel, Künstler, Link); der laufende Titel ist markiert.
// Geöffnet aus der Lobby, den Einstellungen und der Titel-Einblendung.
import { ref, watch } from 'vue'
import { useLobbyStore } from '../stores/lobby'
import { useSettingsStore } from '../stores/settings'
import { nowPlaying, playlistInfo, playTrack, type TrackInfo } from '../utils/audio'
import { vFocusTrap } from '../utils/focusTrap'
import { useBackButton } from '../utils/backButton'
import { t } from '../i18n'

const lobby = useLobbyStore()
const settings = useSettingsStore()

/** Titel wählen; ist die Musik aus, wird sie dabei eingeschaltet */
function pick(list: 'lobby' | 'game', i: number) {
  if (!settings.musicOn) {
    settings.musicOn = true
    settings.applyVolumes()
  }
  playTrack(list, i)
}
const lists = ref<{ lobby: TrackInfo[]; game: TrackInfo[] } | null>(null)

watch(
  () => lobby.playlistOpen,
  async (open) => {
    if (open) lists.value = await playlistInfo()
  },
)

const close = () => (lobby.playlistOpen = false)
useBackButton(
  () => lobby.playlistOpen,
  () => {
    close()
    return true
  },
)

const isPlaying = (list: 'lobby' | 'game', i: number) => nowPlaying.value?.list === list && nowPlaying.value.index === i
const host = (link: string) => {
  try {
    return new URL(link).hostname.replace(/^www\./, '')
  } catch {
    return link
  }
}
</script>

<template>
  <div v-if="lobby.playlistOpen" class="modal pop-in" @click.self="close" @keydown.esc="close">
    <div v-focus-trap class="box panel" role="dialog" aria-modal="true" :aria-label="t('music.title')">
      <div class="head">
        <h2>{{ t('music.title') }}</h2>
        <div class="head-actions">
          <button class="ghost mute" @click="settings.musicOn = !settings.musicOn">
            {{ settings.musicOn ? '🔊 ' + t('music.mute') : '🔇 ' + t('music.unmute') }}
          </button>
          <button class="ghost" :aria-label="t('common.close')" @click="close">✕</button>
        </div>
      </div>
      <p v-if="!lists" class="muted">{{ t('common.loading') }}</p>
      <div v-else class="lists">
        <section v-for="key in ['lobby', 'game'] as const" :key="key">
          <h3>{{ t(key === 'lobby' ? 'music.lobby' : 'music.game') }}</h3>
          <ol>
            <li v-for="(tr, i) in lists[key]" :key="i" :class="{ playing: isPlaying(key, i) }">
              <span class="note" aria-hidden="true">{{ isPlaying(key, i) ? '♪' : '' }}</span>
              <button v-if="nowPlaying?.list === key" class="what pick" :title="t('music.play')" @click="pick(key, i)">
                <span class="name">{{ tr.title || t('music.unknown') }}</span>
                <span v-if="tr.artist" class="muted"> · {{ tr.artist }}</span>
                <span v-if="isPlaying(key, i)" class="sr-only">{{ t('music.playing') }}</span>
              </button>
              <span v-else class="what">
                <span class="name">{{ tr.title || t('music.unknown') }}</span>
                <span v-if="tr.artist" class="muted"> · {{ tr.artist }}</span>
              </span>
              <a v-if="tr.link" :href="tr.link" target="_blank" rel="noopener noreferrer" class="link small">↗ {{ host(tr.link) }}</a>
            </li>
          </ol>
        </section>
        <p class="muted small">{{ t('music.thanks') }}</p>
      </div>
    </div>
  </div>
</template>

<style scoped>
.modal {
  position: fixed;
  inset: 0;
  z-index: 75;
  background: rgba(2, 3, 8, 0.6);
  backdrop-filter: blur(3px);
  display: grid;
  place-items: center;
}
.box {
  width: min(620px, 94vw);
  max-height: 88vh;
  padding: 22px;
  display: flex;
  flex-direction: column;
  gap: 12px;
  background: rgba(10, 12, 22, 0.97);
}
.head {
  display: flex;
  justify-content: space-between;
  align-items: center;
}
h2 {
  font-size: 1.1rem;
  font-weight: 600;
}
h3 {
  font-size: 0.8rem;
  text-transform: uppercase;
  letter-spacing: 0.08em;
  color: var(--muted);
  margin: 0 0 6px;
}
.lists {
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 16px;
}
ol {
  list-style: none;
  margin: 0;
  padding: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
}
li {
  display: grid;
  grid-template-columns: 16px 1fr auto;
  gap: 8px;
  align-items: baseline;
  padding: 6px 8px;
  border-radius: 6px;
}
li.playing {
  background: var(--accent-soft, rgba(94, 231, 255, 0.08));
}
li.playing .name,
.note {
  color: var(--accent);
}
.name {
  font-weight: 600;
}
.link {
  white-space: nowrap;
}
.head-actions {
  display: flex;
  align-items: center;
  gap: 4px;
}
.mute {
  white-space: nowrap;
}
.pick {
  all: unset;
  cursor: pointer;
}
.pick:hover .name,
.pick:focus-visible .name {
  color: var(--accent);
  text-decoration: underline;
}
.sr-only {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip: rect(0 0 0 0);
}
</style>
