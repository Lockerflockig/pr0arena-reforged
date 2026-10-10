<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from 'vue'
import type { PlayerInfo, PlayerView } from '../protocol'

const props = defineProps<{
  info: PlayerInfo
  player: PlayerView
  scoreLabel: string
  /** dieser Spieler ist gerade am Zug */
  active: boolean
  isYou?: boolean
}>()

// Countdown bis zur automatischen Niederlage, lokal heruntergezählt
const left = ref<number | null>(null)
let timer: ReturnType<typeof setInterval> | null = null
watch(
  () => props.info.forfeits_in,
  (secs) => {
    if (timer) clearInterval(timer)
    left.value = secs ?? null
    if (secs != null) {
      timer = setInterval(() => {
        if (left.value != null && left.value > 0) left.value--
      }, 1000)
    }
  },
  { immediate: true },
)
onUnmounted(() => timer && clearInterval(timer))

const initial = computed(() => props.info.name.charAt(0).toUpperCase())
</script>

<template>
  <div class="bar" :class="{ active, you: isYou }">
    <div class="avatar">
      <img v-if="info.avatar" :src="info.avatar" alt="" />
      <span v-else>{{ initial }}</span>
    </div>
    <div class="who">
      <div class="name">
        {{ info.name }}
        <span v-if="isYou" class="tag">Du</span>
      </div>
      <div v-if="!info.connected" class="offline">
        Verbindung getrennt<template v-if="left != null"> – verliert in {{ left }} s</template>
      </div>
      <div v-else class="meta">
        <template v-if="info.deck_owner">Deck von {{ info.deck_owner }} · </template>Deck: {{ player.deck_count }} · Hand: {{
          player.hand_count
        }}
      </div>
    </div>
    <div class="score">
      <strong>{{ player.score }}</strong>
      <small>{{ scoreLabel }}</small>
    </div>
  </div>
</template>

<style scoped>
.bar {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 8px 14px;
  border-radius: 12px;
  background: rgba(10, 10, 21, 0.75);
  border: 2px solid transparent;
  transition: border-color 0.3s, box-shadow 0.3s;
  min-width: 260px;
}
.bar.active {
  border-color: var(--accent);
  box-shadow: 0 0 18px rgba(238, 77, 46, 0.45);
}
.avatar {
  width: 42px;
  height: 42px;
  border-radius: 50%;
  overflow: hidden;
  background: #2a2a3a;
  display: grid;
  place-items: center;
  font-weight: bold;
  flex-shrink: 0;
}
.avatar img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}
.who {
  flex: 1;
  min-width: 0;
}
.name {
  font-weight: 600;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.tag {
  font-size: 0.7rem;
  background: #333348;
  padding: 1px 6px;
  border-radius: 6px;
  margin-left: 4px;
  vertical-align: middle;
}
.meta {
  font-size: 0.8rem;
  color: var(--muted);
}
.offline {
  font-size: 0.8rem;
  color: #ffb347;
}
.score {
  display: flex;
  flex-direction: column;
  align-items: center;
  line-height: 1;
}
.score strong {
  font-size: 1.8rem;
}
.score small {
  font-size: 0.7rem;
  color: var(--muted);
}
</style>
