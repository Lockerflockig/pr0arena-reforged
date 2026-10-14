<script setup lang="ts">
// Ergebnis der letzten Runde + Rundenverlauf. Blockiert nie das Spiel:
// Panel am rechten Rand oder kurz eingeblendete Leiste (Spieler-Einstellung).
import { computed, onUnmounted, ref, watch } from 'vue'
import type { Seat } from '../protocol'
import { useGameStore } from '../stores/game'
import { useSettingsStore } from '../stores/settings'
import GameCard from './GameCard.vue'
import { ABILITIES } from '../modes'
import { t } from '../i18n'
import { playerName } from '../utils/players'

/** Kurzform für das Panel: „↯ +10“, „⛉“, „◎“ */
function abilityTags(list: string[] | undefined, bonus: number): string[] {
  return (list ?? []).map((a) =>
    a === 'overload' ? `${ABILITIES.overload.icon} +${bonus}` : (ABILITIES[a as keyof typeof ABILITIES]?.icon ?? a),
  )
}

const BANNER_MS = 2600

const game = useGameStore()
const settings = useSettingsStore()
const battle = computed(() => game.lastBattle)
const log = computed(() => [...(game.view?.log ?? [])].reverse())
const names = computed(() => game.players?.map(playerName) ?? ['', ''])
const bonus = computed(() => Number((game.view?.extra as Record<string, unknown> | undefined)?.overload_bonus ?? 0))
/** Links Gegner, rechts man selbst (Zuschauer: Platz 1 / Platz 0) */
const order = computed<[Seat, Seat]>(() => [game.opp, game.me])

function verdict(winner: Seat | null, blocked?: boolean): string {
  if (winner === null) return t('battle.draw')
  if (blocked) return t('battle.blocked')
  if (game.isSpectator) return t('battle.playerWins', { name: names.value[winner]! })
  return winner === game.me ? t('battle.won') : t('battle.lost')
}

function tone(winner: Seat | null, blocked?: boolean): string {
  if (winner === null || blocked) return 'neutral'
  if (game.isSpectator) return ''
  return winner === game.me ? 'good' : 'bad'
}

/** Schmale Bildschirme, Einstellung „Panel“: Panel als Schublade (sonst verdeckt es das Spielbrett) */
const drawer = ref(false)

const flash = ref(0)
const banner = ref(false)
let timer: ReturnType<typeof setTimeout> | null = null
watch(
  () => game.battleSeq,
  (n) => {
    flash.value = n
    banner.value = true
    if (timer) clearTimeout(timer)
    timer = setTimeout(() => (banner.value = false), BANNER_MS)
  },
)
onUnmounted(() => timer && clearTimeout(timer))
</script>

<template>
  <div class="battle" :class="`mode-${settings.battleDisplay}`">
    <button class="drawer-toggle panel" :aria-expanded="drawer" @click="drawer = !drawer">
      {{ t('battle.history') }}
    </button>
    <div v-if="drawer" class="drawer-backdrop" aria-hidden="true" @click="drawer = false" />
    <aside class="side panel" :class="{ open: drawer }">
      <button class="drawer-close ghost" :aria-label="t('common.close')" @click="drawer = false">✕</button>
      <div class="label">{{ t('battle.lastRound') }}</div>
      <div v-if="battle" :key="flash" class="last flash">
        <div class="stat">{{ battle.stat }}</div>
        <div class="duel">
          <div v-for="seat in order" :key="seat" class="fighter" :class="{ win: battle.winner === seat }">
            <GameCard :card="battle.cards[seat]" small />
            <div class="value num">{{ battle.values[seat] }}</div>
            <div v-if="battle.abilities?.[seat]?.length" class="tags">
              <span v-for="t in abilityTags(battle.abilities[seat], bonus)" :key="t" class="tag">{{ t }}</span>
            </div>
            <div class="who">{{ names[seat] }}</div>
          </div>
        </div>
        <div class="verdict" :class="tone(battle.winner, battle.blocked)">
          {{ verdict(battle.winner, battle.blocked) }}
        </div>
      </div>
      <p v-else-if="!log.length" class="muted empty">{{ t('battle.noRound') }}</p>

      <template v-if="log.length">
        <div class="label">{{ t('battle.history') }}</div>
        <ol class="log">
          <li v-for="r in log" :key="r.round" :class="tone(r.winner, r.blocked)">
            <span class="r num">{{ r.round }}</span>
            <span class="s">{{ r.stat }}<template v-if="r.blocked"> ⛉</template></span>
            <span class="v num">{{ r.values[order[0]] }}:{{ r.values[order[1]] }}</span>
          </li>
        </ol>
      </template>
    </aside>

    <div
        v-if="battle && banner"
        class="banner panel pop-in"
        :class="tone(battle.winner, battle.blocked)"
        @click="banner = false"
      >
        <span class="muted">{{ battle.stat }}</span>
        <span class="num">{{ battle.values[order[0]] }} : {{ battle.values[order[1]] }}</span>
        <strong>{{ verdict(battle.winner, battle.blocked) }}</strong>
    </div>
  </div>
