import { readFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { deflateSync } from 'node:zlib'
import { expect, test, type Locator, type Page } from '@playwright/test'

// Ende-zu-Ende: Dummy-Login (devapi) → Lobby → Deck-Editor → Spiel gegen die KI → Ergebnis → Historie.
// Classic ist im Test-Stack auf 1 Punkt gestellt (e2e/stack.mjs) – ein Kampf entscheidet.

const DEVAPI = 'http://localhost:18090'

async function login(page: Page, userId: number) {
  await page.goto(`${DEVAPI}/login/${userId}`)
  await expect(page).toHaveURL(/localhost:15173/)
}

/** Eigenes Konto: gleich nach dem Anmelden den Anzeigenamen wählen – in den Tests „N“ + Anmeldename */
async function pickNick(page: Page, login: string) {
  await expect(page.getByRole('heading', { name: 'Wähle deinen Anzeigenamen' })).toBeVisible()
  await page.getByLabel('Anzeigename').fill('N' + login)
  await page.getByRole('button', { name: 'Festlegen' }).click()
}

/** Spielt Züge, bis das Ergebnis da ist: Starthand behalten, erste erlaubte Karte + Eigenschaft bzw. kontern */
async function playToEnd(page: Page) {
  const toLobby = page.getByRole('button', { name: 'Zur Lobby' })
  const keep = page.getByRole('button', { name: /^(Behalten|\d+ tauschen)$/ })
  const myCards = page.locator('section.hand.mine .card.interactive')
  const stat = page.locator('.actions button.stat:not([disabled])').first()
  // Tiebreaker: „Karte wählen“ statt „Kontern“
  const counter = page.getByRole('button', { name: /^(Kontern|Karte wählen)/ })

  // Draft Best of 3: Zwischenbild nach jedem Teilspiel
  const nextGame = page.getByRole('button', { name: /^Weiter zu Spiel/ })

  for (let i = 0; i < 250 && !(await toLobby.isVisible()); i++) {
    try {
      if (await nextGame.isVisible()) await nextGame.click({ timeout: 2000 })
      else if (await keep.isVisible()) await keep.click({ timeout: 2000 })
      else if (await myCards.count()) {
        await myCards.first().click({ timeout: 2000 })
        if (await stat.isVisible()) await stat.click({ timeout: 2000 })
        else if (await counter.isVisible()) await counter.click({ timeout: 2000 })
      }
    } catch {
      // Stand hat sich zwischendurch geändert (z.B. KI war schneller) – nächster Versuch
    }
    await page.waitForTimeout(300)
  }
  await expect(toLobby).toBeVisible({ timeout: 20_000 })
}

/** Spielt wie `playToEnd`, bis `target` sichtbar ist (z.B. das Zwischenbild nach Spiel 1) */
async function playUntil(page: Page, target: Locator) {
  const keep = page.getByRole('button', { name: /^(Behalten|\d+ tauschen)$/ })
  const stat = page.locator('.actions button.stat:not([disabled])').first()
  const counter = page.getByRole('button', { name: /^(Kontern|Karte wählen)/ })
  for (let i = 0; i < 250 && !(await target.isVisible()); i++) {
    try {
      if (await keep.isVisible()) await keep.click({ timeout: 1000 })
      else {
        await page.locator('section.hand.mine .card.interactive').first().click({ timeout: 1000 })
        if (await stat.isVisible()) await stat.click({ timeout: 1000 })
        else if (await counter.isVisible()) await counter.click({ timeout: 1000 })
      }
    } catch {
      // Stand hat sich geändert
    }
    await page.waitForTimeout(200)
  }
  await expect(target).toBeVisible()
}

async function playAgainstAi(page: Page) {
  await page.getByRole('button', { name: 'KI', exact: true }).click()
  // Genau ein Klick – auch direkt nach dem Speichern eines Decks (eigene Drossel fürs Anmelden)
  await page.getByRole('button', { name: 'Classic spielen' }).click()
  await expect(page.locator('section.hand.mine')).toBeVisible({ timeout: 20_000 })
  await playToEnd(page)
  await expect(page.getByText(/^(SIEG|NIEDERLAGE)$/)).toBeVisible()
  await page.getByRole('button', { name: 'Zur Lobby' }).click()

  // Das Ergebnis steht in der Historie
  await page.getByRole('button', { name: 'Historie' }).click()
  await expect(page.getByText(/^(Sieg|Niederlage)$/).first()).toBeVisible()
}

test('Deck anlegen und gegen die KI bis zum Ende spielen', async ({ page }, info) => {
  test.skip(info.project.name !== 'desktop', 'Deck-Editor per Klick – am Handy öffnet Antippen die Großansicht')
  await login(page, 1099) // Claude-Test: hat Karten, aber noch kein Deck
  await page.getByRole('button', { name: 'Jetzt erstellen →' }).click()

  await page.getByPlaceholder('Name des Decks').fill('E2E-Deck')
  const tiles = page.locator('.tile button.pick:not([disabled])')
  await expect(tiles.first()).toBeVisible({ timeout: 20_000 })
  for (let i = 0; i < 8; i++) await tiles.nth(i).click()
  await expect(page.locator('section.head').getByText('8 Karten')).toBeVisible()
  // beim Scrollen durch die Sammlung: Deck-Leiste unten mit denselben Karten
  await expect(page.getByRole('region', { name: 'Im Deck' }).locator('.dock-mini')).toHaveCount(8)
  await page.locator('section.head').getByRole('button', { name: 'Speichern' }).click()
  await expect(page.getByText('Deck gespeichert')).toBeVisible()
  await page.getByRole('button', { name: '← Lobby' }).click()

  await expect(page.getByRole('combobox', { name: 'Deck' })).toHaveValue(/\d+/)
  await playAgainstAi(page)
})

test('Handy: gegen die KI bis zum Ende spielen', async ({ page }, info) => {
  test.skip(info.project.name !== 'handy', 'nur in Handy-Größe')
  await login(page, 1002) // Testspieler2: hat ein Starterdeck
  await playAgainstAi(page)
})

test('Handy: Karte im Deck-Editor antippen öffnet die Großansicht', async ({ page }, info) => {
  test.skip(info.project.name !== 'handy', 'nur auf Touch-Geräten')
  await login(page, 1002)
  await page.getByRole('button', { name: 'Decks' }).click()
  const tile = page.locator('.tile button.pick').first()
  await expect(tile).toBeVisible({ timeout: 20_000 })
  await tile.click()
  await expect(page.getByRole('button', { name: /^(Ins Deck|Aus dem Deck)$/ })).toBeVisible()
  await page.getByRole('button', { name: 'Zurück' }).click()
})

test('Tastatur: Fokus bleibt im Dialog und kommt danach zurück', async ({ page }, info) => {
  test.skip(info.project.name !== 'desktop', 'Tastaturbedienung am Desktop')
  await login(page, 1001)
  const opener = page.getByRole('button', { name: 'Problem melden' })
  await opener.focus()
  await page.keyboard.press('Enter')
  const dialog = page.getByRole('dialog', { name: 'Problem melden' })
  await expect(dialog).toBeVisible()

  const focusInDialog = () => dialog.evaluate((d) => d.contains(document.activeElement))
  await expect.poll(focusInDialog).toBe(true)
  for (let i = 0; i < 30; i++) {
    await page.keyboard.press(i % 3 === 2 ? 'Shift+Tab' : 'Tab')
    expect(await focusInDialog()).toBe(true)
  }

  await page.keyboard.press('Escape')
  await expect(dialog).toBeHidden()
  await expect(opener).toBeFocused()
})

test('Zuschauer sehen verborgene Hände nicht (Einstellung „Karten vor Zuschauern verbergen“)', async ({ browser }, info) => {
  test.skip(info.project.name !== 'desktop', 'drei Sitzungen gleichzeitig – einmal reicht')
  const session = async () => {
    const ctx = await browser.newContext({ locale: 'de-DE' })
    return { ctx, page: await ctx.newPage() }
  }
  const a = await session() // Testspieler1 verbirgt seine Hand
  const b = await session() // Testspieler2
  const s = await session() // Claude-Test schaut zu
  try {
    await login(a.page, 1001)
    // Konto-Einstellung steht im Profil (Klick auf den eigenen Namen)
    await a.page.getByRole('button', { name: 'Testspieler1' }).click()
    const row = a.page.locator('.row', { hasText: 'Karten vor Zuschauern verbergen' })
    await row.getByRole('button').click()
    await a.page.getByRole('button', { name: 'Übernehmen' }).click()
    await expect(a.page.getByText('Gespeichert', { exact: true })).toBeVisible()
    await a.page.getByRole('button', { name: '← Lobby' }).click()

    await a.page.getByRole('button', { name: 'Mensch', exact: true }).click()
    await a.page.getByRole('button', { name: 'Classic spielen' }).click()
    await login(b.page, 1002)
    await b.page.getByRole('button', { name: 'Mensch', exact: true }).click()
    await b.page.getByRole('button', { name: 'Classic spielen' }).click()
    await expect(a.page.locator('section.hand.mine .card').first()).toBeVisible({ timeout: 20_000 })

    await login(s.page, 1099)
    await s.page.getByRole('button', { name: 'Zuschauen' }).first().click()
    await expect(s.page.getByText('Zuschauer', { exact: false }).first()).toBeVisible()
    // genau eine Hand verborgen: Hinweis + Kartenrücken, die andere offen
    await expect(s.page.getByText('🔒 Karten verborgen')).toHaveCount(1)
    const hidden = s.page.locator('section.hand', { hasText: 'Karten verborgen' })
    await expect(hidden.locator('.back').first()).toBeVisible()
    await expect(hidden.locator('.card')).toHaveCount(0)
    await expect(s.page.locator('section.hand:not(:has-text("Karten verborgen")) .card').first()).toBeVisible()

    // Spieler selbst sieht seine Hand weiterhin
    await expect(a.page.locator('section.hand.mine .card').first()).toBeVisible()
    await a.page.getByRole('button', { name: 'Aufgeben' }).click()
    await a.page.getByRole('alertdialog').getByRole('button', { name: 'Aufgeben' }).click()
  } finally {
    await Promise.all([a.ctx.close(), b.ctx.close(), s.ctx.close()])
  }
})

test('Problem melden → Ticket im Dev-Panel bearbeiten', async ({ page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  // Spieler meldet
  await login(page, 1002)
  await page.getByRole('button', { name: 'Problem melden' }).click()
  const dialog = page.getByRole('dialog', { name: 'Problem melden' })
  await dialog.getByRole('button', { name: 'Spieler melden' }).click()
  await dialog.getByPlaceholder('Name des Spielers').fill('Testspieler1')
  const text = `E2E: Verdacht auf Zweitaccount ${Date.now()}`
  await dialog.getByRole('textbox', { name: /Beschreibung/ }).fill(text)
  // Screenshot anhängen: Vorschau, wieder entfernen geht
  await dialog.locator('input[type=file]').setInputFiles({ name: 'bild.png', mimeType: 'image/png', buffer: noisePng(300, 200) })
  await expect(dialog.locator('.shot img')).toHaveCount(1)
  await dialog.locator('input[type=file]').setInputFiles({ name: 'bild2.png', mimeType: 'image/png', buffer: noisePng(200, 300) })
  await expect(dialog.locator('.shot img')).toHaveCount(2)
  await dialog.getByRole('button', { name: 'Bild entfernen' }).last().click()
  await expect(dialog.locator('.shot img')).toHaveCount(1)
  await dialog.getByRole('button', { name: 'Senden' }).click()
  await expect(page.getByText(/Danke! Meldung #\d+ ist angekommen/)).toBeVisible()
  await expect(dialog).toBeHidden()

  // Admin mit nur dem Recht „Tickets“ anlegen (per Admin-Token) und im Dev-Panel anmelden
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const created = await request.post('http://localhost:18080/dev/api/accounts', {
    headers: { Authorization: `Bearer ${token}`, 'X-Admin': '1' },
    data: { username: 'e2e-tickets', password: 'e2e-passwort-123', rights: ['tickets'] },
  })
  expect([200, 201, 409]).toContain(created.status()) // 409: schon angelegt (Server wiederverwendet)
  await page.goto('http://localhost:18080/dev/login')
  await page.getByLabel('Name').fill('e2e-tickets')
  await page.getByLabel('Passwort', { exact: true }).fill('e2e-passwort-123')
  await page.getByRole('button', { name: 'Anmelden' }).click()

  const tab = page.getByRole('button', { name: /^Tickets/ })
  await expect(tab).toBeVisible()
  await tab.click()
  const ticket = page.locator('.ticket', { hasText: text })
  await expect(ticket).toBeVisible()
  await expect(ticket).toContainText('gemeldeter Spieler: Testspieler1')
  // Screenshot geladen (mit Anmeldung, als Vorschau)
  await expect(ticket.locator('.ticket-shots img')).toHaveCount(1)
  await expect.poll(() => ticket.locator('.ticket-shots img').evaluate((i: HTMLImageElement) => i.naturalWidth)).toBeGreaterThan(0)
  await expect(ticket).toContainText('Testspieler2')
  await ticket.locator('select').selectOption('closed')
  await ticket.getByPlaceholder('Interne Notiz').fill('geprüft, kein Zweitaccount')
  await ticket.getByPlaceholder(/Antwort an den Spieler/).fill('Danke, wir haben es geprüft.')
  await ticket.getByRole('button', { name: 'Speichern' }).click()
  await expect(page.getByText(/Ticket #\d+ gespeichert/)).toBeVisible()
  // „Offen“-Filter: weg; „Erledigt“: da, mit Notiz
  await expect(page.locator('.ticket', { hasText: text })).toHaveCount(0)
  await page.locator('#ticketFilter').selectOption('closed')
  await expect(page.locator('.ticket', { hasText: text }).getByPlaceholder('Interne Notiz')).toHaveValue('geprüft, kein Zweitaccount')
})

test('Integrität: Verdachtsfall entsteht, Konto im Dev-Panel markieren und Markierung entfernen', async ({ browser, page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  // Zwei Konten auf „demselben Gerät“ (gleiche Geräte-ID im Browser-Speicher)
  const sameDevice = async () => {
    const ctx = await browser.newContext({ locale: 'de-DE' })
    await ctx.addInitScript(() => localStorage.setItem('pr0arena.device', 'e2e-ein-geraet'))
    return { ctx, page: await ctx.newPage() }
  }
  const a = await sameDevice()
  const b = await sameDevice()
  try {
    await login(a.page, 1001)
    await a.page.getByRole('button', { name: 'Mensch', exact: true }).click()
    await a.page.getByRole('button', { name: 'Classic spielen' }).click()
    await login(b.page, 1002)
    await b.page.getByRole('button', { name: 'Mensch', exact: true }).click()
    await b.page.getByRole('button', { name: 'Classic spielen' }).click()
    await expect(a.page.locator('section.hand.mine .card').first()).toBeVisible({ timeout: 20_000 })
    // sofort aufgeben → zusätzlich „frühe Aufgabe“
    await a.page.getByRole('button', { name: 'Aufgeben' }).click()
    await a.page.getByRole('alertdialog').getByRole('button', { name: 'Aufgeben' }).click()
    await expect(a.page.getByRole('button', { name: 'Zur Lobby' })).toBeVisible({ timeout: 20_000 })
  } finally {
    await Promise.all([a.ctx.close(), b.ctx.close()])
  }

  // Admin nur mit Recht „Integrität“
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const created = await request.post('http://localhost:18080/dev/api/accounts', {
    headers: { Authorization: `Bearer ${token}`, 'X-Admin': '1' },
    data: { username: 'e2e-integritaet', password: 'e2e-passwort-123', rights: ['integrity'] },
  })
  expect([200, 201, 409]).toContain(created.status())
  await page.goto('http://localhost:18080/dev/login')
  await page.getByLabel('Name').fill('e2e-integritaet')
  await page.getByLabel('Passwort', { exact: true }).fill('e2e-passwort-123')
  await page.getByRole('button', { name: 'Anmelden' }).click()
  await page.getByRole('button', { name: /^Integrität/ }).click()

  const sameDeviceCase = page.locator('.suspicion', { hasText: 'PvP gleiches Gerät' }).first()
  await expect(sameDeviceCase).toBeVisible()
  await expect(page.locator('.suspicion', { hasText: 'Frühe Aufgabe' }).first()).toBeVisible()
  await sameDeviceCase.getByRole('button', { name: 'Testspieler2 markieren' }).click()
  await expect(page.getByText('Testspieler2 markiert').first()).toBeVisible()
  const flagRow = page.locator('.row.flag', { hasText: 'Testspieler2 (1002)' })
  await expect(flagRow).toContainText('PvP gleiches Gerät')

  await flagRow.getByRole('button', { name: 'Markierung entfernen' }).click()
  await page.locator('dialog.ask').getByRole('button', { name: 'Entfernen' }).click()
  await expect(page.locator('.row.flag', { hasText: 'Testspieler2 (1002)' })).toHaveCount(0)
})

test('Shop: Dunkle Materie buchen, Rückseite kaufen und fürs Deck wählen, Hintergrund kaufen und verwenden', async ({ page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const admin = { Authorization: `Bearer ${token}`, 'X-Admin': '1' }
  const base = 'http://localhost:18080/dev/api/cardbacks/players/1002'
  // wiederholbar (Server wird ggf. wiederverwendet): vorher wegnehmen, dann Dunkle Materie buchen
  await request.post(`${base}/revoke`, { headers: admin, data: { id: 'circuit_orange' } })
  await request.post(`${base}/revoke`, { headers: admin, data: { id: 'e2e_bg' } })
  const booked = await request.post(`${base}/coins`, { headers: admin, data: { delta: 400, reason: 'E2E' } })
  expect(booked.status()).toBe(200)
  // Hintergrund im Shop anlegen
  const bg = await request.put('http://localhost:18080/dev/api/cardbacks/catalog/e2e_bg', {
    headers: admin,
    data: { id: 'e2e_bg', kind: 'background', name: 'E2E-Nebel', image: '/cardbacks/jupiter.webp', unlock: { kind: 'shop', price: 100 }, active: true, order: 0, dim: 20 },
  })
  expect(bg.status()).toBe(200)

  await login(page, 1002) // Testspieler2: hat ein Starterdeck
  await page.getByRole('button', { name: /Shop & Dunkle Materie/ }).click()
  const shop = page.getByRole('dialog', { name: 'Shop' })
  // Tab „Shop“ zeigt nur Kaufbares, „Erspielbar“ die Meilensteine
  await expect(shop.locator('li', { hasText: 'Gasriese' })).toHaveCount(0)
  const item = shop.locator('li', { hasText: 'Root-Zugriff' })
  if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'shop.png') })
  await item.getByRole('button', { name: /Kaufen/ }).click()
  await page.getByRole('alertdialog').getByRole('button', { name: 'Kaufen' }).click()
  await expect(item).toContainText('im Besitz')
  await shop.getByRole('tab', { name: 'Erspielbar' }).click()
  await expect(shop.locator('li', { hasText: 'Gasriese' })).toContainText('25 Spiele')
  if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'shop-earn.png') })
  // Hintergründe: eigene Kategorie, kaufen und verwenden; Rückseiten tauchen dort nicht auf
  await shop.getByRole('tab', { name: 'Hintergründe' }).click()
  await shop.getByRole('tab', { name: 'Shop', exact: true }).click()
  await expect(shop.locator('li', { hasText: 'Root-Zugriff' })).toHaveCount(0)
  const bgItem = shop.locator('li', { hasText: 'E2E-Nebel' })
  await bgItem.getByRole('button', { name: /Kaufen/ }).click()
  await page.getByRole('alertdialog').getByRole('button', { name: 'Kaufen' }).click()
  await bgItem.getByRole('button', { name: 'Verwenden' }).click()
  await expect(bgItem.getByRole('button', { name: '✓ Aktiv' })).toBeDisabled()
  await expect(shop).toContainText('Aktueller Hintergrund: E2E-Nebel')
  await expect(page.locator('.live-bg')).toHaveAttribute('style', /jupiter\.webp/)
  if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'shop-backgrounds.png') })
  await shop.getByRole('button', { name: 'Schließen' }).click()
  if (process.env.SHOT_DIR) {
    // Lesbarkeit auf hellem Hintergrund
    await page.getByRole('button', { name: 'Testspieler2' }).click()
    await page.waitForTimeout(1200)
    await page.screenshot({ path: join(process.env.SHOT_DIR, 'profile-bg.png') })
    await page.getByRole('button', { name: '← Lobby' }).click()
  }

  // Deck-Editor: Rückseite für dieses Deck wählen
  await page.getByRole('button', { name: /Kartenrückseite ändern/ }).click()
  const pick = page.getByRole('button', { name: 'Root-Zugriff wählen' })
  await expect(pick).toBeVisible()
  await pick.click()
  await expect(pick).toHaveAttribute('aria-pressed', 'true')
  await page.mouse.move(0, 0)
  if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'editor-back.png'), clip: { x: 300, y: 170, width: 700, height: 190 } })
  await page.getByRole('button', { name: '← Lobby' }).click()
  await expect(page.locator('.deck-back img')).toHaveAttribute('src', '/cardbacks/circuit_orange.webp')

  // Dev-Panel: Reiter mit Katalog und Spieleransicht
  const created = await request.post('http://localhost:18080/dev/api/accounts', {
    headers: admin,
    data: { username: 'e2e-cardbacks', password: 'e2e-passwort-123', rights: ['cardbacks'] },
  })
  expect([200, 201, 409]).toContain(created.status())
  await page.goto('http://localhost:18080/dev/login')
  await page.getByLabel('Name').fill('e2e-cardbacks')
  await page.getByLabel('Passwort', { exact: true }).fill('e2e-passwort-123')
  await page.getByRole('button', { name: 'Anmelden' }).click()
  await page.getByRole('button', { name: 'Shop', exact: true }).click()
  await expect(page.locator('.cb-row')).toHaveCount(9)
  await page.getByRole('button', { name: 'Hintergründe', exact: true }).click()
  await expect(page.locator('.cb-row', { hasText: 'e2e_bg' })).toBeVisible()
  await expect(page.locator('.cb-row', { hasText: 'circuit_orange' })).toHaveCount(0)
  await page.locator('#shopSections').getByRole('tab', { name: 'Spieler' }).click()
  await page.locator('#cbUser').fill('1002')
  await page.getByRole('button', { name: 'Anzeigen' }).click()
  await expect(page.locator('#cbPlayer')).toContainText('circuit_orange')
  await expect(page.locator('#cbPlayer')).toContainText('E2E-Nebel (e2e_bg) – gewählt')
  if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'devpanel.png'), fullPage: true })

  // Booster: gemeinsame Chancen für alle Packs ohne eigene
  await page.locator('#shopSections').getByRole('tab', { name: 'Booster' }).click()
  const common = page.locator('#boosterOdds input').first()
  await expect(common).toHaveValue('600')
  await common.fill('601')
  await page.locator('#boosterOdds').getByRole('button', { name: 'Speichern' }).click()
  await expect(page.locator('#msg')).toHaveText('Chancen gespeichert')
  const boosters = await (await request.get('http://localhost:18080/dev/api/boosters', { headers: admin })).json()
  expect(boosters.odds.weights.common).toBe(601)
  await page.locator('#boosterList details.booster > summary').first().click()
  await expect(page.locator('#boosterList details.booster').first()).toContainText('nutzt die gemeinsamen Chancen')
  if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'devpanel-odds.png'), fullPage: true })
  await request.put('http://localhost:18080/dev/api/boosters/odds', { headers: admin, data: { weights: { ...boosters.odds.weights, common: 600 } } })
})

