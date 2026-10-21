<script setup lang="ts">
// Profil: Statistik, Konto (Passwort, Abmelden, Datenschutz), alle Einstellungen, eigene Daten.
import { computed, onMounted, ref } from 'vue'
import { useSessionStore } from '../stores/session'
import { useLobbyStore } from '../stores/lobby'
import { useProfileStore } from '../stores/profile'
import { useCardBackStore } from '../stores/cardbacks'
import { logout, send } from '../services/connection'
import { askConfirm } from '../utils/confirm'
import { useBackButton } from '../utils/backButton'
import SettingsDialog from '../components/SettingsDialog.vue'
import { AVATAR_MAX_FILE, isOwnAvatar, prepareAvatar } from '../utils/avatar'
import { localeTag, t } from '../i18n'

const session = useSessionStore()
const lobby = useLobbyStore()
const profile = useProfileStore()
const cardBacks = useCardBackStore()

onMounted(() => {
  send({ type: 'get_profile' })
  send({ type: 'get_card_backs' })
})

// ---------- Profilbild ----------
const avatarInput = ref<HTMLInputElement | null>(null)
const ownAvatar = computed(() => isOwnAvatar(session.user?.avatar))
async function pickAvatar(e: Event) {
  const input = e.target as HTMLInputElement
  const file = input.files?.[0]
  input.value = ''
  if (!file || profile.avatarBusy) return
  // Art prüft der Server am Inhalt (die vom System gemeldete stimmt bei „GIFs“ aus Chats oft nicht)
  if (file.size > AVATAR_MAX_FILE) {
    session.notify(t('profile.avatarTooBig'), 'error')
    return
  }
  profile.avatarBusy = true
  try {
    const data = await prepareAvatar(file)
    if (!send({ type: 'set_avatar', data })) profile.avatarBusy = false
  } catch {
    profile.avatarBusy = false
    session.notify(t('profile.avatarUnreadable'), 'error')
  }
}
async function removeAvatar() {
  if (profile.avatarBusy || !(await askConfirm(t('profile.avatarRemoveConfirm'), { ok: t('profile.avatarRemove'), danger: true }))) return
  if (send({ type: 'remove_avatar' })) profile.avatarBusy = true
}

function useDefaultBack(id: string) {
  if (cardBacks.busy || cardBacks.defaultBack === id) return
  if (send({ type: 'set_default_card_back', id })) cardBacks.busy = true
}
function useBackground(id: string | null) {
  if (cardBacks.busy || (cardBacks.background?.id ?? null) === id) return
  if (send({ type: 'set_background', id })) cardBacks.busy = true
}
const slotsFull = computed(() => cardBacks.emoteSlots.length >= cardBacks.emoteSlotCount)
function setSlots(ids: string[]) {
  if (send({ type: 'set_emote_slots', ids })) cardBacks.busy = true
}
/** Emote in einen Platz legen (hinten) oder aus den Plätzen nehmen */
function toggleSlot(id: string) {
  if (cardBacks.busy) return
  const slots = cardBacks.emoteSlots
  if (slots.includes(id)) setSlots(slots.filter((s) => s !== id))
  else if (!slotsFull.value) setSlots([...slots, id])
}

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
    { label: t('profile.rankPvp'), value: d.rank_pvp ? `#${d.rank_pvp}` : '–' },
    { label: t('profile.rankAi'), value: d.rank_ai ? `#${d.rank_ai}` : '–' },
    { label: t('cardbacks.coins'), value: d.coins },
  ]
})

