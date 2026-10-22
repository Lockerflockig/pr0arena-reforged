// Dev-Panel: Einstellungen als Formular. Ohne Inline-Skripte (CSP), DOM nur über textContent.
'use strict'

const REMOVE = Symbol('entfernen')
let data = null
/** Pfad → neuer Wert oder REMOVE (zurück auf den Wert darunter) */
const pending = new Map()

// ---------- Hilfen ----------
function el(tag, props = {}, ...children) {
  const e = document.createElement(tag)
  Object.assign(e, props)
  for (const c of children) if (c !== null && c !== undefined) e.append(c)
  return e
}

function notify(text, bad = false) {
  const m = document.getElementById('msg')
  m.textContent = text
  m.className = bad ? 'bad' : ''
  m.style.display = 'block'
  clearTimeout(notify.t)
  notify.t = setTimeout(() => (m.style.display = 'none'), bad ? 8000 : 3000)
}

/** Bestätigungsdialog im Stil der Seite statt confirm() (das zeigt „Abbrechen / OK“ des Browsers) */
function ask(text, okLabel, danger = false) {
  return new Promise((resolve) => {
    const ok = el('button', { className: danger ? 'danger-btn' : 'primary', textContent: okLabel })
    const cancel = el('button', { type: 'button', textContent: 'Abbrechen' })
    const dlg = el('dialog', { className: 'ask' },
      el('form', { method: 'dialog', className: 'pwform' },
        el('p', { className: 'ask-text', textContent: text }),
        el('div', { className: 'row-end' }, cancel, ok),
      ),
    )
    const done = (v) => {
      dlg.close()
      dlg.remove()
      resolve(v)
    }
    ok.addEventListener('click', (e) => {
      e.preventDefault()
      done(true)
    })
    cancel.addEventListener('click', () => done(false))
    dlg.addEventListener('cancel', (e) => {
      e.preventDefault()
      done(false)
    })
    document.body.append(dlg)
    dlg.showModal()
    ok.focus()
  })
}

/** Wie `ask`, mit einem freien Textfeld; `null` = abgebrochen, sonst der (evtl. leere) Text */
function askText(text, label, placeholder, okLabel) {
  return new Promise((resolve) => {
    const input = el('input', { placeholder, autocomplete: 'off', maxLength: 200 })
    const ok = el('button', { className: 'danger-btn', textContent: okLabel })
    const cancel = el('button', { type: 'button', textContent: 'Abbrechen' })
    const dlg = el('dialog', { className: 'ask' },
      el('form', { method: 'dialog', className: 'pwform' },
        el('p', { className: 'ask-text', textContent: text }),
        el('label', {}, label, input),
        el('div', { className: 'row-end' }, cancel, ok),
      ),
    )
    const done = (v) => {
      dlg.close()
      dlg.remove()
      resolve(v)
    }
    ok.addEventListener('click', (e) => {
      e.preventDefault()
      done(input.value.trim())
    })
    cancel.addEventListener('click', () => done(null))
    dlg.addEventListener('cancel', (e) => {
      e.preventDefault()
      done(null)
    })
    document.body.append(dlg)
    dlg.showModal()
    input.focus()
  })
}

/** Wie `ask`, aber erst nach Eintippen von `expected` bestätigbar (für Endgültiges) */
function askTyped(text, expected, okLabel) {
  return new Promise((resolve) => {
    const input = el('input', { placeholder: expected, autocomplete: 'off' })
    const ok = el('button', { className: 'danger-btn', textContent: okLabel, disabled: true })
    const cancel = el('button', { type: 'button', textContent: 'Abbrechen' })
    const dlg = el('dialog', { className: 'ask' },
      el('form', { method: 'dialog', className: 'pwform' },
        el('p', { className: 'ask-text', textContent: text }),
        el('label', {}, 'Zum Bestätigen „' + expected + '“ eintippen', input),
        el('div', { className: 'row-end' }, cancel, ok),
      ),
    )
    const done = (v) => {
      dlg.close()
      dlg.remove()
      resolve(v)
    }
    input.addEventListener('input', () => (ok.disabled = input.value.trim() !== expected))
    ok.addEventListener('click', (e) => {
      e.preventDefault()
      if (!ok.disabled) done(true)
    })
    cancel.addEventListener('click', () => done(false))
    dlg.addEventListener('cancel', (e) => {
      e.preventDefault()
      done(false)
    })
    document.body.append(dlg)
    dlg.showModal()
    input.focus()
  })
}

async function api(path, options = {}) {
  // location.origin statt relativer URL: funktioniert auch, wenn die Seite mit user:pw@ in der Adresse geöffnet wurde
  const res = await fetch(location.origin + '/dev/api' + path, {
    ...options,
    headers: {
      'X-Admin': '1',
      'Content-Type': 'application/json',
      ...(options.headers || {}),
    },
  })
  if (res.status === 401) {
    location.href = '/dev/login'
    throw new Error('nicht angemeldet')
  }
  if (!res.ok) {
    let text = res.status + ' ' + res.statusText
    try { text = (await res.json()).error || text } catch { /* kein JSON */ }
    throw new Error(text)
  }
  return res.json()
}

const parts = (path) => path.split('.')
function getPath(obj, path) {
  let cur = obj
  for (const p of parts(path)) {
    if (cur === null || typeof cur !== 'object' || !(p in cur)) return undefined
    cur = cur[p]
  }
  return cur
}
function setPath(obj, path, value) {
  const ps = parts(path)
  let cur = obj
  for (const p of ps.slice(0, -1)) {
    if (cur[p] === null || typeof cur[p] !== 'object') cur[p] = {}
    cur = cur[p]
  }
  cur[ps[ps.length - 1]] = value
}
/** Entfernt den Wert und leere Eltern-Objekte */
function removePath(obj, path) {
  const ps = parts(path)
  const chain = [obj]
  for (const p of ps.slice(0, -1)) {
    const next = chain[chain.length - 1][p]
    if (next === null || typeof next !== 'object') return
    chain.push(next)
  }
  delete chain[chain.length - 1][ps[ps.length - 1]]
  for (let i = chain.length - 1; i > 0; i--) {
    if (Object.keys(chain[i]).length === 0) delete chain[i - 1][ps[i - 1]]
  }
}

const SOURCES = {
  panel: ['Dev-Panel', 'src-panel'],
  pr0data: ['pr0data', 'src-pr0data'],
  file: ['settings.toml', 'src-file'],
  default: ['Standard', 'src-default'],
}
function sourceOf(path) {
  const l = data.layers
  if (getPath(l.overrides, path) !== undefined) return 'panel'
  if (l.pr0data && getPath(l.pr0data, path) !== undefined) return 'pr0data'
  if (getPath(l.file, path) !== undefined) return 'file'
  return 'default'
}

/** Wert ohne Dev-Panel (was gilt, wenn man die Änderung zurücknimmt) */
function baseValue(field) {
  const l = data.layers
  for (const layer of [l.pr0data, l.file, data.defaults]) {
    const v = layer ? getPath(layer, field.path) : undefined
    if (v !== undefined) return v
  }
  return field.type === 'bool' ? true : undefined
}

function currentValue(field) {
  if (pending.has(field.path)) {
    const v = pending.get(field.path)
    return v === REMOVE ? baseValue(field) : v
  }
  const v = getPath(data.effective, field.path)
  return v === undefined ? baseValue(field) : v
}

function show(field, v) {
  if (field.type === 'bool') return v ? 'an' : 'aus'
  if (field.type === 'text') return v ? String(v) : '(leer)'
  if (field.type === 'enum') return (field.options.find((o) => o[0] === v) || [v, String(v)])[1]
  return String(v)
}

// ---------- Darstellung ----------
function control(field) {
  const v = currentValue(field)
  if (field.type === 'bool') {
    const input = el('input', { type: 'checkbox', checked: !!v })
    input.addEventListener('change', () => change(field, input.checked))
    return input
  }
  if (field.type === 'enum') {
    const select = el('select', {}, ...field.options.map(([value, label]) => el('option', { value, textContent: label })))
    select.value = v
    select.addEventListener('change', () => change(field, select.value))
    return select
  }
  if (field.type === 'text') {
    const input = el('input', { type: 'text', value: v ?? '', placeholder: field.placeholder || '' })
    input.addEventListener('change', () => change(field, input.value.trim()))
    return input
  }
  const input = el('input', { type: 'number', min: field.min, max: field.max, step: 1, value: v })
  input.addEventListener('change', () => {
    const n = Number(input.value)
    if (!Number.isInteger(n) || n < field.min || n > field.max) {
      notify(`${field.label}: ganze Zahl von ${field.min} bis ${field.max}`, true)
      input.value = currentValue(field)
      return
    }
    change(field, n)
  })
  return input
}

function meta(field) {
  const src = pending.has(field.path) ? (pending.get(field.path) === REMOVE ? null : 'panel') : sourceOf(field.path)
  const parts = []
  if (src) {
    const [label, cls] = SOURCES[src]
    parts.push(el('span', { className: 'src ' + cls, textContent: label }))
  }
  const def = getPath(data.defaults, field.path)
  if (def !== undefined && def !== currentValue(field)) parts.push(el('span', { textContent: 'Standard: ' + show(field, def) }))
  const overridden = pending.has(field.path) ? pending.get(field.path) !== REMOVE : sourceOf(field.path) === 'panel'
  if (overridden) {
    const base = baseValue(field)
    const btn = el('button', { className: 'link', textContent: 'zurücksetzen', title: base === undefined ? '' : 'wieder ' + show(field, base) })
    btn.addEventListener('click', () => {
      if (getPath(data.layers.overrides, field.path) === undefined) pending.delete(field.path)
      else pending.set(field.path, REMOVE)
      render()
    })
    parts.push(btn)
  }
  return el('div', { className: 'meta' }, ...parts)
}

function change(field, value) {
  const saved = getPath(data.layers.overrides, field.path)
  // Gleich dem Wert darunter → kein eigener Eintrag nötig
  if (value === baseValue(field)) {
    if (saved === undefined) pending.delete(field.path)
    else pending.set(field.path, REMOVE)
  } else if (saved === value) pending.delete(field.path)
  else pending.set(field.path, value)
  render()
}

// Bereiche der Einstellungen (Reiter); gewählter Bereich bleibt im Browser gemerkt
const SECTIONS = [['general', 'Allgemein'], ['modes', 'Spielmodi'], ['tournaments', 'Turniere']]
let section = (() => {
  try {
    return localStorage.getItem('devSettingsSection') || 'general'
  } catch {
    return 'general'
  }
})()

function renderSections() {
  const pendingIn = (id) => data.schema.filter((g) => g.section === id).flatMap((g) => g.fields).filter((f) => pending.has(f.path)).length
  document.getElementById('settingsSections').replaceChildren(
    ...SECTIONS.map(([id, label]) => {
      const n = pendingIn(id)
      const b = el('button', { className: id === section ? 'on' : '', textContent: label, role: 'tab' },
        n ? el('span', { className: 'count', textContent: String(n), title: 'ungespeicherte Änderungen' }) : null)
      b.setAttribute('aria-selected', String(id === section))
      b.addEventListener('click', () => {
        section = id
        try {
          localStorage.setItem('devSettingsSection', id)
        } catch {
          // ohne Speicher: nur für diese Sitzung
        }
        render()
      })
      return b
    }),
  )
}

function render() {
  renderSections()
  const groups = document.getElementById('groups')
  groups.replaceChildren(
    ...data.schema.filter((g) => (g.section || 'general') === section).map((g) =>
      el('div', { className: 'group' },
        el('h2', {}, g.title, g.hint ? el('span', { className: 'muted', textContent: g.hint }) : null),
        ...g.fields.map((f) =>
          el('div', { className: 'field' + (pending.has(f.path) ? ' pending' : '') },
            el('span', { className: 'label', textContent: f.label }),
            el('div', {}, control(f)),
            meta(f),
          ),
        ),
      ),
    ),
  )
  document.getElementById('save').disabled = pending.size === 0
  document.getElementById('discard').disabled = pending.size === 0
  document.getElementById('pending').textContent = pending.size ? `${pending.size} ungespeicherte Änderung(en)` : ''
  document.getElementById('notPersistent').hidden = data.persistent
  document.getElementById('status').textContent = 'Quelle: ' + data.source
}

// ---------- Aktionen ----------
async function load() {
  try {
    data = await api('/settings', { method: 'GET' })
    render()
  } catch (e) {
    notify('Laden fehlgeschlagen: ' + e.message, true)
  }
}

async function save() {
  const overrides = structuredClone(data.layers.overrides || {})
  for (const [path, value] of pending) {
    if (value === REMOVE) removePath(overrides, path)
    else setPath(overrides, path, value)
  }
  try {
    data = await api('/settings', { method: 'PUT', body: JSON.stringify(overrides) })
    pending.clear()
    render()
    notify('Gespeichert (Regeln ab dem nächsten Spiel)')
  } catch (e) {
    notify('Nicht gespeichert: ' + e.message, true)
  }
}

document.getElementById('save').addEventListener('click', save)
document.getElementById('discard').addEventListener('click', () => {
  pending.clear()
  render()
})
window.addEventListener('beforeunload', (e) => {
  if (pending.size) e.preventDefault()
})

// ==================== Tabs ====================
const tabLoaders = {
  settings: () => data || load(),
  assets: () => assets || loadAssets(),
  log: () => loadLog(),
  cards: () => {
    if (!cardsData) loadCards()
    loadRepo()
  },
  notes: () => loadNotes(),
  tickets: () => loadTickets(),
  games: () => {
    loadGames()
    loadTournaments()
  },
  players: () => {
    loadPlayers()
    loadLeaderboardInfo()
    loadTournamentHistoryInfo()
  },
  integrity: () => loadIntegrity(),
  cardbacks: () => loadCardBacks(),
  layouts: () => loadLayouts(),
  draft: () => loadDraft(),
  accounts: () => loadAccounts(),
  transfer: () => {},
}
/** Reiter zeigen; `load = false`, wenn der Aufrufer selbst lädt */
function showTab(tab, load = true) {
  const b = document.querySelector(`nav button[data-tab=${tab}]`)
  document.querySelectorAll('nav button, main > section').forEach((x) => x.classList.remove('on'))
  b.classList.add('on')
  b.classList.remove('fresh')
  document.getElementById(tab).classList.add('on')
  if (load) tabLoaders[tab]()
}
document.querySelectorAll('nav button').forEach((b) => b.addEventListener('click', () => showTab(b.dataset.tab)))

// ==================== Assets ====================
let assets = null
/** Bearbeitete Zuordnung (wird erst mit „Zuordnung speichern“ übernommen) */
let draft = null
const LIVE = '/live/files/'
const DEFAULT_FADE = 2

function normalize(m) {
  return {
    sfx: { ...(m.sfx || {}) },
    music: Object.fromEntries(assets.slots.music.map((s) => [s.id, [...((m.music || {})[s.id] || [])].map((t) => ({ ...t }))])),
    background: m.background ? { ...m.background } : null,
  }
}
/** Leere Bereiche weglassen – der Server bekommt nur, was gesetzt ist */
function compact(d) {
  const out = {}
  if (Object.keys(d.sfx).length) out.sfx = d.sfx
  const music = Object.fromEntries(Object.entries(d.music).filter(([, list]) => list.length))
  if (Object.keys(music).length) out.music = music
  if (d.background) out.background = d.background
  return out
}
const assetsDirty = () => JSON.stringify(compact(draft)) !== JSON.stringify(compact(normalize(assets.manifest)))

const filesOf = (kind) => assets.files.filter((f) => f.kind === kind)
const sizeText = (b) => (b >= 1024 * 1024 ? (b / 1024 / 1024).toFixed(1) + ' MB' : Math.ceil(b / 1024) + ' KB')
const mmss = (s) => Math.floor(s / 60) + ':' + String(Math.round(s % 60)).padStart(2, '0')
function parseTime(text) {
  const n = String(text).trim().split(':').reduce((acc, p) => acc * 60 + Number(p), 0)
  return Number.isFinite(n) && n >= 0 ? n : null
}

function fileSelect(kind, value, emptyLabel, onChange) {
  const select = el('select', {},
    el('option', { value: '', textContent: emptyLabel }),
    ...filesOf(kind).map((f) => el('option', { value: f.name, textContent: f.name })),
  )
  select.value = value || ''
  select.addEventListener('change', () => onChange(select.value || null))
  return select
}

let previewAudio = null
function playButton(getFile) {
  const btn = el('button', { className: 'small', textContent: '▶', title: 'Anhören' })
  btn.addEventListener('click', () => {
    const file = getFile()
    if (previewAudio) {
      previewAudio.pause()
      const same = previewAudio.dataset.file === file
      previewAudio = null
      if (same) return
    }
    if (!file) return
    previewAudio = new Audio(LIVE + file)
    previewAudio.dataset.file = file
    previewAudio.play().catch((e) => notify('Abspielen nicht möglich: ' + e.message, true))
  })
  return btn
}

function usedBy(name) {
  const out = []
  for (const s of assets.slots.sfx) if (draft.sfx[s.id] === name) out.push('Sound: ' + s.label)
  for (const s of assets.slots.music) if (draft.music[s.id].some((t) => t.file === name)) out.push('Musik: ' + s.label)
  if (draft.background && draft.background.file === name) out.push('Hintergrund')
  return out.join(', ')
}

function smallButton(text, title, onClick) {
  const b = el('button', { className: 'small', textContent: text, title })
  b.addEventListener('click', onClick)
  return b
}

