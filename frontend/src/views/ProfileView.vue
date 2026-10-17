<script setup lang="ts">
// Profil: Statistik, Konto (Passwort, Abmelden, Datenschutz), alle Einstellungen, eigene Daten.
import { computed, onMounted, ref } from 'vue'
import { useSessionStore } from '../stores/session'
import { useLobbyStore } from '../stores/lobby'
import { useProfileStore } from '../stores/profile'
import { logout, send } from '../services/connection'
import { askConfirm } from '../utils/confirm'
import { useBackButton } from '../utils/backButton'
import SettingsDialog from '../components/SettingsDialog.vue'
import { t } from '../i18n'

const session = useSessionStore()
const lobby = useLobbyStore()
const profile = useProfileStore()

onMounted(() => send({ type: 'get_profile' }))

const back = () => (lobby.page = 'main')
useBackButton(
  () => true,
  () => {
    back()
    return true
  },
)

const p = computed(() => profile.data)
const stats = computed(() => {
  const d = p.value
  if (!d) return []
  return [
    { label: t('profile.games'), value: d.games },
    { label: t('profile.wins'), value: d.wins },
    { label: t('profile.winsHuman'), value: d.wins_vs_human },
    { label: t('profile.winsAi'), value: d.wins_vs_ai },
    { label: t('profile.bestStreak'), value: d.best_streak },
    { label: t('profile.rank'), value: d.rank ? `#${d.rank}` : '–' },
    { label: t('cardbacks.coins'), value: d.coins },
  ]
})

// Passwort ändern (nur eigene Konten)
const oldPw = ref('')
const newPw = ref('')
const newPw2 = ref('')
const MIN_PASSWORD = 8
/** Wiederholung passt nicht (erst zeigen, wenn etwas drinsteht) */
const mismatch = computed(() => newPw2.value.length > 0 && newPw2.value !== newPw.value)
const canChange = computed(
  () => oldPw.value.length > 0 && newPw.value.length >= MIN_PASSWORD && newPw2.value === newPw.value && !profile.busy,
)
function changePassword() {
  if (!canChange.value) return
  if (send({ type: 'change_password', old: oldPw.value, new: newPw.value })) {
    profile.busy = true
    oldPw.value = ''
    newPw.value = ''
    newPw2.value = ''
  }
}

function exportData(format: 'html' | 'json') {
  if (send({ type: 'get_my_data' })) profile.pendingExport = format
}

async function requestDeletion() {
  if (await askConfirm(t('profile.deleteConfirm'), { ok: t('profile.deleteRequest'), danger: true })) send({ type: 'request_deletion' })
}
</script>

<template>
  <div class="profile">
    <header>
      <h1>{{ t('profile.title') }}</h1>
      <button class="ghost" @click="back">{{ t('common.toLobby') }}</button>
    </header>

    <section class="who panel">
      <div class="avatar">
        <img v-if="session.user?.avatar" :src="session.user.avatar" alt="" />
        <span v-else>{{ session.user?.name.charAt(0).toUpperCase() }}</span>
      </div>
      <div>
        <div class="name">{{ session.user?.name }}</div>
        <div class="muted small">
          {{ p?.own_account ? t('profile.ownAccount') : t('profile.pr0dataAccount') }}
          <template v-if="p?.created_at"> · {{ t('profile.since', { date: p.created_at.slice(0, 10) }) }}</template>
        </div>
      </div>
    </section>

    <section class="panel">
      <h2>{{ t('profile.stats') }}</h2>
      <p v-if="!p" class="muted">{{ t('common.loading') }}</p>
      <dl v-else class="stats">
        <div v-for="s in stats" :key="s.label">
          <dt class="muted">{{ s.label }}</dt>
          <dd class="num">{{ s.value }}</dd>
        </div>
      </dl>
    </section>

    <section class="panel">
      <h2>{{ t('profile.account') }}</h2>
      <form v-if="p?.own_account" class="pw" @submit.prevent="changePassword">
        <label>
          <span>{{ t('profile.oldPassword') }}</span>
          <input v-model="oldPw" type="password" autocomplete="current-password" maxlength="200" />
        </label>
        <label>
          <span>{{ t('profile.newPassword') }}</span>
          <input v-model="newPw" type="password" autocomplete="new-password" maxlength="200" />
        </label>
        <label>
          <span>{{ t('profile.repeatPassword') }}</span>
          <input v-model="newPw2" type="password" autocomplete="new-password" maxlength="200" :aria-invalid="mismatch" />
        </label>
        <p v-if="mismatch" class="mismatch small" role="alert">{{ t('profile.passwordMismatch') }}</p>
        <button class="primary" :disabled="!canChange">{{ t('profile.changePassword') }}</button>
      </form>
      <div class="row">
        <button class="ghost" @click="profile.privacyOpen = true">{{ t('common.privacy') }}</button>
        <button class="ghost" @click="logout">{{ t('lobby.logout') }}</button>
      </div>
    </section>

    <section class="panel">
      <h2>{{ t('common.settings') }}</h2>
      <SettingsDialog inline />
    </section>

    <section class="panel">
      <h2>{{ t('profile.myData') }}</h2>
      <p class="muted small">{{ t('profile.myDataHint') }}</p>
      <div class="row">
        <button class="ghost" :disabled="!!profile.pendingExport" @click="exportData('html')">{{ t('profile.downloadReadable') }}</button>
        <button class="ghost" :disabled="!!profile.pendingExport" @click="exportData('json')">{{ t('profile.downloadJson') }}</button>
      </div>
      <button class="ghost danger" @click="requestDeletion">{{ t('profile.deleteRequest') }}</button>
    </section>
  </div>
</template>

<style scoped>
.profile {
  max-width: 720px;
  margin: 0 auto;
  padding: 24px 16px 48px;
  display: flex;
  flex-direction: column;
  gap: 16px;
}
header {
  display: flex;
  justify-content: space-between;
  align-items: center;
}
section {
  padding: 16px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}
h2 {
  font-size: 1rem;
  font-weight: 600;
}
.who {
  flex-direction: row;
  align-items: center;
  gap: 14px;
}
.avatar {
  width: 52px;
  height: 52px;
  border-radius: 50%;
  overflow: hidden;
  display: grid;
  place-items: center;
  background: var(--surface-2);
  font-size: 1.4rem;
}
.avatar img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}
.name {
  font-size: 1.2rem;
  font-weight: 600;
}
.small {
  font-size: 0.85rem;
}
.stats {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(130px, 1fr));
  gap: 12px;
  margin: 0;
}
.stats dt {
  font-size: 0.8rem;
}
.stats dd {
  margin: 2px 0 0;
  font-size: 1.3rem;
  font-weight: 600;
}
.pw {
  display: flex;
  flex-wrap: wrap;
  gap: 10px;
  align-items: flex-end;
}
.pw label {
  display: flex;
  flex-direction: column;
  gap: 4px;
  font-size: 0.85rem;
  flex: 1 1 180px;
}
.row {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}
.mismatch {
  flex-basis: 100%;
  margin: 0;
  color: var(--bad);
}
.danger {
  align-self: flex-start;
  color: var(--bad);
}
</style>
