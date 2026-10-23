<script setup lang="ts">
// Spielbrett für Spieler UND Zuschauer. Keine Spielregeln hier: Was klickbar ist,
// steht in `view.allowed` vom Server. Lokal gemerkt wird nur die aktuelle Auswahl.
import { computed, nextTick, ref, watch } from 'vue'
import { isAbility, type Ability, type AllowedAction, type Card, type CardId, type ClientMsg } from '../protocol'
import { send } from '../services/connection'
import { useGameStore } from '../stores/game'
import { useSettingsStore } from '../stores/settings'
import { useSessionStore } from '../stores/session'
import { ABILITIES, modeUi } from '../modes'
import { playSfx } from '../utils/audio'
import GameCard from '../components/GameCard.vue'
import CardBack from '../components/CardBack.vue'
import DeckPile from '../components/DeckPile.vue'
import BattleClash from '../components/BattleClash.vue'
import { motionAllowed } from '../utils/warp'
import PlayerBar from '../components/PlayerBar.vue'
import StatPicker from '../components/StatPicker.vue'
import AbilityBar from '../components/AbilityBar.vue'
import BattlePanel from '../components/BattlePanel.vue'
import ResultOverlay from '../components/ResultOverlay.vue'
import CardPreview from '../components/CardPreview.vue'
import SeriesInterlude from '../components/SeriesInterlude.vue'
import DraftInfo from '../modes/DraftInfo.vue'
import { t } from '../i18n'
import { askConfirm } from '../utils/confirm'
import { playerName } from '../utils/players'
import { pickSpot } from '../utils/emoteSpot'
import { useReportStore } from '../stores/report'
import { useCardBackStore } from '../stores/cardbacks'

const game = useGameStore()
const settings = useSettingsStore()
const cardBacks = useCardBackStore()

// ---------- Emotes ----------
const canEmote = computed(() => settings.emotes && !game.isSpectator && !view.value.outcome)
const emotePicker = ref(false)
function toggleEmotes() {
  emotePicker.value = !emotePicker.value
  if (emotePicker.value && cardBacks.backs === null) send({ type: 'get_card_backs' })
}
/** Was ein Emote nicht verdecken soll: gespielte Karte, Fähigkeiten/Knöpfe, Hände, Spielerleisten, Rundenpanel */
const EMOTE_AVOID = '.table .played, .actions > *, .hand > *, header.top > *, footer.bottom > *, .battle .side, .battle .drawer-toggle'
const emoteStage = ref<HTMLElement | null>(null)
/** Stelle je gezeigtem Emote (Mittelpunkt in px relativ zur Bühne, Verkleinerung), beim Erscheinen einmal ausgewürfelt */
const emoteSpots = ref<Record<string, { x: number; y: number; scale: number }>>({})
/** Ohne freie Stelle (v.a. am Handy) wird das Emote kleiner, bis es in eine Lücke passt */
const EMOTE_SCALES = [1, 0.8, 0.65, 0.5]
const spotKey = (seat: number, key: number) => `${seat}-${key}`
function placeEmote(seat: number, key: number) {
  const stage = emoteStage.value
  if (!stage?.parentElement) return
  const area = stage.getBoundingClientRect()
  const obstacles = [...stage.parentElement.querySelectorAll(EMOTE_AVOID)]
    .map((e) => e.getBoundingClientRect())
    .filter((r) => r.width > 0 && r.height > 0)
    .map((r) => ({ left: r.left - area.left, top: r.top - area.top, width: r.width, height: r.height }))
  const full = area.width < 760 ? { width: 106, height: 106 } : { width: 138, height: 138 }
  // Gegner eher oben, eigene eher unten; Bänder überlappen, damit sich meist eine freie Stelle findet
  const band: [number, number] = seat === game.opp ? [0.08, 0.6] : [0.3, 0.92]
  let best: { x: number; y: number; cover: number; scale: number } | null = null
  for (const scale of EMOTE_SCALES) {
    const spot = pickSpot(area, band, { width: full.width * scale, height: full.height * scale }, obstacles)
    if (!best || spot.cover < best.cover) best = { ...spot, scale }
    if (spot.cover === 0) break
  }
  if (best) emoteSpots.value[spotKey(seat, key)] = { x: best.x, y: best.y, scale: best.scale }
}
watch(
  () => game.emotes.map((e) => e?.key ?? null),
  (keys, old) => {
    keys.forEach((key, seat) => key !== null && key !== old?.[seat] && placeEmote(seat, key))
    // alte Stellen vergessen
    const live = new Set(keys.flatMap((key, seat) => (key === null ? [] : [spotKey(seat, key)])))
    for (const k of Object.keys(emoteSpots.value)) if (!live.has(k)) delete emoteSpots.value[k]
  },
)
/** Gezeigte Emotes an einer zufälligen freien Stelle um die Mitte */
const emoteSlots = computed(() =>
  ([game.opp, game.me] as const).flatMap((seat) => {
    const emote = game.emotes[seat]
    const info = players.value[seat]
    if (!emote || !info) return []
    const spot = emoteSpots.value[spotKey(seat, emote.key)]
    const style = spot
      ? { left: `${spot.x}px`, top: `${spot.y}px`, '--emote-scale': spot.scale }
      : { left: '50%', top: '50%' }
    return [{ seat, emote, style }]
  }),
)
function sendEmote(id: string) {
  emotePicker.value = false
  send({ type: 'emote', id })
}
const session = useSessionStore()
const report = useReportStore()
/** Melden aus dem Spiel: menschlichen Gegner als Vorschlag für „Spieler melden“ */
function openReport() {
  const opp = game.isSpectator ? null : game.players?.[game.opp]
  report.show(opp && !opp.bot ? opp.name : '')
}


