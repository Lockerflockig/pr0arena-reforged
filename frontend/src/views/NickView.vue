<script setup lang="ts">
// Eigenes Konto ohne Anzeigenamen: vor der Lobby einen wählen. Andere sehen nur ihn, nie den Anmeldenamen.
import { computed, ref } from 'vue'
import { useSessionStore } from '../stores/session'
import { chooseNick, logout } from '../services/connection'
import { t } from '../i18n'

const session = useSessionStore()
const nick = ref('')
/** Gleiche Regeln wie beim Server: 3–24 Zeichen, Buchstaben, Ziffern, _ - . */
const valid = computed(() => /^[\p{L}\p{N}_.-]{3,24}$/u.test(nick.value.trim()))
function submit() {
  if (valid.value && !session.nickBusy) chooseNick(nick.value.trim())
}
</script>

<template>
  <main class="center">
    <form class="box form" @submit.prevent="submit">
      <h1>{{ t('nick.title') }}</h1>
      <p class="muted">{{ t('nick.intro') }}</p>
      <label>
        <span>{{ t('nick.label') }}</span>
        <input v-model="nick" maxlength="24" autocomplete="nickname" required autofocus />
      </label>
      <p v-if="session.nickError" class="error" role="alert">{{ session.nickError }}</p>
      <p class="muted small">{{ t('nick.rules') }}</p>
      <button class="primary" :disabled="!valid || session.nickBusy">{{ t('nick.save') }}</button>
      <button type="button" class="ghost muted small" @click="logout">{{ t('nick.logout') }}</button>
    </form>
  </main>
</template>

<style scoped>
.center {
  min-height: 100vh;
  display: grid;
  place-items: center;
  padding: 16px;
}
.box {
  display: flex;
  flex-direction: column;
  gap: 12px;
  width: min(340px, 90vw);
  padding: 22px;
  background: var(--panel-bg);
  border: 1px solid var(--line);
}
h1 {
  font-size: 1.4rem;
}
.form label {
  display: flex;
  flex-direction: column;
  gap: 4px;
  font-size: 0.85rem;
}
.form input {
  width: 100%;
}
.error {
  color: var(--bad);
}
.small {
  font-size: 0.8rem;
}
</style>
