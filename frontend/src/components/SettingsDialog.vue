<script setup lang="ts">
// Einstellungen werden als Entwurf bearbeitet: „Übernehmen“ speichert, „Verwerfen“
// (oder Esc / Klick daneben) stellt den alten Stand wieder her. Lautstärken wirken
// während des Einstellens vorläufig, damit man sie hört.
// Als Dialog (⚙) nur das Nötigste; `inline` im Profil alles.
import { computed, onMounted, onUnmounted, reactive, watch } from 'vue'
import type { BattleDisplay } from '../stores/settings'
import { useSettingsStore } from '../stores/settings'
import { useSessionStore } from '../stores/session'
import { nextTrack, playSfx, setVolumes } from '../utils/audio'
import { LOCALES, locale, setLocale, t, type Key } from '../i18n'
import { vFocusTrap } from '../utils/focusTrap'
import { send } from '../services/connection'
import { useBackButton } from '../utils/backButton'
import { useLobbyStore } from '../stores/lobby'
import { useGameStore } from '../stores/game'

const props = defineProps<{ inline?: boolean }>()
const settings = useSettingsStore()
const session = useSessionStore()
const lobby = useLobbyStore()
const game = useGameStore()
/** Sichtbar: im Profil immer, sonst als Dialog */
const shown = computed(() => props.inline || settings.open)
/** Kurzfassung im Dialog: Ton, Rundenergebnis, Emotes */
const full = computed(() => !!props.inline)

const displays: { id: BattleDisplay; label: Key }[] = [
  { id: 'auto', label: 'settings.displayAuto' },
  { id: 'panel', label: 'settings.displayPanel' },
  { id: 'banner', label: 'settings.displayBanner' },
]

const current = () => ({
  battleDisplay: settings.battleDisplay,
  sfxVolume: settings.sfxVolume,
  musicVolume: settings.musicVolume,
  sfxOn: settings.sfxOn,
  musicOn: settings.musicOn,
  fx: settings.fx,
  statOverlay: settings.statOverlay,
  emotes: settings.emotes,
})
const draft = reactive(current())
/** Konto-Einstellung (Server), getrennt von den Geräte-Einstellungen */
const account = reactive({ hideHand: false })

// Beim Öffnen: Entwurf = aktueller Stand
function reset() {
  Object.assign(draft, current())
  account.hideHand = session.prefs.hide_hand_from_spectators
}
watch(
  () => settings.open,
  (open) => open && !props.inline && reset(),
)
onMounted(() => props.inline && reset())

// Vorhören
watch(
  () => [draft.sfxVolume, draft.musicVolume, draft.sfxOn, draft.musicOn],
  () =>
    shown.value &&
    setVolumes(draft.sfxOn ? draft.sfxVolume : 0, draft.musicOn ? draft.musicVolume : 0),
)

const accountDirty = () => !!session.user && account.hideHand !== session.prefs.hide_hand_from_spectators
const dirty = () => accountDirty() || (Object.keys(draft) as (keyof typeof draft)[]).some((k) => draft[k] !== settings[k])

function apply() {
  Object.assign(settings, { ...draft })
  if (accountDirty()) send({ type: 'set_prefs', prefs: { ...session.prefs, hide_hand_from_spectators: account.hideHand } })
  if (props.inline) session.notify(t('settings.saved'))
  else settings.open = false
}

/** Aus dem Dialog ins Profil (dort alle Einstellungen) */
function toProfile() {
  discard()
  lobby.page = 'profile'
}

// Zurück-Taste = Verwerfen (wie Esc) – nur als Dialog
useBackButton(
  () => settings.open && !props.inline,
  () => {
    discard()
    return true
  },
)

function discard() {
  settings.applyVolumes()
  if (props.inline) reset()
  else settings.open = false
}

function onKey(e: KeyboardEvent) {
  if (!props.inline && settings.open && e.key === 'Escape') discard()
}
window.addEventListener('keydown', onKey)
onUnmounted(() => window.removeEventListener('keydown', onKey))

const pct = (v: number) => `${Math.round(v * 100)}%`
</script>

