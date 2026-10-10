<script setup lang="ts">
// Ergebnis der letzten Runde + Rundenverlauf. Blockiert nie das Spiel:
// Desktop = festes Seitenpanel, schmale Bildschirme = kurz eingeblendete Leiste.
import { computed, onUnmounted, ref, watch } from 'vue'
import type { Seat } from '../protocol'
import { useGameStore } from '../stores/game'
import { useSettingsStore } from '../stores/settings'
import GameCard from './GameCard.vue'

const BANNER_MS = 3000

const game = useGameStore()
const settings = useSettingsStore()
const battle = computed(() => game.lastBattle)
const log = computed(() => [...(game.view?.log ?? [])].reverse())
const names = computed(() => game.players?.map((p) => p.name) ?? ['', ''])
/** Links Gegner, rechts man selbst (Zuschauer: Platz 1 / Platz 0) */
const order = computed<[Seat, Seat]>(() => [game.opp, game.me])

function verdict(winner: Seat | null): string {
  if (winner === null) return 'Unentschieden'
  if (game.isSpectator) return `${names.value[winner]} gewinnt`
  return winner === game.me ? 'Gewonnen' : 'Verloren'
}

function tone(winner: Seat | null): string {
  if (winner === null || game.isSpectator) return ''
  return winner === game.me ? 'good' : 'bad'
}

// Aufleuchten bei neuer Runde; auf schmalen Bildschirmen kurz als Leiste zeigen
const flash = ref(false)
const banner = ref(false)
let timer: ReturnType<typeof setTimeout> | null = null
watch(
  () => game.battleSeq,
  () => {
    flash.value = false
    requestAnimationFrame(() => (flash.value = true))
    banner.value = true
    if (timer) clearTimeout(timer)
    timer = setTimeout(() => (banner.value = false), BANNER_MS)
  },
)
onUnmounted(() => timer && clearTimeout(timer))
</script>

<template>
  <div class="battle" :class="`mode-${settings.battleDisplay}`">
  <!-- Seitenpanel -->
  <aside class="panel">
    <h3>Letzte Runde</h3>
    <div v-if="battle" class="last" :class="{ flash }">
      <div class="stat">{{ battle.stat }}</div>
      <div class="duel">
        <div v-for="seat in order" :key="seat" class="side" :class="{ win: battle.winner === seat }">
          <GameCard :card="battle.cards[seat]" small :highlighted-stat="battle.stat" />
          <div class="value">{{ battle.values[seat] }}</div>
          <div class="who">{{ names[seat] }}</div>
        </div>
      </div>
      <div class="verdict" :class="tone(battle.winner)">{{ verdict(battle.winner) }}</div>
    </div>
    <p v-else class="empty">Noch keine Runde gespielt.</p>

    <template v-if="log.length">
      <h3>Verlauf</h3>
      <ol class="log">
        <li v-for="r in log" :key="r.round" :class="tone(r.winner)">
          <span class="round">{{ r.round }}</span>
          <span class="what">{{ r.stat }}</span>
          <span class="vals">{{ r.values[order[0]] }} : {{ r.values[order[1]] }}</span>
        </li>
      </ol>
    </template>
  </aside>

  <!-- Kurze, nicht blockierende Leiste -->
  <Transition name="slide" :duration="200">
    <div v-if="battle && banner" class="banner" :class="tone(battle.winner)" @click="banner = false">
      <span class="stat">{{ battle.stat }}</span>
      <span class="vals">{{ battle.values[order[0]] }} : {{ battle.values[order[1]] }}</span>
      <strong>{{ verdict(battle.winner) }}</strong>
    </div>
  </Transition>
  </div>
</template>

<style scoped>
.panel {
  position: fixed;
  top: 12px;
  right: 12px;
  bottom: 12px;
  width: 280px;
  overflow-y: auto;
  background: rgba(10, 10, 21, 0.82);
  border: 1px solid #2a2a3e;
  border-radius: 14px;
  padding: 14px;
  display: flex;
  flex-direction: column;
  gap: 10px;
  z-index: 5;
}
h3 {
  font-size: 0.8rem;
  text-transform: uppercase;
  letter-spacing: 0.08em;
  color: var(--muted);
}
.empty {
  color: var(--muted);
  font-size: 0.85rem;
}
.last {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 8px;
  padding: 8px;
  border-radius: 10px;
}
.last.flash {
  animation: flash 0.9s ease-out;
}
@keyframes flash {
  from {
    background: rgba(238, 77, 46, 0.35);
  }
  to {
    background: transparent;
  }
}
.stat {
  color: var(--accent);
  text-transform: uppercase;
  letter-spacing: 0.06em;
  font-weight: 600;
}
.duel {
  display: flex;
  gap: 10px;
}
.side {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 4px;
  opacity: 0.7;
}
.side.win {
  opacity: 1;
}
.duel :deep(.card.small) {
  width: 104px;
}
.value {
  font-size: 1.5rem;
  font-weight: bold;
}
.side.win .value {
  color: #6fe36f;
}
.who {
  font-size: 0.75rem;
  color: var(--muted);
  max-width: 104px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.verdict {
  font-size: 1.2rem;
  font-weight: bold;
}
.good {
  color: #6fe36f;
}
.bad {
  color: #ff6b6b;
}
.log {
  list-style: none;
  display: flex;
  flex-direction: column;
  gap: 2px;
  font-size: 0.85rem;
}
.log li {
  display: grid;
  grid-template-columns: 24px 1fr auto;
  gap: 6px;
  padding: 3px 6px;
  border-radius: 6px;
  background: rgba(255, 255, 255, 0.03);
}
.log li.good .vals {
  color: #6fe36f;
}
.log li.bad .vals {
  color: #ff6b6b;
}
.round {
  color: var(--muted);
}

.banner {
  position: fixed;
  top: 10px;
  left: 50%;
  transform: translateX(-50%);
  z-index: 20;
  display: flex;
  gap: 12px;
  align-items: center;
  padding: 8px 16px;
  border-radius: 999px;
  background: rgba(10, 10, 21, 0.92);
  border: 1px solid #44445c;
  white-space: nowrap;
  cursor: pointer;
}
.banner.good {
  border-color: #6fe36f;
}
.banner.bad {
  border-color: #ff6b6b;
}
.banner .stat {
  font-size: 0.85rem;
}
.slide-enter-active,
.slide-leave-active {
  transition: opacity 0.2s, transform 0.2s;
}
.slide-enter-from,
.slide-leave-to {
  opacity: 0;
  transform: translate(-50%, -10px);
}

/* Anzeige je nach Spieler-Einstellung */
.mode-panel .banner,
.mode-banner .panel {
  display: none;
}
@media (max-width: 1100px) {
  .mode-auto .panel {
    display: none;
  }
}
@media (min-width: 1101px) {
  .mode-auto .banner {
    display: none;
  }
}
</style>
