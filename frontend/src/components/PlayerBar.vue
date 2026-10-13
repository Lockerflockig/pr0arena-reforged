<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from 'vue'
import type { PlayerInfo, PlayerView } from '../protocol'
import { t } from '../i18n'
import { playerName } from '../utils/players'

const props = defineProps<{
  info: PlayerInfo
  player: PlayerView
  scoreLabel: string
  /** dieser Spieler ist gerade am Zug */
  active: boolean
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
/** Hover über „Deck“: Deckname (bei der KI mit Besitzer) */
const deckTitle = computed(() => {
  const { deck_name: name, deck_owner: owner } = props.info
  if (!name) return owner ? t('player.deckOf', { owner }) : undefined
  return owner ? t('player.deckNamedOf', { name, owner }) : name
})
</script>

<template>
  <div class="bar panel" :class="{ active, offline: !info.connected }">
    <div class="avatar">
      <img v-if="info.avatar" :src="info.avatar" alt="" />
      <span v-else>{{ info.bot ? '◇' : initial }}</span>
    </div>

    <div class="who">
      <div class="name">{{ playerName(info) }}</div>
      <div v-if="!info.connected" class="warn">
        {{ t('player.disconnected') }}<template v-if="left != null">{{ t('player.losesIn', { n: left }) }}</template>
      </div>
      <div v-else class="meta num" :title="deckTitle">{{ t('player.deck') }} · {{ player.deck_count }}</div>
    </div>

    <div v-if="energy" class="energy" :title="t('player.energy', { value: energy.value, max: energy.max })">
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
.meta {
  font-size: 0.78rem;
  color: var(--muted);
}
.meta[title] {
  cursor: help;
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

@media (max-width: 760px) {
  .bar {
    min-width: 0;
    gap: 8px;
    padding: 6px 10px 6px 8px;
  }
  .avatar {
    width: 28px;
    height: 28px;
  }
  .score {
    min-width: 32px;
  }
  .score strong {
    font-size: 1.3rem;
  }
}
</style>