<template>
  <div v-if="shown" :class="inline ? 'inline' : 'modal pop-in'" @click.self="!inline && discard()">
      <div
        v-focus-trap="!inline"
        :class="inline ? 'form' : 'box panel'"
        :role="inline ? undefined : 'dialog'"
        :aria-modal="inline ? undefined : 'true'"
        :aria-label="t('common.settings')"
      >
        <h2 v-if="!inline">{{ t('common.settings') }}</h2>

        <div v-if="full" class="row">
          <span class="label">{{ t('common.language') }}</span>
          <div class="seg">
            <button
              v-for="l in LOCALES"
              :key="l.id"
              class="chip"
              :class="{ on: locale === l.id }"
              :aria-pressed="locale === l.id"
              @click="setLocale(l.id)"
            >
              {{ l.label }}
            </button>
          </div>
        </div>

        <div class="row">
          <span class="label">{{ t('settings.battleDisplay') }}</span>
          <div class="seg">
            <button
              v-for="d in displays"
              :key="d.id"
              class="chip"
              :class="{ on: draft.battleDisplay === d.id }"
              @click="draft.battleDisplay = d.id"
            >
              {{ t(d.label) }}
            </button>
          </div>
        </div>

        <div class="row" :class="{ muted: !draft.sfxOn }">
          <div class="label">
            <span>{{ t('settings.sfx') }}</span>
            <button
              class="chip toggle"
              :class="{ on: draft.sfxOn }"
              :aria-pressed="draft.sfxOn"
              @click="draft.sfxOn = !draft.sfxOn"
            >
              {{ draft.sfxOn ? t('common.on') : t('common.off') }}
            </button>
          </div>
          <label class="slider">
            <input
              v-model.number="draft.sfxVolume"
              type="range"
              min="0"
              max="1"
              step="0.05"
              :aria-label="t('settings.sfxVolume')"
              :disabled="!draft.sfxOn"
              @change="playSfx('select')"
            />
            <span class="num">{{ pct(draft.sfxVolume) }}</span>
          </label>
        </div>

        <div class="row" :class="{ muted: !draft.musicOn }">
          <div class="label">
            <span>{{ t('settings.music') }}</span>
            <button
              class="chip toggle"
              :class="{ on: draft.musicOn }"
              :aria-pressed="draft.musicOn"
              @click="draft.musicOn = !draft.musicOn"
            >
              {{ draft.musicOn ? t('common.on') : t('common.off') }}
            </button>
          </div>
          <label class="slider">
            <input
              v-model.number="draft.musicVolume"
              type="range"
              min="0"
              max="1"
              step="0.05"
              :aria-label="t('settings.musicVolume')"
              :disabled="!draft.musicOn"
            />
            <span class="num">{{ pct(draft.musicVolume) }}</span>
          </label>
        </div>
        <button class="ghost next" :disabled="!draft.musicOn || draft.musicVolume <= 0" @click="nextTrack()">
          {{ t('settings.nextTrack') }}
        </button>

        <div v-if="full" class="row">
          <div class="label">
            <span>{{ t('settings.animations') }} <span class="muted">{{ t('common.test') }}</span></span>
            <button class="chip toggle" :class="{ on: draft.fx }" :aria-pressed="draft.fx" @click="draft.fx = !draft.fx">
              {{ draft.fx ? t('common.on') : t('common.off') }}
            </button>
          </div>
        </div>

        <div v-if="full && session.feature('stat_overlay')" class="row">
          <div class="label">
            <span>{{ t('settings.statOverlay') }} <span class="muted">{{ t('common.test') }}</span></span>
            <button
              class="chip toggle"
              :class="{ on: draft.statOverlay }"
              :aria-pressed="draft.statOverlay"
              @click="draft.statOverlay = !draft.statOverlay"
            >
              {{ draft.statOverlay ? t('common.on') : t('common.off') }}
            </button>
          </div>
        </div>

        <div class="row">
          <div class="label">
            <span>{{ t('settings.emotes') }}</span>
            <button class="chip toggle" :class="{ on: draft.emotes }" :aria-pressed="draft.emotes" @click="draft.emotes = !draft.emotes">
              {{ draft.emotes ? t('common.on') : t('common.off') }}
            </button>
          </div>
        </div>

        <!-- Konto: gilt auf allen Geräten, gespeichert auf dem Server -->
        <div v-if="full && session.user" class="row">
          <div class="label">
            <span>{{ t('settings.hideHand') }}</span>
            <button
              class="chip toggle"
              :class="{ on: account.hideHand }"
              :aria-pressed="account.hideHand"
              @click="account.hideHand = !account.hideHand"
            >
              {{ account.hideHand ? t('common.on') : t('common.off') }}
            </button>
          </div>
          <p class="muted note">{{ t('settings.accountNote') }}</p>
        </div>

        <!-- Tastenkürzel (siehe GameView.vue `onKey`); auf reinen Touch-Geräten ausgeblendet -->
        <details v-if="full" class="keys">
          <summary>{{ t('settings.shortcuts') }}</summary>
          <dl>
            <dt><kbd>1</kbd>–<kbd>9</kbd></dt>
            <dd>{{ t('settings.keyStat') }}</dd>
            <dt><kbd>Enter</kbd></dt>
            <dd>{{ t('settings.keyEnter') }}</dd>
            <dt><kbd>Esc</kbd></dt>
            <dd>{{ t('settings.keyEsc') }}</dd>
          </dl>
        </details>

        <p class="muted note">{{ t('settings.deviceNote') }}</p>
        <button v-if="!inline && !game.current" class="ghost more" @click="toProfile">{{ t('settings.more') }}</button>
        <div class="buttons">
          <button class="ghost" @click="discard">{{ t('settings.discard') }}</button>
          <button class="primary" :disabled="!dirty()" @click="apply">{{ t('settings.apply') }}</button>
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
.keys summary {
  cursor: pointer;
  color: var(--muted);
  font-size: 0.85rem;
}
.keys dl {
  display: grid;
  grid-template-columns: auto 1fr;
  gap: 6px 12px;
  margin: 10px 0 0;
  font-size: 0.82rem;
}
.keys dd {
  margin: 0;
  color: var(--muted);
}
kbd {
  display: inline-block;
  min-width: 1.4em;
  padding: 0 5px;
  border: 1px solid rgba(255, 255, 255, 0.2);
  border-radius: 4px;
  font: inherit;
  font-size: 0.75rem;
  text-align: center;
}
@media (hover: none) and (pointer: coarse) {
  .keys {
    display: none;
  }
}
.buttons {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
}
.form {
  display: flex;
  flex-direction: column;
  gap: 18px;
  max-width: 420px;
}
.more {
  align-self: flex-start;
}
</style>
