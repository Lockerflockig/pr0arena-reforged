<script setup lang="ts">
defineProps<{ small?: boolean }>()
</script>

<template>
  <div class="back" :class="{ small }" aria-hidden="true"><span /></div>
</template>

<style scoped>
.back {
  --w: var(--card-back-w, 64px);
  width: var(--w);
  aspect-ratio: 2 / 3;
  border-radius: var(--card-radius);
  background:
    radial-gradient(circle at 30% 25%, rgba(94, 231, 255, 0.18), transparent 55%),
    radial-gradient(circle at 75% 80%, rgba(166, 139, 255, 0.2), transparent 55%),
    #0b0d16;
  box-shadow:
    0 0 0 1px var(--line),
    0 6px 16px rgba(0, 0, 0, 0.45);
  display: grid;
  place-items: center;
}
.back.small {
  --w: 44px;
}
span {
  width: 36%;
  aspect-ratio: 1;
  border-radius: 50%;
  border: 1px solid rgba(94, 231, 255, 0.4);
  box-shadow: inset 0 0 8px rgba(94, 231, 255, 0.25);
}
</style>
