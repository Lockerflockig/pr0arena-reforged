import type { Card, Trait } from '../types/game'

/**
 * Holt den Wert eines Traits aus einer Karte
 * @param card Die Karte
 * @param trait Der Trait-Name (z.B. "Reputation")
 * @returns Der Wert als Number
 */
export function getTraitValue(card: Card, trait: Trait): number {
  const combatValue = card.combat_values.find(cv => cv.unit === trait)
  return combatValue ? parseInt(combatValue.value, 10) : 0
}

/**
 * Alle verfügbaren Traits einer Karte
 */
export function getAllTraits(card: Card): Trait[] {
  return card.combat_values.map(cv => cv.unit as Trait)
}

/**
 * Trait-Label Mapping für UI (optional, falls Server keine Labels sendet)
 * Die Unit-Namen kommen dynamisch vom Server
 */
export function getTraitLabel(trait: string): string {
  // Fallback: Erste 3 Buchstaben uppercase
  const fallbackLabels: Record<string, string> = {
    'Reputation': 'REP',
    'Diplomatie': 'DIP',
    'Aggressivität': 'AGG',
    'Ausdauer': 'END',
    'Taktik': 'TAC',
    'Aktivität': 'ACT'
  }
  return fallbackLabels[trait] || trait.substring(0, 3).toUpperCase()
}