test('Handy: Draft – Karte gedrückt halten zeigt sie groß', async ({ page }, info) => {
  test.skip(info.project.name !== 'handy', 'nur in Handy-Größe')
  await login(page, 1001)
  await page.getByRole('button', { name: 'Draft', exact: true }).click()
  await page.getByRole('button', { name: 'KI', exact: true }).click()
  await page.getByRole('button', { name: 'Draft spielen' }).click()
  const card = page.locator('.pick .card').first()
  await card.waitFor({ timeout: 20_000 })
  const box = (await card.boundingBox())!
  // echter Finger (Chrome DevTools): gedrückt halten → Vorschau, loslassen → weg
  const cdp = await page.context().newCDPSession(page)
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x: box.x + box.width / 2, y: box.y + box.height / 2 }] })
  await expect(page.locator('.card-preview')).toBeVisible()
  await cdp.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] })
  await expect(page.locator('.card-preview')).toHaveCount(0)
  await page.getByRole('button', { name: 'Draft verlassen' }).click()
  await page.getByRole('alertdialog').getByRole('button', { name: 'Draft verlassen' }).click()
  await expect(page.getByRole('button', { name: 'Draft spielen' })).toBeVisible()
})

test('Handy: Zurück-Taste schließt Dialoge und führt aus dem Deck-Editor zur Lobby', async ({ page }, info) => {
  test.skip(info.project.name !== 'handy', 'nur in Handy-Größe')
  await login(page, 1001)
  const lobby = page.getByRole('button', { name: 'Classic', exact: true })
  await expect(lobby).toBeVisible()

  await page.getByRole('button', { name: 'Problem melden' }).click()
  await expect(page.getByRole('dialog', { name: 'Problem melden' })).toBeVisible()
  await page.goBack()
  await expect(page.getByRole('dialog', { name: 'Problem melden' })).toBeHidden()
  await expect(page).toHaveURL(/localhost:15173/)

  await page.getByRole('button', { name: /Shop & Dunkle Materie/ }).click()
  await expect(page.getByRole('dialog', { name: 'Shop' })).toBeVisible()
  await page.goBack()
  await expect(page.getByRole('dialog', { name: 'Shop' })).toBeHidden()

  await page.getByRole('button', { name: 'Decks' }).click()
  await expect(page.getByRole('heading', { name: 'Decks' })).toBeVisible()
  await page.goBack()
  await expect(lobby).toBeVisible()
  await expect(page).toHaveURL(/localhost:15173/)

})

test('Kartenlayouts: Wertfelder im Dev-Panel aufziehen und speichern', async ({ page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const created = await request.post('http://localhost:18080/dev/api/accounts', {
    headers: { Authorization: `Bearer ${token}`, 'X-Admin': '1' },
    data: { username: 'e2e-layouts', password: 'e2e-passwort-123', rights: ['settings'] },
  })
  expect([200, 201, 409]).toContain(created.status())
  await page.goto('http://localhost:18080/dev/login')
  await page.getByLabel('Name').fill('e2e-layouts')
  await page.getByLabel('Passwort', { exact: true }).fill('e2e-passwort-123')
  await page.getByRole('button', { name: 'Anmelden' }).click()
  await page.getByRole('button', { name: 'Kartenlayouts' }).click()

  // irgendein Bild im Kartenformat (2:3) – hier eine Kartenrückseite aus dem Frontend
  const name = `E2E-Layout ${Date.now()}`
  await page.locator('#clUrl').fill('http://localhost:15173/cardbacks/standard.webp')
  await page.getByRole('button', { name: 'Laden' }).click()
  const stage = page.locator('#clStage img')
  await expect(stage).toBeVisible()
  await page.locator('#clName').fill(name)
  const box = (await stage.boundingBox())!
  const drag = async (x0: number, y0: number, x1: number, y1: number) => {
    await page.mouse.move(box.x + box.width * x0, box.y + box.height * y0)
    await page.mouse.down()
    await page.mouse.move(box.x + box.width * x1, box.y + box.height * y1, { steps: 4 })
    await page.mouse.up()
  }
  await drag(0.2, 0.6, 0.3, 0.64) // REP
  await drag(0.2, 0.66, 0.31, 0.7) // DIP (danach automatisch)
  await page.getByRole('button', { name: 'Ausrichten' }).click()
  await expect(page.locator('#clMatch')).toContainText('passt auf das geladene Bild')
  if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'layout-tool.png'), fullPage: true })
  await page.getByRole('button', { name: 'Speichern' }).last().click()
  await expect(page.getByText(/Layout gespeichert/)).toBeVisible()
  await expect(page.locator('#clList')).toContainText(name)

  const live = await (await request.get('http://localhost:18080/live/card-layouts.json')).json()
  const saved = live.find((l: { name: string }) => l.name === name)
  expect(saved.pattern).toBe('*/cardbacks/standard.webp')
  expect(Object.keys(saved.boxes).sort()).toEqual(['DIP', 'REP'])
  expect(saved.boxes.REP.left).toBeCloseTo(saved.boxes.DIP.left, 1)
  expect(saved.aspect).toBeCloseTo(2 / 3, 2)
})

