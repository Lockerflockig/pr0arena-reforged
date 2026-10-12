<script setup lang="ts">
// Chaos: alle Fähigkeiten immer sichtbar – mit Kosten. Wirkung und Grund, warum
// eine gerade nicht geht, stehen im Tooltip. Die Regeln selbst prüft der Server; hier wird nur erklärt.
import { computed } from 'vue'
import type { Ability, GameView, Seat } from '../protocol'
import { ABILITIES } from '../modes'

const props = defineProps<{
  view: GameView
  me: Seat
  /** Für Angriff/Konter vorgemerkte Fähigkeit */
  selected: Ability | null
}>()

const emit = defineEmits<{ scan: []; toggle: [ability: Ability] }>()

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

const scores = computed(() => [props.view.players[0].score, props.view.players[1].score])
const behind = computed(() => scores.value[props.me]! < scores.value[props.me === 0 ? 1 : 0]!)
const leading = computed(() => scores.value[props.me]! > scores.value[props.me === 0 ? 1 : 0]!)

// Regeln kommen vom Server (im Dev-Panel einstellbar); ohne Angabe die Standardwerte
type When = 'attack' | 'defend' | 'both'
type Condition = 'always' | 'behind' | 'not_leading'
const DEFAULT_RULES: Record<Ability, { when?: When; condition: Condition }> = {
  scan: { condition: 'behind' },
  overload: { when: 'attack', condition: 'always' },
  shield: { when: 'defend', condition: 'always' },
}
const rules = computed(() => ({ ...DEFAULT_RULES, ...((extra.value.rules ?? {}) as Partial<typeof DEFAULT_RULES>) }))

const WHEN_TEXT: Record<When, string> = {
  attack: 'Nur beim Angriff mit auswählen.',
  defend: 'Nur beim Kontern mit auswählen.',
  both: 'Beim Angriff oder beim Kontern mit auswählen.',
}
const WHEN_REASON: Record<When, string> = { attack: 'nur beim Angriff', defend: 'nur beim Kontern', both: 'nur beim Angriff oder Kontern' }
const CONDITION_TEXT: Record<Condition, string> = {
  always: '',
  behind: 'Nur wenn du nach Punkten hinten liegst.',
  not_leading: 'Nur wenn du nicht führst.',
}
/** Grund, wenn die Spiellage die Fähigkeit gerade sperrt */
function conditionReason(a: Ability): string | null {
  const c = rules.value[a].condition
  if (c === 'behind' && !behind.value) return 'nur wenn du hinten liegst'
  if (c === 'not_leading' && leading.value) return 'nur wenn du nicht führst'
  return null
}
function whenAllows(a: Ability, kind: string | undefined) {
  const w = rules.value[a].when ?? 'attack'
  return (kind === 'attack' && w !== 'defend') || (kind === 'defend' && w !== 'attack')
}

/** Ausführliche Beschreibung für den Tooltip */
const DETAILS: Record<Ability, () => string[]> = {
  scan: () => [
    'Du siehst vor deinem Angriff die komplette Hand des Gegners – bis die Runde vorbei ist.',
    CONDITION_TEXT[rules.value.scan.condition],
    'Nur als Angreifer, einmal pro Runde.',
  ],
  overload: () => [
    `Deine Karte bekommt in dieser Runde +${bonus.value} auf den gewählten Wert (max. 99).`,
    WHEN_TEXT[rules.value.overload.when ?? 'attack'],
    CONDITION_TEXT[rules.value.overload.condition],
    'Der Gegner sieht, dass du sie eingesetzt hast.',
  ],
  shield: () => [
    'Verlierst du diese Runde, bekommt der Gegner keinen Punkt.',
    WHEN_TEXT[rules.value.shield.when ?? 'defend'],
    CONDITION_TEXT[rules.value.shield.condition],
  ],
}