const view = computed(() => game.view!)
const players = computed(() => game.players!)
const mode = computed(() => modeUi(view.value.mode))
const me = computed(() => view.value.players[game.me])
const opp = computed(() => view.value.players[game.opp])
const extra = computed(() => view.value.extra as Record<string, unknown>)

/** Hauptaktion (ohne Spezialaktionen wie Scan) */
// (null-sicher: beim Verlassen des Spiels ist der Stand kurz leer, bevor die Ansicht verschwindet)
const main = computed<AllowedAction | null>(() => game.view?.allowed.find((a) => a.kind !== 'special') ?? null)

// ---------- Chaos ----------
const isChaos = computed(() => Array.isArray(extra.value.energy))
const energyOf = (seat: number) =>
  isChaos.value ? { value: Number((extra.value.energy as number[])[seat]), max: Number(extra.value.max_energy) } : null
const bonus = computed(() => Number(extra.value.overload_bonus ?? 0))
const used = computed(() => (extra.value.used ?? [null, null]) as (Ability | null)[])
const scanning = computed(() => extra.value.scanning === true)

// ---------- Scan: Gegnerkarte anklicken → Werte ansehen ----------
const canInspect = computed(() => scanning.value && !game.isSpectator && !!opp.value.hand)
const inspected = ref<CardId | null>(null)
const inspectedCard = computed<Card | null>(() =>
  canInspect.value ? (opp.value.hand?.find((c) => c.id === inspected.value) ?? null) : null,
)
watch(canInspect, (on) => {
  if (!on) inspected.value = null
})
function onOppCardClick(card: Card) {
  inspected.value = inspected.value === card.id ? null : card.id
}

// ---------- lokale Auswahl ----------
// Zurückgesetzt wird nur, wenn sich *für dich* etwas ändert (Phase, Zug, Runde, Aktion) –
// nicht bei jeder neuen Version (z.B. wenn der Gegner seine Starthand bestätigt).
const picked = ref<CardId | null>(null)
const mulligan = ref<Set<CardId>>(new Set())
const ability = ref<Ability | null>(null)
watch(
  () => {
    const v = game.view
    return v ? `${game.current?.game_id}|${v.phase}|${v.turn}|${v.round}|${main.value?.kind ?? '-'}` : ''
  },
  () => {
    picked.value = null
    mulligan.value = new Set()
    ability.value = null
  },
)