</template>

<style scoped>
.side {
  /* feste Kartengröße in der Seitenleiste, unabhängig vom Spielbrett */
  --card-w-small: 96px;
  position: fixed;
  top: 14px;
  right: 14px;
  bottom: 14px;
  width: 290px;
  overflow-y: auto;
  padding: 14px;
  display: flex;
  flex-direction: column;
  gap: 12px;
  z-index: 5;
  background: rgba(8, 10, 18, 0.78);
}
.empty {
  font-size: 0.85rem;
}
.last {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 10px;
  border-radius: var(--radius-sm);
}
.flash {
  animation: flash 700ms var(--ease);
}
@keyframes flash {
  from {
    background: var(--accent-soft);
  }
  to {
    background: transparent;
  }
}
.stat {
  font-size: 0.8rem;
  letter-spacing: 0.1em;
  text-transform: uppercase;
  color: var(--accent);
}
.duel {
  display: flex;
  gap: 12px;
}
.fighter {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 4px;
  opacity: 0.55;
  transition: opacity var(--med);
}
.fighter.win {
  opacity: 1;
}
.fighter :deep(.card) {
  --w: 100px;
}
.value {
  font-size: 1.5rem;
  font-weight: 600;
}
.fighter.win .value {
  color: var(--good);
}
.tags {
  display: flex;
  gap: 4px;
}
.tag {
  font-size: 0.7rem;
  padding: 1px 6px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--ability);
  color: var(--ability);
  background: var(--ability-soft);
}
.who {
  font-size: 0.72rem;
  color: var(--muted);
  max-width: 100px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.verdict {
  font-weight: 600;
  font-size: 1.05rem;
}
.good {
  color: var(--good);
}
.bad {
  color: var(--bad);
}
.neutral {
  color: var(--muted);
}
.log {
  list-style: none;
  display: flex;
  flex-direction: column;
  gap: 2px;
  font-size: 0.82rem;
}
.log li {
  display: grid;
  grid-template-columns: 22px 1fr auto;
  gap: 8px;
  padding: 4px 8px;
  border-radius: var(--radius-sm);
  color: var(--muted);
}
.log li:nth-child(odd) {
  background: rgba(255, 255, 255, 0.025);
}
.log li.good .v {
  color: var(--good);
}
.log li.bad .v {
  color: var(--bad);
}
.log .r {
  color: var(--faint);
}
.log .s {
  color: var(--text);
}

.banner {
  position: fixed;
  top: 12px;
  left: 50%;
  transform: translateX(-50%);
  z-index: 20;
  display: flex;
  gap: 12px;
  align-items: center;
  padding: 8px 16px;
  border-radius: var(--radius-sm);
  white-space: nowrap;
  cursor: pointer;
  background: rgba(8, 10, 18, 0.92);
}
.banner.good {
  border-color: rgba(93, 252, 155, 0.6);
}
.banner.bad {
  border-color: rgba(255, 93, 115, 0.6);
}

/* Anzeige je nach Spieler-Einstellung */
.mode-panel .banner,
.mode-banner .side {
  display: none;
}
@media (max-width: 1100px) {
  .mode-auto .side {
    display: none;
  }
}

/* Schublade: nur auf schmalen Bildschirmen in der Einstellung „Panel“ */
.drawer-toggle,
.drawer-close,
.drawer-backdrop {
  display: none;
}
@media (max-width: 1100px) {
  /* zu: kurze Leiste wie bei „Automatisch“, dazu der Reiter am Rand */
  .mode-panel .banner {
    display: flex;
  }
  .mode-panel .side {
    display: none;
  }
  .mode-panel .side.open {
    display: flex;
    left: auto;
    top: 0;
    right: 0;
    bottom: 0;
    width: min(300px, 86vw);
    z-index: 46;
    border-radius: 0;
    background: rgba(8, 10, 18, 0.97);
  }
  .mode-panel .drawer-toggle {
    display: block;
    position: fixed;
    right: 0;
    /* neben der Gegnerhand – in der Bildmitte läge er über der Fähigkeitsleiste */
    top: 150px;
    z-index: 30;
    transform: rotate(180deg);
    writing-mode: vertical-rl;
    padding: 12px 6px;
    font-size: 0.75rem;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--muted);
    background: rgba(8, 10, 18, 0.9);
    border-right: none;
  }
  .mode-panel .drawer-backdrop {
    display: block;
    position: fixed;
    inset: 0;
    z-index: 45;
    background: rgba(2, 3, 8, 0.5);
  }
  .mode-panel .drawer-close {
    display: block;
    align-self: flex-end;
    margin: -6px -6px -10px 0;
  }
}
@media (min-width: 1101px) {
  .mode-auto .banner {
    display: none;
  }
}
</style>
