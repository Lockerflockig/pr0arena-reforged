<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import { connect, installReconnectTriggers } from './services/connection'
import { startUiPrefsSync } from './services/uiPrefs'
import { useSessionStore } from './stores/session'
import { useGameStore } from './stores/game'
import { useLobbyStore } from './stores/lobby'
import { useSettingsStore } from './stores/settings'
import { setMusic } from './utils/audio'
import { assembleFromCenter, motionAllowed, playWarp, riseFromCenter } from './utils/warp'
import { preloadAssets } from './utils/preload'
import { liveBackground } from './utils/liveAssets'
import LoginView from './views/LoginView.vue'
import NickView from './views/NickView.vue'
import LobbyView from './views/LobbyView.vue'
import GameView from './views/GameView.vue'
import DeckEditorView from './views/DeckEditorView.vue'
import ToastHost from './components/ToastHost.vue'
import SettingsDialog from './components/SettingsDialog.vue'
import ConfirmDialog from './components/ConfirmDialog.vue'
import ReportDialog from './components/ReportDialog.vue'
import CardBackShop from './components/CardBackShop.vue'
import PrivacyDialog from './components/PrivacyDialog.vue'
import PlaylistDialog from './components/PlaylistDialog.vue'
import BoosterOpening from './components/BoosterOpening.vue'
import NowPlaying from './components/NowPlaying.vue'
import ProfileView from './views/ProfileView.vue'
import { useBoosterStore } from './stores/boosters'
import CollectionView from './views/CollectionView.vue'
import DraftView from './views/DraftView.vue'
import TournamentMapView from './views/TournamentMapView.vue'
import { useDraftStore } from './stores/draft'
import { t } from './i18n'
import { useCardBackStore } from './stores/cardbacks'

// Früh anlegen, damit die Lautstärken ab dem ersten Ton gelten
const settings = useSettingsStore()

const session = useSessionStore()
const game = useGameStore()
const boosters = useBoosterStore()
const lobby = useLobbyStore()
// Funktion aus → nicht auf der Sammlung stehen bleiben (auch nicht für später, wenn sie wieder angeht)
watch(
  () => boosters.enabled,
  (on) => {
    if (!on && lobby.page === 'collection') lobby.page = 'main'
  },
)
const cardBacks = useCardBackStore()
const draft = useDraftStore()

// Nach dem ersten Login einmal Sounds, Musik und Schriften vorladen (nicht bei jedem Reconnect)
const assetsReady = ref(false)
const loadShare = ref(0)
const stopPreloadWatch = watch(
  () => !!session.user,
  (loggedIn) => {
    if (!loggedIn) return
    stopPreloadWatch()
    void preloadAssets((share) => (loadShare.value = share)).then(() => (assetsReady.value = true))
  },
)

// ---------- Turnier: vor jedem eigenen Match die Turnierkarte (Warp raus → Karte → Warp ins Spiel) ----------
/** So lange steht die Turnierkarte (Dev-Panel „Übergänge“) */
const tournamentMapMs = computed(() => session.ui.tournament_map_ms)
/** Turnierspiele, vor denen die Karte schon kam */
const introduced = ref(new Set<string>())
const tournamentIntro = computed(() => {
  const id = game.current?.game_id
  if (!id || game.isSpectator || introduced.value.has(id)) return false
  // nur ganz am Anfang (nicht nach einem Neuladen mitten im Spiel)
  if ((game.view?.log.length ?? 0) > 0) return false
  return lobby.tournaments.some((x) => id.startsWith(x.id + '-'))
})

const screen = computed(() => {
  if (session.status === 'login_required' || session.status === 'replaced') return 'login'
  if (session.status === 'nick') return 'nick'
  if (!session.user || !assetsReady.value) return 'loading'
  if (game.current) return tournamentIntro.value ? 'tournament' : 'game'
  if (draft.state) return 'draft'
  // Sammlung nur mit Funktion „boosters“ – egal, wie man hingekommen ist
  if (lobby.page === 'collection' && boosters.enabled) return 'collection'
  return lobby.page === 'decks' ? 'decks' : lobby.page === 'profile' ? 'profile' : 'lobby'
})

/** Gekaufter Hintergrund gilt außerhalb von Spielen, im Spiel der aus „Assets“ */
const background = computed(() => {
  // eigener Hintergrund nur angemeldet und außerhalb von Spielen (Login-Seite: Standard)
  const own = session.user ? cardBacks.background : null
  return own && shown.value !== 'game' ? { url: own.image, dim: own.dim / 100 } : liveBackground.value
})

watch(
  screen,
  (s) => setMusic(s === 'game' || s === 'draft' || s === 'tournament' ? 'game' : s === 'lobby' || s === 'decks' || s === 'profile' || s === 'collection' ? 'lobby' : null),
  { immediate: true },
)

