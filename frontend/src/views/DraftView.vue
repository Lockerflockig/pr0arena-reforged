<script setup lang="ts">
// Draft-Runde: pro Runde drei gleich starke Karten, eine wählen. Danach startet das Spiel mit diesem Deck.
// Optional vorher die Sperrphase: jeder sperrt geheim eine Booster-Serie.
import { computed, onMounted, onUnmounted, ref } from 'vue'
import type { Card, DraftCard } from '../protocol'
import { send } from '../services/connection'
import { useDraftStore } from '../stores/draft'
import { askConfirm } from '../utils/confirm'
import { playSfx } from '../utils/audio'
import GameCard from '../components/GameCard.vue'
import CardPreview from '../components/CardPreview.vue'
import { t, tp } from '../i18n'
import { packImage, setLabel } from '../sets'
import { rarityName, rarityTier } from '../utils/rarity'

const draft = useDraftStore()
const d = computed(() => draft.state!)

/** DraftCard → Karte fürs Anzeigen (GameCard) */
const asCard = (c: DraftCard, i: number): Card => ({ id: i, base_card_id: c.id, name: c.name, image_url: c.image, stats: c.stats })

const chosen = computed(() => d.value.chosen)
const waitingFor = computed(() => d.value.players.filter((p) => !p.done).map((p) => p.name))

function pick(i: number) {
  if (chosen.value !== null || draft.busy || d.value.finished) return
  playSfx('select')
  if (send({ type: 'draft_pick', index: i })) draft.busy = true
}

function ban(set: string | null) {
  if (!d.value.banning || d.value.ban_chosen || draft.busy) return
  playSfx('select')
  if (send({ type: 'draft_ban', set })) draft.busy = true
}

/** Nach der Sperrphase: gesperrte Serien und wer sie gesperrt hat */
const bannedList = computed(() =>
  d.value.banned
    .map((set) =>
      t('draft.bannedBy', {
        set: setLabel(set),
        names: d.value.bans
          .filter((b) => b.set === set)
          .map((b) => b.name)
          .join(', '),
      }),
    )
    .join(' · '),
)
/** Jemand hat gesperrt, aber nicht alles gilt (es bleiben mindestens zwei Serien) */
const banSkipped = computed(() => d.value.bans.some((b) => b.set && !d.value.banned.includes(b.set)))

async function leave() {
  if (await askConfirm(t('draft.leaveConfirm'), { ok: t('draft.leave'), danger: true })) send({ type: 'forfeit' })
}

// Countdown: Restzeit vom Server, lokal heruntergezählt
const now = ref(performance.now())
let timer = 0
onMounted(() => {
  timer = window.setInterval(() => (now.value = performance.now()), 250)
})
onUnmounted(() => {
  window.clearInterval(timer)
})
const remaining = computed(() => Math.max(0, d.value.remaining_ms - (now.value - draft.receivedAt)))
const share = computed(() => (d.value.total_ms ? remaining.value / d.value.total_ms : 0))

</script>

