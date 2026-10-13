<script setup lang="ts">
import { computed } from 'vue'
import { useSessionStore } from '../stores/session'
import { loginUrl } from '../runtimeConfig'
import { LOCALES, locale, setLocale, t } from '../i18n'

const session = useSessionStore()
const replaced = computed(() => session.status === 'replaced')
const reload = () => window.location.reload()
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
        <p v-if="session.loginError" class="error">{{ session.loginError }}</p>
        <a class="primary button" :href="loginUrl">{{ t('login.login') }}</a>
        <p class="muted small">{{ t('login.via') }}</p>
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