// ---------- Test: Warp-Übergänge ----------
// Angezeigt wird `shown`. Lobby → Spiel: Die Lobby bleibt stehen, bis der Warp aufblitzt; dann erscheint
// das Spielbrett und baut sich aus der Bildmitte auf. Spiel → Lobby: Warp rückwärts, im Dunkeln wird
// getauscht, die Lobby baut sich ebenso auf. Bei einer Revanche (startingGame) kein Rückwärts-Warp.
const shown = ref(screen.value)
const arrivedByWarp = ref(false)
watch(screen, async (next, prev) => {
  // rein: ins Spiel (auch nach der Turnierkarte) und aus Lobby/Draft zur Turnierkarte; raus: Spiel → Lobby/Turnierkarte
  const back = prev === 'game' && ((next === 'lobby' && !lobby.startingGame) || next === 'tournament')
  const forward = !back && ((next === 'game' && (prev === 'lobby' || prev === 'decks' || prev === 'tournament')) || next === 'tournament')
  if (!(forward || back) || !settings.fx || !session.feature('screen_transitions') || !motionAllowed()) {
    arrivedByWarp.value = false
    shown.value = next
    return
  }
  await playWarp({ reverse: back })
  // Inzwischen kann sich der Bildschirm schon wieder geändert haben (z.B. Spiel sofort beendet)
  arrivedByWarp.value = screen.value === next
  shown.value = screen.value
  if (!arrivedByWarp.value) return
  await nextTick()
  // Spiel: Teile einzeln aus der Mitte. Lobby: als Ganzes aus der Mitte nach oben, erst wenn der Warp ausblendet.
  if (next === 'game') {
    const board = document.querySelector('.board')
    if (board) assembleFromCenter(board)
  } else {
    const lobbyEl = document.querySelector<HTMLElement>('.screen > *')
    if (lobbyEl) riseFromCenter(lobbyEl, 180)
  }
})

// Karte steht → nach der eingestellten Zeit weiter ins Spiel (der Warp kommt über den Bildschirmwechsel)
let mapTimer: ReturnType<typeof setTimeout> | null = null
watch(shown, (s) => {
  if (mapTimer) clearTimeout(mapTimer)
  mapTimer = null
  if (s !== 'tournament') return
  const id = game.current?.game_id
  mapTimer = setTimeout(() => {
    if (id) introduced.value = new Set([...introduced.value, id])
  }, tournamentMapMs.value)
})

onMounted(() => {
  startUiPrefsSync()
  connect()
  installReconnectTriggers()
})
</script>

<template>
  <div
    v-if="background"
    class="live-bg"
    aria-hidden="true"
    :style="{ backgroundImage: `url('${background.url}')`, '--dim': String(background.dim) }"
  />
  <div class="starfield" aria-hidden="true" />

  <div class="app">
    <div v-if="session.status === 'reconnecting' && session.user" class="offline">
      <span class="dot" /> {{ t('app.reconnecting') }}
    </div>

    <!-- Reine Einblend-Animation per CSS: blockiert nie (auch nicht in Hintergrund-Tabs) -->
    <div :key="shown" class="screen" :class="{ warped: arrivedByWarp }">
      <LoginView v-if="shown === 'login'" />
      <NickView v-else-if="shown === 'nick'" />
      <main v-else-if="shown === 'loading'" class="loading">
        <div v-if="session.user" class="loader">
          <span class="label">{{ t('app.loadingAssets') }}</span>
          <div class="bar" role="progressbar" :aria-valuenow="Math.round(loadShare * 100)" aria-valuemin="0" aria-valuemax="100">
            <span :style="{ width: `${loadShare * 100}%` }" />
          </div>
        </div>
        <span v-else class="pulse" />
      </main>
      <GameView v-else-if="shown === 'game'" />
      <DraftView v-else-if="shown === 'draft'" />
      <TournamentMapView v-else-if="shown === 'tournament'" :duration-ms="tournamentMapMs" />
      <DeckEditorView v-else-if="shown === 'decks'" />
      <ProfileView v-else-if="shown === 'profile'" />
      <CollectionView v-else-if="shown === 'collection'" />
      <LobbyView v-else />
    </div>

    <SettingsDialog />
    <ConfirmDialog />
    <ReportDialog />
    <CardBackShop />
    <PrivacyDialog />
    <PlaylistDialog />
    <BoosterOpening />
    <NowPlaying v-if="session.user" />
    <ToastHost />
  </div>
</template>

<style scoped>
.app {
  position: relative;
  z-index: 1;
  min-height: 100vh;
}
.loading {
  min-height: 100vh;
  display: grid;
  place-items: center;
}
.pulse {
  width: 10px;
  height: 10px;
  border-radius: 50%;
  background: var(--accent);
  box-shadow: 0 0 0 0 var(--accent-soft);
  animation: pulse 1.2s infinite;
}
@keyframes pulse {
  to {
    box-shadow: 0 0 0 18px transparent;
  }
}
.loader {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  width: min(260px, 70vw);
}
.bar {
  width: 100%;
  height: 4px;
  background: var(--surface-2);
}
.bar span {
  display: block;
  height: 100%;
  background: var(--accent);
  transition: width var(--med) var(--ease);
}
.offline {
  position: fixed;
  top: 10px;
  left: 50%;
  transform: translateX(-50%);
  z-index: 90;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 14px;
  border-radius: var(--radius-sm);
  background: rgba(255, 200, 87, 0.12);
  border: 1px solid rgba(255, 200, 87, 0.4);
  color: var(--warn);
  font-size: 0.85rem;
}
.dot {
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--warn);
}
.screen {
  animation: screen-in 160ms var(--ease) backwards;
}
/* nach dem Warp übernimmt der Aufbau aus der Mitte */
.screen.warped {
  animation: none;
}
@keyframes screen-in {
  from {
    opacity: 0;
    transform: translateY(6px);
  }
}
</style>
