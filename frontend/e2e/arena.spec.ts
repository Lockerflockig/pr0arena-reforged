import { expect, test, type Page } from '@playwright/test'

// Ende-zu-Ende: Dummy-Login (devapi) → Lobby → Deck-Editor → Spiel gegen die KI → Ergebnis → Historie.
// Classic ist im Test-Stack auf 1 Punkt gestellt (e2e/stack.mjs) – ein Kampf entscheidet.

const DEVAPI = 'http://localhost:18090'

async function login(page: Page, userId: number) {
  await page.goto(`${DEVAPI}/login/${userId}`)
  await expect(page).toHaveURL(/localhost:15173/)
}

/** Spielt Züge, bis das Ergebnis da ist: Starthand behalten, erste erlaubte Karte + Eigenschaft bzw. kontern */
async function playToEnd(page: Page) {
  const toLobby = page.getByRole('button', { name: 'Zur Lobby' })
  const keep = page.getByRole('button', { name: /^(Behalten|\d+ tauschen)$/ })
  const myCards = page.locator('section.hand.mine .card.interactive')
  const stat = page.locator('.actions button.stat:not([disabled])').first()
  const counter = page.getByRole('button', { name: /^Kontern/ })

  for (let i = 0; i < 80 && !(await toLobby.isVisible()); i++) {
    try {
      if (await keep.isVisible()) await keep.click({ timeout: 2000 })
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
  await expect(page.getByText('8 Karten')).toBeVisible()
  await page.getByRole('button', { name: 'Speichern' }).click()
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

test('Tastatur: Fokus bleibt im Einstellungsdialog und kommt danach zurück', async ({ page }, info) => {
  test.skip(info.project.name !== 'desktop', 'Tastaturbedienung am Desktop')
  await login(page, 1001)
  const opener = page.getByRole('button', { name: 'Einstellungen' })
  await opener.focus()
  await page.keyboard.press('Enter')
  const dialog = page.getByRole('dialog', { name: 'Einstellungen' })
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