<template>
  <div class="draft">
    <header>
      <div>
        <h1>{{ d.title }}</h1>
        <div class="muted">{{ d.banning ? t('draft.banTitle') : t('draft.round', { n: d.round, total: d.rounds }) }}</div>
        <div v-if="!d.banning && d.ban_options.length" class="bans muted small">
          {{ d.banned.length ? t('draft.bannedList', { list: bannedList }) : t('draft.noneBanned') }}
          <span v-if="banSkipped"> – {{ t('draft.banSkipped') }}</span>
        </div>
      </div>
      <div class="players">
        <span v-for="p in d.players" :key="p.name" class="chip" :class="{ done: p.done || d.finished }">
          {{ p.name }} <span aria-hidden="true">{{ p.done || d.finished ? '✓' : '…' }}</span>
        </span>
      </div>
      <button class="ghost" @click="leave">{{ t('draft.leave') }}</button>
    </header>

    <section v-if="d.banning" class="offer-area">
      <div class="timer" :class="{ low: share < 0.25 }" role="progressbar" :aria-valuenow="Math.ceil(remaining / 1000)">
        <span :style="{ width: share * 100 + '%' }" />
      </div>
      <h2>
        {{ !d.ban_chosen ? t('draft.banPick') : waitingFor.length ? t('draft.waiting', { names: waitingFor.join(', ') }) : t('draft.allChosen') }}
        <span class="muted small">{{ t('draft.secondsLeft', { n: Math.ceil(remaining / 1000) }) }}</span>
      </h2>
      <p class="muted small ban-hint">{{ t('draft.banHint') }}</p>
      <div class="ban-options">
        <button
          v-for="o in d.ban_options"
          :key="o.set"
          class="ban-pack"
          :class="{ chosen: d.my_ban === o.set, other: d.ban_chosen && d.my_ban !== o.set }"
          :disabled="d.ban_chosen || draft.busy"
          :aria-pressed="d.my_ban === o.set"
          @click="ban(o.set)"
        >
          <span class="art" :class="{ drawn: !packImage(o.image, [o.set]) }">
            <img v-if="packImage(o.image, [o.set])" :src="packImage(o.image, [o.set])" alt="" />
            <span v-else class="art-name">{{ setLabel(o.set) }}</span>
            <span v-if="d.my_ban === o.set" class="stamp">{{ t('draft.banned') }}</span>
          </span>
          <span class="name">{{ setLabel(o.set) }}</span>
          <span class="muted small">{{ tp('draft.banCards', o.cards) }}</span>
        </button>
      </div>
      <button class="ghost" :disabled="d.ban_chosen || draft.busy" @click="ban(null)">
        {{ d.ban_chosen && !d.my_ban ? t('draft.noBanChosen') : t('draft.noBan') }}
      </button>
      <p class="muted small">{{ t('draft.banAuto') }}</p>
    </section>
    <section v-else-if="!d.finished" class="offer-area">
      <div class="timer" :class="{ low: share < 0.25 }" role="progressbar" :aria-valuenow="Math.ceil(remaining / 1000)">
        <span :style="{ width: share * 100 + '%' }" />
      </div>
      <h2>
        {{ chosen === null ? t('draft.pick') : waitingFor.length ? t('draft.waiting', { names: waitingFor.join(', ') }) : t('draft.allChosen') }}
        <span class="muted small">{{ t('draft.secondsLeft', { n: Math.ceil(remaining / 1000) }) }}</span>
      </h2>
      <div class="offer">
        <div
          v-for="(c, i) in d.offer"
          :key="c.id + '-' + i"
          class="pick"
          :class="[`rarity-${rarityTier(c.rarity)}`, { chosen: chosen === i, other: chosen !== null && chosen !== i }]"
        >
          <GameCard
            :card="asCard(c, i)"
            zoom="center"
            :interactive="chosen === null && !draft.busy"
            :selected="chosen === i"
            :dimmed="chosen !== null && chosen !== i"
            @click="pick(i)"
            @enter="pick(i)"
          />
          <span v-if="c.version" class="rarity" :class="`tier-${rarityTier(c.rarity)}`">{{ rarityName(c.version) }}</span>
        </div>
      </div>
      <p class="muted small">{{ t('draft.autoPick') }}</p>
    </section>
    <section v-else class="finished panel">
      <span class="spinner" /> {{ t('draft.finished') }}
    </section>

    <section class="deck panel">
      <h2>{{ t('draft.yourDeck', { n: d.picks.length, total: d.rounds }) }}</h2>
      <div class="picks">
        <GameCard v-for="(c, i) in d.picks" :key="'p' + i" :card="asCard(c, 1000 + i)" small zoom="up" />
      </div>
      <template v-for="o in d.opponents" :key="o.name">
        <h2>{{ t('draft.picksOf', { name: o.name }) }}</h2>
        <div class="picks">
          <GameCard v-for="(c, i) in o.picks" :key="o.name + i" :card="asCard(c, 2000 + i)" small zoom="up" />
        </div>
      </template>
    </section>
    <!-- Handy: Karte gedrückt halten → groß (wie im Spiel) -->
    <CardPreview />
  </div>
</template>

