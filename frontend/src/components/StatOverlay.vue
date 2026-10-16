<script setup lang="ts">
// Test: aktuelle Werte (aus den Kartendaten) über die aufgedruckten Werte legen.
// Liegt deckungsgleich auf dem Kartenbild (gleiches Seitenverhältnis, mittig wie object-fit: contain).
import { computed, ref, watch } from 'vue'
import type { Stat } from '../protocol'
import { layoutFor } from '../cardLayouts'
import { sampleBackgrounds } from '../utils/cardBackground'
import { useSettingsStore } from '../stores/settings'
import { useSessionStore } from '../stores/session'
// Schrift der neueren Sets (Allstars, U1L, U6 Heroes, Unbreakable Bonds)
import '@fontsource/orbitron/700.css'

const props = defineProps<{ card: { image_url: string; stats?: Stat[] } }>()
const settings = useSettingsStore()
const session = useSessionStore()

const layout = computed(() =>
  settings.statOverlay && session.feature('stat_overlay') ? layoutFor(props.card.image_url) : null,
)
const backgrounds = ref<Record<string, string> | null>(null)

watch(
  () => [props.card.image_url, layout.value] as const,
  async ([url, l]) => {
    backgrounds.value = null
    if (!l) return
    const bg = await sampleBackgrounds(url, l)
    if (props.card.image_url === url) backgrounds.value = bg
  },
  { immediate: true },
)

const fields = computed(() => {
  const l = layout.value
  if (!l) return []
  // Werte sind generisch (Name → Wert): „REP“ direkt, sonst die ersten drei Buchstaben („Reputation“ → REP)
  const boxOf = (name: string) => l.boxes[name] ?? l.boxes[name.slice(0, 3).toUpperCase()]
  return (props.card.stats ?? [])
    .filter((s) => boxOf(s.name))
    .map((s) => {
      const b = boxOf(s.name)!
      return {
        name: s.name,
        value: s.value,
        style: {
          left: `${b.left}%`,
          top: `${b.top}%`,
          width: `${b.width}%`,
          height: `${b.height}%`,
          paddingLeft: `${l.textInset}%`,
          background: backgrounds.value?.[s.name] ?? l.background,
        },
      }
    })
})

const frameStyle = computed(() => {
  const l = layout.value
  if (!l) return {}
  return {
    aspectRatio: String(l.aspect),
    fontFamily: l.fontFamily,
    fontWeight: String(l.fontWeight),
    color: l.color,
    '--font-size': `${l.fontSize}cqw`,
  }
})
</script>

<template>
  <div v-if="fields.length" class="stat-overlay" :style="frameStyle" aria-hidden="true">
    <span v-for="f in fields" :key="f.name" class="val" :style="f.style">{{ f.value }}</span>
  </div>
</template>

<style scoped>
/* So breit wie das Bild, vertikal mittig – wie das Bild bei object-fit: contain */
.stat-overlay {
  position: absolute;
  left: 0;
  right: 0;
  top: 50%;
  transform: translateY(-50%);
  container-type: inline-size;
  pointer-events: none;
}
.val {
  position: absolute;
  display: flex;
  align-items: center;
  font-size: var(--font-size);
  line-height: 1;
  letter-spacing: 0.01em;
  /* leichtes Leuchten wie die aufgedruckte Schrift */
  text-shadow: 0 0 0.25em rgba(120, 230, 255, 0.35);
  white-space: nowrap;
}
</style>
