// Seltenheit von Karten (Booster-Packs, Draft): Anzeigename und Stufe für Leuchten und Farbe
import { tMaybe } from '../i18n'

/** Name der Seltenheit (Version), z.B. „Common Holo“ */
export const rarityName = (version: string) => tMaybe(`boosters.rarity.${version}`, version)

/** Stufe für Effekte aus dem Rang (Reihenfolge `RARITIES` im Backend): 0 gewöhnlich, 1 selten, 2 Rainbow, 3 Artwork/Gold und besser */
export const rarityTier = (rank: number) => (rank >= 6 ? 3 : rank >= 4 ? 2 : rank >= 2 ? 1 : 0)