function trackRow(list, t, i, rerender) {
  const start = el('input', { className: 'time', value: mmss(t.start || 0), title: 'Einstieg (m:ss)' })
  start.addEventListener('change', () => {
    const v = parseTime(start.value)
    if (v === null) {
      notify('Einstieg als m:ss oder Sekunden', true)
      start.value = mmss(t.start || 0)
      return
    }
    t.start = v
    rerender()
  })
  const fade = el('input', { className: 'fade', type: 'number', min: 0, max: 30, step: 0.5, value: t.fade ?? DEFAULT_FADE, title: 'Einblenden (s)' })
  fade.addEventListener('change', () => {
    const v = Number(fade.value)
    if (!(v >= 0 && v <= 30)) {
      notify('Einblenden: 0–30 Sekunden', true)
      fade.value = t.fade
      return
    }
    t.fade = v
    rerender()
  })
  const move = (d) => {
    const j = i + d
    if (j < 0 || j >= list.length) return
    const tmp = list[i]
    list[i] = list[j]
    list[j] = tmp
    rerender()
  }
  // Nennung der Künstler: erscheint im Spiel beim Titelwechsel und in der Playlist
  const credit = (key, placeholder, width) => {
    const i = el('input', { className: 'credit', value: t[key] || '', placeholder, maxLength: key === 'link' ? 300 : 120 })
    i.style.width = width
    i.addEventListener('change', () => {
      const v = i.value.trim()
      if (key === 'link' && v && !/^https?:\/\//.test(v)) {
        notify('Link muss mit https:// beginnen', true)
        i.value = t[key] || ''
        return
      }
      if (v) t[key] = v
      else delete t[key]
      rerender()
    })
    return i
  }
  const credits = el('div', { className: 'row track credits' },
    el('span', { className: 'muted', textContent: 'Nennung' }),
    credit('title', 'Titel', '200px'),
    credit('artist', 'Künstler', '160px'),
    credit('link', 'Link (z.B. YouTube)', '280px'))
  return el('div', {}, el('div', { className: 'row track' },
    fileSelect('audio', t.file, '– Datei wählen –', (v) => {
      if (v) t.file = v
      rerender()
    }),
    el('span', { className: 'muted', textContent: 'Einstieg' }), start,
    el('span', { className: 'muted', textContent: 'Einblenden s' }), fade,
    playButton(() => t.file),
    smallButton('↑', 'nach oben', () => move(-1)),
    smallButton('↓', 'nach unten', () => move(1)),
    smallButton('✕', 'aus der Playlist', () => {
      list.splice(i, 1)
      rerender()
    }),
  ), credits)
}

function renderAssets() {
  document.getElementById('assetsOff').hidden = assets.enabled
  document.getElementById('upload').disabled = !assets.enabled
  const dirty = assetsDirty()
  document.getElementById('saveAssets').disabled = !dirty
  document.getElementById('discardAssets').disabled = !dirty
  const rerender = () => renderAssets()

  const sfx = el('div', { className: 'group' },
    el('h2', {}, 'Soundeffekte', el('span', { className: 'muted', textContent: 'leer = eingebauter Sound' })),
    ...assets.slots.sfx.map((s) =>
      el('div', { className: 'row' },
        el('span', { className: 'label', textContent: s.label }),
        fileSelect('audio', draft.sfx[s.id], '– eingebaut –', (v) => {
          if (v) draft.sfx[s.id] = v
          else delete draft.sfx[s.id]
          rerender()
        }),
        playButton(() => draft.sfx[s.id]),
      ),
    ),
  )

  const music = assets.slots.music.map((s) => {
    const list = draft.music[s.id]
    const rows = list.map((t, i) => trackRow(list, t, i, rerender))
    const add = el('button', { className: 'add', textContent: '+ Titel' })
    add.disabled = filesOf('audio').length === 0
    add.addEventListener('click', () => {
      list.push({ file: filesOf('audio')[0].name, start: 0, fade: DEFAULT_FADE })
      rerender()
    })
    return el('div', { className: 'group' },
      el('h2', {}, 'Musik: ' + s.label, el('span', { className: 'muted', textContent: 'Reihenfolge = Abspielfolge, Start bei zufälligem Titel; leer = eingebaute Playlist' })),
      ...(rows.length ? rows : [el('div', { className: 'empty', textContent: 'eingebaute Playlist' })]),
      add,
    )
  })

  const bg = draft.background
  const dimValue = bg ? bg.dim : 0.5
  const dim = el('input', { type: 'range', min: 0, max: 0.95, step: 0.05, value: dimValue, disabled: !bg })
  const dimText = el('span', { className: 'muted', textContent: 'Abdunkeln ' + Math.round(dimValue * 100) + ' %' })
  dim.addEventListener('input', () => (dimText.textContent = 'Abdunkeln ' + Math.round(Number(dim.value) * 100) + ' %'))
  dim.addEventListener('change', () => {
    draft.background.dim = Number(dim.value)
    rerender()
  })
  const background = el('div', { className: 'group' },
    el('h2', {}, 'Hintergrund', el('span', { className: 'muted', textContent: 'liegt hinter dem Sternenhimmel' })),
    el('div', { className: 'row' },
      fileSelect('image', bg && bg.file, '– Sternenhimmel (eingebaut) –', (v) => {
        draft.background = v ? { file: v, dim: draft.background ? draft.background.dim : 0.5 } : null
        rerender()
      }),
      dim, dimText,
    ),
    bg ? el('div', { className: 'row' }, el('img', { className: 'bgpreview', src: LIVE + bg.file, alt: '' })) : null,
  )

  const fileRows = assets.files.map((f) => {
    const preview = f.kind === 'image'
      ? el('img', { className: 'thumb', src: LIVE + f.name, alt: '', loading: 'lazy' })
      : el('audio', { controls: true, preload: 'none', src: LIVE + f.name })
    return el('tr', {},
      el('td', {}, preview),
      el('td', { className: 'mono', textContent: f.name }),
      el('td', { className: 'muted', textContent: sizeText(f.size) }),
      el('td', { className: 'muted', textContent: usedBy(f.name) || '–' }),
      el('td', {},
        f.kind === 'image' && hasRight('cardbacks')
          ? smallButton('→ Rückseite', 'Als Kartenrückseite in den Shop', () => newShopItem(LIVE + f.name, 'card_back'))
          : null,
        f.kind === 'image' && hasRight('cardbacks')
          ? smallButton('→ Hintergrund', 'Als Hintergrund in den Shop', () => newShopItem(LIVE + f.name, 'background'))
          : null,
        f.kind === 'image' && hasRight('cardbacks')
          ? smallButton('→ Emote', 'Als Emote in den Shop', () => newShopItem(LIVE + f.name, 'emote'))
          : null,
        smallButton('Löschen', '', () => deleteAsset(f.name))),
    )
  })
  const total = assets.files.reduce((a, f) => a + f.size, 0)
  const files = el('div', { className: 'group' },
    el('h2', {}, 'Dateien', el('span', { className: 'muted', textContent: assets.files.length + ' · ' + sizeText(total) + ' von 1 GB · max. ' + assets.max_file_mb + ' MB je Datei' })),
    fileRows.length
      ? el('table', { className: 'files' },
          el('thead', {}, el('tr', {}, ...['', 'Datei', 'Größe', 'benutzt für', ''].map((h) => el('th', { textContent: h })))),
          el('tbody', {}, ...fileRows),
        )
      : el('div', { className: 'empty', textContent: 'noch keine Dateien' }),
  )

  document.getElementById('assetGroups').replaceChildren(sfx, ...music, background, files)
}

async function loadAssets(keepDraft = false) {
  try {
    const fresh = await api('/assets', { method: 'GET' })
    const old = draft
    assets = fresh
    draft = keepDraft && old ? old : normalize(assets.manifest)
    renderAssets()
  } catch (e) {
    notify('Assets nicht ladbar: ' + e.message, true)
  }
}

async function uploadFiles() {
  const input = document.getElementById('uploadInput')
  const status = document.getElementById('uploadStatus')
  const list = [...input.files]
  if (!list.length) return notify('Erst Dateien auswählen', true)
  let ok = 0
  for (const [i, file] of list.entries()) {
    status.textContent = 'Lade ' + (i + 1) + '/' + list.length + ': ' + file.name + ' …'
    try {
      await api('/assets/upload?name=' + encodeURIComponent(file.name), {
        method: 'POST',
        body: file,
        headers: { 'Content-Type': 'application/octet-stream' },
      })
      ok++
    } catch (e) {
      notify(file.name + ': ' + e.message, true)
    }
  }
  status.textContent = ''
  input.value = ''
  if (ok) notify(ok + ' Datei(en) hochgeladen')
  await loadAssets(true)
}

async function deleteAsset(name) {
  const used = usedBy(name)
  if (!(await ask(name + ' löschen?' + (used ? '\nWird benutzt für: ' + used + ' – dort entfernt.' : ''), 'Löschen', true))) return
  try {
    assets = await api('/assets/files/' + encodeURIComponent(name), { method: 'DELETE' })
    // Verweise auch aus der ungespeicherten Bearbeitung entfernen
    for (const k of Object.keys(draft.sfx)) if (draft.sfx[k] === name) delete draft.sfx[k]
    for (const list of Object.values(draft.music)) {
      for (let i = list.length - 1; i >= 0; i--) if (list[i].file === name) list.splice(i, 1)
    }
    if (draft.background && draft.background.file === name) draft.background = null
    renderAssets()
    notify(name + ' gelöscht')
  } catch (e) {
    notify(e.message, true)
  }
}

async function saveAssets() {
  try {
    assets = await api('/assets/manifest', { method: 'PUT', body: JSON.stringify(compact(draft)) })
    draft = normalize(assets.manifest)
    renderAssets()
    notify('Gespeichert – gilt sofort')
  } catch (e) {
    notify('Nicht gespeichert: ' + e.message, true)
  }
}

document.getElementById('upload').addEventListener('click', uploadFiles)
document.getElementById('saveAssets').addEventListener('click', saveAssets)
document.getElementById('discardAssets').addEventListener('click', () => {
  draft = normalize(assets.manifest)
  renderAssets()
})
window.addEventListener('beforeunload', (e) => {
  if (assets && draft && assetsDirty()) e.preventDefault()
})

// ==================== Änderungsprotokoll ====================
const AREAS = { card_layouts: 'Kartenlayouts', cardbacks: 'Kartenrückseiten', integrity: 'Integrität', settings: 'Einstellungen', cards: 'Karten', pr0data: 'pr0data', assets: 'Assets', patchnotes: 'Patchnotes', accounts: 'Konten' }
/** Zeilen, die in Patchnotes meist nichts verloren haben (bleiben im Protokoll sichtbar) */
const NOT_FOR_NOTES = /^(Datei hochgeladen|Datei gelöscht|Patchnotes )/
let logEntries = []
const selected = new Set()

const timeText = (ms) => new Date(ms).toLocaleString('de-DE', { dateStyle: 'short', timeStyle: 'short' })

function renderLog() {
  const filter = document.getElementById('logFilter').value
  const list = logEntries.filter((e) => !filter || e.area === filter)
  const rows = list.map((e) => {
    const box = el('input', { type: 'checkbox', checked: selected.has(e.id) })
    box.addEventListener('change', () => {
      if (box.checked) selected.add(e.id)
      else selected.delete(e.id)
      renderLog()
    })
    return el('div', { className: 'entry' + (selected.has(e.id) ? ' selected' : '') },
      box,
      el('div', {},
        el('div', { className: 'head' },
          el('strong', { textContent: e.who }),
          el('span', { textContent: timeText(e.at) }),
          el('span', { className: 'area', textContent: AREAS[e.area] || e.area }),
        ),
        el('ul', {}, ...e.lines.map((l) => el('li', { textContent: l }))),
      ),
    )
  })
  document.getElementById('logList').replaceChildren(
    el('div', { className: 'group' }, ...(rows.length ? rows : [el('div', { className: 'empty', textContent: 'noch keine Änderungen' })])),
  )
  document.getElementById('logSelected').textContent = selected.size ? selected.size + ' ausgewählt' : ''
  document.getElementById('toDraft').disabled = selected.size === 0
}

async function loadLog() {
  try {
    const data = await api('/changelog', { method: 'GET' })
    logEntries = data.entries
    document.getElementById('logOff').hidden = data.persistent
    renderLog()
  } catch (e) {
    notify('Protokoll nicht ladbar: ' + e.message, true)
  }
}

/** Ausgewählte Einträge (älteste zuerst) als Punkte in den Patchnotes-Editor */
function draftFromSelection() {
  const items = logEntries
    .filter((e) => selected.has(e.id))
    .sort((a, b) => a.at - b.at)
    .flatMap((e) => e.lines)
    .filter((l) => !NOT_FOR_NOTES.test(l))
  const textarea = document.getElementById('noteItems')
  const existing = textarea.value.trim()
  textarea.value = (existing ? existing + '\n' : '') + [...new Set(items)].join('\n')
  if (!document.getElementById('noteTitle').value) document.getElementById('noteTitle').value = 'Balancing-Update'
  selected.clear()
  document.querySelector('nav button[data-tab=notes]').click()
  notify(items.length ? items.length + ' Punkte übernommen – bitte noch für Spieler formulieren' : 'Keine passenden Punkte (nur Uploads/Löschungen ausgewählt)')
}

document.getElementById('logFilter').addEventListener('change', renderLog)
document.getElementById('logReload').addEventListener('click', loadLog)
document.getElementById('toDraft').addEventListener('click', draftFromSelection)

// ==================== Patchnotes ====================
let published = []

function today() {
  const d = new Date()
  return d.getFullYear() + '-' + String(d.getMonth() + 1).padStart(2, '0') + '-' + String(d.getDate()).padStart(2, '0')
}

function renderNotes() {
  const cards = published.map((n, i) => {
    const remove = el('button', { className: 'small', textContent: 'Entfernen' })
    remove.addEventListener('click', async () => {
      if (!(await ask('„' + n.title + '“ aus den Patchnotes entfernen?', 'Entfernen', true))) return
      await saveNotes(published.filter((_, j) => j !== i), 'Entfernt')
    })
    const edit = el('button', { className: 'small', textContent: 'In den Editor', title: 'Zum Bearbeiten in den Editor laden (danach erneut veröffentlichen)' })
    edit.addEventListener('click', () => {
      document.getElementById('noteDate').value = n.date
      document.getElementById('noteTitle').value = n.title
      document.getElementById('noteItems').value = n.items.join('\n')
      editing = i
      document.getElementById('noteHint').textContent = 'ersetzt „' + n.title + '“'
      window.scrollTo(0, 0)
    })
    return el('div', { className: 'group note-card' },
      el('h3', {}, n.title, el('span', { className: 'muted', textContent: n.date }), el('span', { className: 'spacer' }), edit, remove),
      el('ul', {}, ...n.items.map((it) => el('li', { textContent: it }))),
    )
  })
  document.getElementById('notesList').replaceChildren(
    el('h2', { className: 'muted', textContent: 'Veröffentlicht (' + published.length + ')' }),
    ...(cards.length ? cards : [el('div', { className: 'group' }, el('div', { className: 'empty', textContent: 'noch nichts veröffentlicht' }))]),
  )
}

/** Index des Eintrags, der gerade im Editor bearbeitet wird (null = neuer Eintrag) */
let editing = null

async function loadNotes() {
  if (!document.getElementById('noteDate').value) document.getElementById('noteDate').value = today()
  try {
    published = await api('/patchnotes', { method: 'GET' })
    renderNotes()
  } catch (e) {
    notify('Patchnotes nicht ladbar: ' + e.message, true)
  }
}

async function saveNotes(list, done) {
  try {
    published = await api('/patchnotes', { method: 'PUT', body: JSON.stringify(list) })
    renderNotes()
    notify(done)
    return true
  } catch (e) {
    notify('Nicht gespeichert: ' + e.message, true)
    return false
  }
}

async function publish() {
  const note = {
    date: document.getElementById('noteDate').value,
    title: document.getElementById('noteTitle').value.trim(),
    items: document.getElementById('noteItems').value.split('\n').map((l) => l.trim()).filter(Boolean),
  }
  if (!note.date || !note.title || !note.items.length) return notify('Datum, Titel und ein Punkt fehlen noch', true)
  const rest = editing === null ? published : published.filter((_, j) => j !== editing)
  const list = [note, ...rest].sort((a, b) => b.date.localeCompare(a.date))
  if (await saveNotes(list, 'Veröffentlicht – in der Lobby sichtbar')) {
    editing = null
    document.getElementById('noteHint').textContent = ''
    document.getElementById('noteTitle').value = ''
    document.getElementById('noteItems').value = ''
    document.getElementById('noteDate').value = today()
  }
}

document.getElementById('publish').addEventListener('click', publish)

// ==================== Anmeldung, Benutzerbereich ====================
let meInfo = null

function button(text, onClick, cls = '') {
  const b = el('button', { textContent: text, className: cls })
  b.addEventListener('click', onClick)
  return b
}

async function toTestAdmin() {
  try {
    const { url } = await api('/handoff', { method: 'POST' })
    location.href = url
  } catch (e) {
    notify(e.message, true)
  }
}

async function logout() {
  try {
    await api('/logout', { method: 'POST' })
  } catch {
    // trotzdem zur Anmeldung
  }
  location.href = '/dev/login'
}

/** Passwort-Dialog: eigenes Passwort (mit altem) oder für ein anderes Konto (Superadmin) */
function passwordDialog(forUser) {
  const dialog = document.getElementById('pwDialog')
  document.getElementById('pwTitle').textContent = forUser ? 'Neues Passwort für ' + forUser : 'Passwort ändern'
  document.getElementById('pwOldRow').hidden = !!forUser
  document.getElementById('pwOld').value = ''
  document.getElementById('pwNew').value = ''
  dialog.dataset.user = forUser || ''
  dialog.showModal()
}
document.getElementById('pwCancel').addEventListener('click', () => document.getElementById('pwDialog').close())
document.getElementById('pwForm').addEventListener('submit', async (e) => {
  e.preventDefault()
  const dialog = document.getElementById('pwDialog')
  const user = dialog.dataset.user
  const pw = document.getElementById('pwNew').value
  try {
    if (user) {
      accountsData = await api('/accounts/' + encodeURIComponent(user), { method: 'PUT', body: JSON.stringify({ password: pw }) })
      renderAccounts()
    } else {
      await api('/me/password', { method: 'PUT', body: JSON.stringify({ old: document.getElementById('pwOld').value, new: pw }) })
    }
    dialog.close()
    notify('Passwort gespeichert')
  } catch (err) {
    notify(err.message, true)
  }
})