<style scoped>
.draft {
  --card-w: clamp(150px, min(30vh, 26vw), 260px);
  --card-w-small: 90px;
  max-width: 1100px;
  margin: 0 auto;
  padding: 18px;
  display: flex;
  flex-direction: column;
  gap: 16px;
}
header {
  display: flex;
  align-items: center;
  gap: 16px;
  flex-wrap: wrap;
}
header h1 {
  font-size: 1.4rem;
  margin: 0;
}
.players {
  flex: 1;
  display: flex;
  gap: 6px;
  flex-wrap: wrap;
  justify-content: flex-end;
}
.chip.done {
  border-color: var(--accent);
  color: var(--accent);
}
h2 {
  font-size: 1rem;
  font-weight: 600;
  margin: 0;
  display: flex;
  gap: 10px;
  align-items: baseline;
}
.offer-area {
  display: flex;
  flex-direction: column;
  gap: 12px;
  align-items: center;
}
.timer {
  width: 100%;
  height: 4px;
  background: var(--surface-2);
  border-radius: 2px;
  overflow: hidden;
}
.timer span {
  display: block;
  height: 100%;
  background: var(--accent);
  transition: width 0.25s linear;
}
.timer.low span {
  background: var(--danger, #ff5d6c);
}
.offer {
  display: flex;
  gap: 18px;
  justify-content: center;
  flex-wrap: wrap;
}
.pick {
  width: var(--card-w);
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 6px;
}
.ban-hint {
  margin: 0;
  text-align: center;
}
.ban-options {
  display: flex;
  gap: 16px;
  justify-content: center;
  flex-wrap: wrap;
}
.ban-pack {
  width: clamp(110px, 16vw, 160px);
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 4px;
  padding: 8px;
  background: none;
  border: 1px solid transparent;
  border-radius: var(--radius);
  color: inherit;
  transition:
    transform var(--fast),
    opacity var(--fast),
    border-color var(--fast);
}
.ban-pack:not(:disabled):hover {
  transform: translateY(-3px);
  border-color: var(--bad);
}
.ban-pack.chosen {
  border-color: var(--bad);
}
.ban-pack.other {
  opacity: 0.45;
}
.ban-pack:disabled {
  cursor: default;
}
/* Packbild wie im Shop; ohne Bild gezeichnet */
.art {
  position: relative;
  width: 100%;
  aspect-ratio: 2 / 3;
  border-radius: 8px;
  overflow: hidden;
  display: grid;
  place-items: center;
}
.art img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}
.art.drawn {
  background:
    linear-gradient(115deg, transparent 30%, rgba(255, 255, 255, 0.18) 45%, transparent 60%),
    linear-gradient(160deg, #1b2a4a, #3a1f5c 55%, #0d1a33);
  border: 1px solid var(--line-strong);
}
.art-name {
  padding: 10px;
  text-align: center;
  font-weight: 700;
  letter-spacing: 0.04em;
  text-transform: uppercase;
  font-size: 0.85rem;
}
.stamp {
  position: absolute;
  inset: auto 0 40% 0;
  padding: 4px 0;
  transform: rotate(-12deg);
  background: var(--bad);
  color: #fff;
  font-weight: 800;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  text-align: center;
}
.ban-pack .name {
  font-weight: 600;
  font-size: 0.9rem;
}
.bans {
  margin-top: 2px;
}
/* Seltenheit (nur Optik): Leuchten und Name in den Farben der Booster-Packs */
.pick.rarity-1 :deep(.card:not(.selected)) {
  box-shadow:
    0 8px 24px rgba(0, 0, 0, 0.45),
    0 0 12px rgba(94, 231, 255, 0.45);
}
.pick.rarity-2 :deep(.card:not(.selected)) {
  box-shadow:
    0 8px 24px rgba(0, 0, 0, 0.45),
    0 0 16px rgba(255, 120, 200, 0.55);
}
.pick.rarity-3 :deep(.card:not(.selected)) {
  box-shadow:
    0 8px 24px rgba(0, 0, 0, 0.45),
    0 0 22px rgba(255, 209, 102, 0.8);
}
.rarity {
  font-size: 0.8rem;
  color: var(--muted);
}
.rarity.tier-1 {
  color: var(--accent);
}
.rarity.tier-2 {
  color: #ff8ad8;
}
.rarity.tier-3 {
  color: #ffd166;
}
.finished {
  padding: 18px;
  display: flex;
  gap: 10px;
  align-items: center;
  justify-content: center;
}
.deck {
  padding: 14px 16px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}
.picks {
  display: flex;
  gap: 8px;
  flex-wrap: wrap;
  min-height: 40px;
}
@media (max-width: 760px) {
  .draft {
    --card-w: min(29vw, 150px);
    --card-w-small: 64px;
    padding: 12px;
  }
  .offer {
    gap: 8px;
    flex-wrap: nowrap;
  }
  .ban-options {
    gap: 8px;
  }
  .ban-pack {
    width: calc((100vw - 24px - 2 * 8px) / 3);
    padding: 4px;
  }
    }
</style>
