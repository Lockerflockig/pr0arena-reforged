<script setup lang="ts">
// Einstellungen werden als Entwurf bearbeitet: „Übernehmen“ speichert, „Verwerfen“
// (oder Esc / Klick daneben) stellt den alten Stand wieder her. Lautstärken wirken
// während des Einstellens vorläufig, damit man sie hört.
import { onUnmounted, reactive, watch } from 'vue'
import type { BattleDisplay } from '../stores/settings'
import { useSettingsStore } from '../stores/settings'
import { nextTrack, playSfx, setVolumes } from '../utils/audio'

const settings = useSettingsStore()

const displays: { id: BattleDisplay; label: string }[] = [
  { id: 'auto', label: 'Automatisch' },
  { id: 'panel', label: 'Panel' },
  { id: 'banner', label: 'Leiste' },
]

const draft = reactive({ battleDisplay: settings.battleDisplay, sfxVolume: settings.sfxVolume, musicVolume: settings.musicVolume })

// Beim Öffnen: Entwurf = aktueller Stand
watch(
  () => settings.open,
  (open) => {
    if (open) Object.assign(draft, { battleDisplay: settings.battleDisplay, sfxVolume: settings.sfxVolume, musicVolume: settings.musicVolume })
  },
)

// Vorhören
watch(
  () => [draft.sfxVolume, draft.musicVolume],
  () => settings.open && setVolumes(draft.sfxVolume, draft.musicVolume),
)

const dirty = () =>
  draft.battleDisplay !== settings.battleDisplay ||
  draft.sfxVolume !== settings.sfxVolume ||
  draft.musicVolume !== settings.musicVolume

function apply() {
  settings.battleDisplay = draft.battleDisplay
  settings.sfxVolume = draft.sfxVolume
  settings.musicVolume = draft.musicVolume
  settings.open = false
}

function discard() {
  setVolumes(settings.sfxVolume, settings.musicVolume)
  settings.open = false
}

function onKey(e: KeyboardEvent) {
  if (settings.open && e.key === 'Escape') discard()
}
window.addEventListener('keydown', onKey)
onUnmounted(() => window.removeEventListener('keydown', onKey))

const pct = (v: number) => `${Math.round(v * 100)}%`
</script>

<template>
  <div v-if="settings.open" class="modal pop-in" @click.self="discard">
      <div class="box panel" role="dialog" aria-label="Einstellungen">
        <h2>Einstellungen</h2>

        <div class="row">
          <span class="label">Rundenergebnis</span>
          <div class="seg">
            <button
              v-for="d in displays"
              :key="d.id"
              class="chip"
              :class="{ on: draft.battleDisplay === d.id }"
              @click="draft.battleDisplay = d.id"
            >
              {{ d.label }}
            </button>
          </div>
        </div>

        <label class="row">
          <span class="label">Effekte <span class="num">{{ pct(draft.sfxVolume) }}</span></span>
          <input
            v-model.number="draft.sfxVolume"
            type="range"
            min="0"
            max="1"
            step="0.05"
            @change="playSfx('select')"
          />
        </label>

        <label class="row">
          <span class="label">Musik <span class="num">{{ pct(draft.musicVolume) }}</span></span>
          <input v-model.number="draft.musicVolume" type="range" min="0" max="1" step="0.05" />
        </label>
        <button class="ghost next" :disabled="draft.musicVolume <= 0" @click="nextTrack()">⏭ Nächster Titel</button>

        <p class="muted note">Gilt für dieses Gerät.</p>
        <div class="buttons">
          <button class="ghost" @click="discard">Verwerfen</button>
          <button class="primary" :disabled="!dirty()" @click="apply">Übernehmen</button>
        </div>
      </div>
  </div>
</template>

<style scoped>
.modal {
  position: fixed;
  inset: 0;
  z-index: 60;
  background: rgba(2, 3, 8, 0.6);
  backdrop-filter: blur(3px);
  display: grid;
  place-items: center;
}
.box {
  width: min(380px, 92vw);
  padding: 22px;
  display: flex;
  flex-direction: column;
  gap: 18px;
  background: rgba(10, 12, 22, 0.97);
}
h2 {
  font-size: 1.1rem;
  font-weight: 600;
}
.row {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.row .label {
  display: flex;
  justify-content: space-between;
}
.seg {
  display: flex;
  gap: 6px;
}
input[type='range'] {
  padding: 0;
  border: 0;
  background: none;
  accent-color: var(--accent);
}
.next {
  align-self: flex-start;
  margin-top: -8px;
}
.note {
  font-size: 0.78rem;
}
.buttons {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
</style>