const clickable = computed<Set<CardId>>(() => {
  const a = main.value
  return a && 'card_ids' in a ? new Set(a.card_ids) : new Set()
})
const choosingCard = computed(() => clickable.value.size > 0)
// Auswahl bereinigen, wenn Karten/Fähigkeiten nicht mehr gültig sind
watch(clickable, (ids) => {
  if (picked.value !== null && !ids.has(picked.value)) picked.value = null
  if ([...mulligan.value].some((id) => !ids.has(id))) mulligan.value = new Set([...mulligan.value].filter((id) => ids.has(id)))
})
const battleOptions = computed<Ability[]>(() => {
  const a = main.value
  return a && (a.kind === 'attack' || a.kind === 'defend') ? (a.abilities ?? []).filter(isAbility) : []
})
watch(battleOptions, (opts) => {
  if (ability.value && !opts.includes(ability.value)) ability.value = null
})
const pickedCard = computed<Card | null>(() => me.value.hand?.find((c) => c.id === picked.value) ?? null)
/** Offen liegende Angriffskarte (Classic/Chaos) */
// Nachziehen: neue Handkarten fliegen vom Stapel in die Hand
const handMine = ref<HTMLElement | null>(null)
const handOpp = ref<HTMLElement | null>(null)
const DRAW_MS = 420
const DRAW_STAGGER_MS = 90
const DISCARD_MS = 350
/** Bis dahin fliegen getauschte Starthand-Karten zurück auf den Stapel; die neuen kommen erst danach */
let discardUntil = 0
function flyFromDeck(section: HTMLElement | null, cards: Element[]) {
  if (!section || !cards.length || !settings.fx || !motionAllowed()) return
  const pile = section.querySelector('.deck-pile .stack')
  if (!pile) return
  const from = pile.getBoundingClientRect()
  cards.forEach((el, i) => {
    const to = el.getBoundingClientRect()
    if (!to.width) return
    const dx = from.left + from.width / 2 - (to.left + to.width / 2)
    const dy = from.top + from.height / 2 - (to.top + to.height / 2)
    el.animate(
      [
        { transform: `translate(${dx}px, ${dy}px) scale(${from.width / to.width})`, opacity: 0 },
        { transform: 'none', opacity: 1 },
      ],
      // erst nach der Kampf-Animation bzw. dem Ablegen; bis dahin ist die neue Karte unsichtbar
      {
        duration: DRAW_MS,
        delay: Math.max(game.battleAnimLeft(), discardUntil - performance.now(), 0) + i * DRAW_STAGGER_MS,
        easing: 'cubic-bezier(.2,.8,.2,1)',
        fill: 'backwards',
      },
    )
  })
}
/** Karten einer Hand, die neu sind: offene Hand über die IDs, verdeckte über die Anzahl (neue liegen hinten) */
async function animateDraw(section: HTMLElement | null, ids: number[], before: number[] | undefined, count: number, countBefore: number | undefined) {
  await nextTick()
  if (!section) return
  if (ids.length) {
    const old = new Set(before ?? [])
    const els = ids.filter((id) => !old.has(id)).map((id) => section.querySelector(`:scope > [data-card-id="${id}"]`))
    flyFromDeck(section, els.filter((e): e is Element => !!e))
  } else if (count > (countBefore ?? 0)) {
    const backs = [...section.querySelectorAll(':scope > .back')]
    flyFromDeck(section, backs.slice(countBefore ?? 0))
  }
}
/** Starthand tauschen: die abgelegten Karten fliegen zurück auf den Stapel. Läuft vor dem Neuzeichnen (die Karten
 *  sind dann noch im DOM) – als Kopie, weil Vue die echten gleich entfernt. */
function animateDiscard(ids: number[]) {
  const section = handMine.value
  const pile = section?.querySelector('.deck-pile .stack')
  if (!section || !pile || !settings.fx || !motionAllowed()) return
  const to = pile.getBoundingClientRect()
  ids.forEach((id, i) => {
    const el = section.querySelector<HTMLElement>(`:scope > [data-card-id="${id}"]`)
    const r = el?.getBoundingClientRect()
    if (!el || !r?.width) return
    const ghost = el.cloneNode(true) as HTMLElement
    Object.assign(ghost.style, {
      position: 'fixed',
      left: `${r.left}px`,
      top: `${r.top}px`,
      width: `${r.width}px`,
      height: `${r.height}px`,
      margin: '0',
      zIndex: '50',
      pointerEvents: 'none',
    })
    // Größe hängt sonst an Variablen des Bretts
    ghost.style.setProperty('--card-w', `${r.width}px`)
    ghost.style.setProperty('--card-w-small', `${r.width}px`)
    document.body.appendChild(ghost)
    const dx = to.left + to.width / 2 - (r.left + r.width / 2)
    const dy = to.top + to.height / 2 - (r.top + r.height / 2)
    ghost
      .animate(
        [
          { transform: 'none', opacity: 1 },
          { transform: `translate(${dx}px, ${dy}px) scale(${to.width / r.width})`, opacity: 0.2 },
        ],
        { duration: DISCARD_MS, delay: i * DRAW_STAGGER_MS, easing: 'cubic-bezier(.5,0,.75,.4)', fill: 'forwards' },
      )
      .finished.catch(() => {})
      .finally(() => ghost.remove())
  })
  discardUntil = performance.now() + DISCARD_MS + (ids.length - 1) * DRAW_STAGGER_MS
}

const mineIds = computed(() => me.value.hand?.map((c) => c.id) ?? [])
const oppIds = computed(() => opp.value.hand?.map((c) => c.id) ?? [])
watch([mineIds, () => me.value.hand_count], ([ids, n], [before, nBefore]) => animateDraw(handMine.value, ids, before, n, nBefore))
// nur in der Starthand-Phase verlassen Karten die Hand, ohne auf den Tisch zu kommen
watch([mineIds, () => view.value.phase], ([ids], [before, phase]) => {
  if (phase !== 'mulligan' || !before) return
  const gone = before.filter((id) => !ids.includes(id))
  if (gone.length) animateDiscard(gone)
})
watch([oppIds, () => opp.value.hand_count], ([ids, n], [before, nBefore]) => animateDraw(handOpp.value, ids, before, n, nBefore))

const attacker = computed(() => view.value.turn)
const tableCard = computed(() => view.value.players[attacker.value].played)

function act(msg: ClientMsg) {
  // Antwort auf die letzte Aktion steht noch aus → keine Doppel-Klicks
  if (game.waiting) return
  playSfx('select')
  if (send(msg)) game.waiting = true
}

