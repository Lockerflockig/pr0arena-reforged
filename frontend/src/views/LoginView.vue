<script lang="ts">
import { ref } from 'vue'

// Bleibt über das Neuladen der Ansicht erhalten (beim Anmelden verschwindet sie kurz; nach einem Fehler
// sollen Name und Modus noch da sein)
const mode = ref<'login' | 'register'>('login')
const name = ref('')
</script>

<script setup lang="ts">
import { computed, onMounted } from 'vue'
import { useSessionStore } from '../stores/session'
import { loginUrl, ownLogin } from '../runtimeConfig'
import { loginWithPassword } from '../services/connection'
import { useProfileStore } from '../stores/profile'
import { LOCALES, locale, setLocale, t } from '../i18n'

const session = useSessionStore()
const profile = useProfileStore()
// Neu geöffnet (z.B. nach dem Abmelden): „Anmelden“ – nur nach einem Fehler beim Erstellen bleibt der Reiter
onMounted(() => {
  if (!session.loginError) mode.value = 'login'
  void loadSwitches()
})

/** Schalter aus dem Dev-Panel: Registrieren und Anmelden erlaubt? (unbekannt = erlaubt) */
const switches = ref({ signups: true, logins: true })
async function loadSwitches() {
  try {
    const res = await fetch('/live/login.json', { cache: 'no-store' })
    if (res.ok) switches.value = { ...switches.value, ...((await res.json()) as Partial<typeof switches.value>) }
  } catch {
    // Server nicht erreichbar – die Anmeldung meldet das dann selbst
  }
  if (!switches.value.signups) mode.value = 'login'
}
const replaced = computed(() => session.status === 'replaced')
const reload = () => window.location.reload()

// Eigenes Konto: anmelden oder neu anlegen (Passwort nach einem Fehler leer)
const password = ref('')
const password2 = ref('')
/** Beim Erstellen: Wiederholung passt nicht (erst zeigen, wenn etwas drinsteht) */
const mismatch = computed(() => mode.value === 'register' && password2.value.length > 0 && password2.value !== password.value)
const MIN_PASSWORD = 8
const canSend = computed(
  () =>
    name.value.trim().length >= 3 &&
    (mode.value === 'register' ? password.value.length >= MIN_PASSWORD && password2.value === password.value : password.value.length > 0),
)
function submit() {
  if (canSend.value) loginWithPassword(mode.value, name.value.trim(), password.value)
}
</script>

<template>
  <main class="center">
    <div class="box">
      <div class="orbit" aria-hidden="true"><span /></div>
      <h1>pr0game <span class="accent">Arena</span></h1>
      <template v-if="replaced">
        <p class="muted">{{ t('login.replaced') }}</p>
        <button class="primary" @click="reload">{{ t('login.continueHere') }}</button>
      </template>
      <template v-else>
        <p v-if="session.loginError" class="error" role="alert">{{ session.loginError }}</p>
        <p v-if="!switches.logins" class="notice" role="status">{{ t('login.loginsOff') }}</p>
        <form v-if="ownLogin && switches.logins" class="form" @submit.prevent="submit">
          <div v-if="switches.signups" class="tabs" role="tablist">
            <button type="button" role="tab" class="chip" :class="{ on: mode === 'login' }" :aria-selected="mode === 'login'" @click="mode = 'login'">
              {{ t('login.login') }}
            </button>
            <button type="button" role="tab" class="chip" :class="{ on: mode === 'register' }" :aria-selected="mode === 'register'" @click="mode = 'register'">
              {{ t('login.register') }}
            </button>
          </div>
          <label>
            <span>{{ t('login.name') }}</span>
            <input v-model="name" autocomplete="username" maxlength="24" required />
          </label>
          <label>
            <span>{{ t('login.password') }}</span>
            <input
              v-model="password"
              type="password"
              :autocomplete="mode === 'register' ? 'new-password' : 'current-password'"
              maxlength="200"
              required
            />
          </label>
          <label v-if="mode === 'register'">
            <span>{{ t('login.repeatPassword') }}</span>
            <input v-model="password2" type="password" autocomplete="new-password" maxlength="200" required :aria-invalid="mismatch" />
          </label>
          <p v-if="mismatch" class="error small" role="alert">{{ t('profile.passwordMismatch') }}</p>
          <p v-if="mode === 'register'" class="muted small">{{ t('login.registerHint', { min: MIN_PASSWORD }) }}</p>
          <button class="primary" :disabled="!canSend">{{ mode === 'register' ? t('login.create') : t('login.login') }}</button>
        </form>
        <p v-if="ownLogin && switches.logins && !switches.signups" class="muted small">{{ t('login.signupsOff') }}</p>
        <template v-if="loginUrl && switches.logins">
          <p v-if="ownLogin" class="muted small">{{ t('login.or') }}</p>
          <a class="button" :class="{ primary: !ownLogin }" :href="loginUrl">{{ t('login.viaPr0data') }}</a>
        </template>
      </template>
      <div class="langs" role="group" :aria-label="t('common.language')">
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
      <button class="ghost muted small" @click="profile.privacyOpen = true">{{ t('common.privacy') }}</button>
    </div>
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
  align-items: center;
  gap: 14px;
  text-align: center;
  max-width: 380px;
}
h1 {
  font-size: 2rem;
}
.accent {
  color: var(--accent);
}
.button {
  padding: 12px 40px;
  font-size: 1.05rem;
}
.error {
  color: var(--bad);
}
.notice {
  padding: 10px 14px;
  border: 1px solid var(--line-strong);
  background: var(--surface);
}
.form {
  display: flex;
  flex-direction: column;
  gap: 10px;
  width: min(300px, 86vw);
  text-align: left;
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
.tabs {
  display: flex;
  gap: 8px;
  justify-content: center;
}
.small {
  font-size: 0.8rem;
}
.langs {
  display: flex;
  gap: 6px;
  margin-top: 10px;
}
.orbit {
  width: 72px;
  height: 72px;
  border-radius: 50%;
  border: 1px solid var(--line-strong);
  position: relative;
  animation: spin 6s linear infinite;
  margin-bottom: 6px;
}
.orbit::before {
  content: '';
  position: absolute;
  inset: 24px;
  border-radius: 50%;
  background: radial-gradient(circle, var(--accent), transparent 70%);
}
.orbit span {
  position: absolute;
  top: -4px;
  left: 50%;
  width: 8px;
  height: 8px;
  margin-left: -4px;
  border-radius: 50%;
  background: var(--ability);
  box-shadow: 0 0 10px var(--ability);
}
@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