function renderUserBox() {
  const box = document.getElementById('userBox')
  const parts = [
    el('span', { className: 'muted' }, 'Angemeldet: ', el('strong', { textContent: meInfo.username })),
    meInfo.testadmin ? button('Test-Admin ↗', toTestAdmin) : null,
    meInfo.token_login ? null : button('Passwort', () => passwordDialog(null)),
    button('Abmelden', logout),
  ]
  box.replaceChildren(...parts.filter(Boolean))
}

async function start() {
  try {
    meInfo = await api('/me', { method: 'GET' })
  } catch {
    return
  }
  renderUserBox()
  // Reiter nur mit passendem Recht
  const allowed = (b) => !b.dataset.right || (b.dataset.right === 'superadmin' ? meInfo.superadmin : meInfo.rights.includes(b.dataset.right))
  const tabs = [...document.querySelectorAll('nav button')]
  tabs.forEach((b) => (b.hidden = !allowed(b)))
  // Zahl offener Tickets/Verdachtsfälle und laufender Spiele im Reiter zeigen und regelmäßig nachladen
  const watched = [
    ['tickets', '/tickets?status=open', 'ticketCount', (d) => d.open || 0],
    ['integrity', '/integrity?status=open', 'integrityCount', (d) => d.open || 0],
    ['games', '/games', 'gameCount', (d) => d.games.length],
  ].filter(([tab]) => allowed(document.querySelector(`nav button[data-tab=${tab}]`)))
  if (watched.length) {
    pollCounts(watched)
    setInterval(() => pollCounts(watched), COUNT_POLL_MS)
  }
  tabs.find((b) => !b.hidden)?.click()
}

/** Wie oft die Zahlen in den Reitern Tickets/Integrität/Spiele nachgeladen werden */
const COUNT_POLL_MS = 30000
/** Zuletzt gesehene Zahl je Reiter (undefined = noch nie geladen) */
const lastCounts = {}

/** Zahlen laden; wächst eine, wird der Reiter hervorgehoben, bis er geöffnet wird */
async function pollCounts(watched) {
  await Promise.all(
    watched.map(async ([tab, path, countId, count]) => {
      let open
      try {
        open = count(await api(path, { method: 'GET' }))
      } catch {
        return
      }
      document.getElementById(countId).textContent = open ? String(open) : ''
      if (lastCounts[tab] !== undefined && open > lastCounts[tab]) {
        document.querySelector(`nav button[data-tab=${tab}]`).classList.add('fresh')
      }
      lastCounts[tab] = open
    }),
  )
  // im Fenstertitel nur, was bearbeitet werden muss (laufende Spiele nicht)
  const total = Object.entries(lastCounts).reduce((a, [tab, n]) => (tab === 'games' ? a : a + n), 0)
  document.title = (total ? `(${total}) ` : '') + 'pr0arena Dev-Panel'
}

// ==================== Laufende Spiele ====================
const GAME_POLL_MS = 10000

function duration(secs) {
  const m = Math.floor(secs / 60)
  return m >= 60 ? Math.floor(m / 60) + ' h ' + (m % 60) + ' min' : m + ' min ' + (secs % 60) + ' s'
}

async function loadGames() {
  let d
  try {
    d = await api('/games', { method: 'GET' })
  } catch (e) {
    return notify('Spiele nicht ladbar: ' + e.message, true)
  }
  document.getElementById('gameCount').textContent = d.games.length ? String(d.games.length) : ''
  lastCounts.games = d.games.length
  document.getElementById('gamesInfo').textContent = d.games.length + ' laufend · Stand ' + new Date().toLocaleTimeString('de-DE')
  const end = (g, result, label) => async () => {
    const reason = await askText('Spiel ' + g.game_id + ' beenden: ' + label + '?', 'Grund (sehen die Spieler, optional)', 'z.B. Multi-Account', 'Beenden')
    if (reason === null) return
    try {
      await api('/games/' + encodeURIComponent(g.game_id) + '/end', { method: 'POST', body: JSON.stringify({ result, reason }) })
      notify('Spiel beendet')
      setTimeout(loadGames, 500)
    } catch (e) {
      notify('Nicht beendet: ' + e.message, true)
    }
  }
  const tiebreak = (g) => async () => {
    if (!(await ask('Spiel ' + g.game_id + ': laufendes Teilspiel sofort in den Tiebreaker schicken?', 'Tiebreaker'))) return
    try {
      await api('/games/' + encodeURIComponent(g.game_id) + '/tiebreak', { method: 'POST' })
      notify('Tiebreaker gestartet')
    } catch (e) {
      notify('Kein Tiebreaker: ' + e.message, true)
    }
  }
  const ids = (g) => Object.fromEntries(g.humans.map((h) => [h.name, h.user_id]))
  const player = (p, idOf) =>
    el('span', {},
      el('span', { className: 'dot' + (p.connected ? ' on' : '') , title: p.connected ? 'verbunden' : 'getrennt' }),
      p.name + (p.bot ? ' (KI' + (p.deck_owner ? ', Deck von ' + p.deck_owner : '') + ')' : ''),
      idOf[p.name] ? el('span', { className: 'muted', textContent: ' #' + idOf[p.name] }) : null,
      el('div', { className: 'muted small', textContent: p.deck_name }))
  const rows = d.games.map((g) => {
    const idOf = ids(g)
    return el('tr', {},
      el('td', {}, el('div', { textContent: g.mode }), el('div', { className: 'muted small mono', textContent: g.game_id })),
      el('td', {}, player(g.players[0], idOf)),
      el('td', {}, player(g.players[1], idOf)),
      el('td', { className: 'muted', textContent: String(g.spectators) }),
      el('td', { className: 'muted', textContent: duration(g.running_secs) }),
      el('td', {},
        smallButton('Abbrechen', 'ohne Wertung', end(g, 'abort', 'abbrechen ohne Wertung')),
        smallButton('Remis', 'Unentschieden', end(g, 'draw', 'Unentschieden')),
        smallButton('Sieg 1', 'Sieg für ' + g.players[0].name, end(g, 'win0', 'Sieg für ' + g.players[0].name)),
        smallButton('Sieg 2', 'Sieg für ' + g.players[1].name, end(g, 'win1', 'Sieg für ' + g.players[1].name)),
        smallButton('Tiebreaker', 'Teilspiel einer Serie sofort in den Tiebreaker (zum Testen)', tiebreak(g))),
    )
  })
  document.getElementById('gameList').replaceChildren(
    el('div', { className: 'group' },
      rows.length
        ? el('table', { className: 'files' },
            el('thead', {}, el('tr', {}, ...['Modus', 'Platz 1', 'Platz 2', 'Zuschauer', 'Läuft seit', ''].map((h) => el('th', { textContent: h })))),
            el('tbody', {}, ...rows))
        : el('div', { className: 'empty', textContent: 'gerade läuft kein Spiel' })),
  )
}
// Turniere: Stand und Abbrechen (Spiele laufen oben mit)
const TOURNAMENT_STATUS = { open: 'offen', draft: 'Draft', running: 'läuft', finished: 'beendet', cancelled: 'abgebrochen' }
async function loadTournaments() {
  let d
  try {
    d = await api('/tournaments', { method: 'GET' })
  } catch {
    return
  }
  const rows = d.tournaments.map((x) =>
    el('tr', {},
      el('td', {}, el('div', { textContent: x.name }), el('div', { className: 'muted small mono', textContent: x.id })),
      el('td', { className: 'muted', textContent: TOURNAMENT_STATUS[x.status] || x.status }),
      el('td', { textContent: x.players.map((p) => (p.place ? p.place + '. ' : '') + p.name + (p.out ? ' (raus)' : '') + (p.left ? ' (verlassen)' : '')).join(', ') }),
      el('td', { className: 'muted', textContent: String(x.pot) }),
      el('td', {}, ['open', 'draft', 'running'].includes(x.status)
        ? smallButton('Abbrechen', 'Turnier ohne Preise beenden; laufende Spiele ohne Wertung', async () => {
            if (!(await ask(x.name + ' abbrechen?', 'Turnier abbrechen', true))) return
            try {
              await api('/tournaments/' + encodeURIComponent(x.id) + '/cancel', { method: 'POST' })
              notify('Turnier abgebrochen')
              setTimeout(() => { loadTournaments(); loadGames() }, 500)
            } catch (e) {
              notify('Nicht abgebrochen: ' + e.message, true)
            }
          })
        : null)))
  document.getElementById('tournamentList').replaceChildren(
    el('div', { className: 'group' },
      el('h2', {}, 'Turniere'),
      rows.length
        ? el('table', { className: 'files' },
            el('thead', {}, el('tr', {}, ...['Turnier', 'Stand', 'Spieler', 'Topf', ''].map((h) => el('th', { textContent: h })))),
            el('tbody', {}, ...rows))
        : el('div', { className: 'empty', textContent: 'kein Turnier' })),
  )
}
document.getElementById('gamesReload').addEventListener('click', () => {
  loadGames()
  loadTournaments()
})
setInterval(() => {
  if (document.getElementById('games').classList.contains('on') && !document.hidden) {
    loadGames()
    loadTournaments()
  }
}, GAME_POLL_MS)

// ==================== Draft: Kartenbewertung ====================
let draftData = null

async function loadDraft() {
  try {
    draftData = await api('/draft/ratings', { method: 'GET' })
  } catch (e) {
    return notify('Draft-Bewertung nicht ladbar: ' + e.message, true)
  }
  const sel = document.getElementById('draftTier')
  const keep = sel.value
  sel.replaceChildren(el('option', { value: '', textContent: 'Alle Stufen' }),
    ...draftData.tiers.map((t) => el('option', { value: String(t.tier), textContent: 'Stufe ' + t.tier, selected: String(t.tier) === keep })))
  document.getElementById('draftTiers').replaceChildren(
    ...draftData.tiers.map((t) => el('div', {}, el('b', { textContent: 'Stufe ' + t.tier }),
      t.count + ' Karten' + (t.count ? ' · ' + t.min + '–' + t.max : ''))))
  renderDraft()
}

function renderDraft() {
  const q = document.getElementById('draftSearch').value.trim().toLowerCase()
  const tier = document.getElementById('draftTier').value
  const ownOnly = document.getElementById('draftOwnOnly').checked
  const list = draftData.cards.filter((c) =>
    (!q || c.name.toLowerCase().includes(q) || (c.set || '').includes(q)) && (!tier || String(c.tier) === tier) && (!ownOnly || c.overridden))
  // Reihenfolge wie auf den Karten
  const ORDER = ['REP', 'DIP', 'AGG', 'END', 'TAC', 'ACT']
  const rank = (k) => (ORDER.includes(k) ? ORDER.indexOf(k) : ORDER.length)
  const stats = (c) => {
    const best = Math.max(...Object.values(c.stats))
    const entries = Object.entries(c.stats).sort(([a], [b]) => rank(a) - rank(b))
    return el('td', { className: 'draft-stats' }, ...entries.flatMap(([k, v], i) =>
      [i ? ' · ' : '', el('span', { className: v === best ? 'top' : '', textContent: k + ' ' + v })]))
  }
  const rows = list.map((c) => {
    const input = numInput(c.overridden ? c.rating : '', 0, 100, 64)
    input.placeholder = String(c.auto)
    input.title = 'berechnet: ' + c.auto + ' – leer lassen = berechnet'
    input.addEventListener('change', async () => {
      const v = input.value.trim()
      const rating = v === '' ? null : Number(v)
      if (rating !== null && !(Number.isInteger(rating) && rating >= 0 && rating <= 100)) {
        notify('Bewertung: ganze Zahl von 0 bis 100', true)
        input.value = c.overridden ? String(c.rating) : ''
        return
      }
      try {
        draftData = await api('/draft/ratings/' + c.id, { method: 'PUT', body: JSON.stringify({ rating }) })
        notify(c.name + ': ' + (rating === null ? 'wieder berechnet' : 'Bewertung ' + rating))
        loadDraft()
      } catch (e) {
        notify('Nicht gespeichert: ' + e.message, true)
      }
    })
    return el('tr', { className: c.overridden ? 'own-rating' : '' },
      el('td', { className: 'draft-img' }, c.image ? el('img', { src: c.image, alt: '', loading: 'lazy', onerror: (e) => e.target.remove() }) : null),
      el('td', {}, el('div', { textContent: c.name }), el('div', { className: 'muted small', textContent: c.set || '–' })),
      stats(c),
      el('td', { className: 'muted', textContent: String(c.auto) }),
      el('td', {}, input),
      el('td', { className: 'mono', textContent: String(c.tier) }))
  })
  document.getElementById('draftList').replaceChildren(
    el('div', { className: 'group' },
      rows.length
        ? el('table', { className: 'files' },
            el('thead', {}, el('tr', {}, ...['', 'Karte', 'Werte', 'berechnet', 'Bewertung', 'Stufe'].map((h) => el('th', { textContent: h })))),
            el('tbody', {}, ...rows))
        : el('div', { className: 'empty', textContent: draftData.cards.length ? 'keine Treffer' : 'keine Karten im Pool' })),
  )
}
document.getElementById('draftSearch').addEventListener('input', () => draftData && renderDraft())
document.getElementById('draftTier').addEventListener('change', () => draftData && renderDraft())
document.getElementById('draftOwnOnly').addEventListener('change', () => draftData && renderDraft())

// ==================== Spielerliste ====================
let playersData = null
let playerSort = { key: 'last_seen', desc: true }

function renderPlayers() {
  const q = document.getElementById('playerSearch').value.trim().toLowerCase()
  const filter = document.getElementById('playerFilter').value
  // eigene Konten: auch nach Anzeige- und Anmeldenamen suchen
  const matches = (p) => [p.name, p.nick, p.login].some((n) => n && n.toLowerCase().includes(q)) || String(p.user_id) === q
  let list = playersData.filter((p) =>
    (!q || matches(p)) &&
    (filter !== 'online' || p.online) && (filter !== 'flagged' || p.flagged))
  const { key, desc } = playerSort
  list = list.slice().sort((a, b) => {
    const x = a[key] ?? ''
    const y = b[key] ?? ''
    const c = typeof x === 'number' && typeof y === 'number' ? x - y : String(x).localeCompare(String(y), 'de')
    return desc ? -c : c
  })
  document.getElementById('playersInfo').textContent = list.length + ' von ' + playersData.length + ' · ' + playersData.filter((p) => p.online).length + ' online'
  const goto = (tab, input, button, id) => () => {
    showTab(tab)
    document.getElementById(input).value = id
    document.getElementById(button).click()
  }
  const rows = list.map((p) =>
    el('tr', {},
      el('td', { className: 'mono', textContent: String(p.user_id) }),
      el('td', {},
        el('span', { className: 'dot' + (p.in_game ? ' play' : p.online ? ' on' : ''), title: p.in_game ? 'im Spiel' : p.online ? 'online' : 'offline' }),
        p.avatar ? el('img', { className: 'avatar', src: p.avatar, alt: '', title: 'eigenes Profilbild' }) : null,
        // eigene Konten: Anzeigename (sehen alle), Anmeldename nur hier
        p.own_account ? (p.nick || el('em', { className: 'muted', textContent: 'kein Anzeigename' })) : p.name,
        p.nick_locked ? el('span', { textContent: ' 🔒', title: 'Anzeigename gesperrt von ' + p.nick_locked.by + ' (' + p.nick_locked.at + ')' }) : null,
        p.own_account && p.login ? el('span', { className: 'muted small', textContent: ' · Login: ' + p.login }) : null,
        p.flagged ? el('span', { className: 'flagged', textContent: ' ⚑', title: 'markiert: ' + p.flagged }) : null,
        p.avatar_locked ? el('span', { textContent: ' 🔒', title: 'Profilbild gesperrt von ' + p.avatar_locked.by + ' (' + p.avatar_locked.at + ')' }) : null),
      el('td', { className: 'muted', textContent: p.online ? (p.in_game ? 'im Spiel' : 'online') : (p.last_seen || '–') }),
      el('td', { className: 'muted', textContent: p.last_game ? p.last_game + ' (' + p.games + ')' : '–' }),
      // Dunkle Materie nur mit Recht „Shop“ (der Server liefert sie sonst nicht)
      hasRight('cardbacks') ? el('td', { className: 'muted', textContent: String(p.coins ?? '–') }) : null,
      el('td', {},
        hasRight('cardbacks') ? smallButton('Shop', 'Besitz und Dunkle Materie', goto('cardbacks', 'cbUser', 'cbUserLoad', p.user_id)) : null,
        hasRight('integrity') ? smallButton('Integrität', 'Verknüpfte Konten', goto('integrity', 'lookupId', 'lookupLinks', p.user_id)) : null,
        p.own_account ? smallButton('Passwort', 'Neues Passwort erzeugen', () => resetPlayerPassword(p)) : null,
        p.own_account ? smallButton('Name setzen', 'Anzeigenamen festlegen, auf Wunsch gesperrt (Spieler kann ihn dann nicht ändern)', () => setPlayerNick(p)) : null,
        p.own_account && p.nick
          ? smallButton('Name zurücksetzen', 'Anzeigenamen zurücksetzen – der Spieler wählt beim nächsten Verbinden einen neuen', () => resetPlayerNick(p))
          : null,
        p.own_account && p.nick
          ? p.nick_locked
            ? smallButton('Name freigeben', 'Spieler darf seinen Anzeigenamen wieder ändern', () => lockPlayerNick(p, false))
            : smallButton('Name sperren', 'Spieler kann seinen Anzeigenamen nicht mehr ändern', () => lockPlayerNick(p, true))
          : null,
        p.avatar ? smallButton('Bild entfernen', 'Eigenes Profilbild löschen (z.B. unpassend)', () => removePlayerAvatar(p)) : null,
        smallButton('Bild setzen', 'Eigenes Bild für den Spieler hochladen – sperrt sein Profilbild', () => setPlayerAvatar(p)),
        p.avatar_locked
          ? smallButton('Bild freigeben', 'Spieler darf sein Profilbild wieder ändern', () => lockPlayerAvatar(p, false))
          : smallButton('Bild sperren', 'Spieler kann sein Profilbild nicht mehr ändern oder entfernen', () => lockPlayerAvatar(p, true)),
        smallButton('Daten (lesbar)', 'Datenauskunft als Seite (zum Verschicken oder als PDF drucken)', () => exportPlayer(p, 'html')),
        smallButton('Daten (JSON)', 'Datenauskunft maschinenlesbar (Datenübertragbarkeit)', () => exportPlayer(p, 'json')),
        meInfo?.superadmin ? smallButton('Daten löschen', 'Alle Daten des Spielers endgültig löschen (DSGVO)', () => deletePlayer(p)) : null),
    ))
  const cols = [['user_id', 'ID'], ['name', 'Name'], ['last_seen', 'Zuletzt gesehen'], ['last_game', 'Letztes Spiel'], ...(hasRight('cardbacks') ? [['coins', 'Dunkle Materie']] : []), [null, '']]
  const head = cols.map(([k, label]) => {
    const th = el('th', { textContent: label + (k && k === key ? (desc ? ' ▾' : ' ▴') : '') })
    if (k) {
      th.dataset.sort = k
      th.addEventListener('click', () => {
        playerSort = { key: k, desc: playerSort.key === k ? !playerSort.desc : k !== 'name' }
        renderPlayers()
      })
    }
    return th
  })
  document.getElementById('playerList').replaceChildren(
    el('div', { className: 'group' },
      rows.length
        ? el('table', { className: 'files' }, el('thead', {}, el('tr', {}, ...head)), el('tbody', {}, ...rows))
        : el('div', { className: 'empty', textContent: 'keine Spieler' })),
  )
}

