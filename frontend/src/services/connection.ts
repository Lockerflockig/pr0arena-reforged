// WebSocket-Verbindung zum Arena-Server.
//
// Anmeldung:
// - Kommt man von pr0data mit ?userToken=<JWT>, wird das JWT einmal geschickt und
//   sofort aus der URL entfernt. Es wird NIE gespeichert.
// - Der Server antwortet mit einer eigenen Session-ID; nur die wird gespeichert und
//   für Reconnects benutzt (gilt nur für diesen Server, läuft ab).

import type { ClientMsg, ServerMsg, ServerText } from '../protocol'
import { useSessionStore } from '../stores/session'
import { useLobbyStore } from '../stores/lobby'
import { useGameStore } from '../stores/game'
import { useDeckStore } from '../stores/decks'
import { logger } from '../utils/logger'
import { t, tMaybe } from '../i18n'
import { useReportStore } from '../stores/report'
import { useProfileStore } from '../stores/profile'
import { useBoosterStore } from '../stores/boosters'
import { useCardBackStore } from '../stores/cardbacks'
import { useDraftStore } from '../stores/draft'
import { onSessionUiPrefs } from './uiPrefs'

const SESSION_KEY = 'pr0arena.session'
const MAX_BACKOFF_MS = 15_000

let socket: WebSocket | null = null
let authenticated = false
let retry = 0
let retryTimer: ReturnType<typeof setTimeout> | null = null
/** Kein automatischer Reconnect mehr (Login nötig oder anderer Tab übernommen) */
let stopped = false
/** Historie/Bestenliste angefragt, Antwort steht aus – drosselt der Server (`please_wait`), einmal kurz danach nochmal */
let pendingRead: ClientMsg | null = null
/** Etwas länger als die Drossel des Servers (EXPENSIVE_COOLDOWN_MS, Standard 800 ms) */
const READ_RETRY_MS = 900
/** Eigenes Konto ohne Anzeigenamen: Der Server wartet auf `set_nick` (noch keine Sitzung) */
let choosingNick = false
/** Eigenes Konto: wird mit der nächsten Verbindung einmal geschickt */
let pendingLogin: { type: 'login' | 'register'; name: string; password: string } | null = null

function storage(): Storage | null {
  try {
    return window.localStorage
  } catch {
    return null
  }
}

function loadSession(): string | null {
  return storage()?.getItem(SESSION_KEY) ?? null
}

function saveSession(id: string | null) {
  const s = storage()
  if (!s) return
  if (id) s.setItem(SESSION_KEY, id)
  else s.removeItem(SESSION_KEY)
}

/** Holt ?userToken= aus der URL und entfernt es sofort (History, Referer, Lesezeichen). */
function takeTokenFromUrl(): string | null {
  const url = new URL(window.location.href)
  const token = url.searchParams.get('userToken')
  if (token) {
    url.searchParams.delete('userToken')
    window.history.replaceState(null, '', url.pathname + url.search + url.hash)
  }
  return token
}

/** Text einer Server-Meldung in der Sprache des Spielers (unbekannter Code → Text des Servers) */
export function serverText(e: ServerText): string {
  if (!e.code) return e.message
  const own = tMaybe(`server.${e.code}`, e.message, e.params)
  return e.cause ? `${own}: ${serverText(e.cause)}` : own
}

function wsUrl(): string {
  const override = import.meta.env.VITE_WS_URL
  if (override) return `${override.replace(/\/$/, '')}/ws`
  const proto = window.location.protocol === 'https:' ? 'wss' : 'ws'
  return `${proto}://${window.location.host}/ws`
}

/** Zufällige Geräte-ID (Hinweis auf Mehrfach-Accounts, der Server speichert nur einen Hash) */
function deviceId(): string | undefined {
  try {
    let id = localStorage.getItem('pr0arena.device')
    if (!id) {
      id = crypto.randomUUID()
      localStorage.setItem('pr0arena.device', id)
    }
    return id
  } catch {
    return undefined
  }
}