// Anzeigename ändern (nur eigene Konten): höchstens alle 7 Tage, nicht wenn ein Admin ihn gesperrt hat
const NICK_DAYS = 7
const newNick = ref('')
const nickValid = computed(() => /^[\p{L}\p{N}_.-]{3,24}$/u.test(newNick.value.trim()) && newNick.value.trim() !== session.user?.name)
const canChangeNick = computed(() => nickValid.value && !profile.busy && !p.value?.nick_locked && !p.value?.nick_change_after)
/** UTC-Zeitpunkt vom Server lesbar */
const whenUtc = (s: string) => {
  const d = new Date(s.replace(' ', 'T') + 'Z')
  return isNaN(d.getTime()) ? s : d.toLocaleString(localeTag.value, { dateStyle: 'medium', timeStyle: 'short' })
}
async function changeNick() {
  const nick = newNick.value.trim()
  if (!canChangeNick.value || !(await askConfirm(t('profile.nickConfirm', { name: nick, days: NICK_DAYS }), { ok: t('profile.changeNick') }))) return
  if (send({ type: 'set_nick', nick })) {
    profile.busy = true
    newNick.value = ''
  }
}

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
          <template v-if="p?.login_name"> · <span :title="t('profile.loginNameHint')">{{ t('profile.loginName', { name: p.login_name }) }}</span></template>
        </div>
        <p v-if="p?.avatar_locked" class="muted small locked">🔒 {{ t('profile.avatarLocked') }}</p>
        <div v-else class="row avatar-actions">
          <button class="ghost small" :disabled="profile.avatarBusy" @click="avatarInput?.click()">
            {{ ownAvatar ? t('profile.avatarChange') : t('profile.avatarUpload') }}
          </button>
          <button v-if="ownAvatar" class="ghost small" :disabled="profile.avatarBusy" @click="removeAvatar">
            {{ t('profile.avatarRemove') }}
          </button>
          <input
            ref="avatarInput"
            type="file"
            accept="image/png,image/jpeg,image/webp,image/gif"
            hidden
            :aria-label="t('profile.avatarUpload')"
            @change="pickAvatar"
          />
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
      <template v-if="p?.own_account">
        <h3>{{ t('profile.nick') }}</h3>
        <p v-if="p.nick_locked" class="muted small locked">🔒 {{ t('profile.nickLocked') }}</p>
        <template v-else>
          <form class="pw" @submit.prevent="changeNick">
            <label>
              <span>{{ t('profile.newNick') }}</span>
              <input v-model="newNick" maxlength="24" autocomplete="nickname" :placeholder="session.user?.name" :disabled="!!p.nick_change_after" />
            </label>
            <button class="primary" :disabled="!canChangeNick">{{ t('profile.changeNick') }}</button>
          </form>
          <p class="muted small">
            {{ p.nick_change_after ? t('profile.nickAgainAt', { date: whenUtc(p.nick_change_after) }) : t('profile.nickHint', { days: NICK_DAYS }) }}
          </p>
        </template>
        <h3>{{ t('profile.password') }}</h3>
      </template>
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
      <h2>{{ t('profile.look') }}</h2>
      <p v-if="cardBacks.backs === null" class="muted">{{ t('common.loading') }}</p>
      <template v-else>
        <h3>{{ t('profile.defaultBack') }}</h3>
        <p class="muted small">{{ t('profile.defaultBackHint') }}</p>
        <div class="picks backs">
          <button
            v-for="b in cardBacks.owned"
            :key="b.id"
            class="pick-item"
            :class="{ on: cardBacks.defaultBack === b.id }"
            :aria-pressed="cardBacks.defaultBack === b.id"
            :title="b.name"
            @click="useDefaultBack(b.id)"
          >
            <img :src="b.image" :alt="b.name" />
          </button>
        </div>

        <h3>{{ t('cardbacks.catBackgrounds') }}</h3>
        <div class="picks wide">
          <button class="pick-item" :class="{ on: !cardBacks.background }" :aria-pressed="!cardBacks.background" @click="useBackground(null)">
            <span class="plain">{{ t('cardbacks.bgNone') }}</span>
          </button>
          <button
            v-for="b in cardBacks.backgrounds"
            :key="b.id"
            class="pick-item"
            :class="{ on: cardBacks.background?.id === b.id }"
            :aria-pressed="cardBacks.background?.id === b.id"
            :title="b.name"
            @click="useBackground(b.id)"
          >
            <img :src="b.image" :alt="b.name" />
          </button>
        </div>

        <h3>
          {{ t('profile.emoteSlots') }}
          <span class="muted">{{ cardBacks.emoteSlots.length }} / {{ cardBacks.emoteSlotCount }}</span>
        </h3>
        <p class="muted small">{{ t('profile.emoteSlotsHint') }}</p>
        <div class="picks slots">
          <button
            v-for="(e, i) in cardBacks.slotEmotes"
            :key="e.id"
            class="pick-item on"
            :title="t('profile.emoteRemove', { name: e.name })"
            :aria-label="t('profile.emoteRemove', { name: e.name })"
            @click="toggleSlot(e.id)"
          >
            <img :src="e.image" :alt="e.name" />
            <span class="num">{{ i + 1 }}</span>
          </button>
          <span v-for="n in Math.max(0, cardBacks.emoteSlotCount - cardBacks.slotEmotes.length)" :key="'leer' + n" class="pick-item empty" />
        </div>
        <div v-if="cardBacks.emotes.length" class="picks">
          <button
            v-for="e in cardBacks.emotes.filter((x) => !cardBacks.emoteSlots.includes(x.id))"
            :key="e.id"
            class="pick-item"
            :disabled="slotsFull"
            :title="t('profile.emoteAdd', { name: e.name })"
            :aria-label="t('profile.emoteAdd', { name: e.name })"
            @click="toggleSlot(e.id)"
          >
            <img :src="e.image" :alt="e.name" />
          </button>
        </div>
        <p v-else class="muted small">{{ t('game.noEmotes') }}</p>
        <button class="ghost shop" @click="cardBacks.open = true">{{ t('profile.toShop') }}</button>
      </template>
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
.avatar-actions {
  margin-top: 6px;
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
h3 {
  font-size: 0.85rem;
  font-weight: 600;
  margin: 4px 0 0;
}
.picks {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}
.pick-item {
  position: relative;
  width: 64px;
  height: 64px;
  padding: 4px;
  display: grid;
  place-items: center;
  border: 1px solid var(--line);
  border-radius: 10px;
  background: var(--surface);
}
.pick-item.on {
  border-color: var(--accent);
  box-shadow: 0 0 0 1px var(--accent);
}
.pick-item.empty {
  border-style: dashed;
  opacity: 0.5;
}
.pick-item img {
  max-width: 100%;
  max-height: 100%;
  object-fit: contain;
}
.pick-item .num {
  position: absolute;
  top: 2px;
  left: 5px;
  font-size: 0.7rem;
  color: var(--accent);
}
.wide .pick-item {
  width: 112px;
}
.backs .pick-item {
  width: 60px;
  height: 90px;
}
.wide .pick-item img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  border-radius: 6px;
}
.plain {
  font-size: 0.85rem;
}
.shop {
  align-self: flex-start;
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
