import { beforeEach, describe, expect, it, vi } from 'vitest'
import type { Status } from '../../stores/session'

const PR0DATA = 'https://pr0data.test'
const leaveTo = vi.fn<(url: string) => void>()
vi.mock('../../utils/navigate', () => ({ leaveTo }))

interface Setup {
  ownLogin: string
  loginUrl?: string
  status?: Status
  error?: string
}

/** Login-Seite mit der Laufzeit-Konfiguration aus /config.js rendern; gibt den Text zurück */
async function loginPage({ ownLogin, loginUrl = PR0DATA, status = 'login_required', error }: Setup): Promise<string> {
  ;(window as unknown as { arenaConfig: unknown }).arenaConfig = { loginUrl, ownLogin }
  const { createApp } = await import('vue')
  const { createPinia, setActivePinia } = await import('pinia')
  const { useSessionStore } = await import('../../stores/session')
  const { default: LoginView } = await import('../LoginView.vue')
  const pinia = createPinia()
  setActivePinia(pinia)
  const session = useSessionStore()
  session.status = status
  session.loginError = error ?? null
  const root = document.createElement('div')
  const app = createApp(LoginView)
  app.use(pinia).mount(root)
  const text = root.textContent ?? ''
  app.unmount()
  return text
}

beforeEach(() => {
  vi.resetModules()
  leaveTo.mockClear()
})

describe('Datenschutz auf der Login-Seite', () => {
  it('mit eigenen Konten: Knopf ist da', async () => {
    expect(await loginPage({ ownLogin: '1' })).toMatch(/Datenschutz|Privacy/)
  })

  it('nur pr0data-Login: kein Knopf, pr0data übernimmt den Text', async () => {
    const text = await loginPage({ ownLogin: '0' })
    expect(text).toMatch(/pr0data/)
    expect(text).not.toMatch(/Datenschutz|Privacy/)
  })
})

describe('Umleitung zu pr0data', () => {
  it('nur pr0data-Login und nicht angemeldet: direkt weiter', async () => {
    await loginPage({ ownLogin: '0' })
    expect(leaveTo).toHaveBeenCalledExactlyOnceWith(PR0DATA)
  })

  it('bleibt nach einem Fehler stehen und zeigt ihn', async () => {
    expect(await loginPage({ ownLogin: '0', error: 'Anmeldung hat nicht geklappt' })).toContain('Anmeldung hat nicht geklappt')
    expect(leaveTo).not.toHaveBeenCalled()
  })

  it.each<[string, Setup]>([
    ['anderer Tab hat übernommen', { ownLogin: '0', status: 'replaced' }],
    ['eigene Konten an', { ownLogin: '1' }],
    ['keine Login-Adresse', { ownLogin: '0', loginUrl: '' }],
  ])('keine Umleitung: %s', async (_, setup) => {
    await loginPage(setup)
    expect(leaveTo).not.toHaveBeenCalled()
  })
})