/** null = einsetzbar, sonst Grund */
function reason(a: Ability): string | null {
  if (props.view.outcome) return 'Spiel vorbei'
  if (a === 'scan') {
    if (scanAllowed.value) return null
    if (scanning.value) return 'diese Runde schon gescannt'
    if (main.value?.kind !== 'attack') return 'nur vor deinem Angriff'
    if (conditionReason('scan')) return conditionReason('scan')
    if (energy.value < costs.value.scan) return `braucht ${costs.value.scan} Energie`
    return 'gerade nicht möglich'
  }
  if (battleOptions.value.includes(a)) return null
  if (!whenAllows(a, main.value?.kind)) return WHEN_REASON[rules.value[a].when ?? 'attack']
  if (used.value) return 'diese Runde schon eingesetzt'
  if (conditionReason(a)) return conditionReason(a)
  if (energy.value < costs.value[a]) return `braucht ${costs.value[a]} Energie`
  return 'gerade nicht möglich'
}

function click(a: Ability) {
  if (reason(a)) return
  if (a === 'scan') emit('scan')
  else emit('toggle', a)
}

const list: Ability[] = ['scan', 'overload', 'shield']
</script>

<template>
  <div class="abilities" role="group" aria-label="Fähigkeiten">
    <div v-for="a in list" :key="a" class="slot">
      <button
        class="ability"
        :class="{ on: selected === a, active: a === 'scan' && scanning, off: !!reason(a) }"
        :aria-disabled="!!reason(a)"
        :aria-pressed="a === 'scan' ? undefined : selected === a"
        :aria-describedby="`ability-tip-${a}`"
        @click="click(a)"
      >
        <span class="icon">{{ ABILITIES[a].icon }}</span>
        <span class="name">{{ ABILITIES[a].label }}</span>
        <span class="cost num">{{ costs[a] }}</span>
      </button>
      <div :id="`ability-tip-${a}`" class="tip" role="tooltip">
        <div class="tip-head">
          <span class="icon">{{ ABILITIES[a].icon }}</span>
          <strong>{{ ABILITIES[a].label }}</strong>
          <span class="tip-cost">{{ costs[a] }} Energie</span>
        </div>
        <p v-for="(line, i) in DETAILS[a]().filter(Boolean)" :key="i">{{ line }}</p>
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
.ability:hover:not(.off) {
  border-color: var(--ability);
  background: rgba(166, 139, 255, 0.24);
}
.ability.on,
.ability.active {
  border-color: var(--ability);
  background: rgba(166, 139, 255, 0.32);
  box-shadow: 3px 3px 0 rgba(166, 139, 255, 0.3);
}
/* Gewählt: gefüllt und minimal größer */
.ability.on {
  background: var(--ability);
  color: var(--accent-ink);
  transform: scale(1.05);
}
.ability.on .icon,
.ability.on .cost {
  color: var(--accent-ink);
}
.ability.on .cost {
  background: rgba(0, 0, 0, 0.2);
}
/* nicht nutzbar: bleibt antippbar, damit der Tooltip den Grund zeigt (auch auf Touch-Geräten) */
.ability.off {
  background: transparent;
  border-color: var(--line);
  cursor: default;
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
.tip .status {
  margin: 0;
  padding-top: 6px;
  border-top: 1px solid var(--line);
  color: var(--ability);
}
.tip .status.blocked {
  color: var(--faint);
}

/* Handy: kompakte Leiste in einer Zeile, Tooltip mittig über der ganzen Leiste */
@media (max-width: 760px) {
  .abilities {
    position: relative;
    flex-wrap: nowrap;
    gap: 6px;
    width: 100%;
  }
  .slot {
    position: static;
    flex: 1;
    min-width: 0;
  }
  .ability {
    width: 100%;
    min-width: 0;
    gap: 4px;
    padding: 8px 6px;
  }
  .name {
    font-size: 0.75rem;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .icon {
    width: auto;
  }
  .tip {
    width: 100%;
    max-width: none;
  }
}
</style>