function onCardClick(card: Card) {
  if (!clickable.value.has(card.id)) return
  if (main.value?.kind === 'mulligan') {
    const s = new Set(mulligan.value)
    if (s.has(card.id)) s.delete(card.id)
    else s.add(card.id)
    mulligan.value = s
  } else {
    picked.value = picked.value === card.id ? null : card.id
  }
}


function toggleAbility(a: Ability) {
  ability.value = ability.value === a ? null : a
}

function confirmMulligan() {
  act({ type: 'action', action: { kind: 'mulligan', card_ids: [...mulligan.value] } })
}
function attack(stat: string) {
  if (picked.value === null || game.waiting) return
  if (ability.value) game.playOwnAbility(ability.value)
  act({ type: 'action', action: { kind: 'attack', card_id: picked.value, stat, ability: ability.value ?? undefined } })
}
/** Konter-Wert der gewählten Karte (mit Rapidfire-Bonus, falls beim Kontern erlaubt und gewählt) */
const defendValue = computed(() => {
  const base = pickedCard.value?.stats.find((s) => s.name === view.value.stat)?.value ?? 0
  return ability.value === 'overload' ? Math.min(99, base + bonus.value) : base
})

function defend() {
  if (picked.value === null || game.waiting) return
  if (ability.value) game.playOwnAbility(ability.value)
  act({ type: 'action', action: { kind: 'defend', card_id: picked.value, ability: ability.value ?? undefined } })
}
function chooseStat(stat: string) {
  act({ type: 'action', action: { kind: 'choose_stat', stat } })
}
function scan() {
  if (game.waiting) return
  game.playOwnAbility('scan')
  act({ type: 'action', action: { kind: 'special', name: 'scan' } })
}
async function forfeit() {
  if (await askConfirm(t('game.forfeitConfirm'), { ok: t('game.forfeit'), danger: true })) send({ type: 'forfeit' })
}
function leave() {
  if (game.isSpectator && !view.value.outcome) send({ type: 'spectate_leave' })
  game.clear()
}


// ---------- Hinweiszeile ----------
const hint = computed(() => {
  const v = view.value
  if (v.outcome) return ''
  if (v.phase === 'duel') return main.value?.kind === 'defend' || game.isSpectator ? t('game.duel') : t('game.duelWaiting')
  if (game.isSpectator) {
    if (v.phase === 'mulligan') return t('game.startHand')
    const seat = v.phase === 'defend' ? (v.turn === 0 ? 1 : 0) : v.turn
    return t('game.playerTurn', { name: playerName(players.value[seat]) })
  }
  switch (main.value?.kind) {
    case 'mulligan':
      return t('game.swapStartHand')
    case 'attack':
    case 'choose_stat':
      return t('game.yourTurn')
    case 'defend':
      return t('game.counter')
  }
  return v.phase === 'mulligan' ? t('game.waitingOpponent') : t('game.opponentTurn')
})
const yourMove = computed(() => !!main.value && !view.value.outcome)
/** Am Zug (auch Konter und Starthand): Rand, Hand und Hinweis leuchten – nicht beim Zuschauen */
const myTurn = computed(() => yourMove.value && !game.isSpectator)


/** Spielende (Test-Animationen): Niederlage = „Systemausfall“ auf dem Brett, Sieg = Effekt im Ergebnis-Overlay */
const endClass = computed(() => {
  const o = view.value.outcome
  // erst nach der Kampf-Animation, sonst überlagern sich beide
  if (!o || game.isSpectator || o.winner === null || !settings.fx || !session.feature('end_effects') || game.battleAnim) return ''
  return o.winner === game.me ? 'end-win' : 'end-loss'
})
</script>