test('Dev-Panel: Einstellung ändern und speichern', async ({ page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const admin = { Authorization: `Bearer ${token}`, 'X-Admin': '1' }
  const created = await request.post('http://localhost:18080/dev/api/accounts', {
    headers: admin,
    data: { username: 'e2e-settings', password: 'e2e-passwort-123', rights: ['settings'] },
  })
  expect([200, 201, 409]).toContain(created.status())
  const before = (await (await request.get('http://localhost:18080/dev/api/settings', { headers: admin })).json()).layers.overrides
  await page.goto('http://localhost:18080/dev/login')
  await page.getByLabel('Name').fill('e2e-settings')
  await page.getByLabel('Passwort', { exact: true }).fill('e2e-passwort-123')
  await page.getByRole('button', { name: 'Anmelden' }).click()
  await page.getByRole('button', { name: 'Einstellungen', exact: true }).click()

  const field = page.locator('.field', { hasText: 'Sekunden pro Zug' }).locator('input')
  await field.fill('45')
  await field.press('Tab')
  await expect(page.getByText('1 ungespeicherte Änderung(en)')).toBeVisible()
  await page.getByRole('button', { name: 'Speichern', exact: true }).click()
  await expect(page.getByText('1 ungespeicherte Änderung(en)')).toBeHidden()
  const after = (await (await request.get('http://localhost:18080/dev/api/settings', { headers: admin })).json()).layers.overrides
  expect(after.turn_timer.seconds).toBe(45)
  // Ausgangszustand für die anderen Tests wiederherstellen
  const reset = await request.put('http://localhost:18080/dev/api/settings', { headers: admin, data: before })
  expect(reset.status()).toBe(200)
})

test('Shop: neuen Artikel mit hochgeladenem Bild im Dev-Panel anlegen', async ({ page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const admin = { Authorization: `Bearer ${token}`, 'X-Admin': '1' }
  const up = await request.post('http://localhost:18080/dev/api/assets/upload?name=Mein%20Bild.webp', {
    headers: { ...admin, 'Content-Type': 'application/octet-stream' },
    data: readFileSync('public/cardbacks/jupiter.webp'),
  })
  expect(up.status()).toBe(201)
  const file = (await up.json()).name as string
  const created = await request.post('http://localhost:18080/dev/api/accounts', {
    headers: admin,
    data: { username: 'e2e-shop', password: 'e2e-passwort-123', rights: ['cardbacks', 'assets'] },
  })
  expect([200, 201, 409]).toContain(created.status())
  await page.goto('http://localhost:18080/dev/login')
  await page.getByLabel('Name').fill('e2e-shop')
  await page.getByLabel('Passwort', { exact: true }).fill('e2e-passwort-123')
  await page.getByRole('button', { name: 'Anmelden' }).click()
  // Abkürzung aus „Assets“: Bild als Rückseite in den Shop
  await page.getByRole('button', { name: 'Assets' }).click()
  await page.locator('tr', { hasText: file }).getByRole('button', { name: '→ Rückseite' }).click()
  const row = page.locator('.cb-row.cb-new')
  await expect(row.locator('select').first()).toHaveValue(`/live/files/${file}`)
  await row.getByPlaceholder('Name', { exact: true }).fill('Neu hochgeladen')
  await row.getByRole('button', { name: 'Anlegen' }).click()
  await expect(page.locator('#msg')).toContainText('Neu hochgeladen gespeichert')
  await expect(page.locator('.cb-row code', { hasText: /^neu_hochgeladen(_\d+)?$/ }).first()).toBeVisible()
  // „Neuer Artikel“ im Shop: Hintergrund, zuletzt hochgeladenes Bild ist vorgewählt
  await page.getByRole('button', { name: 'Hintergründe', exact: true }).click()
  await page.getByRole('button', { name: 'Neuer Artikel' }).click()
  await expect(row.locator('select').first()).toHaveValue(`/live/files/${file}`)
  await row.getByPlaceholder('Name', { exact: true }).fill('Neuer Hintergrund')
  await row.getByRole('button', { name: 'Anlegen' }).click()
  await expect(page.locator('#msg')).toContainText('Neuer Hintergrund gespeichert')
  await expect(page.locator('.cb-row code', { hasText: /^neuer_hintergrund/ }).first()).toBeVisible()
})

test('Dev-Panel: Spieler in der Spielerliste, laufendes Spiel sehen und beenden', async ({ browser, page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  // Spieler startet ein Spiel gegen die KI und bleibt drin
  const ctx = await browser.newContext({ locale: 'de-DE' })
  const player = await ctx.newPage()
  await login(player, 1001)
  await player.getByRole('button', { name: 'KI', exact: true }).click()
  await player.getByRole('button', { name: 'Classic spielen' }).click()
  await expect(player.locator('section.hand.mine')).toBeVisible({ timeout: 20_000 })

  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const created = await request.post('http://localhost:18080/dev/api/accounts', {
    headers: { Authorization: `Bearer ${token}`, 'X-Admin': '1' },
    data: { username: 'e2e-games', password: 'e2e-passwort-123', rights: ['games'] },
  })
  expect([200, 201, 409]).toContain(created.status())
  await page.goto('http://localhost:18080/dev/login')
  await page.getByLabel('Name').fill('e2e-games')
  await page.getByLabel('Passwort', { exact: true }).fill('e2e-passwort-123')
  await page.getByRole('button', { name: 'Anmelden' }).click()

  // Spielerliste: per ID finden, „im Spiel“
  await page.getByRole('button', { name: 'Spieler', exact: true }).click()
  await page.locator('#playerSearch').fill('1001')
  const row = page.locator('#playerList tbody tr')
  await expect(row).toHaveCount(1)
  await expect(row).toContainText('im Spiel')

  // Spiele: läuft, mit User-ID; ohne Wertung abbrechen
  await page.getByRole('button', { name: /^Spiele( \d+)?$/ }).click()
  const game = page.locator('#gameList tbody tr', { hasText: '#1001' })
  await expect(game).toBeVisible()
  await game.getByRole('button', { name: 'Abbrechen' }).click()
  // mit Grund: den sehen die Spieler
  await page.getByRole('dialog').getByLabel(/Grund/).fill('Multi-Account')
  await page.getByRole('dialog').getByRole('button', { name: 'Beenden' }).click()
  await expect(page.locator('#gameList tbody tr', { hasText: '#1001' })).toHaveCount(0)
  await expect(player.getByText('Ein Admin hat das Spiel beendet: Multi-Account')).toBeVisible({ timeout: 10_000 })
  await expect(player.getByRole('button', { name: 'Zur Lobby' })).toBeVisible({ timeout: 10_000 })
  await ctx.close()
})

test('Deck-Editor: Versionsauswahl bleibt bedienbar, auch direkt nach dem Hover-Zoom', async ({ page }, info) => {
  test.skip(info.project.name !== 'desktop', 'Hover-Zoom nur mit Maus')
  // großes Fenster → große Kacheln: da hat die vergrößerte Karte die Auswahl früher ganz verdeckt
  await page.setViewportSize({ width: 1400, height: 900 })
  await login(page, 1002)
  await page.getByRole('button', { name: 'Decks' }).click()
  await page.getByRole('textbox', { name: /Karten suchen|Search cards/ }).fill('Aalmann')
  const tile = page.locator('.tile', { hasText: /^AALMANN|Aalmann/ }).first()
  const variant = tile.getByRole('combobox')
  // Maus über die Karte (Zoom), dann direkt auf die Auswahl: die vergrößerte Karte darf sie nicht verdecken
  await tile.locator('.pick').hover()
  // Zoom ist an (Übergang abwarten)
  await expect.poll(() => tile.locator('.pick').evaluate((e) => getComputedStyle(e).transform)).not.toBe('none')
  // Maus auf die Auswahl: dort muss die Auswahl oben liegen, nicht die (vergrößerte) Karte
  const box = (await variant.boundingBox())!
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
  await page.waitForTimeout(300)
  const topmost = await page.evaluate(([x, y]) => document.elementFromPoint(x, y)?.tagName, [box.x + box.width / 2, box.y + box.height / 2])
  expect(topmost).toBe('SELECT')
  await variant.click()
  const artwork = await variant.locator('option', { hasText: /^Artwork$/ }).getAttribute('value')
  await variant.selectOption(artwork!)
  await expect(variant).toHaveValue(artwork!)
})

test('Eigenes Konto: anlegen, alle Karten, gegen die KI spielen, Passwort im Dev-Panel zurücksetzen', async ({ browser, page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const name = 'e2e_' + Date.now().toString(36)
  const form = page.locator('form.form')
  await page.goto('http://localhost:15173/')
  await page.getByRole('tab', { name: 'Konto erstellen' }).click()
  await form.getByLabel('Name').fill(name)
  await form.getByLabel('Passwort', { exact: true }).fill('kurz')
  await expect(form.getByRole('button', { name: 'Konto erstellen' })).toBeDisabled()
  await form.getByLabel('Passwort', { exact: true }).fill('geheim123')
  await form.getByLabel('Passwort wiederholen').fill('geheim12')
  await expect(form.getByText('Die Passwörter sind nicht gleich')).toBeVisible()
  await expect(form.getByRole('button', { name: 'Konto erstellen' })).toBeDisabled()
  await form.getByLabel('Passwort wiederholen').fill('geheim123')
  await form.getByRole('button', { name: 'Konto erstellen' }).click()

  // Anzeigename vor der Lobby: nicht der Anmeldename; danach überall nur er
  await expect(page.getByRole('heading', { name: 'Wähle deinen Anzeigenamen' })).toBeVisible()
  await page.getByLabel('Anzeigename').fill(name.toUpperCase())
  await page.getByRole('button', { name: 'Festlegen' }).click()
  await expect(page.getByRole('alert')).toHaveText('Der Anzeigename muss sich vom Anmeldenamen unterscheiden')
  if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'nick.png') })
  await page.getByLabel('Anzeigename').fill('N' + name)
  await page.getByRole('button', { name: 'Festlegen' }).click()
  await expect(page.getByRole('button', { name: 'N' + name, exact: true })).toBeVisible()
  await expect(page.getByRole('button', { name, exact: true })).toHaveCount(0)

  // Alle Karten aus dem Karten-Repo: Deck bauen und gegen die KI spielen
  await page.getByRole('button', { name: 'Jetzt erstellen →' }).click()
  await expect(page.getByRole('heading', { name: /^Classic · 29/ })).toBeVisible({ timeout: 20_000 })
  await expect(page.getByRole('heading', { name: /^Heroes of Uni 6 · 36/ })).toBeVisible()
  await page.getByPlaceholder('Name des Decks').fill('Mein Deck')
  const tiles = page.locator('.tile button.pick:not([disabled])')
  for (let i = 0; i < 8; i++) await tiles.nth(i).click()
  await page.locator('section.head').getByRole('button', { name: 'Speichern' }).click()
  await expect(page.getByText('Deck gespeichert')).toBeVisible()
  await page.getByRole('button', { name: '← Lobby' }).click()
  await playAgainstAi(page)

  // Bestenliste: zwei Ranglisten – das KI-Spiel steht nur unter „Gegen die KI“
  await page.getByRole('dialog', { name: 'Historie' }).getByRole('button', { name: 'Schließen' }).click()
  await page.getByRole('button', { name: 'Bestenliste' }).click()
  const board = page.getByRole('dialog', { name: 'Bestenliste' })
  await expect(board.getByRole('tab', { name: 'Gegen Menschen' })).toHaveAttribute('aria-selected', 'true')
  await expect(board.locator('tr.me')).toHaveCount(0)
  await board.getByRole('tab', { name: 'Gegen die KI' }).click()
  await expect(board.locator('tr.me')).toContainText('N' + name)
  if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'leaderboard-ai.png') })
  await board.getByRole('button', { name: 'Schließen' }).click()

  // gleicher Name nochmal → abgelehnt
  const other = await (await browser.newContext({ locale: 'de-DE' })).newPage()
  await other.goto('http://localhost:15173/')
  await other.getByRole('tab', { name: 'Konto erstellen' }).click()
  await other.locator('form.form').getByLabel('Name').fill(name.toUpperCase())
  await other.locator('form.form').getByLabel('Passwort', { exact: true }).fill('geheim123')
  await other.locator('form.form').getByLabel('Passwort wiederholen').fill('geheim123')
  await other.locator('form.form').getByRole('button', { name: 'Konto erstellen' }).click()
  await expect(other.getByRole('alert')).toHaveText('Den Namen gibt es schon')

  // Dev-Panel: Passwort zurücksetzen
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const created = await request.post('http://localhost:18080/dev/api/accounts', {
    headers: { Authorization: `Bearer ${token}`, 'X-Admin': '1' },
    data: { username: 'e2e-reset', password: 'e2e-passwort-123', rights: ['games'] },
  })
  expect([200, 201, 409]).toContain(created.status())
  const admin = other
  await admin.goto('http://localhost:18080/dev/login')
  await admin.getByLabel('Name').fill('e2e-reset')
  await admin.getByLabel('Passwort', { exact: true }).fill('e2e-passwort-123')
  await admin.getByRole('button', { name: 'Anmelden' }).click()
  await admin.getByRole('button', { name: 'Spieler', exact: true }).click()
  await admin.locator('#playerSearch').fill(name)
  // Liste: Anzeigename und Anmeldename; Anzeigename zurücksetzen → der Spieler wählt sofort einen neuen
  await expect(admin.locator('#playerList tbody tr')).toContainText('N' + name + ' · Login: ' + name)
  await admin.locator('#playerList tbody tr').getByRole('button', { name: 'Name zurücksetzen' }).click()
  await admin.getByRole('dialog').getByRole('button', { name: 'Zurücksetzen' }).click()
  await expect(admin.locator('#msg')).toHaveText('Anzeigename zurückgesetzt')
  await expect(page.getByRole('alert')).toHaveText('Ein Admin hat deinen Anzeigenamen zurückgesetzt – bitte wähle einen neuen.')
  await page.getByLabel('Anzeigename').fill('M' + name)
  await page.getByRole('button', { name: 'Festlegen' }).click()
  await expect(page.getByRole('button', { name: 'M' + name, exact: true })).toBeVisible()
  // Admin setzt einen Namen und sperrt ihn: kommt sofort an, im Profil nicht mehr änderbar
  await admin.locator('#playerList tbody tr').getByRole('button', { name: 'Name setzen' }).click()
  await admin.getByRole('dialog').getByLabel('Anzeigename').fill('Gesetzt' + name.slice(4))
  await admin.getByRole('dialog').getByRole('button', { name: 'Setzen' }).click()
  await expect(admin.locator('#msg')).toHaveText('Anzeigename gesetzt und gesperrt')
  await expect(page.getByText('Ein Admin hat deinen Anzeigenamen geändert: Gesetzt' + name.slice(4))).toBeVisible()
  await page.getByRole('button', { name: 'Gesetzt' + name.slice(4), exact: true }).click()
  await expect(page.getByText('Dein Anzeigename wurde von einem Admin festgelegt')).toBeVisible()
  await page.getByRole('button', { name: '← Lobby' }).click()
  await expect(admin.locator('#playerList tbody tr')).toContainText('🔒')
  await admin.locator('#playerList tbody tr').getByRole('button', { name: 'Passwort' }).click()
  await admin.getByRole('dialog').getByRole('button', { name: 'Zurücksetzen' }).click()
  const shown = admin.getByRole('dialog').locator('.ask-text')
  await expect(shown).toContainText('Neues Passwort für ' + name)
  const newPassword = /: (\S+) –/.exec((await shown.textContent()) ?? '')![1]!

  // alte Sitzung gilt nicht mehr, altes Passwort auch nicht; das neue schon
  await page.reload()
  await expect(form).toBeVisible()
  await form.getByLabel('Name').fill(name)
  await form.getByLabel('Passwort', { exact: true }).fill('geheim123')
  await form.getByRole('button', { name: 'Anmelden' }).click()
  await expect(page.getByRole('alert')).toHaveText('Name oder Passwort falsch')
  await form.getByLabel('Passwort', { exact: true }).fill(newPassword)
  await form.getByRole('button', { name: 'Anmelden' }).click()
  await expect(page.getByRole('button', { name: 'Classic spielen' })).toBeVisible()
})

