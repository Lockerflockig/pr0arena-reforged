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

async function api(path, options = {}) {
  // location.origin statt relativer URL: funktioniert auch, wenn die Seite mit user:pw@ in der Adresse geöffnet wurde
  const res = await fetch(location.origin + '/dev/api' + path, {
    ...options,
    headers: { 'X-Admin': '1', 'Content-Type': 'application/json', ...(options.headers || {}) },
  })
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

function render() {
  const groups = document.getElementById('groups')
  groups.replaceChildren(
    ...data.schema.map((g) =>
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
    notify('Gespeichert – gilt ab sofort (Spielregeln für neue Spiele)')
  } catch (e) {
    notify('Nicht gespeichert: ' + e.message, true)
  }
}

async function reloadPr0data() {
  try {
    data = await api('/settings/reload', { method: 'POST' })
    render()
    notify('pr0data neu geladen')
  } catch (e) {
    notify(e.message, true)
  }
}

document.getElementById('save').addEventListener('click', save)
document.getElementById('discard').addEventListener('click', () => {
  pending.clear()
  render()
})
document.getElementById('reload').addEventListener('click', reloadPr0data)
window.addEventListener('beforeunload', (e) => {
  if (pending.size) e.preventDefault()
})
load()
