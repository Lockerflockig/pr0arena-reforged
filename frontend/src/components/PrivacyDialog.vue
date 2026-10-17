<script setup lang="ts">
// Datenschutzerklärung als Dialog im Stil des Spiels. Inhalt aus /datenschutz.html (bleibt als eigene
// Seite bestehen), je nach Sprache der deutsche oder englische Teil.
import { ref, watch } from 'vue'
import { useProfileStore } from '../stores/profile'
import { locale, t } from '../i18n'
import { vFocusTrap } from '../utils/focusTrap'
import { useBackButton } from '../utils/backButton'

const profile = useProfileStore()
const html = ref<string | null>(null)
const failed = ref(false)

async function load() {
  html.value = null
  failed.value = false
  try {
    const res = await fetch('/datenschutz.html', { cache: 'no-cache' })
    const doc = new DOMParser().parseFromString(await res.text(), 'text/html')
    const en = doc.querySelector('#en')
    doc.querySelector('nav')?.remove()
    let part: Element | null
    if (locale.value === 'en' && en) {
      part = en
    } else {
      en?.remove()
      part = doc.querySelector('main')
    }
    // Überschrift steht schon im Dialogkopf
    part?.querySelector('h1')?.remove()
    html.value = part?.innerHTML ?? ''
  } catch {
    failed.value = true
  }
}
watch(
  () => profile.privacyOpen,
  (open) => open && load(),
)

const close = () => (profile.privacyOpen = false)
useBackButton(
  () => profile.privacyOpen,
  () => {
    close()
    return true
  },
)
</script>

<template>
  <div v-if="profile.privacyOpen" class="modal pop-in" @click.self="close" @keydown.esc="close">
    <div v-focus-trap class="box panel" role="dialog" aria-modal="true" :aria-label="t('common.privacy')">
      <div class="head">
        <h2>{{ t('common.privacy') }}</h2>
        <button class="ghost" :aria-label="t('common.close')" @click="close">✕</button>
      </div>
      <p v-if="failed" class="muted">{{ t('common.retry') }}</p>
      <p v-else-if="html === null" class="muted">{{ t('common.loading') }}</p>
      <!-- eigene, statische Datei vom selben Server -->
      <!-- eslint-disable-next-line vue/no-v-html -->
      <div v-else class="text" v-html="html" />
    </div>
  </div>
</template>

<style scoped>
.modal {
  position: fixed;
  inset: 0;
  z-index: 65;
  background: rgba(2, 3, 8, 0.6);
  backdrop-filter: blur(3px);
  display: grid;
  place-items: center;
}
.box {
  width: min(680px, 94vw);
  max-height: 88vh;
  padding: 22px;
  display: flex;
  flex-direction: column;
  gap: 12px;
  background: rgba(10, 12, 22, 0.97);
}
.head {
  display: flex;
  justify-content: space-between;
  align-items: center;
}
h2 {
  font-size: 1.1rem;
  font-weight: 600;
}
.text {
  overflow-y: auto;
  font-size: 0.9rem;
  line-height: 1.55;
  padding-right: 6px;
}
.text :deep(h2) {
  font-size: 1rem;
  color: var(--accent);
  margin: 18px 0 4px;
}
.text :deep(h3) {
  font-size: 0.92rem;
  margin: 12px 0 2px;
}
.text :deep(p),
.text :deep(ul) {
  margin: 4px 0;
}
.text :deep(ul) {
  padding-left: 20px;
}
.text :deep(a) {
  color: var(--accent);
}
.text :deep(.muted) {
  color: var(--muted);
}
</style>
