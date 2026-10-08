<script setup lang="ts">
// Spielbrett für Spieler UND Zuschauer. Keine Spielregeln hier: Was klickbar ist,
// steht in `view.allowed` vom Server. Lokal gemerkt wird nur die aktuelle Auswahl.
import { computed, ref, watch } from 'vue'
import type { AllowedAction, Card, CardId } from '../protocol'
import { send } from '../services/connection'
import { useGameStore } from '../stores/game'
import { modeUi } from '../modes'
import { playSound } from '../utils/sounds'
import GameCard from '../components/GameCard.vue'
import PlayerBar from '../components/PlayerBar.vue'
import StatPicker from '../components/StatPicker.vue'
import BattleOverlay from '../components/BattleOverlay.vue'
import ResultOverlay from '../components/ResultOverlay.vue'

const game = useGameStore()

const view = computed(() => game.view!)
const players = computed(() => game.players!)
const mode = computed(() => modeUi(view.value.mode))
const me = computed(() => view.value.players[game.me])
const opp = computed(() => view.value.players[game.opp])
const allowed = computed<AllowedAction | null>(() => view.value.allowed[0] ?? null)

// ---------- lokale Auswahl (wird bei jeder neuen Version zurückgesetzt) ----------
const picked = ref<CardId | null>(null)
const mulligan = ref<Set<CardId>>(new Set())
const confirmForfeit = ref(false)
watch(
  () => game.current?.version,
  () => {
    picked.value = null
    mulligan.value = new Set()
  },
)

const clickable = computed<Set<CardId>>(() => {
  const a = allowed.value
  if (a && 'card_ids' in a) return new Set(a.card_ids)
  return new Set()
})
const pickedCard = computed<Card | null>(() => me.value.hand?.find((c) => c.id === picked.value) ?? null)
/** Offen liegende Karte des Angreifers (Classic) */
const tableCard = computed(() => view.value.players[view.value.turn].played)
const attackerIsMe = computed(() => !game.isSpectator && view.value.turn === game.me)

function act(action: Parameters<typeof send>[0]) {
  playSound('cardSelect')
  send(action)
}

function onCardClick(card: Card) {
  if (!clickable.value.has(card.id)) return
  const a = allowed.value
  if (a?.kind === 'mulligan') {
    const s = new Set(mulligan.value)
    if (s.has(card.id)) s.delete(card.id)
    else s.add(card.id)
    mulligan.value = s
  } else {
    picked.value = picked.value === card.id ? null : card.id
  }
}

function confirmMulligan() {
  act({ type: 'action', action: { kind: 'mulligan', card_ids: [...mulligan.value] } })
}

function attack(stat: string) {
  if (picked.value === null) return
  act({ type: 'action', action: { kind: 'attack', card_id: picked.value, stat } })
}

function defend() {
  if (picked.value === null) return
  act({ type: 'action', action: { kind: 'defend', card_id: picked.value } })
}

function chooseStat(stat: string) {
  act({ type: 'action', action: { kind: 'choose_stat', stat } })
}

function forfeit() {
  confirmForfeit.value = false
  send({ type: 'forfeit' })
}

function leave() {
  if (game.isSpectator && !view.value.outcome) send({ type: 'spectate_leave' })
  game.clear()
}

// ---------- Hinweiszeile: sagt immer, was gerade zu tun ist ----------
const oppName = computed(() => players.value[game.opp].name)
const hint = computed(() => {
  const v = view.value
  if (v.outcome) return ''
  const a = allowed.value
  if (game.isSpectator) {
    if (v.phase === 'mulligan') return 'Die Spieler wählen ihre Starthand'
    const name = players.value[v.phase === 'defend' ? (v.turn === 0 ? 1 : 0) : v.turn].name
    return v.phase === 'defend' ? `${name} kontert…` : `${name} ist am Zug`
  }
  switch (a?.kind) {
    case 'mulligan':
      return 'Starthand: Markiere Karten zum Tauschen – oder behalte alle'
    case 'attack':
      return pickedCard.value ? 'Jetzt eine Eigenschaft wählen' : 'Du bist dran: Wähle eine Karte'
    case 'defend': {
      const value = tableCard.value?.stats.find((s) => s.name === v.stat)?.value
      return `${oppName.value} spielt ${v.stat} ${value ?? ''} – wähle eine Karte zum Kontern`
    }
    case 'choose_stat':
      return 'Du bist dran: Wähle die stärkste Eigenschaft deiner Karte'
  }
  if (v.phase === 'mulligan') return `Warte, bis ${oppName.value} die Starthand gewählt hat…`
  if (v.phase === 'defend') return `${oppName.value} kontert…`
  return `${oppName.value} ist am Zug…`
})
</script>