/** Dialog: neuer Anzeigename + sperren; `null` = abgebrochen */
function askNick(p) {
  return new Promise((resolve) => {
    const input = el('input', { value: p.nick || '', maxLength: 24, autocomplete: 'off' })
    const lock = el('input', { type: 'checkbox', checked: true })
    const ok = el('button', { className: 'primary', textContent: 'Setzen' })
    const cancel = el('button', { type: 'button', textContent: 'Abbrechen' })
    const dlg = el('dialog', { className: 'ask' },
      el('form', { method: 'dialog', className: 'pwform' },
        el('p', { className: 'ask-text', textContent: 'Anzeigename für #' + p.user_id + (p.login ? ' (Login: ' + p.login + ')' : '') + '. Bisherige Spiele bekommen ihn auch.' }),
        el('label', {}, 'Anzeigename', input),
        el('label', { className: 'check' }, lock, ' sperren – der Spieler kann ihn dann nicht ändern'),
        el('div', { className: 'row-end' }, cancel, ok),
      ),
    )
    const done = (v) => {
      dlg.close()
      dlg.remove()
      resolve(v)
    }
    ok.addEventListener('click', (e) => {
      e.preventDefault()
      if (input.value.trim()) done({ nick: input.value.trim(), lock: lock.checked })
    })
    cancel.addEventListener('click', () => done(null))
    dlg.addEventListener('cancel', (e) => {
      e.preventDefault()
      done(null)
    })
    document.body.append(dlg)
    dlg.showModal()
    input.select()
  })
}

async function setPlayerNick(p) {
  const r = await askNick(p)
  if (!r) return
  try {
    await api('/players/' + p.user_id + '/nick', { method: 'PUT', body: JSON.stringify(r) })
    notify(r.lock ? 'Anzeigename gesetzt und gesperrt' : 'Anzeigename gesetzt')
    loadPlayers()
  } catch (e) {
    notify('Nicht gesetzt: ' + e.message, true)
  }
}

async function lockPlayerNick(p, locked) {
  try {
    await api('/players/' + p.user_id + '/nick-lock', { method: 'POST', body: JSON.stringify({ locked }) })
    notify(locked ? 'Anzeigename gesperrt' : 'Anzeigename freigegeben')
    loadPlayers()
  } catch (e) {
    notify('Nicht gespeichert: ' + e.message, true)
  }
}

/** Anzeigenamen zurücksetzen: Der Spieler wird (falls online) getrennt und wählt einen neuen */
async function resetPlayerNick(p) {
  if (!(await ask('Anzeigenamen „' + p.nick + '“ zurücksetzen? Der Spieler muss beim nächsten Verbinden einen neuen wählen.', 'Zurücksetzen', true))) return
  try {
    await api('/players/' + p.user_id + '/nick-reset', { method: 'POST' })
    notify('Anzeigename zurückgesetzt')
    loadPlayers()
  } catch (e) {
    notify('Nicht zurückgesetzt: ' + e.message, true)
  }
}

/** Bild für einen Spieler hochladen (sperrt sein Profilbild). Standbilder vorher wie im Spiel auf 256 × 256 zuschneiden. */
function setPlayerAvatar(p) {
  const input = el('input', { type: 'file', accept: 'image/png,image/jpeg,image/webp,image/gif' })
  input.addEventListener('change', async () => {
    const file = input.files?.[0]
    if (!file) return
    try {
      const body = file.type === 'image/gif' || file.type === 'image/webp' ? file : await squareImage(file, 256)
      const res = await api('/players/' + p.user_id + '/avatar', { method: 'PUT', body, headers: { 'Content-Type': 'application/octet-stream' } })
      notify('Profilbild gesetzt und gesperrt')
      p.avatar = res.avatar
      p.avatar_locked = { by: meInfo?.username ?? '', at: 'jetzt' }
      renderPlayers()
    } catch (e) {
      notify('Nicht gesetzt: ' + e.message, true)
    }
  })
  input.click()
}

/** Quadratisch aus der Mitte schneiden und verkleinern (PNG) */
async function squareImage(file, size) {
  const img = await createImageBitmap(file)
  const side = Math.min(img.width, img.height)
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = Math.min(size, side)
  canvas.getContext('2d').drawImage(img, (img.width - side) / 2, (img.height - side) / 2, side, side, 0, 0, canvas.width, canvas.height)
  return new Promise((resolve, reject) => canvas.toBlob((b) => (b ? resolve(b) : reject(new Error('Bild nicht lesbar'))), 'image/png'))
}

async function lockPlayerAvatar(p, locked) {
  try {
    await api('/players/' + p.user_id + '/avatar-lock', { method: 'POST', body: JSON.stringify({ locked }) })
    notify(locked ? 'Profilbild gesperrt' : 'Profilbild freigegeben')
    p.avatar_locked = locked ? { by: meInfo?.username ?? '', at: 'jetzt' } : null
    renderPlayers()
  } catch (e) {
    notify('Nicht geändert: ' + e.message, true)
  }
}

/** Alle Daten eines Spielers löschen (DSGVO). PvP-Spiele und Turniere bleiben anonymisiert für die Gegner. */
async function deletePlayer(p) {
  const text = 'Alle Daten von ' + p.name + ' (#' + p.user_id + ') endgültig löschen? Konto, Decks, Shop, Dunkle Materie, ' +
    'Booster, Profilbild, Meldungen und Spiele gegen die KI verschwinden; Spiele gegen andere und Turniere bleiben als ' +
    '„Gelöschter Spieler“. Das lässt sich nicht rückgängig machen. Tipp: vorher „Daten (JSON)“ sichern, falls nötig.'
  if (!(await askTyped(text, p.name, 'Endgültig löschen'))) return
  try {
    const r = await api('/players/' + p.user_id, { method: 'DELETE' })
    notify('Gelöscht: ' + r.decks + ' Decks, ' + r.meldungen + ' Meldungen, ' + r.spiele_geloescht + ' Spiele; ' +
      r.spiele_anonymisiert + ' Spiele und ' + r.turniere_anonymisiert + ' Turniere anonymisiert')
    loadPlayers()
  } catch (e) {
    notify('Nicht gelöscht: ' + e.message, true)
  }
}

async function removePlayerAvatar(p) {
  if (!(await ask('Profilbild von ' + p.name + ' entfernen?', 'Entfernen', true))) return
  try {
    await api('/players/' + p.user_id + '/avatar', { method: 'DELETE' })
    notify('Profilbild entfernt')
    p.avatar = null
    renderPlayers()
  } catch (e) {
    notify('Nicht entfernt: ' + e.message, true)
  }
}

// ---------- Datenauskunft (DSGVO) ----------
// Reihenfolge hier = Reihenfolge in der lesbaren Auskunft (der Server liefert die Schlüssel alphabetisch)
const EXPORT_LABELS = {
  erstellt: 'Erstellt (UTC)', user_id: 'User-ID', konto: 'Konto', online: 'Online', einstellungen: 'Einstellungen', decks: 'Decks',
  spiele: 'Spiele', shop: 'Shop und Dunkle Materie', meldungen: 'Meldungen', integritaet: 'Schutz vor Mehrfach-Accounts', id: 'ID',
  art: 'Art', name: 'Name', angelegt: 'Angelegt', passwort: 'Passwort', verknuepftes_pr0data_konto: 'Verknüpftes pr0data-Konto',
  zuerst: 'Zuerst', zuletzt: 'Zuletzt', karten_ids: 'Karten (IDs)', zeit: 'Zeit (UTC)', modus: 'Modus', ergebnis: 'Ergebnis',
  punkte: 'Punkte', gegner: 'Gegner', gegen_mensch: 'Gegen Mensch', dunkle_materie: 'Dunkle Materie', buchungen: 'Buchungen',
  besitz: 'Besitz', rueckseite_standard: 'Kartenrückseite (Standard)', rueckseite_je_deck: 'Kartenrückseite je Deck (Deck-ID)',
  hintergrund: 'Hintergrund', profilbild: 'Profilbild', zaehler: 'Zähler', nr: 'Nr.', text: 'Text', status: 'Status', antwort: 'Antwort', hinweis: 'Hinweis',
  spuren: 'Gespeicherte Spuren', markiert: 'Markiert', seit: 'Seit', grund: 'Grund', verdachtsfaelle: 'Verdachtsfälle', spiel: 'Spiel',
  at: 'Zeit (UTC)', delta: 'Änderung', reason: 'Grund', hide_hand_from_spectators: 'Karten vor Zuschauern verbergen',
}
const label = (k) => EXPORT_LABELS[k] || k
const ORDER = Object.keys(EXPORT_LABELS)
const rank = (k) => (ORDER.includes(k) ? ORDER.indexOf(k) : ORDER.length)
const ordered = (keys) => [...keys].sort((a, b) => rank(a) - rank(b))
const esc = (v) => String(v).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c])
function plain(v) {
  if (v === null || v === undefined || v === '') return '–'
  if (v === true) return 'ja'
  if (v === false) return 'nein'
  if (Array.isArray(v)) return v.length ? v.map(plain).join(', ') : '–'
  if (typeof v === 'object' && !Object.keys(v).length) return '–'
  if (typeof v === 'object') return Object.entries(v).map(([k, x]) => label(k) + ': ' + plain(x)).join('; ')
  return String(v)
}
/** JSON → HTML: Objekte als Liste, Listen von Objekten als Tabelle */
function toHtml(v) {
  if (Array.isArray(v) && v.length && v.every((x) => x && typeof x === 'object' && !Array.isArray(x))) {
    const cols = ordered(new Set(v.flatMap(Object.keys)))
    return '<table><thead><tr>' + cols.map((c) => '<th>' + esc(label(c)) + '</th>').join('') + '</tr></thead><tbody>' +
      v.map((row) => '<tr>' + cols.map((c) => '<td>' + esc(plain(row[c])) + '</td>').join('') + '</tr>').join('') + '</tbody></table>'
  }
  if (v && typeof v === 'object' && !Array.isArray(v) && Object.keys(v).length) {
    return '<dl>' + ordered(Object.keys(v)).map((k) => [k, v[k]]).map(([k, x]) => '<dt>' + esc(label(k)) + '</dt><dd>' + toHtml(x) + '</dd>').join('') + '</dl>'
  }
  return esc(plain(v))
}
function download(name, text, type) {
  const a = el('a', { href: URL.createObjectURL(new Blob([text], { type })), download: name })
  document.body.append(a)
  a.click()
  a.remove()
  setTimeout(() => URL.revokeObjectURL(a.href), 1000)
}
async function exportPlayer(p, format) {
  let d
  try {
    d = await api('/players/' + p.user_id + '/export', { method: 'GET' })
  } catch (e) {
    return notify('Datenauskunft nicht erstellt: ' + e.message, true)
  }
  const base = 'datenauskunft-' + String(p.name).replace(/[^\w.-]+/g, '_') + '-' + d.erstellt.slice(0, 10)
  if (format === 'json') return download(base + '.json', JSON.stringify(d, null, 2), 'application/json')
  const sections = ordered(Object.keys(d)).filter((k) => !['erstellt', 'user_id'].includes(k)).map((k) => [k, d[k]])
    .map(([k, v]) => '<h2>' + esc(label(k)) + '</h2>' + toHtml(v)).join('')
  const html = '<!doctype html><html lang="de"><head><meta charset="utf-8"><title>Datenauskunft ' + esc(p.name) + '</title>' +
    '<style>body{font:14px/1.5 system-ui,sans-serif;max-width:900px;margin:24px auto;padding:0 16px;color:#111}h1{font-size:1.4rem}' +
    'h2{font-size:1.1rem;margin-top:28px;border-bottom:1px solid #ccc}table{border-collapse:collapse;width:100%;font-size:13px}' +
    'th,td{border:1px solid #ddd;padding:4px 6px;text-align:left;vertical-align:top}th{background:#f3f3f3}dt{font-weight:600;margin-top:6px}' +
    'dd{margin:0 0 4px 16px}</style></head><body><h1>Datenauskunft – pr0game Arena</h1>' +
    '<p>Gespeicherte Daten zu <b>' + esc(p.name) + '</b> (User-ID ' + esc(d.user_id) + '), erstellt am ' + esc(d.erstellt) + ' UTC.</p>' +
    sections + '<p style="margin-top:32px;color:#666">Fragen: arena@kustodia.de</p></body></html>'
  download(base + '.html', html, 'text/html')
}

/** Eigenes Konto: neues Einmal-Passwort erzeugen und einmal anzeigen */
async function resetPlayerPassword(p) {
  if (!(await ask('Neues Passwort für ' + p.name + '? Das alte gilt dann nicht mehr, angemeldete Geräte werden abgemeldet.', 'Zurücksetzen', true))) return
  try {
    const r = await api('/players/' + p.user_id + '/reset-password', { method: 'POST' })
    await ask('Neues Passwort für ' + r.name + ': ' + r.password + ' – jetzt notieren, es wird nicht noch einmal angezeigt.', 'Notiert')
  } catch (e) {
    notify('Nicht zurückgesetzt: ' + e.message, true)
  }
}

// Bestenliste neu beginnen / wieder alles zählen
async function loadLeaderboardInfo() {
  try {
    renderLeaderboardInfo(await api('/leaderboard', { method: 'GET' }))
  } catch (e) {
    notify('Bestenliste nicht ladbar: ' + e.message, true)
  }
}

/** Zeile „neu beginnen / rückgängig“ (Bestenliste, Turnierverlauf); `o` = Texte und Adresse */
function renderStartOver(target, info, o) {
  const since = info.since ? new Date(info.since.at.replace(' ', 'T') + 'Z').getTime() : null
  const text = since ? o.since(timeText(since), info.counted) : o.all(info.counted)
  const render = (next) => renderStartOver(target, next, o)
  const reset = button(o.button, async () => {
    if (!(await ask(o.confirm, 'Neu beginnen', true))) return
    try {
      render(await api(o.path, { method: 'POST' }))
      notify(o.done)
    } catch (e) {
      notify('Nicht zurückgesetzt: ' + e.message, true)
    }
  }, 'danger-btn')
  const undo = since ? button(o.undo, async () => {
    try {
      render(await api(o.path, { method: 'DELETE' }))
      notify(o.undone)
    } catch (e) {
      notify('Nicht gespeichert: ' + e.message, true)
    }
  }) : null
  document.getElementById(target).replaceChildren(el('span', { className: 'muted', textContent: text }), reset, undo)
}

const LEADERBOARD_START_OVER = {
  path: '/leaderboard/reset',
  since: (time, n) => 'Bestenliste zählt seit ' + time + ' (' + n + ' Spiele)',
  all: (n) => 'Bestenliste zählt alle Spiele (' + n + ')',
  button: 'Bestenliste neu beginnen',
  confirm: 'Bestenliste neu beginnen? Alle bisherigen Spiele zählen dann nicht mehr – auch nicht für Siege und Platz im Profil. Die Spielhistorie bleibt.',
  done: 'Bestenliste neu begonnen',
  undo: 'Wieder alle Spiele zählen',
  undone: 'Bestenliste zählt wieder alle Spiele',
}

function renderLeaderboardInfo(info) {
  renderStartOver('leaderboardInfo', info, LEADERBOARD_START_OVER)
}

const TOURNAMENT_START_OVER = {
  path: '/tournament-history/reset',
  since: (time, n) => 'Turnierverlauf zeigt Turniere seit ' + time + ' (' + n + ')',
  all: (n) => 'Turnierverlauf zeigt alle Turniere (' + n + ')',
  button: 'Turnierverlauf neu beginnen',
  confirm: 'Turnierverlauf neu beginnen? Bisherige Turniere erscheinen nicht mehr im Verlauf, beendete verschwinden auch aus der Lobby. Gespeichert bleibt alles.',
  done: 'Turnierverlauf neu begonnen',
  undo: 'Wieder alle Turniere zeigen',
  undone: 'Turnierverlauf zeigt wieder alle Turniere',
}

async function loadTournamentHistoryInfo() {
  try {
    renderStartOver('tournamentHistoryInfo', await api('/tournament-history', { method: 'GET' }), TOURNAMENT_START_OVER)
  } catch (e) {
    notify('Turnierverlauf nicht ladbar: ' + e.message, true)
  }
}

async function loadPlayers() {
  try {
    playersData = (await api('/players', { method: 'GET' })).players
    renderPlayers()
  } catch (e) {
    notify('Spieler nicht ladbar: ' + e.message, true)
  }
}
document.getElementById('playersReload').addEventListener('click', loadPlayers)
document.getElementById('playerSearch').addEventListener('input', () => playersData && renderPlayers())
document.getElementById('playerFilter').addEventListener('change', () => playersData && renderPlayers())

