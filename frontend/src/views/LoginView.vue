<script setup lang="ts">
import { computed } from 'vue'
import { useSessionStore } from '../stores/session'
import { loginUrl } from '../runtimeConfig'

const session = useSessionStore()
const replaced = computed(() => session.status === 'replaced')

function reload() {
  window.location.reload()
}
</script>

<template>
  <main class="center">
    <div class="box">
      <h1>pr0game Arena</h1>
      <template v-if="replaced">
        <p>Du hast die Arena in einem anderen Tab oder Gerät geöffnet.</p>
        <button class="primary" @click="reload">Hier weiterspielen</button>
      </template>
      <template v-else>
        <p v-if="session.loginError" class="error">{{ session.loginError }}</p>
        <p>Melde dich über pr0data an, um zu spielen.</p>
        <a class="primary button" :href="loginUrl">Anmelden</a>
      </template>
    </div>
  </main>
</template>

<style scoped>
.center {
  min-height: 100vh;
  display: grid;
  place-items: center;
}
.box {
  background: rgba(10, 10, 21, 0.85);
  border: 1px solid #333348;
  border-radius: 16px;
  padding: 40px 48px;
  text-align: center;
  display: flex;
  flex-direction: column;
  gap: 16px;
  max-width: 420px;
}
.error {
  color: #ff6b6b;
}
</style>
