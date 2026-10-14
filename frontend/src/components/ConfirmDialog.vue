<script setup lang="ts">
// Bestätigungsdialog im Stil der Seite (siehe utils/confirm.ts). Esc bricht ab, Enter bestätigt.
import { nextTick, onUnmounted, ref, watch } from 'vue'
import { pendingConfirm } from '../utils/confirm'
import { t } from '../i18n'
import { vFocusTrap } from '../utils/focusTrap'

const okButton = ref<HTMLButtonElement | null>(null)

watch(pendingConfirm, async (req) => {
  if (!req) return
  await nextTick()
  okButton.value?.focus()
})

function onKey(e: KeyboardEvent) {
  const req = pendingConfirm.value
  if (!req) return
  if (e.key === 'Escape') {
    e.preventDefault()
    req.resolve(false)
  }
}
window.addEventListener('keydown', onKey)
onUnmounted(() => window.removeEventListener('keydown', onKey))
</script>

<template>
  <div v-if="pendingConfirm" class="modal pop-in" @click.self="pendingConfirm.resolve(false)">
    <div v-focus-trap class="box panel" role="alertdialog" aria-modal="true" :aria-label="pendingConfirm.text">
      <p class="text">{{ pendingConfirm.text }}</p>
      <div class="buttons">
        <button class="ghost" @click="pendingConfirm.resolve(false)">{{ pendingConfirm.cancel ?? t('common.cancel') }}</button>
        <button
          ref="okButton"
          :class="pendingConfirm.danger ? 'danger' : 'primary'"
          @click="pendingConfirm.resolve(true)"
        >
          {{ pendingConfirm.ok }}
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.modal {
  position: fixed;
  inset: 0;
  z-index: 120;
  background: rgba(2, 3, 8, 0.6);
  backdrop-filter: blur(3px);
  display: grid;
  place-items: center;
  padding: 16px;
}
.box {
  width: min(400px, 100%);
  padding: 18px 20px;
  background: rgba(10, 12, 22, 0.97);
}
.text {
  margin: 0 0 16px;
  line-height: 1.45;
  white-space: pre-line;
}
.buttons {
  display: flex;
  gap: 8px;
  justify-content: flex-end;
  flex-wrap: wrap;
}
</style>