// ==================== Tickets ====================
const TICKET_CATS = { bug: 'Fehler', player: 'Spieler gemeldet', other: 'Sonstiges' }
const TICKET_STATUS = { open: 'Offen', in_progress: 'In Arbeit', closed: 'Erledigt' }
let ticketsData = null

function renderTickets() {
  document.getElementById('ticketsOff').hidden = ticketsData.persistent
  document.getElementById('ticketCount').textContent = ticketsData.open ? String(ticketsData.open) : ''
  const cat = document.getElementById('ticketCategory').value
  const list = ticketsData.tickets.filter((t) => !cat || t.category === cat)
  const rows = list.map((t) => {
    const status = el('select', {}, ...Object.entries(TICKET_STATUS).map(([v, l]) => el('option', { value: v, textContent: l, selected: v === t.status })))
    const note = el('textarea', { value: t.note, placeholder: 'Interne Notiz (nur Admins)', rows: 1, maxLength: 2000 })
    const reply = el('textarea', { value: t.reply || '', placeholder: 'Antwort an den Spieler / Grund fürs Schließen (sieht der Spieler)', rows: 1, maxLength: 2000 })
    const save = button('Speichern', async () => {
      try {
        await api('/tickets/' + t.id, { method: 'PUT', body: JSON.stringify({ status: status.value, note: note.value, reply: reply.value }) })
        notify('Ticket #' + t.id + ' gespeichert')
        loadTickets()
      } catch (e) {
        notify('Nicht gespeichert: ' + e.message, true)
      }
    }, 'primary')
    const ctx = [
      t.reported_player && 'gemeldeter Spieler: ' + t.reported_player,
      t.game_id && 'Spiel ' + t.game_id,
      t.screen && 'Ansicht: ' + t.screen,
      t.updated_by && 'zuletzt: ' + t.updated_by + ' (' + t.updated_at + ')',
    ].filter(Boolean)
    return el('div', { className: 'ticket status-' + t.status },
      el('div', { className: 'head' },
        el('strong', { textContent: '#' + t.id }),
        el('span', { className: 'area cat-' + t.category, textContent: TICKET_CATS[t.category] || t.category }),
        el('span', { textContent: t.user_name + ' (' + t.user_id + ')' }),
        el('span', { textContent: t.created_at + ' UTC' }),
      ),
      el('div', { className: 'text', textContent: t.text }),
      t.images?.length ? el('div', { className: 'ticket-shots' }, ...t.images.map(ticketImage)) : null,
      ctx.length ? el('div', { className: 'ctx', textContent: ctx.join(' · ') }) : null,
      t.user_agent ? el('div', { className: 'ctx', textContent: t.user_agent, title: 'Browser' }) : null,
      el('div', { className: 'edit' }, status, note, reply, save),
    )
  })
  document.getElementById('ticketList').replaceChildren(
    el('div', { className: 'group' }, ...(rows.length ? rows : [el('div', { className: 'empty', textContent: 'keine Tickets' })])),
  )
}

/** Screenshot einer Meldung: mit Anmeldung laden (ein <img src> schickt den X-Admin-Kopf nicht), Klick öffnet groß */
function ticketImage(name) {
  const img = el('img', { alt: 'Screenshot', title: 'Screenshot – klicken zum Vergrößern' })
  fetch(location.origin + '/dev/api/tickets/images/' + encodeURIComponent(name), { headers: { 'X-Admin': '1' } })
    .then((r) => (r.ok ? r.blob() : Promise.reject(new Error(String(r.status)))))
    .then((b) => {
      const url = URL.createObjectURL(b)
      img.src = url
      img.addEventListener('click', () => window.open(url, '_blank'))
    })
    .catch(() => (img.alt = 'Screenshot nicht ladbar'))
  return img
}

async function loadTickets() {
  const status = document.getElementById('ticketFilter').value
  try {
    ticketsData = await api('/tickets' + (status ? '?status=' + status : ''), { method: 'GET' })
    renderTickets()
  } catch (e) {
    notify('Tickets nicht ladbar: ' + e.message, true)
  }
}
document.getElementById('ticketFilter').addEventListener('change', loadTickets)
document.getElementById('ticketCategory').addEventListener('change', () => ticketsData && renderTickets())
document.getElementById('ticketsReload').addEventListener('click', loadTickets)

// ==================== Integrität ====================
const SUSPICION_KINDS = {
  same_ip: 'PvP gleiche IP',
  same_device: 'PvP gleiches Gerät',
  spectator_link: 'Zuschauer verknüpft',
  early_end: 'Frühe Aufgabe',
  repeated_pair: 'Oft dasselbe Paar',
}
const SUSPICION_STATUS = { open: 'offen', confirmed: 'bestätigt', dismissed: 'harmlos' }
let integrityData = null

async function flagUser(userId, name, reason) {
  if (!reason.trim()) return notify('Bitte einen Grund angeben', true)
  try {
    await api('/integrity/flags', { method: 'POST', body: JSON.stringify({ user_id: userId, user_name: name || null, reason }) })
    notify((name || '#' + userId) + ' markiert')
    loadIntegrity()
  } catch (e) {
    notify('Nicht markiert: ' + e.message, true)
  }
}

function renderIntegrity() {
  const d = integrityData
  document.getElementById('integrityOff').hidden = d.persistent
  document.getElementById('retention').textContent = d.retention_days
  document.getElementById('integrityCount').textContent = d.open ? String(d.open) : ''
  const flagged = new Set(d.flags.map((f) => f.user_id))

  const rows = d.suspicions.map((s) => {
    const kind = SUSPICION_KINDS[s.kind] || s.kind
    const reason = el('input', { placeholder: 'Grund fürs Markieren', value: kind + ' (Fall #' + s.id + ')', maxLength: 500 })
    const flagBtn = (id, name) =>
      flagged.has(id)
        ? el('span', { className: 'area', textContent: name + ' markiert' })
        : button(name + ' markieren', () => flagUser(id, name, reason.value))
    const review = (status, label) =>
      button(label, async () => {
        try {
          await api('/integrity/suspicions/' + s.id, { method: 'PUT', body: JSON.stringify({ status }) })
          loadIntegrity()
        } catch (e) {
          notify('Nicht gespeichert: ' + e.message, true)
        }
      })
    return el('div', { className: 'ticket suspicion status-' + (s.status === 'open' ? 'open' : 'closed') },
      el('div', { className: 'head' },
        el('strong', { textContent: '#' + s.id }),
        el('span', { className: 'area cat-player', textContent: kind }),
        el('span', { textContent: s.name_a + ' (' + s.user_a + ') · ' + s.name_b + ' (' + s.user_b + ')' }),
        el('span', { textContent: s.created_at + ' UTC' }),
        el('span', { textContent: SUSPICION_STATUS[s.status] + (s.reviewed_by ? ' von ' + s.reviewed_by : '') }),
      ),
      el('div', { className: 'text', textContent: s.detail }),
      s.game_id.startsWith('tag-') ? null : el('div', { className: 'ctx', textContent: 'Spiel ' + s.game_id }),
      el('div', { className: 'edit' }, reason, flagBtn(s.user_a, s.name_a), flagBtn(s.user_b, s.name_b),
        s.status !== 'confirmed' ? review('confirmed', 'Bestätigt') : null,
        s.status !== 'dismissed' ? review('dismissed', 'Harmlos') : null,
        s.status !== 'open' ? review('open', 'Wieder öffnen') : null),
    )
  })
  document.getElementById('suspicionList').replaceChildren(
    el('div', { className: 'group' }, ...(rows.length ? rows : [el('div', { className: 'empty', textContent: 'keine Verdachtsfälle' })])),
  )

  const flags = d.flags.map((f) =>
    el('div', { className: 'row flag' },
      el('span', { className: 'label', textContent: f.user_name + ' (' + f.user_id + ')' }),
      el('span', { className: 'muted', textContent: f.reason + ' – ' + f.flagged_by + ', ' + f.flagged_at }),
      button('Markierung entfernen', async () => {
        if (!(await ask('Markierung von ' + f.user_name + ' entfernen?', 'Entfernen', true))) return
        try {
          await api('/integrity/flags/' + f.user_id, { method: 'DELETE' })
          notify('Markierung entfernt')
          loadIntegrity()
        } catch (e) {
          notify('Nicht entfernt: ' + e.message, true)
        }
      }),
    ),
  )
  document.getElementById('flagList').replaceChildren(
    el('div', { className: 'group' }, el('h2', { textContent: 'Markierte Konten (' + flags.length + ')' }),
      ...(flags.length ? flags : [el('div', { className: 'empty', textContent: 'keine' })])),
  )
}

async function loadIntegrity() {
  const status = document.getElementById('suspicionFilter').value
  try {
    integrityData = await api('/integrity' + (status ? '?status=' + status : ''), { method: 'GET' })
    renderIntegrity()
  } catch (e) {
    notify('Integritätsdaten nicht ladbar: ' + e.message, true)
  }
}
document.getElementById('suspicionFilter').addEventListener('change', loadIntegrity)
document.getElementById('integrityReload').addEventListener('click', loadIntegrity)
document.getElementById('lookupLinks').addEventListener('click', async () => {
  const id = Number(document.getElementById('lookupId').value)
  if (!id) return notify('Bitte eine User-ID eingeben', true)
  try {
    const r = await api('/integrity/links/' + id, { method: 'GET' })
    const lines = r.links.map((l) =>
      el('div', { className: 'row' },
        el('span', { className: 'label', textContent: l.user_name + ' (' + l.user_id + ')' }),
        el('span', { className: 'muted', textContent: 'teilt ' + l.shared.map((k) => (k === 'ip' ? 'IP' : 'Gerät')).join(' + ') + ', zuletzt ' + l.last_seen }),
      ),
    )
    document.getElementById('linkResult').replaceChildren(
      el('div', { className: 'empty', textContent: (r.name || '#' + id) + ': ' + (lines.length ? lines.length + ' verknüpfte Konten' : 'keine verknüpften Konten') }),
      ...lines,
    )
  } catch (e) {
    notify('Nicht ladbar: ' + e.message, true)
  }
})
document.getElementById('flagUser').addEventListener('click', () => {
  const id = Number(document.getElementById('lookupId').value)
  if (!id) return notify('Bitte eine User-ID eingeben', true)
  flagUser(id, null, document.getElementById('flagReason').value)
})

// ==================== Shop (Kartenrückseiten, Hintergründe) & Münzen ====================
const CB_KINDS = { default: 'Standard', shop: 'Shop', milestone: 'Meilenstein', manual: 'von Hand' }
/** Kategorien des Shops (`kind` im Katalog; fehlt = Rückseite) */
const SHOP_CATEGORIES = { card_back: 'Kartenrückseiten', background: 'Hintergründe', emote: 'Emotes' }
const itemKind = (d) => d.kind || 'card_back'
let shopCategory = 'card_back'

const CB_METRICS = { games: 'Spiele', wins: 'Siege', win_streak: 'Siegesserie', top_rank: 'Platz 1 der Bestenliste (PvP)' }
const CB_STATS = {
  games: 'Spiele', wins: 'Siege', pvp_games: 'PvP-Spiele', pvp_wins: 'PvP-Siege', streak: 'aktuelle Serie', best_streak: 'beste Serie',
  pvp_streak: 'aktuelle PvP-Serie', best_pvp_streak: 'beste PvP-Serie', top_rank: 'war Platz 1',
}
let cbData = null

function numInput(value, min, max, width = 80) {
  const i = el('input', { type: 'number', min, max, value: String(value) })
  i.style.width = width + 'px'
  return i
}

function labeled(text, input) {
  return el('label', {}, text, input)
}

function renderCoinRules() {
  const r = cbData.coin_rules
  const perGame = numInput(r.per_game, 0, 10000)
  const perWin = numInput(r.per_win, 0, 10000)
  const minRounds = numInput(r.min_rounds, 0, 100)
  const cap = numInput(r.daily_cap, 0, 1000000, 100)
  const bots = el('input', { type: 'checkbox', checked: r.bot_games })
  const save = button('Speichern', async () => {
    const next = {
      per_game: Number(perGame.value), per_win: Number(perWin.value), min_rounds: Number(minRounds.value),
      daily_cap: Number(cap.value), bot_games: bots.checked,
    }
    try {
      await api('/cardbacks/rules', { method: 'PUT', body: JSON.stringify(next) })
      cbData.coin_rules = next
      notify('Regeln für Dunkle Materie gespeichert')
    } catch (e) {
      notify('Nicht gespeichert: ' + e.message, true)
    }
  }, 'primary')
  document.getElementById('coinRules').replaceChildren(
    labeled('pro Spiel', perGame), labeled('+ pro Sieg', perWin), labeled('ab Runde', minRounds),
    labeled('Tageslimit (0 = keins)', cap), labeled('auch gegen KI', bots), save,
  )
}

function renderEmoteSlots() {
  const count = numInput(cbData.emote_slots, 1, 24)
  const save = button('Speichern', async () => {
    try {
      await api('/cardbacks/emote-slots', { method: 'PUT', body: JSON.stringify({ count: Number(count.value) }) })
      cbData.emote_slots = Number(count.value)
      notify('Emote-Plätze gespeichert')
    } catch (e) {
      notify('Nicht gespeichert: ' + e.message, true)
    }
  }, 'primary')
  document.getElementById('emoteSlots').replaceChildren(labeled('Plätze', count), save)
}

function select(options, value) {
  const s = el('select')
  for (const [v, label] of Object.entries(options)) s.append(el('option', { value: v, textContent: label, selected: v === value }))
  return s
}