test('Emotes: GIF hochladen, Standard-Emote im Spiel zeigen, in den Einstellungen ausschalten', async ({ page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const admin = { Authorization: `Bearer ${token}`, 'X-Admin': '1' }
  // animiertes GIF wird angenommen
  const gif = Buffer.from('R0lGODlhAQABAIAAAAAAAP///yH5BAEAAAAALAAAAAABAAEAAAIBRAA7', 'base64')
  const up = await request.post('http://localhost:18080/dev/api/assets/upload?name=gg.gif', {
    headers: { ...admin, 'Content-Type': 'application/octet-stream' },
    data: gif,
  })
  expect(up.status()).toBe(201)
  expect((await up.json()).name).toMatch(/\.gif$/)
  // Standard-Emote (hat jeder)
  const put = await request.put('http://localhost:18080/dev/api/cardbacks/catalog/e2e_gg', {
    headers: admin,
    data: { id: 'e2e_gg', kind: 'emote', name: 'GG', image: '/cardbacks/jupiter.webp', unlock: { kind: 'default' }, active: true, order: 0, dim: 50 },
  })
  expect(put.status()).toBe(200)

  await login(page, 1002)
  await page.getByRole('button', { name: 'KI', exact: true }).click()
  await page.getByRole('button', { name: 'Classic spielen' }).click()
  await expect(page.locator('section.hand.mine')).toBeVisible({ timeout: 20_000 })
  await page.getByRole('button', { name: 'Emote zeigen' }).click()
  if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'emote-picker.png') })
  await page.getByRole('menuitem', { name: 'GG' }).click()
  await expect(page.locator('.emote-show img[alt="GG"]')).toBeVisible()
  // die KI antwortet mit einem Emote
  await expect(page.locator('.emote-show')).toHaveCount(2)
  if (process.env.SHOT_DIR) {
    await page.waitForTimeout(400) // Einblenden abwarten
    await page.screenshot({ path: join(process.env.SHOT_DIR, 'emote.png') })
  }
  // … und lässt sich stummschalten
  await page.locator('header .mute').click()
  await expect(page.locator('.emote-show')).toHaveCount(1)

  // ⚙ im Spiel: nur das Nötigste; Einstellung „Emotes“ aus → kein Knopf mehr
  await page.getByRole('button', { name: 'Einstellungen' }).click()
  const dialog = page.getByRole('dialog', { name: 'Einstellungen' })
  await expect(dialog).toContainText('Effekte')
  await expect(dialog).not.toContainText('Sprache')
  await expect(dialog).not.toContainText('Karten vor Zuschauern verbergen')
  await dialog.locator('.row', { hasText: 'Emotes' }).getByRole('button').click()
  await dialog.getByRole('button', { name: 'Übernehmen' }).click()
  await expect(page.getByRole('button', { name: 'Emote zeigen' })).toHaveCount(0)
  // wieder an – die Einstellung gilt fürs Konto (auch in späteren Tests)
  await page.getByRole('button', { name: 'Einstellungen' }).click()
  await dialog.locator('.row', { hasText: 'Emotes' }).getByRole('button').click()
  await dialog.getByRole('button', { name: 'Übernehmen' }).click()
  await expect(page.getByRole('button', { name: 'Emote zeigen' })).toHaveCount(1)
  await page.getByRole('button', { name: 'Aufgeben' }).click()
  await page.getByRole('alertdialog').getByRole('button', { name: 'Aufgeben' }).click()
})

test('Datenauskunft: Spielerdaten als JSON und als lesbare Seite herunterladen', async ({ page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const created = await request.post('http://localhost:18080/dev/api/accounts', {
    headers: { Authorization: `Bearer ${token}`, 'X-Admin': '1' },
    data: { username: 'e2e-export', password: 'e2e-passwort-123', rights: ['games'] },
  })
  expect([200, 201, 400, 409]).toContain(created.status())
  // Testspieler2 war schon da (andere Tests) – sonst einmal anmelden
  await login(page, 1002)
  await page.goto('http://localhost:18080/dev/login')
  await page.getByLabel('Name').fill('e2e-export')
  await page.getByLabel('Passwort', { exact: true }).fill('e2e-passwort-123')
  await page.getByRole('button', { name: 'Anmelden' }).click()
  await page.getByRole('button', { name: 'Spieler', exact: true }).click()
  await page.locator('#playerSearch').fill('1002')
  const row = page.locator('#playerList tbody tr')
  await expect(row).toHaveCount(1)

  const [json] = await Promise.all([page.waitForEvent('download'), row.getByRole('button', { name: 'Daten (JSON)' }).click()])
  expect(json.suggestedFilename()).toMatch(/^datenauskunft-Testspieler2-\d{4}-\d{2}-\d{2}\.json$/)
  const data = JSON.parse(readFileSync(await json.path(), 'utf8'))
  expect(data.user_id).toBe(1002)
  expect(data.konto.art).toBe('pr0data-Konto')
  expect(Array.isArray(data.decks) && data.decks.length).toBeTruthy()
  expect(data.shop).toHaveProperty('dunkle_materie')
  expect(data.integritaet.hinweis).toContain('Hash')

  const [html] = await Promise.all([page.waitForEvent('download'), row.getByRole('button', { name: 'Daten (lesbar)' }).click()])
  const text = readFileSync(await html.path(), 'utf8')
  if (process.env.SHOT_DIR) await html.saveAs(join(process.env.SHOT_DIR, 'datenauskunft.html'))
  expect(text).toContain('Datenauskunft – pr0game Arena')
  expect(text).toContain('<h2>Shop und Dunkle Materie</h2>')
  expect(text).toContain('arena@kustodia.de')
})

test('Profil: Statistik, kurze Einstellungen, Passwort ändern, eigene Daten, Datenschutz', async ({ page }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const name = 'e2e_p' + Date.now().toString(36)
  const form = page.locator('form.form')
  await page.goto('http://localhost:15173/')
  // Datenschutz als Dialog schon auf der Login-Seite
  await page.getByRole('button', { name: 'Datenschutz' }).click()
  const privacy = page.getByRole('dialog', { name: 'Datenschutz' })
  await expect(privacy).toContainText('Wer ist verantwortlich?')
  await expect(privacy).toContainText('arena@kustodia.de')
  if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'privacy.png') })
  await privacy.getByRole('button', { name: 'Schließen' }).click()

  await page.getByRole('tab', { name: 'Konto erstellen' }).click()
  await form.getByLabel('Name').fill(name)
  await form.getByLabel('Passwort', { exact: true }).fill('geheim123')
  await form.getByLabel('Passwort wiederholen').fill('geheim123')
  await form.getByRole('button', { name: 'Konto erstellen' }).click()
  await pickNick(page, name)

  // Profil: Klick auf den eigenen Namen (kein ⚙ mehr in der Lobby)
  await expect(page.getByRole('button', { name: 'Einstellungen' })).toHaveCount(0)
  await page.getByRole('button', { name: name }).click()
  await expect(page.getByRole('heading', { name: 'Profil' })).toBeVisible()
  await expect(page.getByText('Eigenes Konto')).toBeVisible()
  // den Anmeldenamen sieht nur der Spieler selbst – im Profil
  await expect(page.getByText('Anmeldename: ' + name)).toBeVisible()
  // Anzeigename im Profil ändern: danach erst nach 7 Tagen wieder
  await page.getByLabel('Neuer Anzeigename').fill('X' + name)
  await page.getByRole('button', { name: 'Ändern', exact: true }).click()
  await page.getByRole('alertdialog').getByRole('button', { name: 'Ändern' }).click()
  await expect(page.getByText('Anzeigename geändert: X' + name)).toBeVisible()
  await expect(page.locator('.who .name')).toHaveText('X' + name)
  await expect(page.getByText(/Wieder änderbar ab/)).toBeVisible()
  await expect(page.getByLabel('Neuer Anzeigename')).toBeDisabled()
  await expect(page.locator('.stats')).toContainText('Spiele')
  await expect(page.locator('.profile')).toContainText('Sprache')
  if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'profile.png'), fullPage: true })

  // Passwort ändern: falsches altes abgelehnt, richtiges geht
  await page.getByLabel('Altes Passwort').fill('falsch!!!')
  await page.getByLabel('Neues Passwort (mind. 8 Zeichen)').fill('neues-pw-123')
  await page.getByLabel('Neues Passwort wiederholen').fill('neues-pw-123')
  await page.getByRole('button', { name: 'Passwort ändern' }).click()
  await expect(page.getByText('Altes Passwort falsch')).toBeVisible()
  await page.getByLabel('Altes Passwort').fill('geheim123')
  await page.getByLabel('Neues Passwort (mind. 8 Zeichen)').fill('neues-pw-123')
  await page.getByLabel('Neues Passwort wiederholen').fill('neues-pw-123')
  await page.getByRole('button', { name: 'Passwort ändern' }).click()
  await expect(page.getByText(/Passwort geändert/)).toBeVisible()
  // dieses Gerät bleibt angemeldet (neue Sitzung)
  await page.reload()
  await expect(page.getByRole('button', { name: name })).toBeVisible()

  // eigene Daten
  await page.getByRole('button', { name: name }).click()
  const [dl] = await Promise.all([page.waitForEvent('download'), page.getByRole('button', { name: 'Herunterladen (JSON)' }).click()])
  const data = JSON.parse(readFileSync(await dl.path(), 'utf8'))
  expect(data.konto.name).toBe(name)
  expect(data.konto.passwort).toContain('Hash')

  // Löschung beantragen → Meldung an die Admins
  await page.getByRole('button', { name: 'Konto löschen lassen' }).click()
  await page.getByRole('alertdialog').getByRole('button', { name: 'Konto löschen lassen' }).click()
  await expect(page.getByText(/Danke! Meldung #\d+ ist angekommen/)).toBeVisible()

  // Abmelden: Login-Seite mit „Anmelden“ (nicht „Konto erstellen“) und ohne pr0data-Knopf aus dem Konto
  await page.getByRole('button', { name: 'Abmelden' }).click()
  await expect(page.getByRole('tab', { name: 'Anmelden' })).toHaveAttribute('aria-selected', 'true')
})

test('Profil: Hintergrund wählen, Emote-Plätze belegen (Anzahl aus dem Dev-Panel), Auswahl im Spiel', async ({ page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const admin = { Authorization: `Bearer ${token}`, 'X-Admin': '1' }
  const put = (id: string, kind: string, name: string) =>
    request.put(`http://localhost:18080/dev/api/cardbacks/catalog/${id}`, {
      headers: admin,
      data: { id, kind, name, image: '/cardbacks/jupiter.webp', unlock: { kind: 'default' }, active: true, order: 0, dim: 50 },
    })
  for (const [id, name] of [['e2e_s1', 'Slot1'], ['e2e_s2', 'Slot2'], ['e2e_s3', 'Slot3']]) expect((await put(id, 'emote', name)).status()).toBe(200)
  // Hintergrund zum Auswählen (von Hand vergeben)
  await request.put('http://localhost:18080/dev/api/cardbacks/catalog/e2e_bg2', {
    headers: admin,
    data: { id: 'e2e_bg2', kind: 'background', name: 'Profil-BG', image: '/cardbacks/jupiter.webp', unlock: { kind: 'manual' }, active: true, order: 0, dim: 30 },
  })
  await request.post('http://localhost:18080/dev/api/cardbacks/players/1001/grant', { headers: admin, data: { id: 'e2e_bg2' } })
  // Rückseite für die Standard-Wahl
  await request.put('http://localhost:18080/dev/api/cardbacks/catalog/e2e_back', {
    headers: admin,
    data: { id: 'e2e_back', kind: 'card_back', name: 'Profil-Rücken', image: '/cardbacks/jupiter.webp', unlock: { kind: 'manual' }, active: true, order: 0, dim: 30 },
  })
  await request.post('http://localhost:18080/dev/api/cardbacks/players/1001/grant', { headers: admin, data: { id: 'e2e_back' } })
  expect((await request.put('http://localhost:18080/dev/api/cardbacks/emote-slots', { headers: admin, data: { count: 2 } })).status()).toBe(200)
  try {
    await login(page, 1001)
    await page.getByRole('button', { name: 'Testspieler1' }).click()
    // Standard-Rückseite (gilt auch für Draft-Decks)
    await page.getByRole('button', { name: 'Profil-Rücken' }).click()
    await expect(page.getByRole('button', { name: 'Profil-Rücken' })).toHaveAttribute('aria-pressed', 'true')
    // Hintergrund
    await page.getByRole('button', { name: 'Profil-BG' }).click()
    await expect(page.getByRole('button', { name: 'Profil-BG' })).toHaveAttribute('aria-pressed', 'true')
    await expect(page.locator('.live-bg')).toHaveAttribute('style', /jupiter\.webp/)
    // Plätze: 2 von 2 (ohne eigene Wahl die ersten Emotes); einen raus, Slot3 rein
    const heading = page.getByRole('heading', { name: /Emotes im Spiel/ })
    await expect(heading).toContainText('2 / 2')
    const slots = page.locator('.picks.slots .pick-item:not(.empty)')
    const first = (await slots.first().getAttribute('title'))!.replace(' entfernen', '')
    await slots.first().click()
    await expect(heading).toContainText('1 / 2')
    await page.getByRole('button', { name: 'Slot3 hinzufügen' }).click()
    await expect(heading).toContainText('2 / 2')
    // voll → weitere gesperrt
    await expect(page.getByRole('button', { name: `${first} hinzufügen` })).toBeDisabled()

    // Spiel: Auswahl zeigt genau die Plätze, in dieser Reihenfolge
    await page.getByRole('button', { name: '← Lobby' }).click()
    await page.getByRole('button', { name: 'KI', exact: true }).click()
    await page.getByRole('button', { name: 'Classic spielen' }).click()
    await expect(page.locator('section.hand.mine')).toBeVisible({ timeout: 20_000 })
    await page.getByRole('button', { name: 'Emote zeigen' }).click()
    const items = page.getByRole('menuitem')
    await expect(items).toHaveCount(2)
    await expect(items.last()).toHaveAttribute('title', 'Slot3')
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: 'Aufgeben' }).click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Aufgeben' }).click()
  } finally {
    await request.put('http://localhost:18080/dev/api/cardbacks/emote-slots', { headers: admin, data: { count: 6 } })
  }
})

