<script setup lang="ts">
import { useSessionStore } from '../stores/session'

const session = useSessionStore()
</script>

<template>
  <div class="toasts" aria-live="polite">
    <div v-for="t in session.toasts" :key="t.id" class="toast panel pop-in" :class="t.kind" @click="session.dismiss(t.id)">
      {{ t.text }}
    </div>
  </div>
</template>

<style scoped>
.toasts {
  position: fixed;
  bottom: 18px;
  left: 50%;
  transform: translateX(-50%);
  z-index: 100;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  pointer-events: none;
}
.toast {
  pointer-events: auto;
  cursor: pointer;
  padding: 9px 16px;
  font-size: 0.9rem;
  background: rgba(10, 12, 22, 0.95);
}
.toast.error {
  border-color: rgba(255, 93, 115, 0.6);
  color: #ffc2cb;
}
</style>