function catalogRow(def, isNew = false) {
  const u = def.unlock
  const img = el('img', { className: 'cb-thumb', src: def.image, alt: '' })
  img.addEventListener('error', () => (img.style.visibility = 'hidden'))
  img.addEventListener('load', () => (img.style.visibility = 'visible'))
  const name = el('input', { value: def.name, maxLength: 40, placeholder: 'Name' })
  const newId = isNew ? el('input', { value: def.id, maxLength: 40, placeholder: 'ID (aus dem Namen)' }) : null
  const bg = itemKind(def) === 'background'
  const emote = itemKind(def) === 'emote'
  if (bg) img.classList.add('cb-wide')
  if (emote) img.classList.add('cb-square')
  // eingebaute Bilder sind Rückseiten (2:3) – für Hintergründe und Emotes nur hochgeladene
  const choices = cbData.images.filter((i) => !(bg || emote) || !i.startsWith('/cardbacks/'))
  const images = Object.fromEntries([...new Set([def.image, ...choices])].filter(Boolean).map((i) => [i, i.replace(/^.*\//, '')]))
  const image = select(images, def.image)
  image.addEventListener('change', () => (img.src = image.value))
  // Hintergründe haben keinen Standard: ohne Wahl gilt der aus „Assets“
  const kind = select(bg ? Object.fromEntries(Object.entries(CB_KINDS).filter(([k]) => k !== 'default')) : CB_KINDS, u.kind)
  const dim = numInput(def.dim ?? 50, 0, 90, 70)
  const price = numInput(u.price ?? 300, 1, 1000000)
  const metric = select(CB_METRICS, u.metric ?? 'games')
  const mode = el('input', { value: u.mode ?? '', placeholder: 'alle Modi', maxLength: 40 })
  mode.setAttribute('list', 'cbModes') // `list` ist als Eigenschaft nur lesbar
  mode.style.width = '110px'
  const pvp = el('input', { type: 'checkbox', checked: !!u.pvp_only })
  const count = numInput(u.count ?? 10, 1, 1000000)
  const active = el('input', { type: 'checkbox', checked: def.active })
  const order = numInput(def.order, -100000, 100000, 70)
  const shopBox = el('span', { className: 'cb-extra' }, labeled('Preis', price))
  const msBox = el('span', { className: 'cb-extra' }, metric, labeled('Anzahl', count), labeled('Modus', mode), labeled('nur PvP', pvp))
  const sync = () => {
    shopBox.hidden = kind.value !== 'shop'
    msBox.hidden = kind.value !== 'milestone'
    const top = metric.value === 'top_rank'
    count.parentElement.hidden = top
    mode.parentElement.hidden = top
    pvp.parentElement.hidden = top
  }
  kind.addEventListener('change', sync)
  metric.addEventListener('change', sync)
  sync()

  const collect = () => {
    let unlock = { kind: kind.value }
    if (kind.value === 'shop') unlock.price = Number(price.value)
    if (kind.value === 'milestone') {
      unlock = { kind: 'milestone', metric: metric.value, count: metric.value === 'top_rank' ? 1 : Number(count.value), pvp_only: pvp.checked }
      if (mode.value.trim() && metric.value !== 'top_rank') unlock.mode = mode.value.trim()
    }
    const id = isNew ? newId.value.trim() || freeId(name.value) : def.id
    return {
      id, kind: itemKind(def), name: name.value.trim(), image: image.value, unlock,
      active: active.checked, order: Number(order.value), dim: bg ? Number(dim.value) : (def.dim ?? 50),
    }
  }
  const save = button(isNew ? 'Anlegen' : 'Speichern', async () => {
    const item = collect()
    if (isNew && cbData.catalog.some((d) => d.id === item.id)) return notify('Die ID gibt es schon', true)
    try {
      await api('/cardbacks/catalog/' + encodeURIComponent(item.id), { method: 'PUT', body: JSON.stringify(item) })
      notify(item.name + ' gespeichert')
      loadCardBacks()
    } catch (e) {
      notify('Nicht gespeichert: ' + e.message, true)
    }
  }, 'primary')
  const del = isNew
    ? button('Verwerfen', () => renderCatalog())
    : button('Löschen', async () => {
      if (!(await ask(SHOP_CATEGORIES[itemKind(def)] + ': „' + def.name + '“ löschen? Spieler, die sie besitzen, verlieren sie (im Katalog ausblenden behält den Besitz).', 'Löschen', true))) return
      try {
        await api('/cardbacks/catalog/' + encodeURIComponent(def.id), { method: 'DELETE' })
        notify(def.id + ' gelöscht')
        loadCardBacks()
      } catch (e) {
        notify('Nicht gelöscht: ' + e.message, true)
      }
    })
  return el('div', { className: 'row cb-row' + (def.active ? '' : ' cb-off') + (isNew ? ' cb-new' : '') },
    img, isNew ? newId : el('code', { textContent: def.id }), name, image, kind, shopBox, msBox,
    bg ? labeled('Abdunkeln %', dim) : null,
    labeled('aktiv', active), labeled('Reihenfolge', order), save, del)
}

function renderCatalog(extra = null) {
  document.querySelectorAll('#shopCategories button[data-kind]').forEach((b) => b.classList.toggle('on', b.dataset.kind === shopCategory))
  const rows = cbData.catalog.filter((d) => itemKind(d) === shopCategory).map((d) => catalogRow(d))
  if (!rows.length && !extra) rows.push(el('div', { className: 'empty', textContent: 'noch nichts in dieser Kategorie' }))
  const fresh = extra ? catalogRow(extra, true) : null
  const modes = el('datalist', { id: 'cbModes' }, ...cbData.modes.map((m) => el('option', { value: m })))
  document.getElementById('cbCatalog').replaceChildren(modes, ...(fresh ? [fresh] : []), ...rows)
  if (fresh) {
    fresh.scrollIntoView({ block: 'center' })
    fresh.querySelector('input[placeholder="Name"]').focus()
  }
}

function hasRight(right) {
  return !!meInfo && (meInfo.superadmin || meInfo.rights.includes(right))
}

/** Freie ID aus einem Namen (a–z, 0–9, _), notfalls mit Zähler */
function freeId(name) {
  const base = (name.toLowerCase().replace(/ä/g, 'ae').replace(/ö/g, 'oe').replace(/ü/g, 'ue').replace(/ß/g, 'ss')
    .replace(/[^a-z0-9]+/g, '_').replace(/^_+|_+$/g, '').slice(0, 34)) || 'artikel'
  const taken = new Set(cbData.catalog.map((d) => d.id))
  let id = base
  for (let i = 2; taken.has(id); i++) id = base + '_' + i
  return id
}

/** Neue Zeile oben im Katalog; `image` vorgewählt, sonst das zuletzt hochgeladene Bild */
async function newShopItem(image = null, kind = null) {
  if (image) {
    // aus „Assets“: zum Shop wechseln und Katalog laden
    showTab('cardbacks', false)
    showShopSection('catalog')
    await loadCardBacks()
    shopCategory = kind
  }
  // Shop nicht geladen (Fehler wurde schon gemeldet)
  if (!cbData) return
  const uploaded = cbData.images.filter((i) => i.startsWith('/live/files/'))
  const choices = shopCategory === 'card_back' ? cbData.images : uploaded
  const pick = image || uploaded[uploaded.length - 1] || choices[0] || ''
  renderCatalog({ id: '', kind: shopCategory, name: '', image: pick, unlock: { kind: 'manual' }, active: true, order: 1000, dim: 50 })
}

async function loadCardBacks() {
  try {
    cbData = await api('/cardbacks', { method: 'GET' })
    renderCoinRules()
    renderEmoteSlots()
    renderCatalog()
  } catch (e) {
    notify('Shop nicht ladbar: ' + e.message, true)
  }
  loadBoosters()
}

// Unterreiter des Shops; gewählter bleibt im Browser gemerkt
const SHOP_SECTIONS = [['catalog', 'Katalog'], ['boosters', 'Booster'], ['rules', 'Regeln'], ['players', 'Spieler']]
let shopSection = (() => {
  try {
    return localStorage.getItem('devShopSection') || 'catalog'
  } catch {
    return 'catalog'
  }
})()

function showShopSection(id) {
  shopSection = id
  try {
    localStorage.setItem('devShopSection', id)
  } catch {
    // ohne Speicher: nur für diese Sitzung
  }
  document.querySelectorAll('#cardbacks [data-shop]').forEach((g) => (g.hidden = g.dataset.shop !== id))
  document.getElementById('shopSections').replaceChildren(
    ...SHOP_SECTIONS.map(([key, label]) => {
      const b = el('button', { className: key === id ? 'on' : '', textContent: label, role: 'tab' })
      b.setAttribute('aria-selected', String(key === id))
      b.addEventListener('click', () => showShopSection(key))
      return b
    }),
  )
}
showShopSection(shopSection)

// Booster-Packs
let bData = null
const RARITY_NAMES = {
  common: 'Common', common_holo: 'Common Holo', semi_rare: 'Semi Rare', semi_rare_holo: 'Semi Rare Holo',
  rainbow_rare: 'Rainbow Rare', rainbow_rare_holo: 'Rainbow Rare Holo', artwork: 'Artwork', artwork_holo: 'Artwork Holo',
  gold: 'Gold', common_animated: 'Common animiert', semi_rare_animated: 'Semi Rare animiert',
  rainbow_rare_animated: 'Rainbow Rare animiert', tagteam_common_animated: 'Tagteam Common animiert',
  tagteam_rainbow_rare_animated: 'Tagteam Rainbow Rare animiert',
}

async function loadBoosters() {
  try {
    bData = await api('/boosters', { method: 'GET' })
  } catch (e) {
    return notify('Booster nicht ladbar: ' + e.message, true)
  }
  renderBoosters()
}

function renderBoosters(fresh = null) {
  const note = []
  if (!bData.enabled) note.push('Funktion „Booster-Packs“ ist aus (Einstellungen → Funktionen) – Spieler sehen nichts davon.')
  if (!bData.repo) note.push('Kein Karten-Repo (CARDS_DIR) – Packs lassen sich nicht öffnen.')
  const noteEl = document.getElementById('boosterNote')
  noteEl.textContent = note.join(' ')
  noteEl.hidden = !note.length
  renderUpgradeRules()
  renderOdds()
  const rows = bData.packs.map((p) => boosterRow(p))
  if (fresh) rows.unshift(boosterRow(fresh, true))
  if (!rows.length) rows.push(el('div', { className: 'empty', textContent: 'noch keine Packs' }))
  document.getElementById('boosterList').replaceChildren(...rows)
}

/** Eingabe der Gewichte je Seltenheit mit Anteil in %; seltene Sonderversionen eingeklappt (offen, wenn eine ein Gewicht hat) */
function weightEditor(values) {
  const inputs = bData.rarities.map((r) => {
    const i = numInput(values[r] ?? 0, 0, 1000000, 70)
    i.dataset.rarity = r
    return i
  })
  const share = inputs.map(() => el('span', { className: 'muted small' }))
  const updateShares = () => {
    const t = inputs.reduce((sum, i) => sum + Number(i.value), 0)
    share.forEach((s, k) => (s.textContent = t && Number(inputs[k].value) ? ((Number(inputs[k].value) / t) * 100).toFixed(1) + ' %' : ''))
  }
  inputs.forEach((i) => i.addEventListener('input', updateShares))
  updateShares()
  const cell = (i) => el('label', {}, RARITY_NAMES[i.dataset.rarity] || i.dataset.rarity, i, share[inputs.indexOf(i)])
  const main = inputs.filter((i) => bData.chain.includes(i.dataset.rarity))
  const extra = inputs.filter((i) => !bData.chain.includes(i.dataset.rarity))
  const extraBox = el('details', { className: 'booster-extra' },
    el('summary', { textContent: 'weitere Versionen (Gold, Artwork Holo, animiert …)' }),
    el('div', { className: 'booster-grid' }, ...extra.map(cell)))
  extraBox.open = extra.some((i) => Number(i.value) > 0)
  return {
    nodes: [el('div', { className: 'booster-grid' }, ...main.map(cell)), extraBox],
    value: () => Object.fromEntries(inputs.filter((i) => Number(i.value) > 0).map((i) => [i.dataset.rarity, Number(i.value)])),
  }
}

/** Gemeinsame Chancen aller Packs ohne eigene */
function renderOdds() {
  const editor = weightEditor(bData.odds.weights)
  const save = button('Speichern', async () => {
    try {
      bData.odds = (await api('/boosters/odds', { method: 'PUT', body: JSON.stringify({ weights: editor.value() }) })).odds
      notify('Chancen gespeichert')
      renderBoosters()
    } catch (e) {
      notify('Nicht gespeichert: ' + e.message, true)
    }
  }, 'primary')
  const own = bData.packs.filter((p) => p.own_odds).map((p) => p.name)
  document.getElementById('boosterOdds').replaceChildren(
    ...editor.nodes,
    el('div', { className: 'newacc' },
      own.length ? el('span', { className: 'muted small', textContent: 'eigene Chancen: ' + own.join(', ') }) : '',
      el('span', { className: 'spacer' }), save),
  )
}

function boosterRow(def, isNew = false) {
  const name = el('input', { value: def.name, maxLength: 60, placeholder: 'Name' })
  const newId = isNew ? el('input', { value: def.id, maxLength: 40, placeholder: 'ID (aus dem Namen)' }) : null
  const uploaded = (cbData?.images || []).filter((i) => i.startsWith('/live/files/'))
  const images = Object.fromEntries([['', '– gezeichnet –'], ...[...new Set([def.image, ...uploaded])].filter(Boolean).map((i) => [i, i.replace(/^.*\//, '')])])
  const image = select(images, def.image)
  const price = numInput(def.price, 0, 1000000)
  const cards = numInput(def.cards, 1, 15, 60)
  const lastMin = select(Object.fromEntries(bData.rarities.map((r) => [r, RARITY_NAMES[r] || r])), def.last_min)
  const active = el('input', { type: 'checkbox', checked: def.active })
  const order = numInput(def.order, -100000, 100000, 70)
  const sets = bData.sets.map((s) => {
    const box = el('input', { type: 'checkbox', checked: def.sets.includes(s) })
    box.dataset.set = s
    return box
  })
  // eigene Chancen: Gewichte des Packs, sonst gelten die gemeinsamen (Vorlage beim Einschalten)
  const ownOdds = el('input', { type: 'checkbox', checked: !!def.own_odds })
  const weights = weightEditor(def.own_odds ? def.weights : bData.odds.weights)
  const weightBox = el('div', {}, ...weights.nodes)
  const sharedNote = el('p', { className: 'muted small booster-shared', textContent: 'nutzt die gemeinsamen Chancen (oben)' })
  const showOdds = () => {
    weightBox.hidden = !ownOdds.checked
    sharedNote.hidden = ownOdds.checked
  }
  ownOdds.addEventListener('change', showOdds)
  showOdds()
  const collect = () => ({
    id: isNew ? newId.value.trim() || freeBoosterId(name.value) : def.id,
    name: name.value.trim(),
    image: image.value,
    price: Number(price.value),
    cards: Number(cards.value),
    sets: sets.filter((b) => b.checked).map((b) => b.dataset.set),
    own_odds: ownOdds.checked,
    weights: ownOdds.checked ? weights.value() : def.weights,
    last_min: lastMin.value,
    active: active.checked,
    order: Number(order.value),
  })
  const save = button('Speichern', async () => {
    const next = collect()
    try {
      bData.packs = (await api('/boosters/packs/' + encodeURIComponent(next.id), { method: 'PUT', body: JSON.stringify(next) })).packs
      notify('Pack gespeichert')
      renderBoosters()
    } catch (e) {
      notify('Nicht gespeichert: ' + e.message, true)
    }
  }, 'primary')
  const del = isNew ? button('Verwerfen', () => renderBoosters()) : button('Löschen', async () => {
    if (!(await ask('Pack „' + def.name + '“ löschen? Ungeöffnete Packs der Spieler verfallen.', 'Löschen', true))) return
    try {
      bData.packs = (await api('/boosters/packs/' + encodeURIComponent(def.id), { method: 'DELETE' })).packs
      notify('Pack gelöscht')
      renderBoosters()
    } catch (e) {
      notify('Nicht gelöscht: ' + e.message, true)
    }
  })
  // eingeklappt: eine Zeile mit dem Wichtigsten
  const box = el('details', { className: 'group booster' },
    el('summary', {},
      el('strong', { textContent: def.name || 'Neues Pack' }),
      el('span', { className: 'muted', textContent: def.price + ' Dunkle Materie · ' + def.cards + ' Karten · ' + (def.sets.length ? def.sets.join(', ') : 'alle Sets') }),
      el('span', { className: 'tag' + (def.active ? ' on' : ''), textContent: def.active ? 'aktiv' : 'aus' }),
      def.own_odds ? el('span', { className: 'tag', textContent: 'eigene Chancen' }) : '',
      el('span', { className: 'mono muted id', textContent: def.id })),
    el('div', { className: 'booster-grid' },
      ...(isNew ? [labeled('ID', newId)] : []),
      labeled('Name', name), labeled('Bild', image), labeled('Preis', price), labeled('Karten pro Pack', cards),
      labeled('letzte Karte ab', lastMin), labeled('Reihenfolge', order), labeled('aktiv', active), labeled('eigene Chancen', ownOdds)),
    el('div', { className: 'booster-sets' }, el('span', { textContent: 'Sets (keins = alle):' }), ...sets.map((b) => labeled(b.dataset.set, b))),
    sharedNote,
    weightBox,
    el('div', { className: 'newacc' }, save, del),
  )
  box.open = isNew
  return box
}

/** Kopien je Aufwertungsschritt (von → nach) */
function renderUpgradeRules() {
  const chain = bData.chain
  const inputs = chain.slice(0, -1).map((from) => {
    const i = numInput(bData.upgrade.costs[from] ?? 3, 2, 50, 60)
    i.dataset.from = from
    return i
  })
  const save = button('Speichern', async () => {
    const costs = Object.fromEntries(inputs.map((i) => [i.dataset.from, Number(i.value)]))
    try {
      bData.upgrade = (await api('/boosters/upgrade', { method: 'PUT', body: JSON.stringify({ costs }) })).upgrade
      notify('Aufwertung gespeichert')
    } catch (e) {
      notify('Nicht gespeichert: ' + e.message, true)
    }
  }, 'primary')
  document.getElementById('boosterUpgrade').replaceChildren(
    el('div', { className: 'booster-grid' },
      ...inputs.map((i, k) => el('label', {}, (RARITY_NAMES[chain[k]] || chain[k]) + ' → ' + (RARITY_NAMES[chain[k + 1]] || chain[k + 1]), i))),
    el('div', { className: 'newacc' }, save),
  )
}

/** Freie Pack-ID aus einem Namen */
function freeBoosterId(name) {
  const base = (name.toLowerCase().replace(/ä/g, 'ae').replace(/ö/g, 'oe').replace(/ü/g, 'ue').replace(/ß/g, 'ss')
    .replace(/[^a-z0-9]+/g, '_').replace(/^_+|_+$/g, '').slice(0, 34)) || 'pack'
  const taken = new Set(bData.packs.map((p) => p.id))
  let id = base
  for (let i = 2; taken.has(id); i++) id = base + '_' + i
  return id
}

document.getElementById('boosterNew').addEventListener('click', () => {
  if (!bData) return
  renderBoosters({ id: '', name: '', image: '', price: 50, cards: 5, sets: [], weights: { ...bData.odds.weights }, own_odds: false, last_min: 'common_holo', active: false, order: 100 })
})

document.getElementById('cbNew').addEventListener('click', () => cbData && newShopItem())
document.querySelectorAll('#shopCategories button[data-kind]').forEach((b) =>
  b.addEventListener('click', () => {
    shopCategory = b.dataset.kind
    if (cbData) renderCatalog()
  }),
)

function statLabel(key) {
  const [base, mode] = key.split(':')
  return (CB_STATS[base] || base) + (mode ? ' (' + mode + ')' : '')
}

async function loadCardBackPlayer() {
  showShopSection('players')
  const id = Number(document.getElementById('cbUser').value)
  if (!id) return notify('Bitte eine User-ID eingeben', true)
  const box = document.getElementById('cbPlayer')
  let p
  try {
    p = await api('/cardbacks/players/' + id, { method: 'GET' })
  } catch (e) {
    return notify('Nicht ladbar: ' + e.message, true)
  }
  const names = Object.fromEntries((cbData?.catalog || []).map((d) => [d.id, d.name]))
  const kinds = Object.fromEntries((cbData?.catalog || []).map((d) => [d.id, itemKind(d)]))
  const post = async (path, body, okText) => {
    try {
      await api('/cardbacks/players/' + id + path, { method: 'POST', body: JSON.stringify(body) })
      notify(okText)
      loadCardBackPlayer()
    } catch (e) {
      notify('Nicht gespeichert: ' + e.message, true)
    }
  }
  const owned = p.owned.map((b) =>
    el('div', { className: 'row' },
      el('span', { className: 'label', textContent: (names[b] || b) + ' (' + b + ')' + (b === p.selected ? ' – Standard-Wahl' : '') + (b === p.background ? ' – gewählt' : '') }),
      el('span', { className: 'muted', textContent: SHOP_CATEGORIES[kinds[b]] || '' }),
      button('Wegnehmen', async () => {
        if (await ask((names[b] || b) + ' wegnehmen?', 'Wegnehmen', true)) post('/revoke', { id: b }, 'entfernt')
      }),
    ),
  )
  const grantable = Object.fromEntries((cbData?.catalog || []).filter((d) => d.unlock.kind !== 'default' && !p.owned.includes(d.id)).map((d) => [d.id, SHOP_CATEGORIES[itemKind(d)] + ': ' + d.name + ' (' + CB_KINDS[d.unlock.kind] + ')']))
  const grantSel = select(grantable, Object.keys(grantable)[0])
  const delta = numInput(100, -1000000, 1000000, 100)
  const reason = el('input', { placeholder: 'Grund (Pflicht)', maxLength: 200 })
  const stats = Object.entries(p.stats).filter(([k]) => !k.startsWith('streak')).map(([k, v]) =>
    el('div', { className: 'row' }, el('span', { className: 'label', textContent: statLabel(k) }), el('span', { textContent: String(v) })))
  const ledger = p.ledger.map((l) =>
    el('div', { className: 'row' }, el('span', { className: 'muted', textContent: l.at }),
      el('span', { className: l.delta < 0 ? 'cb-minus' : 'cb-plus', textContent: (l.delta > 0 ? '+' : '') + l.delta }),
      el('span', { textContent: l.reason === 'game' ? 'Spiel' : l.reason })))
  box.replaceChildren(
    el('div', { className: 'empty', textContent: (p.name || '#' + id) + ' · ' + p.coins + ' Dunkle Materie' + (p.flagged ? ' · markiert (verdient nichts)' : '') }),
    el('h3', { textContent: 'Rückseite je Deck' }),
    ...(Object.keys(p.deck_backs).length
      ? Object.entries(p.deck_backs).map(([deckId, b]) =>
        el('div', { className: 'row' }, el('span', { className: 'label', textContent: 'Deck ' + deckId }), el('span', { textContent: (names[b] || b) + ' (' + b + ')' })))
      : [el('div', { className: 'empty', textContent: 'keine eigene Wahl – alle Decks: ' + (names[p.selected] || p.selected || 'Standard') })]),
    el('h3', { textContent: 'Hintergrund' }),
    el('div', { className: 'empty', textContent: p.background ? (names[p.background] || p.background) + ' (' + p.background + ')' : 'keiner – Hintergrund aus „Assets“' }),
    el('h3', { textContent: 'Besitz (ohne Standard)' }),
    ...(owned.length ? owned : [el('div', { className: 'empty', textContent: 'nichts' })]),
    el('div', { className: 'newacc' },
      grantSel, button('Vergeben', () => grantSel.value && post('/grant', { id: grantSel.value }, 'vergeben'), 'primary'),
      labeled('Dunkle Materie ±', delta), reason,
      button('Buchen', () => post('/coins', { delta: Number(delta.value), reason: reason.value }, 'gebucht'))),
    ...boosterPlayer(p, id),
    el('h3', { textContent: 'Zähler' }),
    ...(stats.length ? stats : [el('div', { className: 'empty', textContent: 'noch keine gewerteten Spiele' })]),
    el('h3', { textContent: 'Buchungen Dunkle Materie (letzte 30)' }),
    ...(ledger.length ? ledger : [el('div', { className: 'empty', textContent: 'leer' })]),
  )
}
document.getElementById('cbUserLoad').addEventListener('click', loadCardBackPlayer)

/** Booster eines Spielers: ungeöffnete Packs, Gezogenes, Packs vergeben */
function boosterPlayer(p, id) {
  if (!bData) return []
  const names = Object.fromEntries(bData.packs.map((b) => [b.id, b.name]))
  const packs = Object.entries(p.boosters.packs).map(([k, n]) =>
    el('div', { className: 'row' }, el('span', { className: 'label', textContent: (names[k] || k) + ' (' + k + ')' }), el('span', { textContent: n + ' ungeöffnet' })))
  const pick = select(names, Object.keys(names)[0])
  const count = numInput(1, 1, 100, 60)
  const grant = button('Packs vergeben', async () => {
    try {
      await api('/boosters/players/' + id + '/grant', { method: 'POST', body: JSON.stringify({ pack_id: pick.value, count: Number(count.value) }) })
      notify('Packs vergeben')
      loadCardBackPlayer()
    } catch (e) {
      notify('Nicht vergeben: ' + e.message, true)
    }
  }, 'primary')
  return [
    el('h3', { textContent: 'Booster' }),
    ...(packs.length ? packs : [el('div', { className: 'empty', textContent: 'keine ungeöffneten Packs' })]),
    el('div', { className: 'empty', textContent: 'gezogen: ' + p.boosters.pulled + ' Karten, ' + p.boosters.distinct + ' verschiedene' }),
    el('div', { className: 'newacc' }, pick, labeled('Anzahl', count), grant),
  ]
}

// ==================== Kartenlayouts (Klick-Werkzeug) ====================
const CL_STATS = ['REP', 'DIP', 'AGG', 'END', 'TAC', 'ACT']
const CL_TEST = { REP: 11, DIP: 22, AGG: 33, END: 44, TAC: 55, ACT: 66 }
let clData = null
/** Layout in Bearbeitung */
let cl = null
let clActive = 'REP'
let clImg = null

function clBlank() {
  return { id: '', name: '', pattern: '', aspect: 0, boxes: {}, font_size: 3.6, text_inset: 0.8, font: 'techno', font_weight: 700, color: '#f2f2f4', background: '#10203a' }
}

/** rgb(r, g, b) → #rrggbb (für das Farbfeld) */
function clHex(c) {
  const m = /^rgb\((\d+),\s*(\d+),\s*(\d+)\)$/.exec(c || '')
  if (!m) return c && c.startsWith('#') && c.length === 7 ? c : '#000000'
  return '#' + m.slice(1).map((v) => Number(v).toString(16).padStart(2, '0')).join('')
}

function clPathOf(url) {
  try {
    return decodeURIComponent(new URL(url, location.href).pathname)
  } catch {
    return url
  }
}

function clGlob(pattern) {
  const body = pattern.split('*').map((p) => p.replace(/[.+^${}()|[\]\\?]/g, '\\$&')).join('.*')
  return new RegExp('^' + body + '$', 'i')
}

function clSlug(s) {
  return (s || 'layout').toLowerCase().normalize('NFKD').replace(/[^a-z0-9]+/g, '-').replace(/^-+|-+$/g, '').slice(0, 50) || 'layout'
}

function clFormToLayout() {
  cl.name = document.getElementById('clName').value.trim()
  cl.pattern = document.getElementById('clPattern').value.trim()
  cl.font = document.getElementById('clFont').value
  cl.font_size = Number(document.getElementById('clFontSize').value)
  cl.font_weight = Number(document.getElementById('clWeight').value)
  cl.text_inset = Number(document.getElementById('clInset').value)
  cl.color = document.getElementById('clColor').value
  cl.background = document.getElementById('clBg').value
}

function clLayoutToForm() {
  document.getElementById('clTitle').textContent = cl.id ? 'Layout bearbeiten: ' + cl.name : 'Neues Layout'
  document.getElementById('clName').value = cl.name
  document.getElementById('clPattern').value = cl.pattern
  document.getElementById('clFont').value = cl.font
  document.getElementById('clFontSize').value = cl.font_size
  document.getElementById('clWeight').value = String(cl.font_weight)
  document.getElementById('clInset').value = cl.text_inset
  document.getElementById('clColor').value = clHex(cl.color)
  document.getElementById('clBg').value = clHex(cl.background)
  clMatchInfo()
}

function clMatchInfo() {
  const url = document.getElementById('clUrl').value.trim()
  const pattern = document.getElementById('clPattern').value.trim()
  const info = document.getElementById('clMatch')
  if (!url || !pattern) return (info.textContent = '')
  const ok = clGlob(pattern).test(clPathOf(url))
  info.textContent = ok ? '✓ passt auf das geladene Bild' : '✗ passt nicht auf das geladene Bild'
  info.className = ok ? 'muted' : 'cl-bad'
}

function clRenderStats() {
  document.getElementById('clStats').replaceChildren(
    el('span', { className: 'muted', textContent: 'Feld für:' }),
    ...CL_STATS.map((s) => {
      const b = button(s + (cl.boxes[s] ? ' ✓' : ''), () => {
        clActive = s
        clRenderStats()
      })
      if (s === clActive) b.className = 'primary'
      return b
    }),
  )
}

function clRenderBoxes() {
  const stage = document.getElementById('clStage')
  if (!clImg) return
  stage.querySelectorAll('.cl-box').forEach((b) => b.remove())
  const preview = document.getElementById('clPreview').checked
  clFormToLayout()
  const w = stage.clientWidth
  for (const [stat, b] of Object.entries(cl.boxes)) {
    const d = el('div', { className: 'cl-box' + (preview ? ' preview' : '') + (stat === clActive ? ' active' : '') })
    Object.assign(d.style, { left: b.left + '%', top: b.top + '%', width: b.width + '%', height: b.height + '%' })
    if (preview) {
      Object.assign(d.style, {
        background: cl.background,
        color: cl.color,
        fontFamily: cl.font === 'techno' ? "'Orbitron', 'Eurostile', 'Segoe UI', sans-serif" : "'Segoe UI', 'Selawik', Arial, sans-serif",
        fontWeight: String(cl.font_weight),
        fontSize: (cl.font_size / 100) * w + 'px',
        paddingLeft: (cl.text_inset / 100) * w + 'px',
      })
      d.textContent = String(CL_TEST[stat])
    } else {
      d.append(el('span', { className: 'cl-tag', textContent: stat }))
    }
    stage.append(d)
  }
}

function clNext() {
  const i = CL_STATS.indexOf(clActive)
  const free = CL_STATS.slice(i + 1).concat(CL_STATS.slice(0, i + 1)).find((s) => !cl.boxes[s])
  if (free) clActive = free
}

function clLoadImage(url) {
  const stage = document.getElementById('clStage')
  if (!url) return notify('Bitte eine Bild-URL angeben', true)
  const img = el('img', { src: url, alt: '', draggable: false })
  img.addEventListener('load', () => {
    clImg = img
    cl.aspect = Math.round((img.naturalWidth / img.naturalHeight) * 10000) / 10000
    if (!cl.pattern) {
      const parts = clPathOf(url).split('/').filter(Boolean)
      cl.pattern = '*/' + parts.slice(-2).join('/')
      document.getElementById('clPattern').value = cl.pattern
    }
    if (!cl.name) {
      cl.name = clPathOf(url).split('/').pop().replace(/\.[a-z0-9]+$/i, '')
      document.getElementById('clName').value = cl.name
    }
    clMatchInfo()
    clRenderBoxes()
  })
  img.addEventListener('error', () => notify('Bild nicht ladbar: ' + url, true))
  stage.replaceChildren(img)
  clImg = null
}

// Feld aufziehen (Maus und Touch)
;(() => {
  const stage = document.getElementById('clStage')
  let start = null
  let ghost = null
  const pct = (e) => {
    const r = stage.getBoundingClientRect()
    return { x: Math.min(100, Math.max(0, ((e.clientX - r.left) / r.width) * 100)), y: Math.min(100, Math.max(0, ((e.clientY - r.top) / r.height) * 100)) }
  }
  stage.addEventListener('pointerdown', (e) => {
    if (!clImg) return
    e.preventDefault()
    stage.setPointerCapture(e.pointerId)
    start = pct(e)
    ghost = el('div', { className: 'cl-box active' })
    stage.append(ghost)
  })
  stage.addEventListener('pointermove', (e) => {
    if (!start) return
    const p = pct(e)
    Object.assign(ghost.style, {
      left: Math.min(start.x, p.x) + '%', top: Math.min(start.y, p.y) + '%',
      width: Math.abs(p.x - start.x) + '%', height: Math.abs(p.y - start.y) + '%',
    })
  })
  stage.addEventListener('pointerup', (e) => {
    if (!start) return
    const p = pct(e)
    const box = {
      left: Math.round(Math.min(start.x, p.x) * 100) / 100, top: Math.round(Math.min(start.y, p.y) * 100) / 100,
      width: Math.round(Math.abs(p.x - start.x) * 100) / 100, height: Math.round(Math.abs(p.y - start.y) * 100) / 100,
    }
    start = null
    ghost.remove()
    if (box.width < 0.5 || box.height < 0.5) return
    cl.boxes[clActive] = box
    // Schriftgröße aus der Feldhöhe vorschlagen (beim ersten Feld): Zahl ≈ 75 % der Feldhöhe
    if (Object.keys(cl.boxes).length === 1 && clImg) {
      const hPx = (box.height / 100) * clImg.naturalHeight
      cl.font_size = Math.round(((hPx * 0.85) / clImg.naturalWidth) * 1000) / 10
      document.getElementById('clFontSize').value = cl.font_size
    }
    clNext()
    clRenderStats()
    clRenderBoxes()
  })
})()

function clEdit(layout) {
  cl = layout ? JSON.parse(JSON.stringify(layout)) : clBlank()
  clActive = 'REP'
  clImg = null
  document.getElementById('clStage').replaceChildren(el('div', { className: 'empty', textContent: layout ? 'Bild laden, um die Felder zu sehen' : 'Kein Bild geladen' }))
  clLayoutToForm()
  clRenderStats()
  document.getElementById('clInfo').textContent = layout && layout.updated_by ? 'zuletzt ' + layout.updated_by + ', ' + layout.updated_at + ' UTC' : ''
}

function clRenderList() {
  document.getElementById('clCount').textContent = '(' + clData.layouts.length + ')'
  const rows = clData.layouts.map((l) =>
    el('div', { className: 'row' },
      el('span', { className: 'label', textContent: l.name }),
      el('code', { className: 'muted', textContent: l.pattern }),
      button('Bearbeiten', () => clEdit(l)),
      button('Löschen', async () => {
        if (!(await ask('Layout „' + l.name + '“ löschen?', 'Löschen', true))) return
        try {
          await api('/card-layouts/' + encodeURIComponent(l.id), { method: 'DELETE' })
          notify('Layout gelöscht')
          loadLayouts()
        } catch (e) {
          notify('Nicht gelöscht: ' + e.message, true)
        }
      }),
    ))
  document.getElementById('clList').replaceChildren(...(rows.length ? rows : [el('div', { className: 'empty', textContent: 'noch keine – es gelten nur die eingebauten' })]))
  document.getElementById('clImages').replaceChildren(...clData.images.filter((i) => i.image).map((i) => el('option', { value: i.image, label: i.name })))
}

async function loadLayouts() {
  try {
    clData = await api('/card-layouts', { method: 'GET' })
    clRenderList()
    if (!cl) clEdit(null)
  } catch (e) {
    notify('Kartenlayouts nicht ladbar: ' + e.message, true)
  }
}

document.getElementById('clNew').addEventListener('click', () => clEdit(null))
document.getElementById('clLoad').addEventListener('click', () => clLoadImage(document.getElementById('clUrl').value.trim()))
document.getElementById('clUrl').addEventListener('keydown', (e) => e.key === 'Enter' && clLoadImage(e.target.value.trim()))
document.getElementById('clPattern').addEventListener('input', clMatchInfo)
for (const id of ['clPreview', 'clFont', 'clFontSize', 'clWeight', 'clInset', 'clColor', 'clBg']) {
  document.getElementById(id).addEventListener('input', clRenderBoxes)
}
document.getElementById('clClear').addEventListener('click', () => {
  cl.boxes = {}
  clActive = 'REP'
  clRenderStats()
  clRenderBoxes()
})
document.getElementById('clSameSize').addEventListener('click', () => {
  const ref = cl.boxes.REP || Object.values(cl.boxes)[0]
  if (!ref) return
  for (const b of Object.values(cl.boxes)) Object.assign(b, { width: ref.width, height: ref.height })
  clRenderBoxes()
})
document.getElementById('clAlign').addEventListener('click', () => {
  const b = cl.boxes
  const avg = (vals) => Math.round((vals.reduce((a, v) => a + v, 0) / vals.length) * 100) / 100
  for (const col of [['REP', 'DIP', 'AGG'], ['END', 'TAC', 'ACT']]) {
    const have = col.filter((s) => b[s])
    if (have.length) {
      const left = avg(have.map((s) => b[s].left))
      have.forEach((s) => (b[s].left = left))
    }
  }
  for (const row of [['REP', 'END'], ['DIP', 'TAC'], ['AGG', 'ACT']]) {
    const have = row.filter((s) => b[s])
    if (have.length) {
      const top = avg(have.map((s) => b[s].top))
      have.forEach((s) => (b[s].top = top))
    }
  }
  clRenderBoxes()
})
document.getElementById('clSave').addEventListener('click', async () => {
  clFormToLayout()
  if (!cl.aspect) return notify('Erst das Bild laden', true)
  if (!cl.id) cl.id = clSlug(cl.name) + '-' + Date.now().toString(36)
  const { updated_by: _a, updated_at: _b, ...body } = cl
  try {
    await api('/card-layouts/' + encodeURIComponent(cl.id), { method: 'PUT', body: JSON.stringify({ ...body, updated_by: '', updated_at: '' }) })
    notify('Layout gespeichert – im Spiel nach Neuladen')
    await loadLayouts()
    const saved = clData.layouts.find((l) => l.id === cl.id)
    if (saved) document.getElementById('clTitle').textContent = 'Layout bearbeiten: ' + saved.name
  } catch (e) {
    notify('Nicht gespeichert: ' + e.message, true)
  }
})

// ==================== Konten (Superadmin) ====================
let accountsData = null

function renderAccounts() {
  document.getElementById('accountsOff').hidden = meInfo.accounts_persistent
  const rights = meInfo.all_rights
  const rows = accountsData.accounts.map((a) => {
    const boxes = rights.map((r) => el('input', { type: 'checkbox', className: 'chk', checked: a.rights.includes(r.id), disabled: a.superadmin }))
    const sup = el('input', { type: 'checkbox', className: 'chk', checked: a.superadmin, disabled: a.username === meInfo.username })
    sup.addEventListener('change', () => boxes.forEach((b) => (b.disabled = sup.checked)))
    const off = el('input', { type: 'checkbox', className: 'chk', checked: a.disabled, disabled: a.username === meInfo.username })
    const save = button('Speichern', async () => {
      const body = { rights: rights.filter((_, i) => boxes[i].checked).map((r) => r.id), superadmin: sup.checked, disabled: off.checked }
      try {
        accountsData = await api('/accounts/' + encodeURIComponent(a.username), { method: 'PUT', body: JSON.stringify(body) })
        renderAccounts()
        notify(a.username + ' gespeichert')
      } catch (e) {
        notify(e.message, true)
      }
    }, 'small')
    const del = button('Löschen', async () => {
      if (!(await ask('Konto ' + a.username + ' löschen?', 'Löschen', true))) return
      try {
        accountsData = await api('/accounts/' + encodeURIComponent(a.username), { method: 'DELETE' })
        renderAccounts()
        notify(a.username + ' gelöscht')
      } catch (e) {
        notify(e.message, true)
      }
    }, 'small')
    del.disabled = a.username === meInfo.username
    return el('tr', { className: a.disabled ? 'off' : '' },
      el('td', { textContent: a.username }),
      ...boxes.map((b) => el('td', { className: 'c' }, b)),
      el('td', { className: 'c' }, sup),
      el('td', { className: 'c' }, off),
      el('td', {}, save, ' ', button('Passwort', () => passwordDialog(a.username), 'small'), ' ', del),
    )
  })

  // Neues Konto
  const name = el('input', { placeholder: 'Name', maxLength: 30, autocomplete: 'off' })
  const pw = el('input', { type: 'password', placeholder: 'Passwort (mind. 10)', autocomplete: 'new-password' })
  const newBoxes = rights.map((r) => el('input', { type: 'checkbox', className: 'chk' }))
  const newSup = el('input', { type: 'checkbox', className: 'chk' })
  newSup.addEventListener('change', () => newBoxes.forEach((b) => (b.disabled = newSup.checked)))
  const create = button('Anlegen', async () => {
    const body = {
      username: name.value.trim(),
      password: pw.value,
      rights: rights.filter((_, i) => newBoxes[i].checked).map((r) => r.id),
      superadmin: newSup.checked,
    }
    try {
      accountsData = await api('/accounts', { method: 'POST', body: JSON.stringify(body) })
      renderAccounts()
      notify('Konto ' + body.username + ' angelegt')
    } catch (e) {
      notify(e.message, true)
    }
  }, 'primary')

  document.getElementById('accountsList').replaceChildren(
    el('div', { className: 'group' },
      el('h2', {}, 'Konten', el('span', { className: 'muted', textContent: accountsData.accounts.length + ' angelegt' })),
      rows.length
        ? el('table', { className: 'accounts' },
            el('thead', {}, el('tr', {},
              el('th', { textContent: 'Name' }),
              ...rights.map((r) => el('th', { className: 'c', textContent: r.label })),
              el('th', { className: 'c', textContent: 'Superadmin' }),
              el('th', { className: 'c', textContent: 'Gesperrt' }),
              el('th'),
            )),
            el('tbody', {}, ...rows),
          )
        : el('div', { className: 'empty', textContent: 'noch keine Konten angelegt' }),
    ),
    el('div', { className: 'group' },
      el('h2', {}, 'Neues Konto'),
      el('div', { className: 'newacc' },
        name, pw,
        ...rights.map((r, i) => el('label', {}, newBoxes[i], r.label)),
        el('label', {}, newSup, 'Superadmin'),
        create,
      ),
    ),
  )
}

async function loadAccounts() {
  try {
    accountsData = await api('/accounts', { method: 'GET' })
    renderAccounts()
  } catch (e) {
    notify('Konten nicht ladbar: ' + e.message, true)
  }
}

start()

// ==================== Kartenwerte ====================
let cardsData = null
const SET_NAMES = { classic: 'Classic', allstars: 'Allstars', u1l: 'U1L', u6heroes: 'U6 Heroes', unbreakable_bonds: 'Unbreakable Bonds' }
const setName = (s) => SET_NAMES[s] || s || '–'

function renderCards() {
  const q = document.getElementById('cardSearch').value.trim().toLowerCase()
  const set = document.getElementById('cardSet').value
  const ownOnly = document.getElementById('cardOwnOnly').checked
  const offOnly = document.getElementById('cardOffOnly').checked
  const list = cardsData.cards.filter(
    (c) =>
      (!q || c.name.toLowerCase().includes(q)) && (!set || c.set === set) && (!ownOnly || Object.keys(c.override).length) &&
      (!offOnly || c.enabled === false),
  )
  const units = [...new Set(cardsData.cards.flatMap((c) => c.base.map((b) => b.name)))]

  const rows = list.map((c) => {
    const inputs = {}
    const cells = units.map((u) => {
      const base = c.base.find((b) => b.name === u)
      if (!base) return el('td')
      const own = c.override[u]
      const input = el('input', {
        type: 'number', min: 0, max: 99, className: 'stat' + (own !== undefined ? ' own' : ''),
        value: own ?? base.value, title: 'pr0data: ' + base.value,
      })
      input.addEventListener('input', () => input.classList.toggle('dirty', Number(input.value) !== (own ?? base.value)))
      inputs[u] = input
      return el('td', {}, input)
    })
    const save = button('Speichern', async () => {
      const stats = {}
      for (const [u, input] of Object.entries(inputs)) {
        const v = Number(input.value)
        if (!Number.isInteger(v) || v < 0 || v > 99) return notify(c.name + ' ' + u + ': 0–99', true)
        stats[u] = v
      }
      await saveCard(c, stats)
    }, 'small')
    const hasOwn = Object.keys(c.override).length > 0
    const reset = button('pr0data', () => saveCard(c, Object.fromEntries(c.base.map((b) => [b.name, b.value]))), 'small')
    reset.title = 'eigene Werte entfernen'
    reset.disabled = !hasOwn
    // Karte ein-/ausschalten (alle Versionen)
    const active = el('input', { type: 'checkbox', checked: c.enabled !== false, title: 'aktiv – aus: kann nicht ins Deck, KI/Draft/Booster lassen sie weg' })
    active.addEventListener('change', async () => {
      try {
        cardsData = await api('/cards/' + c.id + '/enabled', { method: 'PUT', body: JSON.stringify({ enabled: active.checked }) })
        renderCards()
        notify(c.name + (active.checked ? ' eingeschaltet' : ' ausgeschaltet'))
      } catch (e) {
        active.checked = !active.checked
        notify('Nicht gespeichert: ' + e.message, true)
      }
    })
    return el('tr', { className: c.enabled === false ? 'card-off' : '' },
      el('td', {}, el('img', { src: c.image, alt: '', loading: 'lazy' })),
      el('td', {}, active),
      el('td', { textContent: c.name }),
      el('td', { className: 'muted', textContent: setName(c.set) }),
      ...cells,
      el('td', {}, save, ' ', reset),
    )
  })
  const owned = cardsData.cards.filter((c) => Object.keys(c.override).length).length
  const off = cardsData.cards.filter((c) => c.enabled === false).length
  document.getElementById('cardList').replaceChildren(
    el('div', { className: 'group' },
      el('h2', {}, 'Karten', el('span', { className: 'muted', textContent: list.length + ' von ' + cardsData.cards.length + ' · ' + owned + ' mit eigenen Werten' + (off ? ' · ' + off + ' aus' : '') })),
      rows.length
        ? el('table', { className: 'cards' },
            el('thead', {}, el('tr', {}, el('th'), el('th', { textContent: 'aktiv' }), el('th', { textContent: 'Name' }), el('th', { textContent: 'Set' }), ...units.map((u) => el('th', { textContent: u })), el('th'))),
            el('tbody', {}, ...rows),
          )
        : el('div', { className: 'empty', textContent: cardsData.cards.length ? 'keine Treffer' : 'noch keine Karten bekannt – einmal den Deck-Editor öffnen' }),
    ),
  )
}

async function saveCard(c, stats) {
  try {
    cardsData = await api('/cards/' + c.id, { method: 'PUT', body: JSON.stringify({ stats }) })
    renderCards()
    notify(c.name + ' gespeichert – gilt ab dem nächsten Spiel')
  } catch (e) {
    notify(e.message, true)
  }
}

// ---------- Karten-Repo: nicht eingeordnete Bilder ----------
let repoData = null
let repoPick = null
const REPO_PAGE = 60

async function loadRepo() {
  try {
    repoData = await api('/cardrepo', { method: 'GET' })
  } catch (e) {
    // ohne CARDS_DIR gibt es keinen Katalog – Bereich ausblenden
    document.getElementById('repoGroup').hidden = true
    return
  }
  document.getElementById('repoGroup').hidden = false
  const folders = [...new Set(repoData.uncategorized.map((p) => (p.includes('/') ? p.split('/')[0] : '(Hauptordner)')))].sort()
  const sel = document.getElementById('repoFolder')
  const keep = sel.value
  sel.replaceChildren(el('option', { value: '', textContent: 'Alle Ordner' }), ...folders.map((f) => el('option', { value: f, textContent: f, selected: f === keep })))
  document.getElementById('repoInfo').textContent = '– ' + repoData.cards.length + ' Karten'
  renderRepo()
}

function renderRepo() {
  const folder = document.getElementById('repoFolder').value
  const list = repoData.uncategorized.filter((p) => !folder || (p.includes('/') ? p.split('/')[0] : '(Hauptordner)') === folder)
  document.getElementById('repoCount').textContent = list.length + ' nicht eingeordnet' + (list.length > REPO_PAGE ? ' (die ersten ' + REPO_PAGE + ')' : '')
  document.getElementById('repoGrid').replaceChildren(
    ...list.slice(0, REPO_PAGE).map((p) => {
      const b = el('button', { className: p === repoPick ? 'on' : '', title: p },
        el('img', { src: cardUrl(p), alt: '', loading: 'lazy' }), el('span', { textContent: p.replace(/^.*\//, '') }))
      b.addEventListener('click', () => {
        repoPick = p
        renderRepo()
      })
      return b
    }),
  )
  renderRepoEditor()
}

/** Pfad im Repo → URL unter /cards/ (jedes Segment kodiert, wie im Backend) */
const cardUrl = (p) => '/cards/' + p.split('/').map(encodeURIComponent).join('/')

function renderRepoEditor() {
  const box = document.getElementById('repoEditor')
  if (!repoPick || !repoData.uncategorized.includes(repoPick)) return box.replaceChildren()
  const versions = Object.fromEntries(repoData.versions.map((v) => [v, v]))
  const version = select(versions, repoPick.includes('-holo/') ? 'common_holo' : 'common')
  // bestehende Karte
  const cards = Object.fromEntries([['', '– Karte wählen –'], ...repoData.cards.map((c) => [String(c.id), c.name + ' (' + c.set + ') #' + c.id])])
  const card = select(cards, '')
  const versionsOf = el('div', { className: 'muted' })
  const showVersions = () => {
    const c = repoData.cards.find((x) => String(x.id) === card.value)
    versionsOf.replaceChildren(...(c ? Object.entries(c.versions).map(([v, path]) =>
      el('div', { className: 'row' }, el('span', { textContent: v + ': ' + path }),
        Object.keys(c.versions).length > 1 ? smallButton('entfernen', 'Zuordnung lösen (Bild wird wieder „nicht eingeordnet“)', async () => {
          if (!(await ask(c.name + ': ' + v + ' entfernen?', 'Entfernen', true))) return
          try {
            await api('/cardrepo/cards/' + c.id + '/versions/' + encodeURIComponent(v), { method: 'DELETE' })
            notify('Entfernt')
            loadRepo()
          } catch (e) {
            notify('Nicht entfernt: ' + e.message, true)
          }
        }) : null)) : []))
  }
  card.addEventListener('change', showVersions)
  // neue Karte
  const name = el('input', { placeholder: 'Name', maxLength: 60 })
  const set = el('input', { placeholder: 'Set (z.B. promo)', maxLength: 40 })
  set.setAttribute('list', 'repoSets')
  const sets = el('datalist', { id: 'repoSets' }, ...repoData.sets.map((s) => el('option', { value: s })))
  const stats = Object.fromEntries(repoData.stats.map((k) => [k, numInput(50, 0, 99, 80)]))
  const mode = select({ existing: 'Version einer bestehenden Karte', new: 'Neue Karte' }, 'existing')
  const existingBox = el('div', { className: 'fields' }, labeled('Karte', card), versionsOf)
  const newBox = el('div', { className: 'fields' }, labeled('Name', name), labeled('Set', set), sets,
    el('div', { className: 'stats' }, ...repoData.stats.map((k) => labeled(k.toUpperCase(), stats[k]))))
  const sync = () => {
    existingBox.hidden = mode.value !== 'existing'
    newBox.hidden = mode.value !== 'new'
  }
  mode.addEventListener('change', sync)
  sync()
  const save = button('Einordnen', async () => {
    const body = { path: repoPick, version: version.value }
    if (mode.value === 'existing') {
      if (!card.value) return notify('Erst eine Karte wählen', true)
      body.card_id = Number(card.value)
    } else {
      body.new_card = { name: name.value.trim(), set: set.value.trim(), stats: Object.fromEntries(Object.entries(stats).map(([k, i]) => [k, Number(i.value)])) }
    }
    try {
      await api('/cardrepo/assign', { method: 'POST', body: JSON.stringify(body) })
      notify('Eingeordnet: ' + repoPick)
      repoPick = null
      loadRepo()
    } catch (e) {
      notify('Nicht eingeordnet: ' + e.message, true)
    }
  }, 'primary')
  box.replaceChildren(el('div', { className: 'repo-edit' },
    el('img', { src: cardUrl(repoPick), alt: '' }),
    el('div', { className: 'fields' },
      el('div', { className: 'mono', textContent: repoPick }),
      labeled('Art', mode), labeled('Version', version), existingBox, newBox, el('div', {}, save))))
}

document.getElementById('repoFolder').addEventListener('change', () => repoData && renderRepo())
document.getElementById('repoReload').addEventListener('click', async () => {
  try {
    const r = await api('/cardrepo/reload', { method: 'POST' })
    notify('Neu geladen: ' + r.versions + ' Karten-Versionen')
    loadRepo()
  } catch (e) {
    notify('Nicht geladen: ' + e.message, true)
  }
})

async function loadCards() {
  try {
    cardsData = await api('/cards', { method: 'GET' })
    const sel = document.getElementById('cardSet')
    const sets = [...new Set(cardsData.cards.map((c) => c.set).filter(Boolean))]
    sel.replaceChildren(el('option', { value: '', textContent: 'Alle Sets' }), ...sets.map((s) => el('option', { value: s, textContent: setName(s) })))
    renderCards()
  } catch (e) {
    notify('Karten nicht ladbar: ' + e.message, true)
  }
}

document.getElementById('cardSearch').addEventListener('input', () => cardsData && renderCards())
document.getElementById('cardSet').addEventListener('change', () => cardsData && renderCards())
document.getElementById('cardOwnOnly').addEventListener('change', () => cardsData && renderCards())
document.getElementById('cardOffOnly').addEventListener('change', () => cardsData && renderCards())
document.getElementById('cardsReset').addEventListener('click', async () => {
  if (!(await ask('Alle eigenen Kartenwerte entfernen? Dann gelten wieder die von pr0data.', 'Zurücksetzen', true))) return
  try {
    cardsData = await api('/cards/reset', { method: 'POST' })
    renderCards()
    notify('Alle Kartenwerte zurückgesetzt')
  } catch (e) {
    notify(e.message, true)
  }
})

// ==================== Import & Export ====================
const SECTION_NAMES = { settings: 'Spielmechaniken', cards: 'Kartenwerte', card_layouts: 'Kartenlayouts', patchnotes: 'Patchnotes' }
let importData = null

document.getElementById('doExport').addEventListener('click', async () => {
  const sections = [
    document.getElementById('exSettings').checked && 'settings',
    document.getElementById('exCards').checked && 'cards',
    document.getElementById('exLayouts').checked && 'card_layouts',
    document.getElementById('exNotes').checked && 'patchnotes',
  ].filter(Boolean)
  if (!sections.length) return notify('Mindestens einen Bereich wählen', true)
  try {
    const data = await api('/export?sections=' + sections.join(','), { method: 'GET' })
    const blob = new Blob([JSON.stringify(data, null, 2)], { type: 'application/json' })
    const a = el('a', { href: URL.createObjectURL(blob), download: 'pr0arena-balancing-' + today() + '.json' })
    document.body.append(a)
    a.click()
    a.remove()
    setTimeout(() => URL.revokeObjectURL(a.href), 1000)
  } catch (e) {
    notify('Export fehlgeschlagen: ' + e.message, true)
  }
})

function renderImport(result, applied) {
  const boxes = {}
  const groups = Object.entries(result.sections).map(([section, r]) => {
    const name = SECTION_NAMES[section] || section
    if (!r.ok) {
      return el('div', { className: 'row' }, el('strong', { textContent: name }), el('span', { className: 'bad-text', textContent: r.error }))
    }
    const changes = r.lines.length
    const box = el('input', { type: 'checkbox', className: 'chk', checked: changes > 0 && !applied, disabled: changes === 0 || applied })
    boxes[section] = box
    const status = applied && r.applied ? 'übernommen' : changes ? changes + ' Änderung(en)' : 'keine Änderungen'
    return el('div', { className: 'entry' },
      box,
      el('div', {},
        el('div', { className: 'head' }, el('strong', { textContent: name }), el('span', { textContent: status })),
        changes ? el('ul', {}, ...r.lines.map((l) => el('li', { textContent: l }))) : null,
        r.notes.length ? el('ul', { className: 'muted' }, ...r.notes.map((n) => el('li', { textContent: n }))) : null,
      ),
    )
  })
  const from = result.exported_by ? 'Datei von ' + result.exported_by + (result.exported_at ? ', ' + timeText(result.exported_at) : '') : ''
  const apply = button('Ausgewählte übernehmen', async () => {
    const sections = Object.entries(boxes).filter(([, b]) => b.checked).map(([s]) => s)
    if (!sections.length) return notify('Nichts ausgewählt', true)
    if (!(await ask('Übernehmen? Die gewählten Bereiche werden ersetzt.', 'Übernehmen'))) return
    try {
      const res = await api('/import', { method: 'POST', body: JSON.stringify({ data: importData, sections, apply: true }) })
      renderImport(res, true)
      data = null
      cardsData = null
      notify('Übernommen – gilt ab dem nächsten Spiel')
    } catch (e) {
      notify('Import fehlgeschlagen: ' + e.message, true)
    }
  }, 'primary')
  apply.disabled = applied || !Object.values(boxes).some((b) => !b.disabled)
  document.getElementById('importPreview').replaceChildren(
    from ? el('div', { className: 'empty', textContent: from }) : null,
    ...groups,
    el('div', { className: 'newacc' }, apply),
  )
}

document.getElementById('checkImport').addEventListener('click', async () => {
  const file = document.getElementById('importFile').files[0]
  if (!file) return notify('Erst eine Datei wählen', true)
  try {
    importData = JSON.parse(await file.text())
  } catch {
    return notify('Datei ist kein gültiges JSON', true)
  }
  try {
    const res = await api('/import', { method: 'POST', body: JSON.stringify({ data: importData, sections: [], apply: false }) })
    renderImport(res, false)
  } catch (e) {
    notify(e.message, true)
  }
})
