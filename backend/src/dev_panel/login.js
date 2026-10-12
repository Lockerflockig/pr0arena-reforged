// Login-Seite des Dev-Panels (ohne Inline-Skript wegen CSP)
'use strict'

if (location.search.includes('abgelaufen')) document.getElementById('expired').hidden = false
document.getElementById('username').focus()

document.getElementById('loginForm').addEventListener('submit', async (e) => {
  e.preventDefault()
  const error = document.getElementById('error')
  const button = e.target.querySelector('button')
  error.textContent = ''
  button.disabled = true
  try {
    const res = await fetch(location.origin + '/dev/api/login', {
      method: 'POST',
      headers: { 'Content-Type': 'application/json', 'X-Admin': '1' },
      body: JSON.stringify({
        username: document.getElementById('username').value,
        password: document.getElementById('password').value,
      }),
    })
    if (res.ok) {
      location.href = '/dev'
      return
    }
    let text = 'Anmeldung fehlgeschlagen'
    try {
      text = (await res.json()).error || text
    } catch {
      // keine JSON-Antwort
    }
    error.textContent = text
  } catch {
    error.textContent = 'Server nicht erreichbar'
  } finally {
    button.disabled = false
  }
})