test('Karten-Repo: neues Bild als neue Karte und als Version einordnen, Zuordnung lösen', async ({ page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  test.skip(!!process.env.CARD_IMAGES_DIR, 'nur mit dem Test-Kartenordner')
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const admin = { Authorization: `Bearer ${token}`, 'X-Admin': '1' }
  const created = await request.post('http://localhost:18080/dev/api/accounts', {
    headers: admin,
    data: { username: 'e2e-cards', password: 'e2e-passwort-123', rights: ['settings'] },
  })
  expect([200, 201, 400, 409]).toContain(created.status())
  await page.goto('http://localhost:18080/dev/login')
  await page.getByLabel('Name').fill('e2e-cards')
  await page.getByLabel('Passwort').fill('e2e-passwort-123')
  await page.getByRole('button', { name: 'Anmelden' }).click()
  await page.getByRole('button', { name: 'Karten', exact: true }).click()

  const grid = page.locator('#repoGrid')
  await expect(page.locator('#repoCount')).toHaveText('2 nicht eingeordnet')
  // neue Karte
  await grid.getByTitle('promo/e2e-neu.webp').click()
  const editor = page.locator('#repoEditor')
  await editor.locator('label', { hasText: /^Art/ }).locator('select').selectOption('new')
  await editor.getByPlaceholder('Name').fill('E2E Promo')
  await editor.getByPlaceholder(/Set/).fill('promo')
  await editor.getByRole('button', { name: 'Einordnen' }).click()
  await expect(page.locator('#repoCount')).toHaveText('1 nicht eingeordnet')
  // als Version einer bestehenden Karte (Cornag = #1), danach wieder lösen
  await grid.getByTitle('promo/e2e-version.webp').click()
  await editor.locator('label', { hasText: /^Version/ }).locator('select').selectOption('artwork_holo')
  await editor.locator('label', { hasText: /^Karte/ }).locator('select').selectOption('1')
  await editor.getByRole('button', { name: 'Einordnen' }).click()
  await expect(page.locator('#repoCount')).toHaveText('0 nicht eingeordnet')

  const repo = await (await request.get('http://localhost:18080/dev/api/cardrepo', { headers: admin })).json()
  const promo = repo.cards.find((c: { name: string }) => c.name === 'E2E Promo')
  expect(promo.set).toBe('promo')
  expect(promo.id).toBe(134)
  expect(repo.cards.find((c: { id: number }) => c.id === 1).versions.artwork_holo).toBe('promo/e2e-version.webp')
  const removed = await request.delete('http://localhost:18080/dev/api/cardrepo/cards/1/versions/artwork_holo', { headers: admin })
  expect(removed.status()).toBe(200)
  await page.getByRole('button', { name: 'Karten neu laden' }).click()
  await expect(page.locator('#repoCount')).toHaveText('1 nicht eingeordnet')
})

test('Dev-Panel: einzelne Karte ausschalten – im Deck-Editor nicht mehr wählbar', async ({ browser, page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const admin = { Authorization: `Bearer ${token}`, 'X-Admin': '1' }
  await request.post('http://localhost:18080/dev/api/accounts', {
    headers: admin,
    data: { username: 'e2e-cards', password: 'e2e-passwort-123', rights: ['settings'] },
  })
  // Spieler öffnet einmal den Deck-Editor – dann kennt der Server die Karten
  await login(page, 1002)
  await page.getByRole('button', { name: 'Decks' }).click()
  await page.locator('.tile').first().waitFor()
  const cards = (await (await request.get('http://localhost:18080/dev/api/cards', { headers: admin })).json()).cards as { id: number; name: string }[]
  const card = cards[0]!
  const tile = page.locator('.tile', { has: page.locator('.tile-name', { hasText: new RegExp(`^${card.name}$`) }) })
  await expect(tile.locator('button.pick')).toBeEnabled()

  const dev = await browser.newPage()
  try {
    await dev.goto('http://localhost:18080/dev/login')
    await dev.getByLabel('Name').fill('e2e-cards')
    await dev.getByLabel('Passwort').fill('e2e-passwort-123')
    await dev.getByRole('button', { name: 'Anmelden' }).click()
    await dev.getByRole('button', { name: 'Karten', exact: true }).click()
    await dev.locator('#cardSearch').fill(card.name)
    const row = dev.locator('#cardList tbody tr', { hasText: card.name }).first()
    await row.locator('td:nth-child(2) input[type=checkbox]').uncheck()
    await expect(dev.locator('#msg')).toHaveText(card.name + ' ausgeschaltet')
    await dev.locator('#cardOffOnly').check()
    await expect(dev.locator('#cardList tbody tr')).toHaveCount(1)

    // Deck-Editor neu geöffnet: Karte gesperrt
    await page.getByRole('button', { name: '← Lobby' }).click()
    await page.getByRole('button', { name: 'Decks' }).click()
    await expect(tile.locator('button.pick')).toBeDisabled()
    await expect(tile.locator('button.pick')).toHaveAttribute('title', 'Karte ist gerade ausgeschaltet')
  } finally {
    await request.put(`http://localhost:18080/dev/api/cards/${card.id}/enabled`, { headers: admin, data: { enabled: true } })
    await dev.close()
  }
})

/** PNG mit zufälligen Pixeln (lässt sich kaum komprimieren) */
function noisePng(w: number, h: number): Buffer {
  const crcTable = Array.from({ length: 256 }, (_, n) => {
    let c = n
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1
    return c >>> 0
  })
  const crc = (b: Buffer) => {
    let c = 0xffffffff
    for (const x of b) c = crcTable[(c ^ x) & 0xff]! ^ (c >>> 8)
    return (c ^ 0xffffffff) >>> 0
  }
  const chunk = (type: string, data: Buffer) => {
    const len = Buffer.alloc(4)
    len.writeUInt32BE(data.length)
    const body = Buffer.concat([Buffer.from(type), data])
    const sum = Buffer.alloc(4)
    sum.writeUInt32BE(crc(body))
    return Buffer.concat([len, body, sum])
  }
  const ihdr = Buffer.alloc(13)
  ihdr.writeUInt32BE(w, 0)
  ihdr.writeUInt32BE(h, 4)
  ihdr.set([8, 2, 0, 0, 0], 8)
  const raw = Buffer.alloc((w * 3 + 1) * h)
  for (let i = 0; i < raw.length; i++) raw[i] = i % (w * 3 + 1) === 0 ? 0 : Math.floor(Math.random() * 256)
  const sig = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])
  return Buffer.concat([sig, chunk('IHDR', ihdr), chunk('IDAT', deflateSync(raw)), chunk('IEND', Buffer.alloc(0))])
}

/** Animiertes GIF mit zufälligen Pixeln (LZW ohne echte Kompression: 9-Bit-Codes, regelmäßig „clear“) */
function noiseGif(w: number, h: number, frames: number): Buffer {
  const out: number[] = []
  const u16 = (n: number) => out.push(n & 0xff, n >> 8)
  out.push(...Buffer.from('GIF89a'))
  u16(w)
  u16(h)
  out.push(0xf7, 0, 0)
  for (let i = 0; i < 256; i++) out.push(i, (i * 7) & 0xff, 255 - i)
  out.push(0x21, 0xff, 0x0b, ...Buffer.from('NETSCAPE2.0'), 3, 1, 0, 0, 0)
  for (let f = 0; f < frames; f++) {
    out.push(0x21, 0xf9, 4, 0)
    u16(10)
    out.push(0, 0, 0x2c)
    u16(0)
    u16(0)
    u16(w)
    u16(h)
    out.push(0, 8)
    const bytes: number[] = []
    let acc = 0
    let bits = 0
    const emit = (code: number) => {
      acc |= code << bits
      bits += 9
      while (bits >= 8) {
        bytes.push(acc & 0xff)
        acc >>= 8
        bits -= 8
      }
    }
    emit(256)
    for (let i = 0; i < w * h; i++) {
      if (i % 254 === 253) emit(256)
      emit(Math.floor(Math.random() * 256))
    }
    emit(257)
    if (bits > 0) bytes.push(acc & 0xff)
    for (let i = 0; i < bytes.length; i += 255) {
      const block = bytes.slice(i, i + 255)
      out.push(block.length, ...block)
    }
    out.push(0)
  }
  out.push(0x3b)
  return Buffer.from(out)
}

test('Profilbild: hochladen, in der Lobby sehen, Admin entfernt es im Dev-Panel', async ({ browser, page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const name = 'e2e_av' + Date.now().toString(36)
  const form = page.locator('form.form')
  await page.goto('http://localhost:15173/')
  await page.getByRole('tab', { name: 'Konto erstellen' }).click()
  await form.getByLabel('Name').fill(name)
  await form.getByLabel('Passwort', { exact: true }).fill('geheim123')
  await form.getByLabel('Passwort wiederholen').fill('geheim123')
  await form.getByRole('button', { name: 'Konto erstellen' }).click()
  await pickNick(page, name)
  await page.getByRole('button', { name: name }).click()

  // Rauschen 600 × 400 – auch verkleinert deutlich größer als normale Nachrichten (16 KB)
  const png = noisePng(600, 400)
  await page.locator('.who input[type=file]').setInputFiles({ name: 'ich.png', mimeType: 'image/png', buffer: png })
  await expect(page.getByText('Profilbild gespeichert')).toBeVisible()
  const img = page.locator('.who .avatar img')
  await expect(img).toHaveAttribute('src', /^\/avatars\/\d+-[0-9a-f]+\.(webp|png)$/)
  expect(await img.evaluate((i: HTMLImageElement) => i.naturalWidth)).toBe(256)
  const saved = await request.get('http://localhost:15173' + (await img.getAttribute('src')))
  expect((await saved.body()).length, 'größer als eine normale Nachricht').toBeGreaterThan(16 * 1024)
  // animiertes GIF (~1,6 MB) bleibt animiert und wird auf 256 × 256 verkleinert
  const gif = noiseGif(400, 300, 12)
  expect(gif.length).toBeGreaterThan(1024 * 1024)
  await page.waitForTimeout(2100) // höchstens ein Profilbild alle 2 s
  await page.locator('.who input[type=file]').setInputFiles({ name: 'anim.gif', mimeType: 'image/gif', buffer: gif })
  await expect(img).toHaveAttribute('src', /^\/avatars\/\d+-[0-9a-f]+\.gif$/, { timeout: 20_000 })
  const saved2 = await (await request.get('http://localhost:15173' + (await img.getAttribute('src')))).body()
  expect(saved2.subarray(0, 6).toString()).toBe('GIF89a')
  expect(saved2.readUInt16LE(6)).toBe(256)
  const frames = saved2.reduce((n, b, i) => n + (b === 0x21 && saved2[i + 1] === 0xf9 && saved2[i + 2] === 4 ? 1 : 0), 0)
  expect(frames, 'alle Bilder der Animation').toBe(12)
  // „GIF“ aus dem Chat, das in Wahrheit ein animiertes WebP ist → wird ein animiertes GIF
  await page.waitForTimeout(2100)
  const webp = readFileSync(new URL('../../backend/src/testdata/anim.webp', import.meta.url))
  const before = (await img.getAttribute('src')) ?? ''
  await page.locator('.who input[type=file]').setInputFiles({ name: 'chat.gif', mimeType: 'image/gif', buffer: webp })
  await expect(img).not.toHaveAttribute('src', before, { timeout: 20_000 })
  await expect(img).toHaveAttribute('src', /^\/avatars\/\d+-[0-9a-f]+\.gif$/)
  const saved3 = await (await request.get('http://localhost:15173' + (await img.getAttribute('src')))).body()
  const frames3 = saved3.reduce((n, b, i) => n + (b === 0x21 && saved3[i + 1] === 0xf9 && saved3[i + 2] === 4 ? 1 : 0), 0)
  expect(frames3, 'Animation aus dem WebP').toBe(3)
  // bleibt nach dem Neuladen
  await page.reload()
  await page.getByRole('button', { name: name }).click()
  await expect(img).toHaveAttribute('src', /^\/avatars\//)

  // Admin entfernt es
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const created = await request.post('http://localhost:18080/dev/api/accounts', {
    headers: { Authorization: `Bearer ${token}`, 'X-Admin': '1' },
    data: { username: 'e2e-export', password: 'e2e-passwort-123', rights: ['games'] },
  })
  expect([200, 201, 400, 409]).toContain(created.status())
  const admin = await browser.newPage()
  await admin.goto('http://localhost:18080/dev/login')
  await admin.getByLabel('Name').fill('e2e-export')
  await admin.getByLabel('Passwort', { exact: true }).fill('e2e-passwort-123')
  await admin.getByRole('button', { name: 'Anmelden' }).click()
  await admin.getByRole('button', { name: 'Spieler', exact: true }).click()
  await admin.locator('#playerSearch').fill(name)
  const row = admin.locator('#playerList tbody tr')
  await expect(row).toHaveCount(1)
  await expect(row.locator('img.avatar')).toBeVisible()
  if (process.env.SHOT_DIR) await admin.screenshot({ path: join(process.env.SHOT_DIR, 'dev-avatar.png') })
  await row.getByRole('button', { name: 'Bild entfernen' }).click()
  await admin.getByRole('dialog').getByRole('button', { name: 'Entfernen' }).click()
  await expect(row.locator('img.avatar')).toHaveCount(0)

  // der Spieler sieht es sofort
  await expect(img).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Profilbild hochladen' })).toBeVisible()

  // Admin setzt ein eigenes Bild – das sperrt das Profilbild: der Spieler kann es nicht mehr ändern
  const chooser = admin.waitForEvent('filechooser')
  await row.getByRole('button', { name: 'Bild setzen' }).click()
  await (await chooser).setFiles({ name: 'admin.png', mimeType: 'image/png', buffer: noisePng(300, 300) })
  await expect(row.locator('img.avatar')).toBeVisible()
  await expect(row).toContainText('🔒')
  await expect(img).toBeVisible()
  await expect(page.getByText('Dein Profilbild wurde von einem Admin gesperrt')).toBeVisible()
  await expect(page.getByRole('button', { name: /^(Profilbild hochladen|Bild ändern)$/ })).toHaveCount(0)

  // freigeben: der Spieler darf wieder
  await row.getByRole('button', { name: 'Bild freigeben' }).click()
  await expect(row).not.toContainText('🔒')
  await expect(page.getByRole('button', { name: /^(Profilbild hochladen|Bild ändern)$/ })).toBeVisible()
  await admin.close()
})

test('Draft: Bewertung und Stufen im Dev-Panel, eigene Bewertung setzen und zurücknehmen', async ({ page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const created = await request.post('http://localhost:18080/dev/api/accounts', {
    headers: { Authorization: `Bearer ${token}`, 'X-Admin': '1' },
    data: { username: 'e2e-draft', password: 'e2e-passwort-123', rights: ['settings'] },
  })
  expect([200, 201, 400, 409]).toContain(created.status())
  await page.goto('http://localhost:18080/dev/login')
  await page.getByLabel('Name').fill('e2e-draft')
  await page.getByLabel('Passwort').fill('e2e-passwort-123')
  await page.getByRole('button', { name: 'Anmelden' }).click()
  await page.getByRole('button', { name: 'Draft', exact: true }).click()

  // 5 Stufen, stärkste Karte oben
  await expect(page.locator('#draftTiers > div')).toHaveCount(5)
  const rows = page.locator('#draftList tbody tr')
  await expect(rows.first()).toContainText(/DMANROLF|Cornag & Rolf/)
  await expect(rows.first().locator('td').last()).toHaveText('1')
  if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'dev-draft.png') })

  // Kreischfluch (überall 1) hochsetzen → Stufe 1, dann wieder berechnen
  await page.locator('#draftSearch').fill('Kreischfluch')
  await expect(rows).toHaveCount(1)
  await expect(rows.locator('td').last()).toHaveText('5')
  await rows.locator('input').fill('100')
  await rows.locator('input').press('Enter')
  await expect(page.getByText('Kreischfluch: Bewertung 100')).toBeVisible()
  await expect(rows.locator('td').last()).toHaveText('1')
  await expect(rows).toHaveClass(/own-rating/)
  await rows.locator('input').fill('')
  await rows.locator('input').press('Enter')
  await expect(page.getByText('Kreischfluch: wieder berechnet')).toBeVisible()
  await expect(rows.locator('td').last()).toHaveText('5')
})