<template>
  <div class="board">
    <!-- Kopf: Gegner + Modus-Info + Aufgeben/Verlassen -->
    <div class="top">
      <PlayerBar
        :info="players[game.opp]"
        :player="opp"
        :score-label="mode.scoreLabel"
        :active="!view.outcome && view.turn === game.opp"
      />
      <div class="info">
        <component :is="mode.info" v-if="mode.info" :view="view" />
        <span v-if="game.isSpectator" class="spectating">👁 Zuschauer</span>
      </div>
      <div class="menu">
        <button v-if="game.isSpectator" @click="leave">Verlassen</button>
        <template v-else-if="!view.outcome">
          <button v-if="!confirmForfeit" @click="confirmForfeit = true">Aufgeben</button>
          <span v-else class="confirm">
            Wirklich?
            <button class="danger" @click="forfeit">Ja, aufgeben</button>
            <button @click="confirmForfeit = false">Nein</button>
          </span>
        </template>
      </div>
    </div>

    <!-- Gegnerhand: verdeckt (Spieler) bzw. offen (Zuschauer) -->
    <div class="hand opp">
      <template v-if="opp.hand">
        <GameCard v-for="c in opp.hand" :key="c.id" :card="c" small disabled />
      </template>
      <template v-else>
        <img v-for="n in opp.hand_count" :key="n" class="back" src="/images/card_back.png" alt="" />
      </template>
    </div>

    <!-- Tisch -->
    <div class="table">
      <div class="hint" :class="{ yours: !!allowed }">{{ hint }}</div>

      <div class="center">
        <!-- Angriffskarte offen auf dem Tisch (Classic) -->
        <div v-if="tableCard" class="played">
          <div class="label">{{ attackerIsMe ? 'Dein Angriff' : `${players[view.turn].name} greift an` }}</div>
          <GameCard :card="tableCard" :highlighted-stat="view.stat" played />
        </div>

        <!-- Mulligan -->
        <div v-if="allowed?.kind === 'mulligan'" class="actions">
          <button class="primary" @click="confirmMulligan">
            {{ mulligan.size ? `${mulligan.size} Karte${mulligan.size > 1 ? 'n' : ''} tauschen` : 'Alle behalten' }}
          </button>
        </div>

        <!-- Angriff: Karte gewählt → Eigenschaft wählen -->
        <StatPicker v-if="allowed?.kind === 'attack' && pickedCard" :card="pickedCard" @pick="attack" />

        <!-- Kontern -->
        <div v-if="allowed?.kind === 'defend' && pickedCard" class="actions">
          <button class="primary" @click="defend">
            Mit {{ pickedCard.name }} kontern ({{ pickedCard.stats.find((s) => s.name === view.stat)?.value ?? 0 }})
          </button>
        </div>

        <!-- Supertrumpf: Eigenschaft der obersten Karte -->
        <StatPicker
          v-if="allowed?.kind === 'choose_stat' && me.hand?.[0]"
          :card="me.hand[0]"
          :allowed="allowed.stats"
          @pick="chooseStat"
        />
      </div>
    </div>

    <!-- Eigene Hand (Zuschauer: Spieler auf Platz 0) -->
    <div class="hand mine">
      <GameCard
        v-for="c in me.hand ?? []"
        :key="c.id"
        :card="c"
        :selected="picked === c.id || mulligan.has(c.id)"
        :disabled="!clickable.has(c.id)"
        :small="game.isSpectator"
        :highlighted-stat="allowed?.kind === 'defend' ? view.stat : null"
        @click="onCardClick(c)"
      />
    </div>

    <div class="bottom">
      <PlayerBar
        :info="players[game.me]"
        :player="me"
        :score-label="mode.scoreLabel"
        :active="!view.outcome && view.turn === game.me"
        :is-you="!game.isSpectator"
      />
    </div>

    <BattleOverlay />
    <ResultOverlay @leave="leave" />
  </div>
</template>

<style scoped>
.board {
  min-height: 100vh;
  display: grid;
  grid-template-rows: auto auto 1fr auto auto;
  gap: 10px;
  padding: 12px 16px;
  max-width: 1200px;
  margin: 0 auto;
}
.top,
.bottom {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}
.bottom {
  justify-content: center;
}
.info {
  color: var(--muted);
  display: flex;
  gap: 12px;
  align-items: center;
}
.spectating {
  color: var(--text);
}
.confirm {
  display: flex;
  gap: 6px;
  align-items: center;
}
.hand {
  display: flex;
  justify-content: center;
  gap: 10px;
  flex-wrap: wrap;
  min-height: 60px;
}
.hand.opp .back {
  width: 70px;
  border-radius: 8px;
  box-shadow: 0 4px 10px rgba(0, 0, 0, 0.5);
}
.table {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 16px;
  padding: 8px 0;
}
.hint {
  font-size: 1.15rem;
  padding: 8px 18px;
  border-radius: 999px;
  background: rgba(10, 10, 21, 0.75);
  color: var(--muted);
  text-align: center;
}
.hint.yours {
  color: #fff;
  background: rgba(238, 77, 46, 0.85);
}
.center {
  display: flex;
  gap: 24px;
  align-items: center;
  justify-content: center;
  flex-wrap: wrap;
}
.played {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
}
.label {
  color: var(--muted);
  font-size: 0.85rem;
}
.actions {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
@media (max-width: 700px) {
  .hand.opp .back {
    width: 46px;
  }
}
</style>
