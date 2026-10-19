// Aktuelles Spiel. Enthält KEINE Spiellogik: Der Stand ist immer die letzte View vom Server.
// Ältere Versionen werden verworfen; Events werden nur für Kampf-Anzeige und Sounds genutzt.

import { defineStore } from 'pinia'
import { computed, ref, watch } from 'vue'
import { isAbility, type Ability, type Card, type GameEvent, type GameMsg, type Seat, type ServerMsg } from '../protocol'
import { playSfx, type SfxHandle, type SfxName } from '../utils/audio'
import { useSettingsStore } from './settings'
import { useSessionStore } from './session'
import { motionAllowed } from '../utils/warp'

/** So lange bleibt ein Emote sichtbar */
const EMOTE_MS = 3000
/** Dauer der Kampf-Animation auf dem Tisch (muss zu BattleClash.vue passen) */
export const BATTLE_ANIM_MS = { subtle: 900, clash: 1700 } as const
export type BattleAnimMode = keyof typeof BATTLE_ANIM_MS

export interface ShownEmote {
  image: string
  name: string
  /** neu starten der Animation, wenn dasselbe Emote nochmal kommt */
  key: number
}

export type BattleEvent = Extract<GameEvent, { kind: 'battle' }> & {
  /** In dieser Runde eingesetzte Fähigkeiten je Sitzplatz (Chaos) */
  abilities?: [Ability[], Ability[]]
}

// Fähigkeit → Sound (Rapidfire heißt intern `overload`)
const ABILITY_SFX: Record<string, SfxName> = { scan: 'scan', overload: 'rapidfire', shield: 'shield' }
/** So lange klingt ein Fähigkeits-Sound mindestens an, bevor der Kampf-Sound folgt.
 *  Danach wird er ausgeblendet – manche Effekte sind sehr lang. */
const ABILITY_LEAD_MS = 700
const ABILITY_FADE_MS = 300
/** So lange wird das Server-Echo einer schon beim Klick hörbaren eigenen Fähigkeit erwartet */
const OWN_ECHO_MS = 5000