test('Draft gegen die KI: 8 Karten wählen, Serie bis zum Ende spielen', async ({ page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  test.setTimeout(240_000)
  await login(page, 1002)
  await page.getByRole('button', { name: 'Draft', exact: true }).click()
  await expect(page.getByText(/Kein Deck nötig/)).toBeVisible()
  await expect(page.getByRole('combobox', { name: 'Deck' })).toHaveCount(0)
  await page.getByRole('button', { name: 'KI', exact: true }).click()
  await page.getByRole('button', { name: 'Draft spielen' }).click()

  // Draft-Runde: jedes Mal drei Karten einer Stufe, eine per Klick wählen
  await expect(page.getByRole('heading', { name: 'Draft gegen die KI' })).toBeVisible({ timeout: 20_000 })
  for (let round = 1; round <= 8; round++) {
    await expect(page.getByText(`Runde ${round} von 8`)).toBeVisible()
    const offer = page.locator('.offer .pick')
    await expect(offer).toHaveCount(3)
    await expect(page.locator('.offer')).not.toContainText(/Stufe|Bewertung/)
    // jede Karte in einer Seltenheit (nur Optik), Name darunter
    await expect(offer.locator('.rarity')).toHaveCount(3)
    if (round === 1 && process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'draft-pick.png') })
    await offer.nth(round % 3).locator('.card').click()
    // nach der letzten Wahl startet sofort das Spiel
    if (round < 8) await expect(page.getByText(`Dein Deck (${round} von 8)`)).toBeVisible()
  }

  // Spiel mit dem Draft-Deck: Serie im Kopf, bis zum Ende
  await expect(page.locator('section.hand.mine')).toBeVisible({ timeout: 20_000 })
  await expect(page.locator('.center-info')).toContainText(/Spiel 1 · 0:0 · Best of 3/)
  if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'draft-game.png') })
  // Zwischenbild nach Spiel 1: Ergebnis, Punkte, Stand der Serie; danach Spiel 2
  const interlude = page.getByRole('dialog', { name: 'Spiel 1' })
  await playUntil(page, interlude)
  await expect(interlude).toContainText(/SIEG|NIEDERLAGE/)
  await expect(interlude.locator('.dot.on')).toHaveCount(1)
  await expect(interlude.locator('.deciding')).toContainText('Siegkarte')
  if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'interlude.png') })
  await interlude.getByRole('button', { name: 'Weiter zu Spiel 2' }).click()
  await expect(interlude).toHaveCount(0)
  await expect(page.locator('.center-info')).toContainText(/Spiel 2/)
  // Dev-Panel: Spiel 2 sofort in den Tiebreaker
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const admin = { Authorization: `Bearer ${token}`, 'X-Admin': '1' }
  const games = (await (await request.get('http://localhost:18080/dev/api/games', { headers: admin })).json()).games as {
    game_id: string
    players: { name: string }[]
  }[]
  const mine = games.find((g) => g.players.some((p) => p.name === 'Testspieler2'))!
  const tb = await request.post(`http://localhost:18080/dev/api/games/${mine.game_id}/tiebreak`, { headers: admin })
  expect(tb.ok()).toBe(true)
  await expect(page.locator('.center-info')).toContainText(/Tiebreaker/)
  await expect(page.getByText(/Unentschieden → Tiebreaker/)).toBeVisible()
  await playToEnd(page)
  await expect(page.getByText(/^(SIEG|NIEDERLAGE)$/)).toBeVisible()
  await page.getByRole('button', { name: 'Zur Lobby' }).click()
  await page.getByRole('button', { name: 'Historie' }).click()
  await expect(page.getByText('Draft').first()).toBeVisible()
})

test('Draft mit Sperrphase: Booster-Serie geheim sperren, danach sichtbar', async ({ page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  test.setTimeout(120_000)
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const admin = { Authorization: `Bearer ${token}`, 'X-Admin': '1' }
  const before = (await (await request.get('http://localhost:18080/dev/api/settings', { headers: admin })).json()).layers.overrides
  const put = await request.put('http://localhost:18080/dev/api/settings', {
    headers: admin,
    data: { ...before, draft: { ...(before.draft ?? {}), bans: true, ban_seconds: 60 } },
  })
  expect(put.status()).toBe(200)
  try {
    await login(page, 1002)
    await page.getByRole('button', { name: 'Draft', exact: true }).click()
    await page.getByRole('button', { name: 'KI', exact: true }).click()
    await page.getByRole('button', { name: 'Draft spielen' }).click()

    // Sperrphase: jede Serie als Pack, „Gemischt“ nie; die KI hat schon gesperrt
    await expect(page.getByText('Sperrphase')).toBeVisible({ timeout: 20_000 })
    const packs = page.locator('.ban-pack')
    await expect(packs.filter({ hasText: 'Unbreakable Bonds' })).toBeVisible()
    expect(await packs.count()).toBeGreaterThanOrEqual(5)
    // mitgeliefertes Packbild der Serie (im Dev-Panel ist keins gesetzt)
    await expect(packs.filter({ hasText: 'Classic' }).locator('img')).toHaveAttribute('src', '/boosters/classic.webp')
    await expect(page.locator('.ban-options')).not.toContainText('Gemischt')
    await expect(page.locator('.players .chip.done')).toHaveCount(1)
    if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'draft-ban.png') })
    await packs.filter({ hasText: 'Uni1 Legends' }).click()
    // danach geht es sofort mit Runde 1 weiter; im Kopf steht, wer was gesperrt hat
    await expect(page.getByText('Runde 1 von 8')).toBeVisible()
    await expect(page.locator('.bans')).toContainText(/Gesperrt: .*Uni1 Legends \(/)
    await expect(page.locator('.offer .pick')).toHaveCount(3)
    await page.getByRole('button', { name: 'Draft verlassen' }).click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Draft verlassen' }).click()
    await expect(page.getByRole('button', { name: 'Draft spielen' })).toBeVisible({ timeout: 20_000 })
  } finally {
    // nicht im Draft hängen bleiben (sonst landen spätere Tests mit diesem Konto darin)
    const leave = page.getByRole('button', { name: 'Draft verlassen' })
    if (await leave.isVisible().catch(() => false)) {
      await leave.click()
      await page.getByRole('alertdialog').getByRole('button', { name: 'Draft verlassen' }).click()
    }
    await request.put('http://localhost:18080/dev/api/settings', { headers: admin, data: before })
  }
})

/** Neues eigenes Konto anlegen und in der Lobby landen */
async function register(page: Page, name: string) {
  const form = page.locator('form.form')
  await page.goto('http://localhost:15173/')
  await page.getByRole('tab', { name: 'Konto erstellen' }).click()
  await form.getByLabel('Name').fill(name)
  await form.getByLabel('Passwort', { exact: true }).fill('geheim123')
  await form.getByLabel('Passwort wiederholen').fill('geheim123')
  await form.getByRole('button', { name: 'Konto erstellen' }).click()
  await pickNick(page, name)
  await expect(page.getByRole('button', { name })).toBeVisible()
}

/** Draft-Runde: in jeder Runde die erste Karte wählen, bis das Spiel beginnt */
async function draftFirstCards(page: Page) {
  const hand = page.locator('section.hand.mine')
  const map = page.locator('main.map')
  for (let i = 0; i < 40 && !(await hand.isVisible()) && !(await map.isVisible()); i++) {
    const free = page.locator('.offer .card.interactive').first()
    if (await free.isVisible()) await free.click({ timeout: 2000 }).catch(() => {})
    await page.waitForTimeout(250)
  }
}

test('Draft-Turnier: zu zweit eröffnen, beitreten, starten, Draft, Best of 3, Preise', async ({ browser }, info) => {
  test.skip(info.project.name !== 'desktop', 'zwei Sitzungen gleichzeitig – einmal reicht')
  test.setTimeout(300_000)
  const stamp = Date.now().toString(36)
  const [ca, cb] = [await browser.newContext({ locale: 'de-DE' }), await browser.newContext({ locale: 'de-DE' })]
  const [a, b] = [await ca.newPage(), await cb.newPage()]
  try {
    await register(a, 'e2e_ta' + stamp)
    await register(b, 'e2e_tb' + stamp)

    // A eröffnet; mit 1 Spieler kein Start
    await a.getByRole('button', { name: 'Turnier eröffnen' }).click()
    const card = (p: Page) => p.locator('.tournament', { hasText: 'e2e_ta' + stamp })
    await expect(card(a).getByRole('button', { name: 'Turnier starten' })).toBeDisabled()
    // Warteschlange gesperrt, solange man im Turnier ist
    await a.getByRole('button', { name: 'Draft', exact: true }).click()
    await a.getByRole('button', { name: 'Draft spielen' }).click()
    await expect(a.getByText(/Du bist in einem Turnier/)).toBeVisible()

    // B tritt bei, A startet
    await card(b).getByRole('button', { name: 'Beitreten' }).click()
    await expect(card(a)).toContainText('2 von 8 Spielern')
    if (process.env.SHOT_DIR) await a.screenshot({ path: join(process.env.SHOT_DIR, 'tournament-open.png'), fullPage: true })
    await card(a).getByRole('button', { name: 'Turnier starten' }).click()

    // ein Draft für beide, dann das Match
    await expect(a.getByRole('heading', { name: /Turnier von .* – Draft/ })).toBeVisible({ timeout: 20_000 })
    await Promise.all([draftFirstCards(a), draftFirstCards(b)])
    await expect(a.locator('main.map').getByRole('heading', { name: 'Finale' })).toBeVisible({ timeout: 20_000 })
    await expect(a.locator('section.hand.mine')).toBeVisible({ timeout: 20_000 })
    await expect(b.locator('section.hand.mine')).toBeVisible({ timeout: 20_000 })
    await expect(a.locator('.center-info')).toContainText('Best of 3')
    await Promise.all([playToEnd(a), playToEnd(b)])
    await a.getByRole('button', { name: 'Zur Lobby' }).click()
    await b.getByRole('button', { name: 'Zur Lobby' }).click()

    // beendet: Plätze und Preise (Topf 50 + 2 × 25 = 100 → 66 / 33)
    await expect(card(a)).toContainText('beendet', { timeout: 20_000 })
    await expect(card(a).locator('.prize')).toHaveCount(2)
    expect((await card(a).locator('.prize').allTextContents()).sort()).toEqual(['+33', '+66'])
    if (process.env.SHOT_DIR) await a.screenshot({ path: join(process.env.SHOT_DIR, 'tournament-done.png'), fullPage: true })
    // wieder frei für andere Spiele
    await expect(a.getByRole('button', { name: 'Turnier eröffnen' })).toBeEnabled()
  } finally {
    await ca.close()
    await cb.close()
  }
})

test('Draft-Turnier: Admin bricht ein offenes Turnier im Dev-Panel ab', async ({ browser, page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const name = 'e2e_tc' + Date.now().toString(36)
  await register(page, name)
  await page.getByRole('button', { name: 'Turnier eröffnen' }).click()
  const card = page.locator('.tournament', { hasText: name })
  await expect(card).toContainText('offen')

  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const created = await request.post('http://localhost:18080/dev/api/accounts', {
    headers: { Authorization: `Bearer ${token}`, 'X-Admin': '1' },
    data: { username: 'e2e-export', password: 'e2e-passwort-123', rights: ['games'] },
  })
  expect([200, 201, 400, 409]).toContain(created.status())
  const admin = await browser.newPage()
  await admin.goto('http://localhost:18080/dev/login')
  await admin.getByLabel('Name').fill('e2e-export')
  await admin.getByLabel('Passwort', { exact: true }).fill('e2e-passwort-123')
  await admin.getByRole('button', { name: 'Anmelden' }).click()
  await admin.locator('nav button[data-tab=games]').click()
  const row = admin.locator('#tournamentList tr', { hasText: name })
  await expect(row).toContainText('offen')
  await row.getByRole('button', { name: 'Abbrechen' }).click()
  await admin.getByRole('dialog').getByRole('button', { name: 'Turnier abbrechen' }).click()
  await expect(row).toContainText('abgebrochen')
  await admin.close()

  await expect(card).toContainText('abgebrochen')
  await expect(page.getByRole('button', { name: 'Turnier eröffnen' })).toBeEnabled()
})

test('Draft-Turnier mit KI-Plätzen: 4 Spieler, Turnierbaum mit Ergebnissen, Zwischenbild im Finale', async ({ page }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  test.setTimeout(300_000)
  const name = 'e2e_tk' + Date.now().toString(36)
  await register(page, name)
  await page.getByRole('button', { name: 'Turnier eröffnen' }).click()
  const card = page.locator('.tournament', { hasText: name })
  for (let i = 0; i < 4; i++) await card.getByRole('button', { name: '+ KI-Platz' }).click()
  await expect(card.locator('.players li')).toHaveCount(5)
  await card.locator('.players li').last().locator('button.remove').click()
  await expect(card.locator('.players li')).toHaveCount(4)
  await expect(card.locator('.bot-tag')).toHaveCount(3)
  // KI zählt nicht für den Topf: 50 + 1 × 25
  await expect(card).toContainText('Topf 75')
  await expect(card.locator('.facts')).toContainText('KO · Best of 1, Finale Best of 3')
  await card.getByRole('button', { name: 'Turnier starten' }).click()

  // gemeinsamer Draft (KI wählt sofort), dann Turnierkarte, dann Halbfinale
  await draftFirstCards(page)
  const map = page.locator('main.map')
  await expect(map).toBeVisible({ timeout: 20_000 })
  await expect(map.getByRole('heading', { name: 'Halbfinale' })).toBeVisible()
  await expect(map.locator('.match.current')).toHaveCount(1)
  await expect(page.locator('.warp-canvas')).toHaveCount(0, { timeout: 5000 })
  if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'tournament-intro.png') })
  await expect(page.locator('section.hand.mine')).toBeVisible({ timeout: 20_000 })
  await expect(map).toHaveCount(0)
  await expect(page.locator('.center-info')).toContainText('Best of 1')
  await playToEnd(page)
  const won = await page.getByText('SIEG', { exact: true }).isVisible()
  await page.getByRole('button', { name: 'Zur Lobby' }).click()

  // Baum: Halbfinale mit Ergebnis, KI gegen KI wird nach ein paar Sekunden entschieden
  await expect(card.locator('.round').first().locator('.score')).toHaveCount(4, { timeout: 30_000 })
  if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'tournament-map.png'), fullPage: true })
  if (won) {
    // Finale Best of 3 gegen die KI – mit Zwischenbild nach Spiel 1
    await expect(page.locator('section.hand.mine')).toBeVisible({ timeout: 30_000 })
    await expect(page.locator('.center-info')).toContainText('Best of 3')
    const interlude = page.getByRole('dialog', { name: 'Spiel 1' })
    await playUntil(page, interlude)
    await expect(interlude).toBeVisible()
    await expect(interlude).toContainText(/SIEG|NIEDERLAGE/)
    await expect(interlude.locator('.dot.on')).toHaveCount(1)
    if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'interlude.png') })
    await playToEnd(page)
    await page.getByRole('button', { name: 'Zur Lobby' }).click()
  }
  await expect(card).toContainText('beendet', { timeout: 60_000 })
  await expect(card.locator('.round.last .score')).toHaveCount(2)
  if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'tournament-map-done.png'), fullPage: true })

  // Verlauf: das beendete Turnier mit Platzierungen
  await page.getByRole('button', { name: 'Verlauf' }).click()
  const history = page.getByRole('dialog', { name: 'Turnierverlauf' })
  const entry = history.locator('.entry', { hasText: name }).first()
  await expect(entry).toBeVisible()
  await expect(entry.locator('.ranking li')).toHaveCount(4)
  await expect(entry).toContainText('KO · Best of 1, Finale Best of 3')
})

