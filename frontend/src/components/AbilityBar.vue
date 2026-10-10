<script setup lang="ts">
// Chaos: alle Fähigkeiten immer sichtbar – mit Kosten, Kurzwirkung und Grund,
// warum eine gerade nicht geht. Die Regeln selbst prüft der Server; hier wird nur erklärt.
import { computed } from 'vue'
import type { Ability, GameView, Seat } from '../protocol'
import { ABILITIES, EXPEDITION_RESULTS } from '../modes'
import type { ExpeditionResult } from '../protocol'

const props = defineProps<{
  view: GameView
  me: Seat
  /** Für Angriff/Konter vorgemerkte Fähigkeit */
  selected: Ability | null
}>()

const emit = defineEmits<{ scan: []; expedition: []; toggle: [ability: Ability] }>()

const extra = computed(() => props.view.extra as Record<string, unknown>)
const energy = computed(() => Number((extra.value.energy as number[])[props.me] ?? 0))
const costs = computed(() => (extra.value.costs ?? {}) as Record<Ability, number>)
const bonus = computed(() => Number(extra.value.overload_bonus ?? 0))
const used = computed(() => ((extra.value.used ?? [null, null]) as (Ability | null)[])[props.me])
const scanning = computed(() => extra.value.scanning === true)

const main = computed(() => props.view.allowed.find((a) => a.kind !== 'special') ?? null)
const battleOptions = computed<Ability[]>(() => {
  const a = main.value
  return a && (a.kind === 'attack' || a.kind === 'defend') ? (a.abilities ?? []) : []
})
const scanAllowed = computed(() => props.view.allowed.some((a) => a.kind === 'special' && a.name === 'scan'))

const expedition = computed(() => (extra.value.expedition ?? {}) as { enabled?: boolean; used?: boolean[]; chances?: Record<string, number> })
const expeditionAllowed = computed(() => props.view.allowed.some((a) => a.kind === 'special' && a.name === 'expedition'))
/** Tooltip: Chancen aller Ereignisse */
const expeditionOdds = computed(() =>
  (Object.keys(EXPEDITION_RESULTS) as ExpeditionResult[])
    .filter((k) => expedition.value.chances?.[k] !== undefined)
    .map((k) => `${EXPEDITION_RESULTS[k].label} ${expedition.value.chances![k]}%`)
    .join(' · '),
)

const scores = computed(() => [props.view.players[0].score, props.view.players[1].score])
const behind = computed(() => scores.value[props.me]! < scores.value[props.me === 0 ? 1 : 0]!)

const EFFECT: Record<Ability, () => string> = {
  scan: () => 'Hand sehen',
  overload: () => `+${bonus.value}`,
  shield: () => 'Punkt blocken',
  expedition: () => 'einmal · Glück',
}

/** null = einsetzbar, sonst Grund */
function reason(a: Ability): string | null {
  if (props.view.outcome) return 'Spiel vorbei'
  if (a === 'expedition') {
    if (expeditionAllowed.value) return null
    if (expedition.value.used?.[props.me]) return 'schon unterwegs gewesen'
    if (main.value?.kind !== 'attack') return 'nur vor deinem Angriff'
    return 'gerade nicht möglich'
  }
  if (a === 'scan') {
    if (scanAllowed.value) return null
    if (scanning.value) return 'diese Runde schon gescannt'
    if (main.value?.kind !== 'attack') return 'nur vor deinem Angriff'
    if (!behind.value) return 'nur wenn du hinten liegst'
    if (energy.value < costs.value.scan) return `braucht ${costs.value.scan} Energie`
    return 'gerade nicht möglich'
  }
  if (battleOptions.value.includes(a)) return null
  if (!main.value || (main.value.kind !== 'attack' && main.value.kind !== 'defend')) return 'nur bei Angriff oder Konter'
  if (used.value) return 'diese Runde schon eingesetzt'
  if (energy.value < costs.value[a]) return `braucht ${costs.value[a]} Energie`
  return 'gerade nicht möglich'
}

function click(a: Ability) {
  if (reason(a)) return
  if (a === 'scan') emit('scan')
  else if (a === 'expedition') emit('expedition')
  else emit('toggle', a)
}

const list = computed<Ability[]>(() =>
  expedition.value.enabled ? ['scan', 'overload', 'shield', 'expedition'] : ['scan', 'overload', 'shield'],
)
</script>

<template>
  <div class="abilities" role="group" aria-label="Fähigkeiten">
    <button
      v-for="a in list"
      :key="a"
      class="ability"
      :class="{ on: selected === a, active: a === 'scan' && scanning, off: !!reason(a) }"
      :disabled="!!reason(a)"
      :title="`${ABILITIES[a].label}: ${ABILITIES[a].hint.replace('{bonus}', String(bonus))}${a === 'expedition' ? ' (' + expeditionOdds + ')' : ''}${reason(a) ? ' – ' + reason(a) : ''}`"
      :aria-pressed="a === 'scan' ? undefined : selected === a"
      @click="click(a)"
    >
      <span class="icon">{{ ABILITIES[a].icon }}</span>
      <span class="text">
        <span class="name">{{ ABILITIES[a].label }}</span>
        <span class="effect">{{ reason(a) ?? EFFECT[a]() }}</span>
      </span>
      <span class="cost num">{{ a === 'expedition' ? '1×' : costs[a] }}</span>
    </button>
  </div>
</template>

<style scoped>
.abilities {
  display: flex;
  gap: 8px;
  flex-wrap: wrap;
  justify-content: center;
}
.ability {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 10px 6px 8px;
  border: 1px solid rgba(166, 139, 255, 0.35);
  background: var(--ability-soft);
  min-width: 150px;
  text-align: left;
}
.ability:hover:not(:disabled) {
  border-color: var(--ability);
  background: rgba(166, 139, 255, 0.24);
}
.ability.on,
.ability.active {
  border-color: var(--ability);
  background: rgba(166, 139, 255, 0.32);
  box-shadow: 0 0 16px rgba(166, 139, 255, 0.35);
}
.ability.off,
.ability:disabled {
  opacity: 1;
  background: transparent;
  border-color: var(--line);
}
.ability.off .icon,
.ability.off .name {
  color: var(--faint);
}
.icon {
  font-size: 1.1rem;
  color: var(--ability);
  width: 20px;
  text-align: center;
}
.text {
  display: flex;
  flex-direction: column;
  line-height: 1.15;
  flex: 1;
}
.name {
  font-size: 0.85rem;
  font-weight: 600;
}
.effect {
  font-size: 0.72rem;
  color: var(--muted);
}
.ability.on .effect {
  color: var(--ability);
}
.cost {
  font-size: 0.72rem;
  min-width: 18px;
  height: 18px;
  display: grid;
  place-items: center;
  border-radius: 4px;
  background: rgba(166, 139, 255, 0.25);
  color: var(--ability);
}
.ability.off .cost {
  background: var(--surface-2);
  color: var(--faint);
}
</style>
