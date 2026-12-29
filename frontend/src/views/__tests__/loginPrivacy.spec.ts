import { beforeEach, describe, expect, it, vi } from 'vitest'

/** Login-Seite mit der Laufzeit-Konfiguration aus /config.js rendern */
async function loginPage(ownLogin: string): Promise<string> {
  ;(window as unknown as { arenaConfig: unknown }).arenaConfig = { loginUrl: 'https://pr0data.test', ownLogin }
  const { createApp } = await import('vue')
  const { createPinia } = await import('pinia')
  const { default: LoginView } = await import('../LoginView.vue')
  const root = document.createElement('div')
  const app = createApp(LoginView)
  app.use(createPinia()).mount(root)
  const text = root.textContent ?? ''
  app.unmount()
  return text
}

describe('Datenschutz auf der Login-Seite', () => {
  beforeEach(() => vi.resetModules())

  it('mit eigenen Konten: Knopf ist da', async () => {
    expect(await loginPage('1')).toMatch(/Datenschutz|Privacy/)
  })

  it('nur pr0data-Login: kein Knopf, pr0data übernimmt den Text', async () => {
    const text = await loginPage('0')
    expect(text).toMatch(/pr0data/)
    expect(text).not.toMatch(/Datenschutz|Privacy/)
  })
})