test('Musik: Nennung der Künstler in der Playlist und als Einblendung beim Titelstart', async ({ page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const admin = { Authorization: `Bearer ${token}`, 'X-Admin': '1' }
  const mp3 = readFileSync(new URL('../public/audio/music/05b463c0-0652-45a9-939c-b8e880ee0c1b.mp3', import.meta.url))
  const up = await request.post('http://localhost:18080/dev/api/assets/upload?name=adrift.mp3', {
    headers: { ...admin, 'Content-Type': 'application/octet-stream' },
    data: mp3,
  })
  expect(up.status()).toBe(201)
  const file = (await up.json()).name
  const track = { file, start: 0, fade: 0, title: 'Adrift', artist: 'Hayden Folker', link: 'https://www.youtube.com/watch?v=Ifzb0BZyzT0' }
  const put = await request.put('http://localhost:18080/dev/api/assets/manifest', { headers: admin, data: { music: { lobby: [track] } } })
  expect(put.status()).toBe(200)
  try {
    await login(page, 1002)
    await page.getByRole('button', { name: /Musik$/ }).click()
    const dialog = page.getByRole('dialog', { name: 'Musik' })
    await expect(dialog).toContainText('Adrift')
    await expect(dialog).toContainText('Hayden Folker')
    await expect(dialog.getByRole('link', { name: /youtube\.com/ })).toHaveAttribute('href', track.link)
    // Musik direkt im Dialog aus- und wieder einschalten
    await dialog.getByRole('button', { name: /Musik aus/ }).click()
    await dialog.getByRole('button', { name: /Musik an/ }).click()
    await expect(dialog.getByRole('button', { name: /Musik aus/ })).toBeVisible()
    if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'playlist.png') })
    await dialog.getByRole('button', { name: 'Schließen' }).click()
    // Musik startet nach der ersten Interaktion → Einblendung „♪ Adrift · Hayden Folker“
    await expect(page.locator('.now-playing')).toContainText('Adrift', { timeout: 15_000 })
    if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'now-playing.png') })
  } finally {
    await request.put('http://localhost:18080/dev/api/assets/manifest', { headers: admin, data: {} })
  }
})

test('Dev-Panel: Bereiche der Einstellungen; Turniere aus → kein Turnier-Bereich in der Lobby', async ({ browser, page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const admin = { Authorization: `Bearer ${token}`, 'X-Admin': '1' }
  const created = await request.post('http://localhost:18080/dev/api/accounts', {
    headers: admin,
    data: { username: 'e2e-settings', password: 'e2e-passwort-123', rights: ['settings'] },
  })
  expect([200, 201, 400, 409]).toContain(created.status())
  const before = (await (await request.get('http://localhost:18080/dev/api/settings', { headers: admin })).json()).layers.overrides

  const player = await browser.newPage()
  await login(player, 1002)
  await expect(player.getByText('Turniere', { exact: true })).toBeVisible()

  await page.goto('http://localhost:18080/dev/login')
  await page.getByLabel('Name').fill('e2e-settings')
  await page.getByLabel('Passwort', { exact: true }).fill('e2e-passwort-123')
  await page.getByRole('button', { name: 'Anmelden' }).click()
  await page.getByRole('button', { name: 'Einstellungen', exact: true }).click()
  const tabs = page.locator('#settingsSections')
  await tabs.getByRole('tab', { name: 'Allgemein' }).click()
  await expect(page.locator('#groups h2', { hasText: 'Rundentimer' })).toBeVisible()
  await expect(page.locator('#groups h2', { hasText: 'Classic' })).toHaveCount(0)
  await tabs.getByRole('tab', { name: 'Spielmodi' }).click()
  await expect(page.locator('#groups h2', { hasText: 'Draft-Runde' })).toBeVisible()
  await tabs.getByRole('tab', { name: 'Turniere' }).click()
  await expect(page.locator('#groups h2')).toHaveText([/^Turniere/])
  if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'dev-settings-sections.png') })

  await page.locator('.field', { hasText: 'Turniere möglich' }).locator('input').uncheck()
  await expect(tabs.getByRole('tab', { name: /Turniere/ }).locator('.count')).toHaveText('1')
  await page.getByRole('button', { name: 'Speichern', exact: true }).click()
  await expect(page.getByText('1 ungespeicherte Änderung(en)')).toBeHidden()

  // sofort beim Spieler, ohne Neuladen
  await expect(player.getByText('Turniere', { exact: true })).toHaveCount(0)
  try {
    const reset = await request.put('http://localhost:18080/dev/api/settings', { headers: admin, data: before })
    expect(reset.status()).toBe(200)
    await expect(player.getByText('Turniere', { exact: true })).toBeVisible()
  } finally {
    await player.close()
  }
})

test('Turnier mit eigenen Decks und Adventure-Regeln: Deck beim Eröffnen, KI-Plätze, Fähigkeiten im Match', async ({ page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  test.setTimeout(300_000)
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const admin = { Authorization: `Bearer ${token}`, 'X-Admin': '1' }
  const before = (await (await request.get('http://localhost:18080/dev/api/settings', { headers: admin })).json()).layers.overrides
  const put = await request.put('http://localhost:18080/dev/api/settings', {
    headers: admin,
    data: { ...before, tournament: { ...(before.tournament ?? {}), rules: 'chaos', decks: 'own' } },
  })
  expect(put.status()).toBe(200)
  try {
    await login(page, 1001)
    const deckName = await page.getByRole('combobox', { name: 'Deck' }).locator('option:checked').textContent()
    await page.getByRole('button', { name: 'Turnier eröffnen' }).click()
    const card = page.locator('.tournament', { hasText: 'Testspieler1' })
    await expect(card.locator('.fact.mode')).toHaveText('Adventure')
    await expect(card).toContainText('Eigene Decks')
    await expect(card.locator('.players li').first()).toContainText(deckName!.trim())
    for (let i = 0; i < 3; i++) await card.getByRole('button', { name: '+ KI-Platz' }).click()
    await card.getByRole('button', { name: 'Turnier starten' }).click()

    // kein Draft: direkt Turnierkarte, dann Match mit Adventure-Fähigkeiten
    await expect(page.locator('main.map')).toBeVisible({ timeout: 20_000 })
    await expect(page.locator('section.hand.mine')).toBeVisible({ timeout: 20_000 })
    await expect(page.locator('.center-info')).toContainText('Best of 1')
    await expect(page.getByRole('button', { name: /Rapidfire/ })).toBeVisible()
    await playToEnd(page)
    await page.getByRole('button', { name: 'Zur Lobby' }).click()
    await expect(card.locator('.round').first().locator('.score')).toHaveCount(4, { timeout: 30_000 })
  } finally {
    // Turnier abbrechen (falls noch offen) und Einstellungen zurück
    const list = (await (await request.get('http://localhost:18080/dev/api/tournaments', { headers: admin })).json()).tournaments
    for (const x of list) await request.post(`http://localhost:18080/dev/api/tournaments/${x.id}/cancel`, { headers: admin })
    await request.put('http://localhost:18080/dev/api/settings', { headers: admin, data: before })
  }
})

test('Spiel verlassen: keine Konsolenfehler, alte Musik verstummt (volle Lautstärke)', async ({ page }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  test.setTimeout(120_000)
  // alle Musik-Elemente mitschreiben (sie hängen nicht im DOM)
  await page.addInitScript(() => {
    localStorage.setItem('pr0arena.settings', JSON.stringify({ musicVolume: 1, sfxVolume: 0.8 }))
    const list: HTMLAudioElement[] = []
    ;(window as unknown as { __audios: HTMLAudioElement[] }).__audios = list
    const play = HTMLMediaElement.prototype.play
    HTMLMediaElement.prototype.play = function (this: HTMLMediaElement) {
      if (this instanceof HTMLAudioElement && !list.includes(this)) list.push(this)
      return play.call(this)
    }
  })
  const errors: string[] = []
  page.on('pageerror', (e) => errors.push(e.message))
  const playing = () =>
    page.evaluate(() =>
      (window as unknown as { __audios: HTMLAudioElement[] }).__audios
        .filter((a) => !a.paused && !a.ended && a.src && !a.src.startsWith('blob:'))
        .map((a) => a.src.split('/').pop()),
    )
  await login(page, 1002)
  for (let round = 0; round < 2; round++) {
    await page.getByRole('button', { name: 'KI', exact: true }).click()
    await page.getByRole('button', { name: 'Classic spielen' }).click()
    await expect(page.locator('section.hand.mine')).toBeVisible({ timeout: 20_000 })
    await page.getByRole('button', { name: 'Aufgeben' }).click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Aufgeben' }).click()
    await page.getByRole('button', { name: 'Zur Lobby' }).click({ timeout: 20_000 })
  }
  // nach dem Ausblenden läuft nur noch ein Titel
  await expect.poll(playing, { timeout: 10_000 }).toHaveLength(1)
  expect(errors).toEqual([])
})

test('Kampf-Animation (im Test-Stack sonst aus): Duell auf dem Tisch, Ergebnis erst danach', async ({ page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const admin = { Authorization: `Bearer ${token}`, 'X-Admin': '1' }
  const before = (await (await request.get('http://localhost:18080/dev/api/settings', { headers: admin })).json()).layers.overrides
  const on = await request.put('http://localhost:18080/dev/api/settings', {
    headers: admin,
    data: { ...before, ui: { ...before.ui, battle_animation: 'clash' } },
  })
  expect(on.status()).toBe(200)
  try {
    await login(page, 1002)
    await page.getByRole('button', { name: 'KI', exact: true }).click()
    await page.getByRole('button', { name: 'Classic spielen' }).click()
    await expect(page.locator('section.hand.mine')).toBeVisible({ timeout: 20_000 })
    const clash = page.locator('.clash')
    const result = page.getByText(/^(SIEG|NIEDERLAGE)$/)
    const stat = page.locator('.actions button.stat:not([disabled])').first()
    const counter = page.getByRole('button', { name: /^Kontern/ })
    const keep = page.getByRole('button', { name: /^(Behalten|\d+ tauschen)$/ })
    for (let i = 0; i < 60 && !(await clash.isVisible()); i++) {
      try {
        if (await keep.isVisible()) await keep.click({ timeout: 500 })
        await page.locator('section.hand.mine .card.interactive').first().click({ timeout: 500 })
        if (await stat.isVisible()) await stat.click({ timeout: 500 })
        else if (await counter.isVisible()) await counter.click({ timeout: 500 })
      } catch {
        // Stand hat sich geändert
      }
    }
    // Classic auf 1 Punkt: dieser Kampf entscheidet – beide Karten auf dem Tisch, das Ergebnis wartet
    await expect(clash.locator('.side')).toHaveCount(2)
    await expect(result).toHaveCount(0)
    await expect(clash).toHaveCount(0, { timeout: 5000 })
    await expect(result).toBeVisible({ timeout: 5000 })
  } finally {
    await request.put('http://localhost:18080/dev/api/settings', { headers: admin, data: before })
  }
})

test('Booster-Packs: aus = keine Spur; an = kaufen, ein Pack aufdecken, mehrere als Übersicht, Sammlung und Aufwerten', async ({ page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  test.setTimeout(150_000)
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const admin = { Authorization: `Bearer ${token}`, 'X-Admin': '1' }
  const settings = 'http://localhost:18080/dev/api/settings'
  const before = (await (await request.get(settings, { headers: admin })).json()).layers.overrides
  const boosters = async (on: boolean) =>
    expect((await request.put(settings, { headers: admin, data: { ...before, features: { ...before.features, boosters: on } } })).status()).toBe(200)
  const shopButton = page.getByRole('button', { name: /Shop & Dunkle Materie/ })
  const shop = page.getByRole('dialog', { name: 'Shop' })
  try {
    await boosters(false)
    await login(page, 1002)
    await shopButton.click()
    await expect(shop.getByRole('tab', { name: 'Booster' })).toHaveCount(0)
    await shop.getByRole('button', { name: 'Schließen' }).click()

    await boosters(true)
    await request.post('http://localhost:18080/dev/api/cardbacks/players/1002/coins', { headers: admin, data: { delta: 1000, reason: 'E2E Booster' } })
    await page.reload()
    await shopButton.click()
    await shop.getByRole('tab', { name: 'Booster' }).click()
    const pack = shop.locator('li.pack', { hasText: 'Classic-Pack' })
    await pack.getByLabel('Anzahl').fill('4')
    await pack.getByRole('button', { name: /Kaufen/ }).click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Kaufen' }).click()
    await expect(pack.locator('.owned')).toHaveText(/×4/)

    // ein Pack: verdeckt, einzeln und dann alle aufdecken
    await pack.getByRole('button', { name: '1 öffnen' }).click()
    const opening = page.getByRole('dialog', { name: /Classic-Pack/ })
    await expect(opening.locator('.slot')).toHaveCount(5)
    await expect(opening.locator('.slot.flipped')).toHaveCount(0)
    await opening.locator('.slot').first().hover()
    await opening.getByRole('button', { name: 'Karte aufdecken' }).first().click()
    await expect(opening.locator('.slot.flipped')).toHaveCount(1)
    await opening.getByRole('button', { name: 'Alle aufdecken' }).click()
    await expect(opening.locator('.slot.flipped')).toHaveCount(5)
    // letzte Karte mindestens Common Holo
    await expect(opening.locator('.slot').last().locator('.rarity')).not.toHaveText('Common')
    if (process.env.SHOT_DIR) {
      await page.waitForTimeout(700)
      await page.screenshot({ path: join(process.env.SHOT_DIR, 'booster-single.png') })
    }
    // nächstes Pack direkt im Fenster: wieder alles verdeckt, Namen und Seltenheit blitzen nicht kurz auf
    await expect(opening.locator('.caption').last()).toHaveCSS('opacity', '1')
    await opening.getByRole('button', { name: 'Nächstes öffnen (3 übrig)' }).click()
    await expect(opening.getByRole('button', { name: 'Alle aufdecken' })).toBeVisible()
    expect(await opening.locator('.caption').evaluateAll((els) => els.filter((e) => getComputedStyle(e).opacity !== '0').length)).toBe(0)
    await expect(opening.locator('.slot.flipped')).toHaveCount(0)
    await opening.locator('.head').getByRole('button', { name: 'Schließen' }).click()

    // die übrigen zwei auf einmal: Übersicht mit Anzahl je Karte
    await pack.getByRole('button', { name: '2 öffnen' }).click()
    await expect(opening).toContainText('2 Packs · 10 Karten')
    await expect(opening.locator('.tile').first()).toBeVisible()
    // vergrößerte Karte am Rand bleibt im Fenster (wächst zur freien Seite)
    const corner = opening.locator('.tile .pick').first()
    await corner.hover()
    await page.waitForTimeout(400)
    const [zoomed, box] = [await corner.boundingBox(), await opening.boundingBox()]
    expect(zoomed!.width).toBeGreaterThan(150)
    expect(zoomed!.x).toBeGreaterThanOrEqual(box!.x)
    expect(zoomed!.y).toBeGreaterThanOrEqual(box!.y)
    if (process.env.SHOT_DIR) {
      await page.waitForTimeout(600)
      await page.screenshot({ path: join(process.env.SHOT_DIR, 'booster-multi.png') })
    }
    await opening.locator('.actions').getByRole('button', { name: 'Schließen' }).click()
    await expect(pack.locator('.owned')).toHaveCount(0)
    await shop.getByRole('button', { name: 'Schließen' }).click()

    // Sammlung: viele Packs für Doppelte, neue Karten leuchten, alles aufwerten, beim nächsten Besuch nichts mehr neu
    // … diesmal direkt in der Sammlung geöffnet (Leiste „Ungeöffnete Packs“)
    await request.post('http://localhost:18080/dev/api/boosters/players/1002/grant', { headers: admin, data: { pack_id: 'classic', count: 30 } })
    await page.reload()
    await page.getByRole('button', { name: 'Sammlung', exact: true }).click()
    const collection = page.locator('.collection')
    await expect(collection.locator('.packs-bar')).toContainText('Classic-Pack ×30')
    await collection.locator('.packs-bar').getByRole('button', { name: '30 öffnen' }).click()
    await expect(opening).toContainText('30 Packs · 150 Karten')
    // im Test-Stack fehlen die Holo-Bilder → keine Holo-Version gezogen
    await expect(opening.locator('.tile-name', { hasText: 'Holo' })).toHaveCount(0)
    await opening.locator('.actions').getByRole('button', { name: 'Schließen' }).click()
    await expect(collection.locator('.packs-bar')).toContainText('keine')
    await expect(collection).toContainText('170 Karten')
    await expect(collection.locator('.tile').first()).toBeVisible()
    await expect(collection.locator('.tile.fresh').first()).toBeVisible()
    // Darüberfahren nimmt „neu“ weg (und zoomt wie im Deck-Editor)
    const freshBefore = await collection.locator('.tile.fresh').count()
    await collection.locator('.tile.fresh .pick').first().hover()
    await expect(collection.locator('.tile.fresh')).toHaveCount(freshBefore - 1)
    if (process.env.SHOT_DIR) {
      await page.waitForTimeout(300)
      await page.screenshot({ path: join(process.env.SHOT_DIR, 'collection-hover.png') })
      await page.screenshot({ path: join(process.env.SHOT_DIR, 'collection.png'), fullPage: true })
    }
    await collection.getByRole('button', { name: 'Alle aufwerten' }).click()
    await page.getByRole('alertdialog').getByRole('button', { name: 'Alle aufwerten' }).click()
    // Ergebnis als Kartenübersicht wie beim Ziehen: neue Version mit Bild und Herkunft
    const upgraded = page.getByRole('dialog', { name: 'Aufgewertet' })
    await expect(upgraded).toContainText(/\d+ Karten? aufgewertet/)
    await expect(upgraded.locator('.tile img').first()).toBeVisible()
    await expect(upgraded.locator('.tile .from').first()).toHaveText(/^aus /)
    if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'upgraded.png') })
    await upgraded.locator('.actions').getByRole('button', { name: 'Schließen' }).click()
    await collection.getByRole('button', { name: /Lobby/ }).click()
    await page.getByRole('button', { name: 'Sammlung', exact: true }).click()
    await expect(collection.locator('.tile').first()).toBeVisible()
    await expect(collection.locator('.tile.fresh')).toHaveCount(0)
    // Reiter je Set mit Fortschritt (gesammelt/gesamt): nur Classic gezogen
    const setTabs = collection.getByRole('tablist', { name: 'Sets' })
    await expect(setTabs.getByRole('tab', { name: /^Classic \d+\/\d+$/ })).toBeVisible()
    await expect(collection.locator('section h3', { hasText: 'Classic' })).toContainText(/\d+\/\d+/)
    await setTabs.getByRole('tab', { name: /^Allstars 0\/\d+$/ }).click()
    await expect(collection.locator('.tile')).toHaveCount(0)
    await setTabs.getByRole('tab', { name: /^Classic / }).click()
    await expect(collection.locator('section h3')).toHaveCount(1)
    await expect(collection.locator('.tile').first()).toBeVisible()
    if (process.env.SHOT_DIR) await page.screenshot({ path: join(process.env.SHOT_DIR, 'collection-sets.png') })

    // Funktion aus, während man in der Sammlung ist: sofort zurück in die Lobby, Menüpunkt weg (ohne Neuladen).
    // Sammlung im Deck-Editor prüft der Server-Test – die Testspieler haben hier schon alle Karten.
    await boosters(false)
    await expect(collection).toHaveCount(0)
    await expect(page.getByRole('button', { name: 'Sammlung', exact: true })).toHaveCount(0)
    await page.reload()
    await expect(page.getByRole('button', { name: 'Sammlung', exact: true })).toHaveCount(0)
    await shopButton.click()
    await expect(shop.getByRole('tab', { name: 'Booster' })).toHaveCount(0)
  } finally {
    await request.put(settings, { headers: admin, data: before })
  }
})

