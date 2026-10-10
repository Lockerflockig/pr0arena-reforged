<script setup lang="ts">
import { useSessionStore } from '../stores/session'

const session = useSessionStore()
</script>

<template>
  <div class="toasts">
    <TransitionGroup name="toast">
      <div v-for="t in session.toasts" :key="t.id" class="toast" :class="t.kind" @click="session.dismiss(t.id)">
        {{ t.text }}
      </div>
    </TransitionGroup>
  </div>
</template>

<style scoped>
.toasts {
  position: fixed;
  top: 16px;
  left: 50%;
  transform: translateX(-50%);
  z-index: 100;
  display: flex;
  flex-direction: column;
  gap: 8px;
  pointer-events: none;
}
.toast {
  pointer-events: auto;
  cursor: pointer;
  padding: 10px 18px;
  border-radius: 10px;
  background: #1e1e30;
  border: 1px solid #44445c;
  box-shadow: 0 6px 18px rgba(0, 0, 0, 0.4);
}
.toast.error {
  border-color: #ff6b6b;
}
.toast-enter-active,
.toast-leave-active {
  transition: all 0.25s;
}
.toast-enter-from,
.toast-leave-to {
  opacity: 0;
  transform: translateY(-10px);
}
</style>
