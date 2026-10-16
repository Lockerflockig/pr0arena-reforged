// Wertfelder je Kartenvorlage (Rahmen), aus den Kartenbildern vermessen. Darüber legt StatOverlay die
// aktuellen Werte aus den Kartendaten, weil die Werte im Kartenbild aufgedruckt sind.
// Alle Karten einer Vorlage haben die Ziffern pixelgenau an derselben Stelle; Holo-/Animiert-GIFs
// wie ihr PNG. Vermessen 2026-10-15 (Skript: helle Schrift im Wertebereich finden, mehrere Karten
// je Vorlage vergleichen). Artworks haben je Karte eine eigene Anordnung: `artworkLayouts.ts`.

import { ref } from 'vue'
import { ARTWORK_LAYOUTS } from './artworkLayouts'

export interface StatBox {
  /** Position und Größe in Prozent des Bildes */
  left: number
  top: number
  width: number
  height: number
}

export interface CardLayout {
  id: string
  /** Welche Bilder diese Vorlage haben (Pfad der Bild-URL) */
  match: RegExp
  /** Breite / Höhe des Bildes */
  aspect: number
  /** Schlüssel = Name der Eigenschaft, z.B. "REP" */
  boxes: Record<string, StatBox>
  /** Schriftgröße in Prozent der Bildbreite */
  fontSize: number
  /** Textabstand zum Feldrand in Prozent der *Bild*breite (CSS-padding in % bezieht sich aufs umgebende Element) */
  textInset: number
  fontFamily: string
  fontWeight: number
  color: string
  /** Rückfall, wenn die Farbe nicht messbar ist (Bildquelle ohne CORS) */
  background: string
}

/** Box aus Pixeln eines Bildes der Größe w × h */
function box(w: number, h: number, x: number, y: number, bw: number, bh: number): StatBox {
  return { left: (x / w) * 100, top: (y / h) * 100, width: (bw / w) * 100, height: (bh / h) * 100 }
}

// Classic, Common und Common-Holo (436 × 649). Ziffern stehen bei x 153–174 bzw. 328–349,
// Zeilen y 385–400 / 410–425 / 436–451 – bei allen geprüften Karten pixelgenau gleich.
const C_W = 436
const C_H = 649
const classicBox = (x: number, y: number) => box(C_W, C_H, x, y, 34, 22)

// Allstars, U6 Heroes, Unbreakable Bonds (500 × 750) – Common, Semi-Rare, Rainbow und Holo gleich.
// Ziffern bei x 98–122 bzw. 316–339, Zeilen y 424–437 / 462–475 / 501–514.
const M_W = 500
const M_H = 750
const modernBox = (x: number, y: number) => box(M_W, M_H, x, y, 34, 20)

// Classic Rainbow (+Holo), 436 × 649: Ziffern bei x 161–180 bzw. 324–343, Zeilen y 388 / 411 / 433, 14 px hoch, weiß.
const classicRainbowBox = (x: number, y: number) => box(C_W, C_H, x, y, 30, 20)
// Classic Semi-Rare (+Holo), 436 × 649: Ziffern bei x 158–179 bzw. 328–349, Zeilen y 374 / 399 / 425, 16 px hoch.
const classicSemiBox = (x: number, y: number) => box(C_W, C_H, x, y, 34, 22)

// U1L Common/Common-Holo (500 × 711). Ziffern bei x 103–127 bzw. 326–350, Zeilen y 437 / 471 / 504.
const U_W = 500
const U_H = 711
const u1lBox = (x: number, y: number) => box(U_W, U_H, x, y, 33, 19)
// U1L Rainbow/Semi-Rare (+Holo/Animiert), 500 × 750: Ziffern bei x 96–120 bzw. 331–354, 14 px hoch.
// Zeilen Rainbow y 461 / 496 / 531, Semi-Rare y 446 / 480 / 515.
const u1lRareBox = (x: number, y: number) => box(M_W, M_H, x, y, 33, 20)

/** Eckige Techno-Schrift der neueren Sets: nachgebaut mit Orbitron (frei, im Frontend gebündelt) */
const TECHNO_FONT = "'Orbitron', 'Segoe UI', Arial, sans-serif"