test('Dev-Panel-Schalter: ohne Registrierung kein „Konto erstellen“, ohne Anmeldung nur ein Hinweis', async ({ page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const admin = { Authorization: `Bearer ${token}`, 'X-Admin': '1' }
  const settings = 'http://localhost:18080/dev/api/settings'
  const before = (await (await request.get(settings, { headers: admin })).json()).layers.overrides
  const set = async (features: Record<string, boolean>) =>
    expect((await request.put(settings, { headers: admin, data: { ...before, features: { ...before.features, ...features } } })).status()).toBe(200)
  try {
    await set({ signups: false })
    await page.goto('http://localhost:15173/')
    await expect(page.getByRole('tab', { name: 'Anmelden' })).toHaveCount(0)
    await expect(page.getByRole('tab', { name: 'Konto erstellen' })).toHaveCount(0)
    await expect(page.getByText('Neue Konten können gerade nicht angelegt werden.')).toBeVisible()
    await expect(page.getByLabel('Passwort', { exact: true })).toBeVisible()

    await set({ logins: false })
    await page.reload()
    await expect(page.getByText('Anmelden ist gerade nicht möglich')).toBeVisible()
    await expect(page.getByLabel('Passwort', { exact: true })).toHaveCount(0)
    await expect(page.getByRole('link', { name: /pr0data/ })).toHaveCount(0)
  } finally {
    await request.put(settings, { headers: admin, data: before })
  }
  await page.reload()
  await expect(page.getByRole('tab', { name: 'Konto erstellen' })).toBeVisible()
})

test('Einstellungen: Karten-Zoom beim Darüberfahren abschalten und Stärke wählen', async ({ page }, info) => {
  test.skip(info.project.name !== 'desktop', 'nur mit Maus')
  const zoom = () => page.evaluate(() => getComputedStyle(document.documentElement).getPropertyValue('--card-zoom').trim())
  await login(page, 1001)
  expect(await zoom()).toBe('1.6')
  await page.getByRole('button', { name: 'Testspieler1' }).click()
  const row = page.locator('.row', { hasText: 'Karten-Zoom beim Darüberfahren' })
  await row.getByLabel('Zoom in Prozent').fill('200')
  await page.getByRole('button', { name: 'Übernehmen' }).click()
  expect(await zoom()).toBe('2')
  await row.getByRole('button', { name: 'An' }).click()
  await page.getByRole('button', { name: 'Übernehmen' }).click()
  expect(await zoom()).toBe('1')
  // zurück auf Standard für die anderen Tests
  await row.getByRole('button', { name: 'Aus' }).click()
  await row.getByLabel('Zoom in Prozent').fill('160')
  await page.getByRole('button', { name: 'Übernehmen' }).click()
  expect(await zoom()).toBe('1.6')
})

test('Einstellungen gelten fürs Konto: auf einem anderen Gerät gleich da', async ({ browser }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const device = async () => (await browser.newContext({ locale: 'de-DE' })).newPage()
  const [a, b] = [await device(), await device()]
  const battleRow = (p: Page) => p.locator('.row', { hasText: 'Rundenergebnis' })
  try {
    // Gerät A: Rundenergebnis als Leiste
    await login(a, 1001)
    await a.getByRole('button', { name: 'Testspieler1' }).click()
    await battleRow(a).getByRole('button', { name: 'Leiste' }).click()
    await a.getByRole('button', { name: 'Übernehmen' }).click()
    await a.waitForTimeout(1500) // wird kurz nach der Änderung hochgeladen

    // Gerät B (frischer Browser): dieselbe Einstellung
    await login(b, 1001)
    await b.getByRole('button', { name: 'Testspieler1' }).click()
    await expect(battleRow(b).getByRole('button', { name: 'Leiste' })).toHaveClass('chip on')
    // zurück auf Automatisch (für die anderen Tests)
    await battleRow(b).getByRole('button', { name: 'Automatisch' }).click()
    await b.getByRole('button', { name: 'Übernehmen' }).click()
    await b.waitForTimeout(1500)
  } finally {
    await Promise.all([a.context().close(), b.context().close()])
  }
})

test('Dev-Panel: Spielerdaten löschen (DSGVO) – nur nach Eintippen des Namens, Spieler wird abgemeldet', async ({ browser, page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const name = 'e2e_del' + Date.now().toString(36)
  const form = page.locator('form.form')
  await page.goto('http://localhost:15173/')
  await page.getByRole('tab', { name: 'Konto erstellen' }).click()
  await form.getByLabel('Name').fill(name)
  await form.getByLabel('Passwort', { exact: true }).fill('geheim123')
  await form.getByLabel('Passwort wiederholen').fill('geheim123')
  await form.getByRole('button', { name: 'Konto erstellen' }).click()
  await pickNick(page, name)
  await expect(page.getByRole('button', { name })).toBeVisible()

  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const created = await request.post('http://localhost:18080/dev/api/accounts', {
    headers: { Authorization: `Bearer ${token}`, 'X-Admin': '1' },
    data: { username: 'e2e-super', password: 'e2e-passwort-123', rights: [], superadmin: true },
  })
  expect([200, 201, 400, 409]).toContain(created.status())
  const admin = await browser.newPage()
  await admin.goto('http://localhost:18080/dev/login')
  await admin.getByLabel('Name').fill('e2e-super')
  await admin.getByLabel('Passwort', { exact: true }).fill('e2e-passwort-123')
  await admin.getByRole('button', { name: 'Anmelden' }).click()
  await admin.getByRole('button', { name: 'Spieler', exact: true }).click()
  await admin.locator('#playerSearch').fill(name)
  const row = admin.locator('#playerList tbody tr')
  await expect(row).toHaveCount(1)
  await row.getByRole('button', { name: 'Daten löschen' }).click()
  const dialog = admin.getByRole('dialog')
  const confirm = dialog.getByRole('button', { name: 'Endgültig löschen' })
  await expect(confirm).toBeDisabled()
  await dialog.getByRole('textbox').fill('N' + name)
  await confirm.click()
  await expect(admin.getByText(/^Gelöscht: /)).toBeVisible()
  await expect(row).toHaveCount(0)
  await admin.close()

  // der Spieler war noch angemeldet: abgemeldet mit Hinweis, Anmelden geht nicht mehr
  await expect(page.getByText('Dein Konto und deine Daten wurden gelöscht.')).toBeVisible()
  await page.getByRole('tab', { name: 'Anmelden' }).click()
  await form.getByLabel('Name').fill(name)
  await form.getByLabel('Passwort', { exact: true }).fill('geheim123')
  await form.getByRole('button', { name: 'Anmelden' }).click()
  await expect(page.getByRole('button', { name })).toHaveCount(0)
  await expect(form).toBeVisible()
})

test('Dev-Panel: Bestenliste und Turnierverlauf neu beginnen und rückgängig', async ({ browser, page, request }, info) => {
  test.skip(info.project.name !== 'desktop', 'einmal reicht')
  const token = readFileSync(join(tmpdir(), 'pr0arena-e2e-18080-admin-token'), 'utf8').trim()
  const created = await request.post('http://localhost:18080/dev/api/accounts', {
    headers: { Authorization: `Bearer ${token}`, 'X-Admin': '1' },
    data: { username: 'e2e-super', password: 'e2e-passwort-123', rights: [], superadmin: true },
  })
  expect([200, 201, 400, 409]).toContain(created.status())
  const admin = await browser.newPage()
  try {
    await admin.goto('http://localhost:18080/dev/login')
    await admin.getByLabel('Name').fill('e2e-super')
    await admin.getByLabel('Passwort', { exact: true }).fill('e2e-passwort-123')
    await admin.getByRole('button', { name: 'Anmelden' }).click()
    await admin.getByRole('button', { name: 'Spieler', exact: true }).click()
    const info = admin.locator('#leaderboardInfo')
    await expect(info).toContainText('zählt alle Spiele')
    await info.getByRole('button', { name: 'Bestenliste neu beginnen' }).click()
    await admin.getByRole('dialog').getByRole('button', { name: 'Neu beginnen' }).click()
    await expect(info).toContainText('zählt seit')

    await login(page, 1001)
    await page.getByRole('button', { name: 'Bestenliste' }).click()
    const board = page.getByRole('dialog', { name: 'Bestenliste' })
    await expect(board).toContainText('Gezählt seit')
    await expect(board).toContainText('noch keine Spiele')
    await board.getByRole('button', { name: 'Schließen' }).click()

    // Turnierverlauf genauso
    const tInfo = admin.locator('#tournamentHistoryInfo')
    await expect(tInfo).toContainText('zeigt alle Turniere')
    await tInfo.getByRole('button', { name: 'Turnierverlauf neu beginnen' }).click()
    await admin.getByRole('dialog').getByRole('button', { name: 'Neu beginnen' }).click()
    await expect(tInfo).toContainText('zeigt Turniere seit')
    await page.getByRole('button', { name: 'Verlauf' }).click()
    const history = page.getByRole('dialog', { name: 'Turnierverlauf' })
    await expect(history).toContainText('Turniere seit')
    await expect(history).toContainText('Noch kein Turnier beendet.')
  } finally {
    const auth = { headers: { Authorization: `Bearer ${token}`, 'X-Admin': '1' } }
    await request.delete('http://localhost:18080/dev/api/leaderboard/reset', auth)
    await request.delete('http://localhost:18080/dev/api/tournament-history/reset', auth)
  }
  await admin.reload()
  await admin.getByRole('button', { name: 'Spieler', exact: true }).click()
  await expect(admin.locator('#leaderboardInfo')).toContainText('zählt alle Spiele')
  await expect(admin.locator('#tournamentHistoryInfo')).toContainText('zeigt alle Turniere')
  await admin.close()
})
