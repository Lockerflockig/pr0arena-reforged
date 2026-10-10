<script setup lang="ts">
defineProps<{
  playing?: boolean
}>()
</script>

<template>
  <div class="opponent-card" :class="{ playing }">
    <img src="/images/card_back.png" alt="Kartenrücken" />
  </div>
</template>

<style scoped>
.opponent-card {
  width: 125px;
  height: 188px;
  border-radius: 10px;
  overflow: hidden;
  transition: transform 0.5s ease, opacity 0.5s ease;
}

.opponent-card img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.opponent-card.playing {
  transform: translateY(120px) scale(0.5);
  opacity: 0;
}

/* Tablet */
@media (max-width: 768px) {
  .opponent-card {
    width: 100px;
    height: 150px;
  }
}

/* Mobile - Sehr kompakt */
@media (max-width: 480px) {
  .opponent-card {
    width: 45px;
    height: 68px;
    border-radius: 5px;
  }

  .opponent-card.playing {
    transform: translateY(60px) scale(0.5);
  }
}
</style>
