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
  /** Chaos: Energie (sonst weglassen) */
  energy?: { value: number; max: number } | null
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
  <div class="bar panel" :class="{ active, offline: !info.connected }">
    <div class="avatar">
      <img v-if="info.avatar" :src="info.avatar" alt="" />
      <span v-else>{{ info.bot ? '◇' : initial }}</span>
    </div>

    <div class="who">
      <div class="name">
        {{ info.name }}<span v-if="isYou" class="you">du</span>
      </div>
      <div v-if="!info.connected" class="warn">
        getrennt<template v-if="left != null"> · verliert in {{ left }}s</template>
      </div>
      <div v-else class="meta num">
        <template v-if="info.deck_owner">Deck von {{ info.deck_owner }} · </template>{{ player.deck_count }} im Stapel
      </div>
    </div>

    <div v-if="energy" class="energy" :title="`Energie ${energy.value}/${energy.max}`">
      <span v-for="i in energy.max" :key="i" class="pip" :class="{ full: i <= energy.value }" />
    </div>

    <div class="score num">
      <strong>{{ player.score }}</strong>
      <span class="label">{{ scoreLabel }}</span>
    </div>
  </div>
</template>

<style scoped>
.bar {
  position: relative;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 8px 14px 8px 10px;
  min-width: 260px;
  transition:
    border-color var(--med),
    box-shadow var(--med);
}
.bar.active {
  border-color: rgba(94, 231, 255, 0.5);
  box-shadow: 0 0 0 1px rgba(94, 231, 255, 0.2), 0 0 24px rgba(94, 231, 255, 0.12);
}
.bar.active::before {
  content: '';
  position: absolute;
  left: -1px;
  top: 10px;
  bottom: 10px;
  width: 3px;
  border-radius: var(--radius-sm);
  background: var(--accent);
}
.bar.offline {
  opacity: 0.7;
}
.avatar {
  width: 36px;
  height: 36px;
  border-radius: 50%;
  overflow: hidden;
  background: var(--surface-2);
  display: grid;
  place-items: center;
  font-weight: 600;
  color: var(--muted);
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
.you {
  margin-left: 6px;
  font-size: 0.68rem;
  font-weight: 500;
  color: var(--accent);
  letter-spacing: 0.08em;
  text-transform: uppercase;
}
.meta {
  font-size: 0.78rem;
  color: var(--muted);
}
.warn {
  font-size: 0.78rem;
  color: var(--warn);
}
.energy {
  display: flex;
  gap: 4px;
}
.pip {
  width: 8px;
  height: 14px;
  border-radius: var(--radius-sm);
  background: rgba(166, 139, 255, 0.15);
  border: 1px solid rgba(166, 139, 255, 0.35);
  transition:
    background var(--med),
    box-shadow var(--med);
}
.pip.full {
  background: var(--ability);
  box-shadow: 0 0 8px rgba(166, 139, 255, 0.6);
}
.score {
  display: flex;
  flex-direction: column;
  align-items: center;
  line-height: 1;
  min-width: 44px;
}
.score strong {
  font-size: 1.7rem;
  font-weight: 600;
}
.score .label {
  font-size: 0.6rem;
  margin-top: 2px;
}
</style>
