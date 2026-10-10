<script setup lang="ts">
// Chaos: alle Fähigkeiten immer sichtbar – mit Kosten. Wirkung und Grund, warum
// eine gerade nicht geht, stehen im Tooltip. Die Regeln selbst prüft der Server; hier wird nur erklärt.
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
const scanAllowed = computed(() =>
  props.view.allowed.some((a) => a.kind === 'special' && a.name === 'scan'),
)

const expedition = computed(
  () =>
    (extra.value.expedition ?? {}) as {
      enabled?: boolean
      used?: boolean[]
      chances?: Record<string, number>
      resources_energy?: number
      pirates_energy?: number
      ships_cards?: number
    },
)
const expeditionAllowed = computed(() =>
  props.view.allowed.some((a) => a.kind === 'special' && a.name === 'expedition'),
)
/** Tooltip: alle Ereignisse mit Chance und Wirkung */
const expeditionOdds = computed(() => {
  const exp = expedition.value
  const n: Partial<Record<ExpeditionResult, number | undefined>> = {
    resources: exp.resources_energy,
    pirates: exp.pirates_energy,
    ships: exp.ships_cards,
  }
  return (Object.keys(EXPEDITION_RESULTS) as ExpeditionResult[])
    .filter((k) => exp.chances?.[k] !== undefined)
    .map((k) => ({
      key: k,
      label: EXPEDITION_RESULTS[k].label,
      effect: EXPEDITION_RESULTS[k].effect.replace('{n}', String(n[k] ?? '')),
      chance: exp.chances![k]!,
      good: EXPEDITION_RESULTS[k].good,
    }))
})

const scores = computed(() => [props.view.players[0].score, props.view.players[1].score])
const behind = computed(() => scores.value[props.me]! < scores.value[props.me === 0 ? 1 : 0]!)

/** Ausführliche Beschreibung für den Tooltip */
const DETAILS: Record<Ability, () => string[]> = {
  scan: () => [
    'Du siehst vor deinem Angriff die komplette Hand des Gegners – bis die Runde vorbei ist.',
    'Nur als Angreifer und nur, wenn du nach Punkten hinten liegst. Einmal pro Runde.',
  ],
  overload: () => [
    `Deine Karte bekommt in dieser Runde +${bonus.value} auf den gewählten Wert (max. 99).`,
    'Beim Angriff oder Konter mit auswählen. Setzt du sie als Angreifer ein, sieht der Gegner das.',
  ],
  shield: () => [
    'Verlierst du diese Runde, bekommt der Gegner keinen Punkt.',
    'Beim Angriff oder Konter mit auswählen. Pro Runde nur eine Fähigkeit (Rapidfire oder Schild).',
  ],
  expedition: () => [
    'Einmal pro Spiel vor deinem Angriff, kostet keine Energie. Löst ein zufälliges Ereignis aus:',
  ],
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
  if (!main.value || (main.value.kind !== 'attack' && main.value.kind !== 'defend'))
    return 'nur bei Angriff oder Konter'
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
  expedition.value.enabled
    ? ['scan', 'overload', 'shield', 'expedition']
    : ['scan', 'overload', 'shield'],
)
</script>

<template>
  <div class="abilities" role="group" aria-label="Fähigkeiten">
    <div v-for="a in list" :key="a" class="slot">
      <button
        class="ability"
        :class="{ on: selected === a, active: a === 'scan' && scanning, off: !!reason(a) }"
        :disabled="!!reason(a)"
        :aria-pressed="a === 'scan' ? undefined : selected === a"
        :aria-describedby="`ability-tip-${a}`"
        @click="click(a)"
      >
        <span class="icon">{{ ABILITIES[a].icon }}</span>
        <span class="name">{{ ABILITIES[a].label }}</span>
        <span class="cost num">{{ a === 'expedition' ? '1×' : costs[a] }}</span>
      </button>
      <div :id="`ability-tip-${a}`" class="tip" role="tooltip">
        <div class="tip-head">
          <span class="icon">{{ ABILITIES[a].icon }}</span>
          <strong>{{ ABILITIES[a].label }}</strong>
          <span class="tip-cost">{{
            a === 'expedition' ? 'einmal pro Spiel' : `${costs[a]} Energie`
          }}</span>
        </div>
        <p v-for="(line, i) in DETAILS[a]()" :key="i">{{ line }}</p>
        <ul v-if="a === 'expedition'" class="odds">
          <li
            v-for="o in expeditionOdds"
            :key="o.key"
            :class="{ good: o.good === true, bad: o.good === false }"
          >
            <span>
              {{ o.label }} <span class="faint">– {{ o.effect }}</span>
            </span>
            <span class="num">{{ o.chance }}%</span>
          </li>
        </ul>
        <p class="status" :class="{ blocked: !!reason(a) }">
          {{ reason(a) ? `Gerade nicht möglich: ${reason(a)}` : 'Jetzt einsetzbar' }}
        </p>
      </div>
    </div>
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
  min-width: 120px;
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
  box-shadow: 3px 3px 0 rgba(166, 139, 255, 0.3);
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
.name {
  font-size: 0.85rem;
  font-weight: 600;
  flex: 1;
}
.cost {
  font-size: 0.72rem;
  min-width: 18px;
  height: 18px;
  display: grid;
  place-items: center;
  border-radius: var(--radius-sm);
  background: rgba(166, 139, 255, 0.25);
  color: var(--ability);
}
.ability.off .cost {
  background: var(--surface-2);
  color: var(--faint);
}
.slot {
  position: relative;
}
.tip {
  position: absolute;
  bottom: calc(100% + 8px);
  left: 50%;
  transform: translateX(-50%);
  width: 280px;
  max-width: calc(100vw - 32px);
  padding: 10px 12px;
  border: 1px solid rgba(166, 139, 255, 0.45);
  border-radius: var(--radius-sm);
  background: #11121c;
  box-shadow: var(--hard-shadow);
  font-size: 0.78rem;
  line-height: 1.4;
  text-align: left;
  z-index: 20;
  pointer-events: none;
  opacity: 0;
  visibility: hidden;
  transition:
    opacity 0.12s,
    visibility 0.12s;
}
.slot:hover .tip,
.slot:focus-within .tip {
  opacity: 1;
  visibility: visible;
  transition-delay: 0.2s;
}
.tip-head {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-bottom: 6px;
}
.tip-head .icon {
  width: auto;
}
.tip-cost {
  margin-left: auto;
  font-size: 0.7rem;
  color: var(--ability);
}
.tip p {
  margin: 0 0 6px;
  color: var(--muted);
}
.odds {
  list-style: none;
  margin: 0 0 6px;
  padding: 0;
}
.odds li {
  display: flex;
  justify-content: space-between;
  gap: 8px;
}
.odds li.good > span:first-child {
  color: var(--good);
}
.odds li.bad > span:first-child {
  color: var(--bad);
}
.faint {
  color: var(--faint);
}
.tip .status {
  margin: 0;
  padding-top: 6px;
  border-top: 1px solid var(--line);
  color: var(--ability);
}
.tip .status.blocked {
  color: var(--faint);
}
</style>