export const CARD_LAYOUTS: CardLayout[] = [
  {
    id: 'classic-common',
    match: /\/(common|common-holo)\/_?Folie\d+\.(png|gif)$/i,
    aspect: C_W / C_H,
    boxes: {
      REP: classicBox(149, 382),
      DIP: classicBox(149, 407),
      AGG: classicBox(149, 433),
      END: classicBox(324, 382),
      TAC: classicBox(324, 407),
      ACT: classicBox(324, 433),
    },
    // Ziffernhöhe 16 px → Schriftgröße ≈ 22 px bei 436 px Breite
    fontSize: (22 / C_W) * 100,
    textInset: (4 / C_W) * 100,
    // Aufgedruckt ist Segoe UI Semibold (Windows). Andere Systeme fallen auf eine ähnliche Sans zurück.
    fontFamily: "'Segoe UI', 'Selawik', 'Helvetica Neue', Arial, sans-serif",
    fontWeight: 600,
    color: 'rgb(178, 249, 249)',
    background: 'rgb(3, 5, 7)',
  },
  {
    id: 'modern',
    match: /\/(allstars|u6heroes|unbreakable_bonds)(-holo)?\/[^/]+_(common|semi_rare|rainbow_rare)(_holo)?\.(png|gif)$/i,
    aspect: M_W / M_H,
    boxes: {
      REP: modernBox(95, 421),
      DIP: modernBox(95, 459),
      AGG: modernBox(95, 498),
      END: modernBox(312, 421),
      TAC: modernBox(312, 459),
      ACT: modernBox(312, 498),
    },
    // Ziffernhöhe 14 px → Orbitron Bold 17 px (im Vergleich am nächsten am Original)
    fontSize: (17 / M_W) * 100,
    textInset: (3 / M_W) * 100,
    fontFamily: TECHNO_FONT,
    fontWeight: 700,
    color: 'rgb(242, 242, 244)',
    background: 'rgb(16, 32, 58)',
  },
  {
    id: 'classic-rainbow',
    match: /\/(rainbow|rainbow-holo)\/_?Folie\d+\.(png|gif)$/i,
    aspect: C_W / C_H,
    boxes: {
      REP: classicRainbowBox(157, 385),
      DIP: classicRainbowBox(157, 408),
      AGG: classicRainbowBox(157, 430),
      END: classicRainbowBox(320, 385),
      TAC: classicRainbowBox(320, 408),
      ACT: classicRainbowBox(320, 430),
    },
    // Ziffernhöhe 14 px (Common 16 px → 22 px Schrift)
    fontSize: (19 / C_W) * 100,
    textInset: (4 / C_W) * 100,
    fontFamily: "'Segoe UI', 'Selawik', 'Helvetica Neue', Arial, sans-serif",
    fontWeight: 600,
    color: 'rgb(255, 255, 255)',
    background: 'rgb(3, 14, 20)',
  },
  {
    id: 'classic-semi',
    match: /\/(semi-rare|semi-rare-holo)\/_?Folie\d+\.(png|gif)$/i,
    aspect: C_W / C_H,
    boxes: {
      REP: classicSemiBox(154, 371),
      DIP: classicSemiBox(154, 396),
      AGG: classicSemiBox(154, 422),
      END: classicSemiBox(324, 371),
      TAC: classicSemiBox(324, 396),
      ACT: classicSemiBox(324, 422),
    },
    fontSize: (22 / C_W) * 100,
    textInset: (4 / C_W) * 100,
    fontFamily: "'Segoe UI', 'Selawik', 'Helvetica Neue', Arial, sans-serif",
    fontWeight: 600,
    color: 'rgb(183, 255, 255)',
    background: 'rgb(1, 3, 6)',
  },
  {
    // U6 Heroes Gold (1024 × 1536): exakt die U6-Vorlage in doppelter Auflösung (Felder in Prozent → gleiche Werte)
    id: 'u6-gold',
    match: /\/u6heroes-gold\/[^/]+_gold\.(png|gif)$/i,
    aspect: M_W / M_H,
    boxes: {
      REP: modernBox(95, 421),
      DIP: modernBox(95, 459),
      AGG: modernBox(95, 498),
      END: modernBox(312, 421),
      TAC: modernBox(312, 459),
      ACT: modernBox(312, 498),
    },
    fontSize: (17 / M_W) * 100,
    textInset: (3 / M_W) * 100,
    fontFamily: TECHNO_FONT,
    fontWeight: 700,
    color: 'rgb(255, 255, 255)',
    background: 'rgb(109, 72, 9)',
  },
  {
    id: 'u1l-rainbow',
    match: /\/u1l(-holo)?\/[^/]+_rainbow_rare(_holo)?\.(png|gif)$/i,
    aspect: M_W / M_H,
    boxes: {
      REP: u1lRareBox(93, 458),
      DIP: u1lRareBox(93, 493),
      AGG: u1lRareBox(93, 528),
      END: u1lRareBox(328, 458),
      TAC: u1lRareBox(328, 493),
      ACT: u1lRareBox(328, 528),
    },
    fontSize: (17 / M_W) * 100,
    textInset: (3 / M_W) * 100,
    fontFamily: TECHNO_FONT,
    fontWeight: 700,
    color: 'rgb(255, 255, 255)',
    background: 'rgb(37, 15, 37)',
  },
  {
    id: 'u1l-semi',
    match: /\/u1l(-holo)?\/[^/]+_semi_rare(_holo)?\.(png|gif)$/i,
    aspect: M_W / M_H,
    boxes: {
      REP: u1lRareBox(93, 443),
      DIP: u1lRareBox(93, 477),
      AGG: u1lRareBox(93, 512),
      END: u1lRareBox(328, 443),
      TAC: u1lRareBox(328, 477),
      ACT: u1lRareBox(328, 512),
    },
    fontSize: (17 / M_W) * 100,
    textInset: (3 / M_W) * 100,
    fontFamily: TECHNO_FONT,
    fontWeight: 700,
    color: 'rgb(253, 253, 253)',
    background: 'rgb(12, 29, 55)',
  },
  {
    id: 'u1l-common',
    match: /\/u1l(-holo)?\/[^/]+_common(_holo)?\.(png|gif)$/i,
    aspect: U_W / U_H,
    boxes: {
      REP: u1lBox(100, 434),
      DIP: u1lBox(100, 468),
      AGG: u1lBox(100, 501),
      END: u1lBox(323, 434),
      TAC: u1lBox(323, 468),
      ACT: u1lBox(323, 501),
    },
    fontSize: (16 / U_W) * 100,
    textInset: (3 / U_W) * 100,
    fontFamily: TECHNO_FONT,
    fontWeight: 700,
    color: 'rgb(242, 243, 244)',
    background: 'rgb(12, 26, 46)',
  },
]