export const useGameStore = defineStore('game', () => {
  const current = ref<GameMsg | null>(null)
  /** Server hat das Spiel abgeschlossen (Ergebnis steht, Rückkehr zur Lobby möglich) */
  const closed = ref(false)
  /** Zuletzt aufgelöster Kampf (für das Kampf-Panel) */
  const lastBattle = ref<BattleEvent | null>(null)
  /** Zählt Kämpfe hoch – damit die Anzeige auch bei gleichem Inhalt neu aufleuchtet */
  const battleSeq = ref(0)
  /** Laufende Kampf-Animation; Ergebnis und Zwischenbild warten, bis sie vorbei ist */
  const battleAnim = ref<{ battle: BattleEvent; mode: BattleAnimMode; key: number; until: number } | null>(null)
  /** Restzeit der laufenden Kampf-Animation in ms */
  const battleAnimLeft = () => (battleAnim.value ? Math.max(0, battleAnim.value.until - performance.now()) : 0)
  function startBattleAnim(battle: BattleEvent) {
    const mode = useSessionStore().ui.battle_animation
    if (mode === 'off' || !useSettingsStore().fx || !motionAllowed()) return
    const key = battleSeq.value
    const ms = BATTLE_ANIM_MS[mode]
    battleAnim.value = { battle, mode, key, until: performance.now() + ms }
    setTimeout(() => {
      if (battleAnim.value?.key === key) battleAnim.value = null
    }, ms)
  }
  /** Sieg-Sound, den das Ergebnis-Overlay beim Erscheinen abspielt (Niederlage spielt sofort) */
  const endSfx = ref<SfxName | null>(null)
  /** Aktion gesendet, Antwort steht aus (Schutz vor Doppel-Klicks). Jede Spiel- oder
   *  Fehlernachricht vom Server hebt das wieder auf. */
  const waiting = ref(false)
  // ---------- für den Ergebnis-Bildschirm ----------
  /** Spielbeginn (lokale Uhr) – für die Spieldauer */
  const startedAt = ref(0)
  /** Im Kampf gesehene Karten je Basiskarte – das Rundenprotokoll enthält nur IDs */
  const seenCards = new Map<number, Card>()
  /** Eingesetzte Fähigkeiten je Sitzplatz */
  const abilityCounts = ref<[Partial<Record<Ability, number>>, Partial<Record<Ability, number>>]>([{}, {}])
  const cardByBase = (baseId: number) => seenCards.get(baseId) ?? null

  /** Fähigkeiten seit dem letzten Kampf – werden dem nächsten Kampf zugeordnet */
  let roundAbilities: [Ability[], Ability[]] = [[], []]
  /** Zuletzt gestarteter Fähigkeits-Sound (für die Abfolge Fähigkeit → Kampf) */
  let abilitySound: { handle: SfxHandle; at: number } | null = null
  /** Eigene Fähigkeit, deren Sound schon beim Klick lief – das Echo vom Server spielt ihn nicht nochmal */
  let ownAbilityPlayed: { ability: Ability; at: number } | null = null

  /** Eigene Fähigkeit sofort hörbar machen (nicht erst, wenn der Server antwortet) */
  function playOwnAbility(ability: Ability) {
    const sfx = ABILITY_SFX[ability]
    if (!sfx) return
    abilitySound = { handle: playSfx(sfx), at: performance.now() }
    ownAbilityPlayed = { ability, at: performance.now() }
  }

  /** Kampf-Sound nach einem eventuell laufenden Fähigkeits-Sound, nicht gleichzeitig */
  function playBattleSound() {
    const prev = abilitySound
    abilitySound = null
    const lead = prev ? Math.max(0, ABILITY_LEAD_MS - (performance.now() - prev.at)) : 0
    // Mit Kampf-Animation: Start an der eingestellten Stelle (Dev-Panel, Standard: an ihrem Ende) –
    // etwas zu spät klingt natürlicher als zu früh
    const anim = battleAnimLeft()
    const wait = Math.max(lead, (anim * useSessionStore().ui.battle_sound_at) / 100)
    const go = () => {
      prev?.handle.fadeOut(ABILITY_FADE_MS)
      playSfx('battle')
    }
    if (wait > 0) setTimeout(go, wait)
    else go()
  }

  /** Zuletzt gezeigter Stand. Bleibt nach `clear()` stehen: Das Brett ist beim Verlassen noch zu sehen, bis der Warp
   *  es verdeckt – ohne Stand läsen seine Teile ins Leere. Ob ein Spiel läuft, sagt `current`. */
  const shown = ref<GameMsg | null>(null)
  const view = computed(() => shown.value?.view ?? null)
  const players = computed(() => shown.value?.players ?? null)
  /** Eigener Platz; Zuschauer sehen Platz 0 unten */
  const me = computed<Seat>(() => view.value?.you ?? 0)
  const opp = computed<Seat>(() => (me.value === 0 ? 1 : 0))
  const isSpectator = computed(() => !!view.value && view.value.you === null)

  /** Abgeschlossene Teilspiele einer Serie */
  const seriesGames = (m: GameMsg | null) => (m?.view.extra as { series?: { games?: unknown[] } } | undefined)?.series?.games?.length ?? 0

  function apply(msg: GameMsg) {
    const prev = current.value
    const sameGame = prev?.game_id === msg.game_id
    waiting.value = false
    if (sameGame && msg.version < prev.version) return

    if (!sameGame) {
      startedAt.value = Date.now()
      seenCards.clear()
      abilityCounts.value = [{}, {}]
      lastBattle.value = null
      battleAnim.value = null
      roundAbilities = [[], []]
      abilitySound = null
      ownAbilityPlayed = null
      closed.value = false
      endSfx.value = null
      if (msg.view.you !== null) playSfx('match')
    }
    current.value = msg
    shown.value = msg

    const you = msg.view.you
    // Entscheidet der Kampf ein (Teil-)Spiel, ersetzt dessen Sieg-/Niederlagen-Sound den Kampf-Sound
    const decides = you !== null && (msg.events.some((e) => e.kind === 'game_over') || (sameGame && seriesGames(msg) > seriesGames(prev)))
    for (const ev of msg.events) {
      switch (ev.kind) {
        case 'battle':
          for (const c of ev.cards) seenCards.set(c.base_card_id, c)
          lastBattle.value = { ...ev, abilities: roundAbilities }
          roundAbilities = [[], []]
          battleSeq.value++
          startBattleAnim(lastBattle.value)
          if (!decides) playBattleSound()
          break
        case 'ability_used': {
          const ability = ev.ability
          if (!isAbility(ability)) break
          roundAbilities[ev.seat].push(ability)
          abilityCounts.value[ev.seat][ability] = (abilityCounts.value[ev.seat][ability] ?? 0) + 1
          if (
            you !== null &&
            ev.seat === you &&
            ownAbilityPlayed?.ability === ability &&
            performance.now() - ownAbilityPlayed.at < OWN_ECHO_MS
          )
            ownAbilityPlayed = null
          else if (ABILITY_SFX[ability]) abilitySound = { handle: playSfx(ABILITY_SFX[ability]!), at: performance.now() }
          break
        }
        case 'turn_started':
          if (you !== null && ev.seat === you) playSfx('turn')
          break
        case 'game_over':
          // Niederlage: Sound sofort, zusammen mit dem Glitch auf dem Brett. Sieg: erst mit dem
          // Ergebnis-Overlay (dort startet die Supernova, siehe ResultOverlay)
          if (you !== null && ev.outcome.winner !== null) {
            if (ev.outcome.winner === you) endSfx.value = 'win'
            // mit dem Glitch, der nach der Kampf-Animation startet
            else if (battleAnim.value) setTimeout(() => playSfx('loss'), battleAnimLeft())
            else playSfx('loss')
          }
          break
      }
    }
  }

  function markClosed(gameId: string) {
    if (current.value?.game_id === gameId) closed.value = true
  }

  // ---------- Emotes ----------
  /** Gerade gezeigtes Emote je Platz (verschwindet nach ein paar Sekunden) */
  const emotes = ref<[ShownEmote | null, ShownEmote | null]>([null, null])
  /** Platz für dieses Spiel stummgeschaltet */
  const muted = ref<[boolean, boolean]>([false, false])
  const emoteTimers: [ReturnType<typeof setTimeout> | null, ReturnType<typeof setTimeout> | null] = [null, null]

  function onEmote(msg: Extract<ServerMsg, { type: 'emote' }>) {
    if (current.value?.game_id !== msg.game_id || !useSettingsStore().emotes || muted.value[msg.seat]) return
    emotes.value[msg.seat] = { image: msg.image, name: msg.name, key: Date.now() }
    const timer = emoteTimers[msg.seat]
    if (timer) clearTimeout(timer)
    emoteTimers[msg.seat] = setTimeout(() => (emotes.value[msg.seat] = null), EMOTE_MS)
  }

  function toggleMute(seat: 0 | 1) {
    muted.value[seat] = !muted.value[seat]
    if (muted.value[seat]) emotes.value[seat] = null
  }

  // neues Spiel → Stummschaltung und Emotes zurücksetzen
  watch(
    () => current.value?.game_id,
    () => {
      muted.value = [false, false]
      emotes.value = [null, null]
    },
  )

  function clear() {
    waiting.value = false
    current.value = null
    closed.value = false
    lastBattle.value = null
    battleAnim.value = null
    endSfx.value = null
  }

  return {
    current,
    closed,
    lastBattle,
    battleSeq,
    battleAnim,
    battleAnimLeft,
    endSfx,
    waiting,
    view,
    players,
    me,
    opp,
    isSpectator,
    startedAt,
    abilityCounts,
    cardByBase,
    emotes,
    muted,
    apply,
    playOwnAbility,
    markClosed,
    onEmote,
    toggleMute,
    clear,
  }
})