<template>
  <div class="board" :class="[`panel-${settings.battleDisplay}`, endClass, { waiting: game.waiting || !!game.battleAnim, chaos: isChaos, 'my-turn': myTurn }]">
    <!-- Kopf -->
    <header class="top">
      <PlayerBar
        :info="players[game.opp]"
        :player="opp"
        :score-label="t(mode.scoreLabel)"
        :active="!view.outcome && view.turn === game.opp"
        :energy="energyOf(game.opp)"
        :mutable="settings.emotes"
        :muted="game.muted[game.opp]"
        @toggle-mute="game.toggleMute(game.opp)"
      />
      <div class="center-info">
        <div class="hint" :class="{ yours: yourMove }">{{ hint }}</div>
        <div class="info muted">
          <!-- Serie (Draft, Turnier): Stand der Serie statt Rundenzahl – in jedem Modus -->
          <DraftInfo v-if="extra.series" :view="view" />
          <component :is="mode.info" v-else-if="mode.info" :view="view" />
          <span v-if="game.isSpectator">· {{ t('game.spectator') }}</span>
        </div>
      </div>
      <div class="menu">
        <button class="ghost" :title="t('report.open')" :aria-label="t('report.open')" @click="openReport">⚑</button>
        <button class="ghost" :title="t('common.settings')" :aria-label="t('common.settings')" @click="settings.open = true">⚙</button>
        <button v-if="game.isSpectator" class="ghost" @click="leave">{{ t('game.leave') }}</button>
        <template v-else-if="!view.outcome">
          <button class="ghost" @click="forfeit">{{ t('game.forfeit') }}</button>
        </template>
      </div>
    </header>

    <!-- Gegnerhand -->
    <section ref="handOpp" class="hand opp" :class="{ scanned: scanning }">
      <DeckPile :count="opp.deck_count" :image="players[game.opp].card_back" mirrored />
      <span v-if="scanning" class="scan-tag">{{ t('game.scan') }}</span>
      <span v-else-if="game.isSpectator && players[game.opp].hides_hand" class="hidden-tag">🔒 {{ t('game.handHidden') }}</span>
      <template v-if="opp.hand">
        <GameCard
          v-for="c in opp.hand"
          :key="c.id"
          :data-card-id="c.id"
          :card="c"
          small
          zoom="down"
          :interactive="canInspect"
          :selected="inspected === c.id"
          @click="onOppCardClick(c)"
        />
      </template>
      <template v-else>
        <CardBack v-for="n in opp.hand_count" :key="n" :image="players[game.opp].card_back" />
      </template>
    </section>

    <!-- Tisch -->
    <section class="table">
      <BattleClash v-if="game.battleAnim" :key="game.battleAnim.key" :battle="game.battleAnim.battle" :mode="game.battleAnim.mode" />
      <div v-if="tableCard && !game.battleAnim" class="played">
        <GameCard
          :card="tableCard"
          zoom="center"
          :highlighted-stat="view.stat"
          :bonus="used[attacker] === 'overload' ? bonus : 0"
        />
        <div class="played-info">
          <span class="label">{{ attacker === game.me && !game.isSpectator ? t('game.yourAttack') : playerName(players[attacker]) }}</span>
          <span v-if="used[attacker]" class="ability-tag">
            {{ ABILITIES[used[attacker]!].icon }} {{ ABILITIES[used[attacker]!].label }}
          </span>
        </div>
      </div>

      <div class="actions">
        <!-- Scan: Werte der angeklickten Gegnerkarte (nur ansehen) -->
        <div v-if="inspectedCard" class="inspect">
          <span class="label">{{ t('game.opponentCard', { name: inspectedCard.name }) }}</span>
          <StatPicker :card="inspectedCard" readonly />
        </div>

        <!-- Starthand -->
        <button v-if="main?.kind === 'mulligan'" class="primary" @click="confirmMulligan">
          {{ mulligan.size ? t('game.swap', { n: mulligan.size }) : t('game.keep') }}
        </button>

        <!-- Chaos: alle Fähigkeiten immer sichtbar (mit Grund, wenn gerade nicht nutzbar) -->
        <AbilityBar
          v-if="isChaos && !game.isSpectator"
          :view="view"
          :me="game.me"
          :selected="ability"
          @scan="scan"
          @toggle="toggleAbility"
        />

        <!-- Angriff: Eigenschaft wählen -->
        <StatPicker
          v-if="main?.kind === 'attack' && pickedCard"
          :card="pickedCard"
          :bonus="ability === 'overload' ? bonus : 0"
          @pick="attack"
        />

        <!-- Kontern -->
        <button v-if="main?.kind === 'defend' && pickedCard" class="primary" @click="defend">
          <template v-if="view.phase === 'duel'">{{ t('game.duelPick') }}</template>
          <template v-else>
            {{ t('game.counter') }}
            <span class="num">{{ defendValue }}</span>
          </template>
        </button>

        <!-- Supertrumpf -->
        <StatPicker
          v-if="main?.kind === 'choose_stat' && me.hand?.[0]"
          :card="me.hand[0]"
          :allowed="main.stats"
          @pick="chooseStat"
        />
      </div>
    </section>

    <!-- Eigene Hand -->
    <section ref="handMine" class="hand mine" :style="{ '--hand-n': Math.max(3, me.hand?.length ?? me.hand_count) }">
      <DeckPile :count="me.deck_count" :image="players[game.me].card_back" />
      <!-- Zuschauer: Spieler hat seine Hand verborgen -->
      <template v-if="!me.hand">
        <span v-if="players[game.me].hides_hand" class="hidden-tag">🔒 {{ t('game.handHidden') }}</span>
        <CardBack v-for="n in me.hand_count" :key="n" :image="players[game.me].card_back" />
      </template>
      <GameCard
        v-for="c in me.hand ?? []"
        :key="c.id"
        :data-card-id="c.id"
        :card="c"
        zoom="up"
        :selected="picked === c.id || mulligan.has(c.id)"
        :interactive="clickable.has(c.id)"
        :dimmed="choosingCard && !clickable.has(c.id)"
        :small="game.isSpectator"
        :highlighted-stat="main?.kind === 'defend' ? view.stat : null"
        @click="onCardClick(c)"
        @enter="onCardClick(c)"
      />
    </section>

    <footer class="bottom">
      <PlayerBar
        :info="players[game.me]"
        :player="me"
        :score-label="t(mode.scoreLabel)"
        :active="!view.outcome && view.turn === game.me"
        :energy="energyOf(game.me)"
        :mutable="settings.emotes && game.isSpectator"
        :muted="game.muted[game.me]"
        @toggle-mute="game.toggleMute(game.me)"
      />
      <!-- Emotes rechts neben dem eigenen Spielerfeld -->
      <div v-if="canEmote" class="emotes">
        <button class="ghost emote-btn" :aria-expanded="emotePicker" :title="t('game.emote')" :aria-label="t('game.emote')" @click="toggleEmotes">
        <svg viewBox="0 0 24 24" width="17" height="17" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
          <path d="M4 5.5h16v10H10l-4.5 3.5v-3.5H4z" />
          <path d="M9 9.5h.01M15 9.5h.01M9.2 12.3c1.6 1.2 4 1.2 5.6 0" />
        </svg>
        </button>
        <div v-if="emotePicker" class="emote-picker panel pop-in" role="menu">
          <p v-if="cardBacks.backs === null" class="muted small">{{ t('common.loading') }}</p>
          <p v-else-if="!cardBacks.slotEmotes.length" class="muted small">{{ t('game.noEmotes') }}</p>
          <button v-for="e in cardBacks.slotEmotes" :key="e.id" class="ghost" role="menuitem" :title="e.name" @click="sendEmote(e.id)">
            <img :src="e.image" :alt="e.name" />
          </button>
        </div>
      </div>
    </footer>

    <!-- Emotes: zufällige freie Stelle um die Mitte, klickt man durch (Gegner oben, eigene unten) -->
    <div ref="emoteStage" class="emote-stage" aria-live="polite">
      <div v-for="s in emoteSlots" :key="s.seat + '-' + s.emote.key" class="emote-spot" :style="s.style">
        <div class="emote-show pop-in">
          <img :src="s.emote.image" :alt="s.emote.name" />
        </div>
      </div>
    </div>

    <BattlePanel />
    <ResultOverlay @leave="leave" />
    <SeriesInterlude />
    <CardPreview />
  </div>