/** Mit eigenem Konto anmelden oder ein Konto anlegen */
export function loginWithPassword(type: 'login' | 'register', name: string, password: string) {
  const session = useSessionStore()
  session.loginError = null
  pendingLogin = { type, name, password }
  saveSession(null)
  socket?.close()
  socket = null
  connect()
}

/** Anzeigenamen wählen (nur nach `nick_required`) */
export function chooseNick(nick: string) {
  const session = useSessionStore()
  if (!choosingNick || socket?.readyState !== WebSocket.OPEN) return
  session.nickError = null
  session.nickBusy = true
  const msg: ClientMsg = { type: 'set_nick', nick }
  socket.send(JSON.stringify(msg))
}

/** Wie `send`, aber ohne Hinweis, wenn gerade keine Verbindung besteht (für Hintergrund-Abgleich) */
export function sendQuiet(msg: ClientMsg): boolean {
  if (socket?.readyState !== WebSocket.OPEN || !authenticated) return false
  socket.send(JSON.stringify(msg))
  return true
}

export function send(msg: ClientMsg): boolean {
  if (socket?.readyState !== WebSocket.OPEN || !authenticated) {
    useSessionStore().notify(t('toast.noConnection'), 'error')
    return false
  }
  socket.send(JSON.stringify(msg))
  if (msg.type === 'get_history' || msg.type === 'get_leaderboard') pendingRead = msg
  return true
}

export function connect() {
  const session = useSessionStore()
  if (retryTimer) {
    clearTimeout(retryTimer)
    retryTimer = null
  }
  if (socket && socket.readyState <= WebSocket.OPEN) return

  const token = takeTokenFromUrl()
  const creds = pendingLogin
  pendingLogin = null
  const resumeId = loadSession()
  if (!token && !creds && !resumeId) {
    session.status = 'login_required'
    return
  }

  stopped = false
  authenticated = false
  session.status = session.user ? 'reconnecting' : 'connecting'
  const ws = new WebSocket(wsUrl())
  socket = ws
  // Mit Token oder Name + Passwort wird neu angemeldet (z.B. anderer Account), sonst Session fortsetzen
  const usedToken = !!token || !!creds

  ws.onopen = () => {
    const device = deviceId()
    const first: ClientMsg = creds
      ? creds.type === 'login'
        ? { type: 'login', name: creds.name, password: creds.password, device }
        : { type: 'register', name: creds.name, password: creds.password, device }
      : token
        ? { type: 'authenticate', token, device }
        : { type: 'resume', session: resumeId!, device }
    ws.send(JSON.stringify(first))
  }

  ws.onmessage = (ev) => {
    let msg: ServerMsg
    try {
      msg = JSON.parse(ev.data)
    } catch {
      logger.warn('Unlesbare Nachricht', ev.data)
      return
    }
    // Eigenes Konto ohne Anzeigenamen: Sitzung merken (Neuladen fragt erneut), Namen wählen lassen
    if (msg.type === 'nick_required') {
      choosingNick = true
      retry = 0
      saveSession(msg.session)
      session.nickBusy = false
      session.status = 'nick'
      return
    }
    if (choosingNick && msg.type === 'error') {
      session.nickBusy = false
      session.nickError = serverText(msg)
      return
    }
    if (!authenticated && msg.type === 'error') {
      // Anmeldung abgelehnt → nicht endlos neu versuchen
      saveSession(null)
      stopped = true
      session.status = 'login_required'
      session.loginError = usedToken ? serverText(msg) : null
      ws.close()
      return
    }
    handle(msg)
  }

  ws.onclose = () => {
    if (socket === ws) socket = null
    authenticated = false
    choosingNick = false
    useSessionStore().nickBusy = false
    // gesendete Anfragen ohne Antwort nicht ewig „beschäftigt“ lassen
    useProfileStore().avatarBusy = false
    if (stopped) return
    session.status = 'reconnecting'
    const delay = Math.min(1000 * 2 ** retry, MAX_BACKOFF_MS)
    retry++
    logger.info(`Verbindung weg – neuer Versuch in ${delay} ms`)
    retryTimer = setTimeout(connect, delay)
  }
}

