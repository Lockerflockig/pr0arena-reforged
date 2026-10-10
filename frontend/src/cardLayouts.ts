// Test: Kartenwerte überschreiben (Balancing).
//
// Die Karten sind fertige Bilder, die Werte sind aufgedruckt. Damit geänderte Werte (aus den Kartendaten)
// sichtbar werden, liegt über jedem Wertfeld ein kleines Feld mit dem aktuellen Wert. Dafür braucht
// jede Kartenvorlage ihre Koordinaten – die werden einmal von Hand vermessen (Pixel im Originalbild).
// Hintergrundfarbe der Felder: wird aus dem Bild gemessen (cardBackground.ts), sonst `background`.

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
  /** Seitenverhältnis des Bildes (Breite / Höhe) – das Overlay muss genau auf dem Bild liegen */
  aspect: number
  /** Wertfeld je Eigenschaft (Schlüssel = Name der Eigenschaft, z.B. "REP") */
  boxes: Record<string, StatBox>
  /** Schriftgröße in Prozent der Bildbreite */
  fontSize: number
  /** Abstand des Textes vom linken Feldrand in Prozent der Bildbreite
   *  (CSS rechnet padding in % immer von der Breite des umgebenden Elements = Bild, nicht vom Feld) */
  textInset: number
  fontFamily: string
  fontWeight: number
  color: string
  /** Rückfall, falls die Farbe nicht aus dem Bild gemessen werden kann (z.B. fremde Bildquelle ohne CORS) */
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

// U1L Common/Common-Holo (500 × 711). Ziffern bei x 103–127 bzw. 326–350, Zeilen y 437 / 471 / 504.
// (U1L Rainbow/Semi-Rare haben ein anderes Format – noch nicht vermessen.)
const U_W = 500
const U_H = 711
const u1lBox = (x: number, y: number) => box(U_W, U_H, x, y, 33, 19)

/** Eckige Techno-Schrift der neueren Sets: nachgebaut mit Orbitron (frei, im Frontend gebündelt) */
const TECHNO_FONT = "'Orbitron', 'Segoe UI', Arial, sans-serif"

export const CARD_LAYOUTS: CardLayout[] = [
  {
    id: 'classic-common',
    match: /\/(common|common-holo)\/Folie\d+\.(png|gif)$/i,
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

export function layoutFor(imageUrl: string): CardLayout | null {
  let path = imageUrl
  try {
    path = decodeURIComponent(new URL(imageUrl, location.href).pathname)
  } catch {
    /* ungültige URL – dann eben den Rohtext prüfen */
  }
  return CARD_LAYOUTS.find((l) => l.match.test(path)) ?? null
}