</template>

<style scoped>
.board {
  /* Kartengröße passt sich dem Fenster an (Desktop). Höhe: Gegnerhand + Tisch + eigene Hand
     (~3,9 Kartenbreiten bei 2:3) plus ~240px für Kopf, Fuß und Abstände; Breite: Platz für ~5 Handkarten. */
  --card-base: clamp(120px, min(calc(25vh - 60px), 15vw), 320px);
  --card-w: var(--card-base);
  --card-w-small: calc(var(--card-base) * 0.6);
  --card-back-w: calc(var(--card-base) * 0.45);
  min-height: 100vh;
  display: grid;
  grid-template-rows: auto auto 1fr auto auto;
  gap: 14px;
  padding: 14px 18px;
  max-width: 1600px;
  margin: 0 auto;
}
@media (min-width: 1101px) {
  .board.panel-auto,
  .board.panel-panel {
    padding-right: 320px;
    max-width: 1920px;
  }
  /* Emotes in der Mitte des Spielfelds, nicht des Fensters */
  .board.panel-auto .emote-stage,
  .board.panel-panel .emote-stage {
    right: 320px;
  }
}
/* Während eine Aktion unterwegs ist: kein zweiter Klick */
.board.waiting .actions,
.board.waiting .hand.mine {
  pointer-events: none;
}
.top {
  display: grid;
  grid-template-columns: auto 1fr auto;
  align-items: center;
  gap: 16px;
}
.center-info {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 4px;
}
.hint {
  font-size: 1.05rem;
  font-weight: 600;
  padding: 6px 16px;
  border-radius: var(--radius-sm);
  color: var(--muted);
  border: 1px solid var(--line);
  transition:
    color var(--fast),
    border-color var(--fast),
    background var(--fast);
}
.hint.yours {
  color: var(--accent-ink);
  border-color: var(--accent);
  background: var(--accent);
  /* beim Zugbeginn kurz aufploppen, dann ruhig pulsieren */
  animation:
    turn-pop 0.45s ease-out,
    turn-ring 1.8s ease-out 0.45s infinite;
}
@keyframes turn-pop {
  0% {
    transform: scale(0.85);
    box-shadow: 0 0 0 0 rgba(94, 231, 255, 0.7);
  }
  60% {
    transform: scale(1.12);
  }
  100% {
    transform: scale(1);
    box-shadow: 0 0 0 14px rgba(94, 231, 255, 0);
  }
}
@keyframes turn-ring {
  0% {
    box-shadow: 0 0 0 0 rgba(94, 231, 255, 0.55);
  }
  70%,
  100% {
    box-shadow: 0 0 0 12px rgba(94, 231, 255, 0);
  }
}
/* Am Zug: Bildschirmrand leuchtet und die eigene Hand bekommt einen Schein */
.board.my-turn::after {
  content: '';
  position: fixed;
  inset: 0;
  pointer-events: none;
  z-index: 30;
  box-shadow:
    inset 0 0 0 2px rgba(94, 231, 255, 0.45),
    inset 0 0 70px rgba(94, 231, 255, 0.18);
  animation: turn-edge 2.4s ease-in-out infinite;
}
@keyframes turn-edge {
  0%,
  100% {
    opacity: 0.55;
  }
  50% {
    opacity: 1;
  }
}
/* als Hintergrund der Hand (kein Pseudo-Element: das läge über den Karten oder bräuchte einen Stapelkontext,
   der die vergrößerte Karte einsperrt) */
