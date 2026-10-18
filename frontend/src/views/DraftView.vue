<script setup lang="ts">
// Draft-Runde: pro Runde drei gleich starke Karten, eine wählen. Danach startet das Spiel mit diesem Deck.
import { computed, onMounted, onUnmounted, ref } from 'vue'
import type { Card, DraftCard } from '../protocol'
import { send } from '../services/connection'
import { useDraftStore } from '../stores/draft'
import { askConfirm } from '../utils/confirm'
import { playSfx } from '../utils/audio'
import GameCard from '../components/GameCard.vue'
import { t } from '../i18n'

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

async function leave() {
  if (await askConfirm(t('draft.leaveConfirm'), { ok: t('draft.leave'), danger: true })) send({ type: 'forfeit' })
}

// Countdown: Restzeit vom Server, lokal heruntergezählt
const now = ref(performance.now())
let timer = 0
onMounted(() => {
  timer = window.setInterval(() => (now.value = performance.now()), 250)
  window.addEventListener('keydown', onKey)
})
onUnmounted(() => {
  window.clearInterval(timer)
  window.removeEventListener('keydown', onKey)
})
const remaining = computed(() => Math.max(0, d.value.remaining_ms - (now.value - draft.receivedAt)))
const share = computed(() => (d.value.total_ms ? remaining.value / d.value.total_ms : 0))

/** 1–3: Karte wählen */
function onKey(e: KeyboardEvent) {
  if (e.target instanceof HTMLInputElement) return
  const n = Number(e.key)
  if (Number.isInteger(n) && n >= 1 && n <= d.value.offer.length) pick(n - 1)
}
</script>

<template>
  <div class="draft">
    <header>
      <div>
        <h1>{{ d.title }}</h1>
        <div class="muted">{{ t('draft.round', { n: d.round, total: d.rounds }) }}</div>
      </div>
      <div class="players">
        <span v-for="p in d.players" :key="p.name" class="chip" :class="{ done: p.done || d.finished }">
          {{ p.name }} <span aria-hidden="true">{{ p.done || d.finished ? '✓' : '…' }}</span>
        </span>
      </div>
      <button class="ghost" @click="leave">{{ t('draft.leave') }}</button>
    </header>

    <section v-if="!d.finished" class="offer-area">
      <div class="timer" :class="{ low: share < 0.25 }" role="progressbar" :aria-valuenow="Math.ceil(remaining / 1000)">
        <span :style="{ width: share * 100 + '%' }" />
      </div>
      <h2>
        {{ chosen === null ? t('draft.pick') : waitingFor.length ? t('draft.waiting', { names: waitingFor.join(', ') }) : t('draft.allChosen') }}
        <span class="muted small">{{ t('draft.secondsLeft', { n: Math.ceil(remaining / 1000) }) }}</span>
      </h2>
      <div class="offer">
        <div v-for="(c, i) in d.offer" :key="c.id + '-' + i" class="pick" :class="{ chosen: chosen === i, other: chosen !== null && chosen !== i }">
          <GameCard
            :card="asCard(c, i)"
            zoom="center"
            :interactive="chosen === null && !draft.busy"
            :selected="chosen === i"
            :dimmed="chosen !== null && chosen !== i"
            @click="pick(i)"
            @enter="pick(i)"
          />
          <div class="meta muted small">
            <kbd>{{ i + 1 }}</kbd> {{ t('draft.tier', { n: c.tier }) }} · {{ t('draft.rating', { n: c.rating }) }}
          </div>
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
.pick .meta {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 4px 6px;
  align-items: center;
  text-align: center;
}
kbd {
  border: 1px solid var(--line);
  border-radius: 4px;
  padding: 0 5px;
  font-size: 0.75rem;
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
  .pick .meta {
    font-size: 0.7rem;
  }
  kbd {
    display: none;
  }
}
</style>
