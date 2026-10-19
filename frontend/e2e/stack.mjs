// Startet devapi + Backend + Frontend (Vite) für die Ende-zu-Ende-Tests – auf eigenen Ports,
// damit nichts mit einem laufenden Dev-Stack kollidiert. Playwright ruft das als `webServer` auf
// und beendet es nach den Tests. Läuft unter Windows und Linux (CI).
//
// Secrets sind Wegwerf-Werte in einem Temp-Ordner. Classic geht auf 1 Punkt, damit ein Testspiel
// nach einem Kampf endet.

import { spawn } from 'node:child_process'
import { copyFileSync, linkSync, mkdtempSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { randomBytes } from 'node:crypto'
import { fileURLToPath } from 'node:url'

export const PORTS = { devapi: 18090, backend: 18080, frontend: 15173 }

const here = fileURLToPath(new URL('.', import.meta.url))
const root = resolve(here, '..', '..')
const frontend = resolve(here, '..')
const tmp = mkdtempSync(join(tmpdir(), 'pr0arena-e2e-'))
const secret = (name) => {
  const p = join(tmp, name)
  writeFileSync(p, randomBytes(24).toString('hex'))
  return p
}
const jwt = secret('jwt_secret')
const pr0dataKey = secret('pr0data_api_key')
const adminToken = secret('admin_token')
// Tests brauchen das Admin-Token fürs Dev-Panel (Konto anlegen) – fester Ort, den arena.spec.ts kennt
export const ADMIN_TOKEN_FILE = join(tmpdir(), `pr0arena-e2e-${PORTS.backend}-admin-token`)
writeFileSync(ADMIN_TOKEN_FILE, readFileSync(adminToken, 'utf8'))
const data = join(tmp, 'data')
mkdirSync(data)
writeFileSync(join(data, 'overrides.json'), JSON.stringify({ modes: { classic: { max_score: 1 } }, ui: { battle_animation: 'off' } }))

const children = []
function start(name, cmd, args, opts) {
  const child = spawn(cmd, args, { stdio: ['ignore', 'inherit', 'inherit'], ...opts, env: { ...process.env, ...opts.env } })
  child.on('exit', (code) => {
    if (!stopping) {
      console.error(`[e2e] ${name} beendet (Code ${code}) – Abbruch`)
      stop(1)
    }
  })
  children.push(child)
}

let stopping = false
function stop(code = 0) {
  stopping = true
  for (const c of children) {
    if (process.platform === 'win32' && c.pid) spawn('taskkill', ['/pid', String(c.pid), '/T', '/F'], { stdio: 'ignore' })
    else c.kill('SIGTERM')
  }
  setTimeout(() => process.exit(code), 500)
}
for (const sig of ['SIGINT', 'SIGTERM', 'SIGHUP']) process.on(sig, () => stop(0))

async function waitFor(url, what) {
  for (let i = 0; i < 1200; i++) {
    try {
      if ((await fetch(url)).ok) return
    } catch {
      // noch nicht da
    }
    await new Promise((r) => setTimeout(r, 500))
  }
  console.error(`[e2e] ${what} nicht erreichbar: ${url}`)
  stop(1)
}

const cargo = (dir) => ['run', '--quiet', '--locked', '--manifest-path', join(root, dir, 'Cargo.toml')]

start('devapi', 'cargo', cargo('devapi'), {
  env: {
    PORT: String(PORTS.devapi),
    PUBLIC_URL: `http://localhost:${PORTS.devapi}`,
    FRONTEND_URL: `http://localhost:${PORTS.frontend}`,
    JWT_SECRET_FILE: jwt,
    ARENA_KEY_FILE: pr0dataKey,
    RUST_LOG: 'warn',
  },
})
// Karten-Repo für eigene Konten: mit CARD_IMAGES_DIR die echten Bilder, sonst nur cards.json (ohne Bilder)
let cardsDir = process.env.CARD_IMAGES_DIR
if (!cardsDir) {
  cardsDir = join(data, 'cards')
  mkdirSync(cardsDir, { recursive: true })
  copyFileSync(join(root, 'devapi', 'cards.json'), join(cardsDir, 'cards.json'))
  // zwei noch nicht eingeordnete Bilder (Dev-Panel → Karten → Karten-Repo)
  mkdirSync(join(cardsDir, 'promo'), { recursive: true })
  for (const name of ['e2e-neu.webp', 'e2e-version.webp']) copyFileSync(join(root, 'frontend', 'public', 'cardbacks', 'jupiter.webp'), join(cardsDir, 'promo', name))
  // Platzhalterbild für jede Version – außer den Holo-Ordnern (wie auf einem Server ohne die GIFs):
  // Booster ziehen nur Versionen, deren Bild es gibt
  const placeholder = join(root, 'frontend', 'public', 'cardbacks', 'jupiter.webp')
  for (const card of JSON.parse(readFileSync(join(root, 'devapi', 'cards.json'), 'utf8'))) {
    for (const path of Object.values(card.versions ?? {})) {
      if (/-holo\//.test(path)) continue
      const target = join(cardsDir, path)
      mkdirSync(dirname(target), { recursive: true })
      try {
        linkSync(placeholder, target)
      } catch {
        copyFileSync(placeholder, target)
      }
    }
  }
}

start('backend', 'cargo', cargo('backend'), {
  cwd: join(root, 'backend'),
  env: {
    PORT: String(PORTS.backend),
    API_BASE_URL: `http://localhost:${PORTS.devapi}`,
    ALLOWED_ORIGIN: `http://localhost:${PORTS.frontend}`,
    PR0DATA_API_KEY_FILE: pr0dataKey,
    JWT_SECRET_FILE: jwt,
    ADMIN_TOKEN_FILE: adminToken,
    SETTINGS_FILE: join(root, 'backend', 'settings.toml'),
    OVERRIDES_FILE: join(data, 'overrides.json'),
    DATA_DIR: data,
    ASSETS_DIR: join(data, 'assets'),
    CARDS_DIR: cardsDir,
    BOT_DELAY_MS: '200',
    DEV_PANEL: '1',
    RUST_LOG: 'warn',
  },
})

await waitFor(`http://localhost:${PORTS.devapi}/health`, 'devapi')
await waitFor(`http://localhost:${PORTS.backend}/health`, 'Backend')

// Decks liegen auf dem Arena-Server (nicht bei pr0data/devapi): Testspieler 1 und 2 bekommen ein
// Starterdeck über das echte Protokoll – Login bei devapi, Sammlung laden, Deck speichern.
async function seedDeck(userId, name) {
  const res = await fetch(`http://localhost:${PORTS.devapi}/login/${userId}`, { redirect: 'manual' })
  const token = new URL(res.headers.get('location')).searchParams.get('userToken')
  // Das Backend nimmt nur WebSockets vom Frontend an (Origin-Prüfung)
  const ws = new WebSocket(`ws://localhost:${PORTS.backend}/ws`, { headers: { Origin: `http://localhost:${PORTS.frontend}` } })
  const next = (type) =>
    new Promise((resolve, reject) => {
      const timer = setTimeout(() => reject(new Error(`[e2e] keine Antwort „${type}“ für ${userId}`)), 10_000)
      const on = (ev) => {
        const msg = JSON.parse(ev.data)
        if (msg.type === type || msg.type === 'error') {
          clearTimeout(timer)
          ws.removeEventListener('message', on)
          if (msg.type === 'error') reject(new Error(`[e2e] ${userId}: ${msg.message}`))
          else resolve(msg)
        }
      }
      ws.addEventListener('message', on)
    })
  await new Promise((resolve, reject) => {
    ws.addEventListener('open', resolve, { once: true })
    ws.addEventListener('error', () => reject(new Error(`[e2e] WebSocket für ${userId} nicht geöffnet`)), { once: true })
  })
  ws.send(JSON.stringify({ type: 'authenticate', token }))
  const session = await next('session')
  if (session.decks.length === 0) {
    ws.send(JSON.stringify({ type: 'get_collection' }))
    const { cards } = await next('collection')
    const seen = new Set()
    const ids = cards.filter((c) => !seen.has(c.base_card_id) && seen.add(c.base_card_id)).slice(0, 15).map((c) => c.id)
    // teure Anfragen drosselt der Server (EXPENSIVE_COOLDOWN_MS, Standard 800 ms)
    await new Promise((r) => setTimeout(r, 1000))
    ws.send(JSON.stringify({ type: 'save_deck', deck_id: null, name, card_ids: ids }))
    await next('deck_saved')
  }
  ws.close()
}
try {
  await seedDeck(1001, 'Starterdeck Testspieler1')
  await seedDeck(1002, 'Starterdeck Testspieler2')
} catch (e) {
  console.error(e.message)
  stop(1)
}

start('frontend', process.execPath, [join(frontend, 'node_modules', 'vite', 'bin', 'vite.js'), '--port', String(PORTS.frontend), '--strictPort'], {
  cwd: frontend,
  env: { VITE_BACKEND_URL: `ws://localhost:${PORTS.backend}` },
})
console.log(`[e2e] Stack läuft (Daten: ${tmp})`)