.board.my-turn .hand.mine {
  background: radial-gradient(ellipse 60% 70% at 50% 75%, rgba(94, 231, 255, 0.16), rgba(94, 231, 255, 0) 100%);
}
.info {
  font-size: 0.82rem;
}
.menu {
  display: flex;
  gap: 6px;
  align-items: center;
  justify-content: flex-end;
}

.hand {
  display: flex;
  justify-content: center;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
  min-height: 70px;
  position: relative;
}
.hand.mine {
  /* eigene Handkarten etwas kleiner als die Tischkarte */
  --card-w: calc(var(--card-base) * 0.9);
  gap: 14px;
  padding-top: 14px;
  /* Abstand zur Spielerleiste (Wert-Badge ragt unten aus der Karte) */
  padding-bottom: 20px;
}
.hand.opp.scanned {
  padding: 10px;
  border-radius: var(--radius);
  border: 1px dashed rgba(166, 139, 255, 0.5);
  background: var(--ability-soft);
}
.hidden-tag {
  position: absolute;
  top: -10px;
  /* mittig über den Kartenrücken (die Hand-Zeile ist breiter als die Karten) */
  left: 50%;
  transform: translateX(-50%);
  white-space: nowrap;
  font-size: 0.72rem;
  padding: 2px 8px;
  border-radius: var(--radius-sm);
  background: var(--bg);
  border: 1px solid var(--line, rgba(255, 255, 255, 0.2));
  color: var(--muted);
}
.scan-tag {
  position: absolute;
  top: -10px;
  left: 12px;
  font-size: 0.72rem;
  padding: 2px 8px;
  border-radius: var(--radius-sm);
  background: var(--bg);
  border: 1px solid var(--ability);
  color: var(--ability);
}

.table {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 28px;
  flex-wrap: wrap;
  padding: 18px 0;
}
.played {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
}
.played-info {
  /* Platz für das Wert-Badge an der Kartenunterkante */
  margin-top: 8px;
  display: flex;
  gap: 8px;
  align-items: center;
}
.ability-tag {
  font-size: 0.75rem;
  padding: 2px 8px;
  border-radius: var(--radius-sm);
  background: var(--ability-soft);
  border: 1px solid var(--ability);
  color: var(--ability);
}
.actions {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 12px;
}
.inspect {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
}
.inspect .label {
  color: var(--ability);
}
.actions > button.primary {
  min-width: 160px;
  padding: 10px 22px;
  font-size: 1rem;
}
.bottom {
  display: flex;
  justify-content: center;
  align-items: center;
  gap: 10px;
}

/* ---------- Spielende (Test) ----------
   Niederlage: Bild glitcht (Streifen verschoben, Farbversatz), danach entsättigt und dunkel;
   die eigenen Handkarten fallen nacheinander aus dem Bild. Bleibt so, bis man das Spiel verlässt. */
/* nur die Teile des Bretts – ein Filter auf .board träfe auch das Ergebnis-Overlay darin */
.board.end-loss > header,
.board.end-loss > section,
.board.end-loss > footer {
  animation: board-glitch 1100ms steps(1) both;
}
@keyframes board-glitch {
  0% {
    transform: translate(-6px, 0);
    filter: hue-rotate(80deg) saturate(2);
    clip-path: inset(10% 0 55% 0);
  }
  10% {
    transform: translate(5px, 2px);
    filter: none;
    clip-path: inset(40% 0 20% 0);
  }
  20% {
    transform: translate(-3px, -2px);
    filter: hue-rotate(-60deg) contrast(1.6);
    clip-path: none;
  }
  32% {
    transform: translate(4px, 0);
    filter: brightness(1.8);
    clip-path: inset(0 0 70% 0);
  }
  44% {
    transform: none;
    filter: none;
    clip-path: none;
  }
  56% {
    transform: translate(-2px, 1px);
    filter: hue-rotate(40deg);
    clip-path: inset(60% 0 5% 0);
  }
  70% {
    transform: none;
    filter: grayscale(0.6) brightness(0.8);
    clip-path: none;
  }
  100% {
    transform: none;
    filter: grayscale(1) brightness(0.5);
    clip-path: none;
  }
}
.board.end-loss .hand.mine :deep(.card) {
  animation: card-fall 1300ms cubic-bezier(0.55, 0, 0.75, 0.2) 500ms forwards;
}
.board.end-loss .hand.mine :deep(.card:nth-child(2)) {
  animation-delay: 650ms;
  --fall-rot: -14deg;
}
.board.end-loss .hand.mine :deep(.card:nth-child(3)) {
  animation-delay: 800ms;
  --fall-rot: 22deg;
}
@keyframes card-fall {
  to {
    transform: translateY(110vh) rotate(var(--fall-rot, 9deg));
    opacity: 0.2;
  }
}
/* Sieg: Brett leuchtet kurz auf, bevor das Ergebnis erscheint */
.board.end-win > header,
.board.end-win > section,
.board.end-win > footer {
  animation: board-win 1200ms ease both;
}
@keyframes board-win {
  30% {
    filter: brightness(1.35) saturate(1.2);
  }
  100% {
    filter: brightness(0.85);
  }
}