/** Neu verbinden, sobald der Tab wieder sichtbar/online ist (schneller als der Backoff). */
export function installReconnectTriggers() {
  const kick = () => {
    if (!stopped && !socket) connect()
  }
  window.addEventListener('online', kick)
  document.addEventListener('visibilitychange', () => {
    if (document.visibilityState === 'visible') kick()
  })
}

function handle(msg: ServerMsg) {
  const session = useSessionStore()
  const lobby = useLobbyStore()
  const game = useGameStore()

  switch (msg.type) {
    case 'session':
      authenticated = true
      choosingNick = false
      session.nickError = null
      session.nickBusy = false
      retry = 0
      saveSession(msg.session)
      session.onSession(msg)
      // Einstellungen des Kontos (Sprache, Ton, Anzeige …) übernehmen bzw. die eigenen hochladen
      onSessionUiPrefs(msg.ui_prefs)
      useCardBackStore().coins = msg.coins
      useCardBackStore().background = msg.background
      // Abgleich nach (Re-)Connect: Der Server hat Warteschlange/Zuschauen beim Trennen beendet.
      lobby.queuedMode = null
      lobby.startingGame = false
      useDeckStore().busy = false
      // Läuft noch ein Draft, schickt der Server den Stand gleich danach neu
      useDraftStore().clear()
      // Alten Spiel-/Zuschauerstand verwerfen, wenn der Server dieses Spiel nicht mehr kennt
      // (Ergebnis-Anzeige eines beendeten Spiels bleibt stehen).
      if (game.current && game.current.game_id !== msg.game_id && !game.view?.outcome) game.clear()
      // offene Dialoge, deren Daten vor der Trennung nicht mehr ankamen, neu anfragen
      {
        const report = useReportStore()
        if (report.open && report.tab === 'mine' && report.mine === null) send({ type: 'get_my_reports' })
        const backs = useCardBackStore()
        if (backs.open && backs.backs === null) send({ type: 'get_card_backs' })
      }
      break
    case 'config':
      session.onConfig(msg)
      break
    case 'lobby':
      lobby.queue = msg.queue
      lobby.games = msg.games
      break
    case 'queued':
      lobby.queuedMode = msg.mode
      break
    case 'queue_left':
      lobby.queuedMode = null
      break
    case 'game':
      lobby.queuedMode = null
      lobby.startingGame = false
      useDraftStore().clear()
      game.apply(msg)
      break
    case 'draft':
      lobby.queuedMode = null
      lobby.startingGame = false
      useDraftStore().onDraft(msg.draft)
      break
    case 'draft_closed':
      useDraftStore().clear(msg.id)
      break
    case 'tournaments':
      lobby.tournaments = msg.tournaments
      break
    case 'tournament_history':
      lobby.tournamentHistory = msg.tournaments
      lobby.tournamentHistorySince = msg.since
      break
    case 'emote':
      game.onEmote(msg)
      break
    case 'game_closed':
      game.markClosed(msg.game_id)
      // Ohne Ergebnis geschlossen (z.B. Serverfehler): direkt zurück zur Lobby statt festzuhängen
      if (game.current?.game_id === msg.game_id && !game.view?.outcome) game.clear()
      break
    case 'spectate_left':
      game.clear()
      break
    case 'decks':
      session.setDecks(msg.decks)
      break
    case 'history':
      pendingRead = null
      lobby.history = msg.matches
      break
    case 'leaderboard':
      pendingRead = null
      lobby.leaderboard = { pvp: msg.pvp, ai: msg.ai }
      lobby.leaderboardSince = msg.since
      break
    case 'collection':
      useDeckStore().setCollection(msg.cards, msg.disabled_sets, msg.disabled_cards)
      break
    case 'prefs':
      session.prefs = msg.prefs
      break
    case 'card_backs':
      useCardBackStore().onCardBacks(msg)
      break
    case 'boosters':
      useBoosterStore().onBoosters(msg)
      break
    case 'boosters_opened':
      useBoosterStore().onOpened(msg)
      break
    case 'pulls':
      useBoosterStore().onPulls(msg)
      break
    case 'upgraded':
      useBoosterStore().onUpgraded(msg)
      break
    case 'rewards': {
      const { earned, unlocked } = useCardBackStore().onRewards(msg)
      if (earned > 0) session.notify(t('cardbacks.earned', { n: earned }))
      for (const b of unlocked) session.notify(t('cardbacks.unlocked', { name: b.name }))
      break
    }
    case 'deck_check':
      session.deckChecked(msg.deck_id, msg.problem ?? null)
      break
    case 'deck':
      useDeckStore().loaded(msg.deck)
      break
    case 'deck_saved':
      useDeckStore().saved(msg.deck_id)
      session.notify(t('toast.deckSaved'))
      break
    case 'deck_deleted':
      useDeckStore().deleted(msg.deck_id)
      session.notify(t('toast.deckDeleted'))
      break
    case 'profile':
      useProfileStore().onProfile(msg)
      break
    case 'password_changed':
      saveSession(msg.session)
      useProfileStore().busy = false
      session.notify(t('profile.passwordChanged'))
      break
    case 'avatar_changed':
      if (session.user) session.user.avatar = msg.avatar
      if (useProfileStore().data) useProfileStore().data!.avatar_locked = msg.locked
      if (useProfileStore().avatarBusy) session.notify(t(msg.avatar ? 'profile.avatarSaved' : 'profile.avatarRemoved'))
      useProfileStore().avatarBusy = false
      break
    case 'my_data':
      useProfileStore().onMyData(msg)
      break
    case 'report_received': {
      const report = useReportStore()
      report.busy = false
      report.open = false
      report.mine = null
      session.notify(t('report.thanks', { id: msg.id }))
      break
    }
    case 'my_reports':
      useReportStore().mine = msg.reports
      useReportStore().mineFailed = false
      break
    case 'error':
      useReportStore().busy = false
      if (msg.code === 'reports_load_failed') useReportStore().mineFailed = true
      useCardBackStore().busy = false
      useBoosterStore().busy = false
      game.waiting = false
      lobby.startingGame = false
      useDeckStore().busy = false
      useProfileStore().busy = false
      useProfileStore().avatarBusy = false
      useDraftStore().busy = false
      useProfileStore().pendingExport = null
      // z.B. Historie, dann gleich die Bestenliste: kein Hinweis, die Liste kommt einfach etwas später
      if (msg.code === 'please_wait' && pendingRead) {
        const again = pendingRead
        pendingRead = null
        setTimeout(() => send(again), READ_RETRY_MS)
        break
      }
      session.notify(serverText(msg), 'error')
      break
    case 'notice':
      // bearbeitete Meldung: beim nächsten Öffnen neu laden
      if (msg.code === 'report_updated') useReportStore().mine = null
      session.notify(serverText(msg))
      break
    case 'replaced':
      stopped = true
      session.status = 'replaced'
      break
    case 'nick_changed':
      if (session.user) session.user.name = msg.name
      useProfileStore().busy = false
      session.notify(t(msg.by_admin ? 'nick.changedByAdmin' : 'nick.changed', { name: msg.name }))
      break
    case 'nick_reset':
      // Der Server trennt gleich; beim Wiederverbinden kommt `nick_required`
      session.nickError = t('nick.wasReset')
      break
    case 'account_deleted':
      logout()
      session.loginError = t('login.accountDeleted')
      break
  }
}

/** Abmelden: Session vergessen, Verbindung trennen. */
export function logout() {
  saveSession(null)
  // nichts vom Konto auf der Login-Seite zeigen (z.B. gekaufter Hintergrund)
  useCardBackStore().background = null
  useProfileStore().data = null
  stopped = true
  socket?.close()
  useSessionStore().status = 'login_required'
}
