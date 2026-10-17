// „Meine Daten“: Datenauskunft vom Server als lesbare HTML-Seite oder JSON herunterladen.
// Gleiche Darstellung wie im Dev-Panel (dort `exportPlayer` in panel.js).

// Reihenfolge hier = Reihenfolge auf der Seite (der Server liefert die Schlüssel alphabetisch)
const LABELS: Record<string, string> = {
  erstellt: 'Erstellt (UTC)',
  user_id: 'User-ID',
  konto: 'Konto',
  online: 'Online',
  einstellungen: 'Einstellungen',
  decks: 'Decks',
  spiele: 'Spiele',
  shop: 'Shop und Dunkle Materie',
  meldungen: 'Meldungen',
  integritaet: 'Schutz vor Mehrfach-Accounts',
  id: 'ID',
  art: 'Art',
  name: 'Name',
  angelegt: 'Angelegt',
  passwort: 'Passwort',
  verknuepftes_pr0data_konto: 'Verknüpftes pr0data-Konto',
  zuerst: 'Zuerst',
  zuletzt: 'Zuletzt',
  karten_ids: 'Karten (IDs)',
  zeit: 'Zeit (UTC)',
  modus: 'Modus',
  ergebnis: 'Ergebnis',
  punkte: 'Punkte',
  gegner: 'Gegner',
  gegen_mensch: 'Gegen Mensch',
  dunkle_materie: 'Dunkle Materie',
  buchungen: 'Buchungen',
  besitz: 'Besitz',
  rueckseite_standard: 'Kartenrückseite (Standard)',
  rueckseite_je_deck: 'Kartenrückseite je Deck (Deck-ID)',
  hintergrund: 'Hintergrund',
  profilbild: 'Profilbild',
  zaehler: 'Zähler',
  nr: 'Nr.',
  text: 'Text',
  status: 'Status',
  antwort: 'Antwort',
  hinweis: 'Hinweis',
  spuren: 'Gespeicherte Spuren',
  markiert: 'Markiert',
  seit: 'Seit',
  grund: 'Grund',
  verdachtsfaelle: 'Verdachtsfälle',
  spiel: 'Spiel',
  at: 'Zeit (UTC)',
  delta: 'Änderung',
  reason: 'Grund',
  hide_hand_from_spectators: 'Karten vor Zuschauern verbergen',
}
const ORDER = Object.keys(LABELS)
const label = (k: string) => LABELS[k] ?? k
const rank = (k: string) => (ORDER.includes(k) ? ORDER.indexOf(k) : ORDER.length)
const ordered = (keys: Iterable<string>) => [...keys].sort((a, b) => rank(a) - rank(b))
const esc = (v: unknown) => String(v).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!)

type Obj = Record<string, unknown>
const isObj = (v: unknown): v is Obj => !!v && typeof v === 'object' && !Array.isArray(v)

function plain(v: unknown): string {
  if (v === null || v === undefined || v === '') return '–'
  if (v === true) return 'ja'
  if (v === false) return 'nein'
  if (Array.isArray(v)) return v.length ? v.map(plain).join(', ') : '–'
  if (isObj(v)) return Object.keys(v).length ? ordered(Object.keys(v)).map((k) => `${label(k)}: ${plain(v[k])}`).join('; ') : '–'
  return String(v)
}

/** Objekte als Liste, Listen von Objekten als Tabelle */
function toHtml(v: unknown): string {
  if (Array.isArray(v) && v.length && v.every(isObj)) {
    const cols = ordered(new Set(v.flatMap((r) => Object.keys(r))))
    return (
      '<table><thead><tr>' +
      cols.map((c) => `<th>${esc(label(c))}</th>`).join('') +
      '</tr></thead><tbody>' +
      v.map((row) => '<tr>' + cols.map((c) => `<td>${esc(plain(row[c]))}</td>`).join('') + '</tr>').join('') +
      '</tbody></table>'
    )
  }
  if (isObj(v) && Object.keys(v).length) {
    return '<dl>' + ordered(Object.keys(v)).map((k) => `<dt>${esc(label(k))}</dt><dd>${toHtml(v[k])}</dd>`).join('') + '</dl>'
  }
  return esc(plain(v))
}

export function readableHtml(d: Obj, name: string): string {
  const sections = ordered(Object.keys(d))
    .filter((k) => k !== 'erstellt' && k !== 'user_id')
    .map((k) => `<h2>${esc(label(k))}</h2>${toHtml(d[k])}`)
    .join('')
  return (
    `<!doctype html><html lang="de"><head><meta charset="utf-8"><title>Datenauskunft ${esc(name)}</title>` +
    '<style>body{font:14px/1.5 system-ui,sans-serif;max-width:900px;margin:24px auto;padding:0 16px;color:#111}h1{font-size:1.4rem}' +
    'h2{font-size:1.1rem;margin-top:28px;border-bottom:1px solid #ccc}table{border-collapse:collapse;width:100%;font-size:13px}' +
    'th,td{border:1px solid #ddd;padding:4px 6px;text-align:left;vertical-align:top}th{background:#f3f3f3}dt{font-weight:600;margin-top:6px}' +
    'dd{margin:0 0 4px 16px}</style></head><body><h1>Datenauskunft – pr0game Arena</h1>' +
    `<p>Gespeicherte Daten zu <b>${esc(name)}</b> (User-ID ${esc(d.user_id)}), erstellt am ${esc(d.erstellt)} UTC.</p>` +
    sections +
    '<p style="margin-top:32px;color:#666">Fragen: arena@kustodia.de</p></body></html>'
  )
}

export function downloadData(d: Obj, name: string, format: 'html' | 'json') {
  const base = `datenauskunft-${name.replace(/[^\w.-]+/g, '_')}-${String(d.erstellt ?? '').slice(0, 10)}`
  const [text, type] = format === 'json' ? [JSON.stringify(d, null, 2), 'application/json'] : [readableHtml(d, name), 'text/html']
  const a = document.createElement('a')
  a.href = URL.createObjectURL(new Blob([text], { type }))
  a.download = `${base}.${format}`
  document.body.append(a)
  a.click()
  a.remove()
  setTimeout(() => URL.revokeObjectURL(a.href), 1000)
}