/* ---------- Handy (Hochformat) ----------
   Alles soll ohne Scrollen auf den Bildschirm passen: Kartenbreite aus Bildschirmbreite (3 Handkarten)
   und -höhe (Gegnerhand + Tisch + eigene Hand ≈ 4,2 Kartenbreiten plus ~340px für Leisten, Knöpfe und
   Beschriftung; mit Fähigkeiten-Leiste (Chaos/Adventure) noch eine Zeile mehr). */
@media (max-width: 760px) {
  .board {
    --card-base: clamp(70px, min(calc((100vw - 40px) / 3), calc((100svh - 340px) / 4.2)), 160px);
    --card-back-w: calc(var(--card-base) * 0.4);
    min-height: 100svh;
    padding: 8px;
    gap: 8px;
    overflow-x: hidden;
  }
  .board.chaos {
    --card-base: clamp(70px, min(calc((100vw - 40px) / 3), calc((100svh - 400px) / 4.2)), 160px);
  }
  .top {
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 8px;
  }
  .center-info {
    grid-column: 1 / -1;
    order: 3;
  }
  .hint {
    font-size: 0.95rem;
    padding: 4px 12px;
  }
  .menu {
    gap: 4px;
    flex-wrap: wrap;
  }
  .menu button {
    padding: 6px 10px;
  }
  .hand {
    gap: 6px;
    min-height: 0;
  }
  .hand.mine {
    /* auf dem Handy sind die Handkarten das Wichtigste → volle Breite, alle in einer Reihe
       (wer nicht anfängt, hat eine Karte mehr: `--hand-n` aus der Anzahl) */
    --card-w: min(var(--card-base), calc((100vw - 16px - (var(--hand-n, 3) - 1) * 8px) / var(--hand-n, 3)));
    flex-wrap: nowrap;
    gap: 8px;
    padding-top: 8px;
    padding-bottom: 16px;
  }
  .hand.opp.scanned {
    padding: 12px 6px 6px;
  }
  .table {
    gap: 10px;
    padding: 4px 0;
  }
  .actions {
    width: 100%;
    gap: 8px;
  }
  .actions > button.primary {
    min-width: 0;
    width: min(100%, 320px);
  }
}
.emotes {
  position: relative;
  display: inline-flex;
}
.emote-btn {
  display: inline-grid;
  place-items: center;
  width: 44px;
  height: 44px;
  padding: 0;
}
.emote-btn svg {
  width: 22px;
  height: 22px;
}
/* öffnet nach oben, über der eigenen Hand – rechtsbündig (der Knopf sitzt rechts, am Handy am Rand) */
.emote-picker {
  position: absolute;
  bottom: calc(100% + 8px);
  right: 0;
  max-width: calc(100vw - 16px);
  z-index: 40;
  display: grid;
  grid-template-columns: repeat(4, 72px);
  gap: 6px;
  padding: 10px;
  max-height: 260px;
  overflow-y: auto;
  background: rgba(10, 12, 22, 0.97);
}
.emote-picker p {
  grid-column: 1 / -1;
  width: min(260px, calc(100vw - 40px));
  margin: 0;
}
.emote-picker button {
  padding: 4px;
}
.emote-stage {
  position: fixed;
  inset: 0;
  z-index: 70;
  pointer-events: none;
}
/* Stelle kommt aus emoteSlots; zentriert über den Wrapper, weil die Einblend-Animation transform nutzt */
.emote-spot {
  position: absolute;
  transform: translate(-50%, -50%) scale(var(--emote-scale, 1));
}
.emote-show {
  opacity: 0.92;
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 2px;
}
.emote-show img {
  width: 128px;
  height: 128px;
  object-fit: contain;
  display: block;
  filter: drop-shadow(0 6px 14px rgba(0, 0, 0, 0.6));
}
@media (max-width: 760px) {
  .emote-show img {
    width: 96px;
    height: 96px;
  }
}
.emote-picker img {
  width: 64px;
  height: 64px;
  object-fit: contain;
  display: block;
}
</style>
