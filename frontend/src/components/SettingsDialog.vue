<script setup lang="ts">
import type { BattleDisplay } from '../stores/settings'
import { useSettingsStore } from '../stores/settings'
import { nextTrack, playSfx } from '../utils/audio'

const settings = useSettingsStore()

const displays: { id: BattleDisplay; label: string }[] = [
  { id: 'auto', label: 'Automatisch' },
  { id: 'panel', label: 'Panel' },
  { id: 'banner', label: 'Leiste' },
]

const pct = (v: number) => `${Math.round(v * 100)}%`
</script>

<template>
  <Transition name="fade" :duration="140">
    <div v-if="settings.open" class="modal" @click.self="settings.open = false">
      <div class="box panel" role="dialog" aria-label="Einstellungen">
        <h2>Einstellungen</h2>

        <div class="row">
          <span class="label">Rundenergebnis</span>
          <div class="seg">
            <button
              v-for="d in displays"
              :key="d.id"
              class="chip"
              :class="{ on: settings.battleDisplay === d.id }"
              @click="settings.battleDisplay = d.id"
            >
              {{ d.label }}
            </button>
          </div>
        </div>

        <label class="row">
          <span class="label">Effekte <span class="num">{{ pct(settings.sfxVolume) }}</span></span>
          <input
            v-model.number="settings.sfxVolume"
            type="range"
            min="0"
            max="1"
            step="0.05"
            @change="playSfx('select')"
          />
        </label>

        <label class="row">
          <span class="label">Musik <span class="num">{{ pct(settings.musicVolume) }}</span></span>
          <input v-model.number="settings.musicVolume" type="range" min="0" max="1" step="0.05" />
        </label>
        <button class="ghost next" :disabled="settings.musicVolume <= 0" @click="nextTrack()">⏭ Nächster Titel</button>

        <p class="muted note">Gilt für dieses Gerät.</p>
        <button class="primary" @click="settings.open = false">Fertig</button>
      </div>
    </div>
  </Transition>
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
.fade-enter-active,
.fade-leave-active {
  transition: opacity 140ms var(--ease);
}
.fade-enter-from,
.fade-leave-to {
  opacity: 0;
}
</style>
