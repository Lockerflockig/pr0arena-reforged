<script setup lang="ts">
import { computed, onUnmounted, ref, watch } from 'vue'
import type { PlayerInfo, PlayerView } from '../protocol'
import { t } from '../i18n'
import { playerName } from '../utils/players'
import type { ShownEmote } from '../stores/game'

const props = defineProps<{
  info: PlayerInfo
  player: PlayerView
  scoreLabel: string
  /** dieser Spieler ist gerade am Zug */
  active: boolean
  /** Chaos: Energie (sonst weglassen) */
  energy?: { value: number; max: number } | null
  /** Gerade gezeigtes Emote */
  emote?: ShownEmote | null
  /** Sprechblase über (unten) oder unter (oben) der Leiste */
  emoteBelow?: boolean
  /** Stummschalt-Knopf zeigen (Gegner/Zuschauer) */
  mutable?: boolean
  muted?: boolean
}>()
defineEmits<{ toggleMute: [] }>()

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

// Rundentimer: Server schickt die Restzeit, lokal läuft sie weiter (Balken per CSS-Animation)
const turnLeft = ref<number | null>(null)
/** Neu starten der Balken-Animation bei jedem neuen Timer-Stand */
const turnKey = ref(0)
let turnTick: ReturnType<typeof setInterval> | null = null
watch(
  () => props.info.turn_timer,
  (t) => {
    if (turnTick) clearInterval(turnTick)
    turnTick = null
    turnLeft.value = null
    if (!t) return
    const end = performance.now() + t.remaining_ms
    const update = () => (turnLeft.value = Math.max(0, Math.ceil((end - performance.now()) / 1000)))
    update()
    turnKey.value++
    turnTick = setInterval(update, 250)
  },
  { immediate: true },
)
onUnmounted(() => turnTick && clearInterval(turnTick))
const turnStyle = computed(() => {
  const t = props.info.turn_timer
  if (!t) return {}
  return { '--from': String(t.total_ms > 0 ? t.remaining_ms / t.total_ms : 0), '--dur': `${t.remaining_ms}ms` }
})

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

    <div
      v-if="info.turn_timer && turnLeft != null"
      class="turn num"
      :class="{ urgent: turnLeft <= 10, missed: info.turn_timer.missed }"
      :title="info.turn_timer.missed ? t('player.turnMissed') : t('player.turnTime')"
    >
      <span v-if="info.turn_timer.missed" class="auto">{{ t('player.auto') }}</span>{{ turnLeft }}s
    </div>

    <button
      v-if="mutable"
      class="ghost mute"
      :class="{ on: muted }"
      :aria-pressed="muted"
      :title="muted ? t('game.unmute', { name: playerName(info) }) : t('game.mute', { name: playerName(info) })"
      @click="$emit('toggleMute')"
    >
      {{ muted ? '🔇' : '🔈' }}
    </button>

    <div v-if="emote" :key="emote.key" class="emote pop-in" :class="{ below: emoteBelow }">
      <img :src="emote.image" :alt="emote.name" :title="emote.name" />
    </div>

    <div class="score num">
      <strong>{{ player.score }}</strong>
      <span class="label">{{ scoreLabel }}</span>
    </div>

    <div v-if="info.turn_timer" :key="turnKey" class="turn-bar" :class="{ urgent: turnLeft != null && turnLeft <= 10 }" :style="turnStyle" />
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
/* neben der Leiste: darüber/darunter liegen Handkarten */
.emote {
  position: absolute;
  /* rechts neben dem 😊-Knopf */
  left: calc(100% + 64px);
  bottom: 0;
  z-index: 60;
  padding: 6px;
  border-radius: 14px;
  background: rgba(10, 12, 22, 0.92);
  border: 1px solid var(--line-strong);
  box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5);
  pointer-events: none;
}
.emote.below {
  bottom: auto;
  top: 0;
}
/* Handy: neben der Leiste ist kein Platz → darüber bzw. darunter */
@media (max-width: 760px) {
  .emote {
    left: auto;
    right: 0;
    bottom: calc(100% + 8px);
  }
  .emote.below {
    bottom: auto;
    top: calc(100% + 8px);
  }
}
.emote img {
  display: block;
  width: 112px;
  height: 112px;
  object-fit: contain;
}
.mute {
  padding: 2px 6px;
  font-size: 0.95rem;
  opacity: 0.7;
}
.mute.on {
  opacity: 1;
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
.turn {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 0.9rem;
  font-weight: 600;
  color: var(--accent);
  min-width: 3ch;
  justify-content: flex-end;
}
.turn.urgent {
  color: var(--warn);
}
.turn.missed {
  color: var(--bad);
}
.auto {
  font-size: 0.6rem;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  padding: 1px 5px;
  border-radius: 4px;
  border: 1px solid currentColor;
}
.turn-bar {
  position: absolute;
  left: 10px;
  right: 10px;
  bottom: 0;
  height: 2px;
  border-radius: 2px;
  background: var(--accent);
  transform-origin: left center;
  animation: turn-drain var(--dur) linear forwards;
}
.turn-bar.urgent {
  background: var(--warn);
}
@keyframes turn-drain {
  from {
    transform: scaleX(var(--from));
  }
  to {
    transform: scaleX(0);
  }
}
@media (prefers-reduced-motion: reduce) {
  .turn-bar {
    display: none;
  }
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