// Artworks und Tag-Team-Commons: je Bild eigene Felder; die Holo-Variante (`<set>-holo/<name>_holo.gif`) wie das PNG
const escapeRe = (t: string) => t.replace(/[.+^${}()|[\]\\?*]/g, '\\$&')
for (const [key, a] of Object.entries(ARTWORK_LAYOUTS)) {
  const slash = key.lastIndexOf('/')
  const dir = escapeRe(key.slice(0, slash))
  const name = escapeRe(key.slice(slash + 1))
  CARD_LAYOUTS.push({
    id: `artwork:${key}`,
    match: new RegExp(`/${dir}(-holo)?/${name}(_holo)?\\.(png|gif)$`, 'i'),
    aspect: 500 / 750,
    boxes: Object.fromEntries(Object.entries(a.boxes).map(([k, [left, top, width, height]]) => [k, { left, top, width, height }])),
    fontSize: a.fontSize,
    textInset: (2 / 500) * 100,
    fontFamily: a.techno ? TECHNO_FONT : "'Segoe UI', 'Selawik', 'Helvetica Neue', Arial, sans-serif",
    fontWeight: a.techno ? 700 : 600,
    color: a.color,
    background: a.background,
  })
}

// ---------- Layouts aus dem Dev-Panel (Klick-Werkzeug, `/live/card-layouts.json`) ----------
// Sie gehen den eingebauten vor; genauere Muster (ohne `*`, länger) zuerst.

/** Wie im Backend (`card_layouts.rs`) */
interface ServerLayout {
  id: string
  name: string
  pattern: string
  aspect: number
  boxes: Record<string, StatBox>
  font_size: number
  text_inset: number
  font: 'classic' | 'techno'
  font_weight: number
  color: string
  background: string
}

const CLASSIC_FONT = "'Segoe UI', 'Selawik', 'Helvetica Neue', Arial, sans-serif"

/** Muster mit `*` → regulärer Ausdruck über den ganzen Pfad (Groß-/Kleinschreibung egal) */
export function globToRegExp(pattern: string): RegExp {
  const body = pattern
    .split('*')
    .map((part) => part.replace(/[.+^${}()|[\]\\?]/g, '\\$&'))
    .join('.*')
  return new RegExp(`^${body}$`, 'i')
}

function fromServer(l: ServerLayout): CardLayout {
  return {
    id: `live:${l.id}`,
    match: globToRegExp(l.pattern),
    aspect: l.aspect,
    boxes: l.boxes,
    fontSize: l.font_size,
    textInset: l.text_inset,
    fontFamily: l.font === 'techno' ? TECHNO_FONT : CLASSIC_FONT,
    fontWeight: l.font_weight,
    color: l.color,
    background: l.background,
  }
}

/** Genauere Muster zuerst: weniger `*`, dann länger */
function specificity(pattern: string): [number, number] {
  return [(pattern.match(/\*/g) ?? []).length, -pattern.length]
}

export const serverLayouts = ref<CardLayout[]>([])

export async function loadServerLayouts() {
  try {
    const res = await fetch('/live/card-layouts.json', { cache: 'no-cache' })
    const list: unknown = res.ok ? await res.json() : []
    if (!Array.isArray(list)) return
    serverLayouts.value = (list as ServerLayout[])
      .slice()
      .sort((a, b) => {
        const [sa, sb] = [specificity(a.pattern), specificity(b.pattern)]
        return sa[0] - sb[0] || sa[1] - sb[1]
      })
      .map(fromServer)
  } catch {
    /* ohne Server-Layouts gelten die eingebauten */
  }
}

export function layoutFor(imageUrl: string): CardLayout | null {
  let path = imageUrl
  try {
    path = decodeURIComponent(new URL(imageUrl, location.href).pathname)
  } catch {
    /* ungültige URL – dann eben den Rohtext prüfen */
  }
  return serverLayouts.value.find((l) => l.match.test(path)) ?? CARD_LAYOUTS.find((l) => l.match.test(path)) ?? null
}
