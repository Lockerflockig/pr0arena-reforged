<script setup lang="ts">
// Einstellungen werden als Entwurf bearbeitet: „Übernehmen“ speichert, „Verwerfen“
// (oder Esc / Klick daneben) stellt den alten Stand wieder her. Lautstärken wirken
// während des Einstellens vorläufig, damit man sie hört.
import { onUnmounted, reactive, watch } from 'vue'
import type { BattleDisplay } from '../stores/settings'
import { useSettingsStore } from '../stores/settings'
import { useSessionStore } from '../stores/session'
import { nextTrack, playSfx, setVolumes } from '../utils/audio'

const settings = useSettingsStore()
const session = useSessionStore()

const displays: { id: BattleDisplay; label: string }[] = [
  { id: 'auto', label: 'Automatisch' },
  { id: 'panel', label: 'Panel' },
  { id: 'banner', label: 'Leiste' },
]

const current = () => ({
  battleDisplay: settings.battleDisplay,
  sfxVolume: settings.sfxVolume,
  musicVolume: settings.musicVolume,
  sfxOn: settings.sfxOn,
  musicOn: settings.musicOn,
  fx: settings.fx,
  statOverlay: settings.statOverlay,
})
const draft = reactive(current())

// Beim Öffnen: Entwurf = aktueller Stand
watch(
  () => settings.open,
  (open) => {
    if (open) Object.assign(draft, current())
  },
)

// Vorhören
watch(
  () => [draft.sfxVolume, draft.musicVolume, draft.sfxOn, draft.musicOn],
  () =>
    settings.open &&
    setVolumes(draft.sfxOn ? draft.sfxVolume : 0, draft.musicOn ? draft.musicVolume : 0),
)

const dirty = () => (Object.keys(draft) as (keyof typeof draft)[]).some((k) => draft[k] !== settings[k])

function apply() {
  Object.assign(settings, { ...draft })
  settings.open = false
}

function discard() {
  settings.applyVolumes()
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

        <div class="row" :class="{ muted: !draft.sfxOn }">
          <div class="label">
            <span>Effekte</span>
            <button
              class="chip toggle"
              :class="{ on: draft.sfxOn }"
              :aria-pressed="draft.sfxOn"
              @click="draft.sfxOn = !draft.sfxOn"
            >
              {{ draft.sfxOn ? 'An' : 'Aus' }}
            </button>
          </div>
          <label class="slider">
            <input
              v-model.number="draft.sfxVolume"
              type="range"
              min="0"
              max="1"
              step="0.05"
              aria-label="Lautstärke Effekte"
              :disabled="!draft.sfxOn"
              @change="playSfx('select')"
            />
            <span class="num">{{ pct(draft.sfxVolume) }}</span>
          </label>
        </div>

        <div class="row" :class="{ muted: !draft.musicOn }">
          <div class="label">
            <span>Musik</span>
            <button
              class="chip toggle"
              :class="{ on: draft.musicOn }"
              :aria-pressed="draft.musicOn"
              @click="draft.musicOn = !draft.musicOn"
            >
              {{ draft.musicOn ? 'An' : 'Aus' }}
            </button>
          </div>
          <label class="slider">
            <input
              v-model.number="draft.musicVolume"
              type="range"
              min="0"
              max="1"
              step="0.05"
              aria-label="Lautstärke Musik"
              :disabled="!draft.musicOn"
            />
            <span class="num">{{ pct(draft.musicVolume) }}</span>
          </label>
        </div>
        <button class="ghost next" :disabled="!draft.musicOn || draft.musicVolume <= 0" @click="nextTrack()">
          ⏭ Nächster Titel
        </button>

        <div class="row">
          <div class="label">
            <span>Animationen <span class="muted">(Test)</span></span>
            <button class="chip toggle" :class="{ on: draft.fx }" :aria-pressed="draft.fx" @click="draft.fx = !draft.fx">
              {{ draft.fx ? 'An' : 'Aus' }}
            </button>
          </div>
        </div>

        <div v-if="session.feature('stat_overlay')" class="row">
          <div class="label">
            <span>Aktuelle Kartenwerte anzeigen <span class="muted">(Test)</span></span>
            <button
              class="chip toggle"
              :class="{ on: draft.statOverlay }"
              :aria-pressed="draft.statOverlay"
              @click="draft.statOverlay = !draft.statOverlay"
            >
              {{ draft.statOverlay ? 'An' : 'Aus' }}
            </button>
          </div>
        </div>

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
  align-items: center;
}
.toggle {
  min-width: 52px;
  padding: 4px 10px;
}
.slider {
  display: flex;
  align-items: center;
  gap: 10px;
}
.slider input {
  flex: 1;
}
.slider .num {
  min-width: 3.2em;
  text-align: right;
}
.row.muted .slider {
  opacity: 0.4;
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
