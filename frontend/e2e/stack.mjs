// Startet devapi + Backend + Frontend (Vite) für die Ende-zu-Ende-Tests – auf eigenen Ports,
// damit nichts mit einem laufenden Dev-Stack kollidiert. Playwright ruft das als `webServer` auf
// und beendet es nach den Tests. Läuft unter Windows und Linux (CI).
//
// Secrets sind Wegwerf-Werte in einem Temp-Ordner. Classic geht auf 1 Punkt, damit ein Testspiel
// nach einem Kampf endet.

import { spawn } from 'node:child_process'
import { mkdtempSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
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
writeFileSync(join(data, 'overrides.json'), JSON.stringify({ modes: { classic: { max_score: 1 } } }))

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
    BOT_DELAY_MS: '200',
    DEV_PANEL: '1',
    RUST_LOG: 'warn',
  },
})

await waitFor(`http://localhost:${PORTS.devapi}/health`, 'devapi')
await waitFor(`http://localhost:${PORTS.backend}/health`, 'Backend')

start('frontend', process.execPath, [join(frontend, 'node_modules', 'vite', 'bin', 'vite.js'), '--port', String(PORTS.frontend), '--strictPort'], {
  cwd: frontend,
  env: { VITE_BACKEND_URL: `ws://localhost:${PORTS.backend}` },
})
console.log(`[e2e] Stack läuft (Daten: ${tmp})`)
