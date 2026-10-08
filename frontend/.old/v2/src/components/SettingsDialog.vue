<script setup lang="ts">
import type { BattleDisplay } from '../stores/settings'
import { useSettingsStore } from '../stores/settings'

const settings = useSettingsStore()

const displays: { id: BattleDisplay; label: string; hint: string }[] = [
  { id: 'auto', label: 'Automatisch', hint: 'Panel auf breiten Bildschirmen, sonst kurze Leiste' },
  { id: 'panel', label: 'Panel', hint: 'Letzte Runde + Verlauf immer am rechten Rand' },
  { id: 'banner', label: 'Kurze Leiste', hint: 'Nur kurz oben einblenden' },
]
</script>

<template>
  <div v-if="settings.open" class="modal" @click.self="settings.open = false">
    <div class="box">
      <h3>Einstellungen</h3>

      <fieldset>
        <legend>Rundenergebnis anzeigen</legend>
        <label v-for="d in displays" :key="d.id" class="option">
          <input v-model="settings.battleDisplay" type="radio" name="battleDisplay" :value="d.id" />
          <span>
            <strong>{{ d.label }}</strong>
            <small>{{ d.hint }}</small>
          </span>
        </label>
      </fieldset>

      <label class="option">
        <input v-model="settings.sound" type="checkbox" />
        <span><strong>Sounds</strong></span>
      </label>

      <button class="primary" @click="settings.open = false">Fertig</button>
    </div>
  </div>
</template>

<style scoped>
.modal {
  position: fixed;
  inset: 0;
  background: rgba(0, 0, 0, 0.6);
  display: grid;
  place-items: center;
  z-index: 60;
}
.box {
  background: #12121f;
  border: 1px solid #333348;
  border-radius: 14px;
  padding: 20px 24px;
  min-width: min(380px, 92vw);
  display: flex;
  flex-direction: column;
  gap: 14px;
}
fieldset {
  border: 0;
  display: flex;
  flex-direction: column;
  gap: 8px;
}
legend {
  color: var(--muted);
  font-size: 0.85rem;
  margin-bottom: 6px;
}
.option {
  display: flex;
  gap: 10px;
  align-items: flex-start;
  cursor: pointer;
}
.option span {
  display: flex;
  flex-direction: column;
}
.option small {
  color: var(--muted);
}
input {
  margin-top: 4px;
  accent-color: var(--accent);
}
</style>
