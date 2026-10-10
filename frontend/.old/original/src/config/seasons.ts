/**
 * Seasons/Events Configuration
 *
 * Konfiguriert saisonale Themes wie Weihnachten, Silvester, etc.
 */

export type SeasonId = 'default' | 'christmas' | 'newyear' | 'halloween' | 'easter' | 'summer'

// Effekt-Typen für Victory Screen
export type VictoryEffectType = 'fireworks' | 'snow' | 'confetti' | 'sparkles' | 'leaves' | 'petals'
export type LossEffectType = 'rain' | 'hail' | 'ashes' | 'tears'

export interface FlyingAnimation {
  enabled: boolean
  image: string           // Pfad zum Bild
  width: number           // Breite in px
  height: number          // Höhe in px
  trailColor: string      // Farbe des Trails
}

export interface VictoryEffects {
  winEffect: VictoryEffectType   // Visueller Effekt bei Sieg
  loseEffect: LossEffectType     // Visueller Effekt bei Niederlage
  winColors: string[]            // Partikel-Farben bei Sieg
  loseColors: string[]           // Partikel-Farben bei Niederlage
}

export interface SeasonTheme {
  id: SeasonId
  name: string
  background: string
  flyingAnimation: FlyingAnimation
  victoryEffects: VictoryEffects
}

// Theme Definitionen
const themes: Record<SeasonId, SeasonTheme> = {
  default: {
    id: 'default',
    name: 'Standard',
    background: '/images/background1.png',
    flyingAnimation: {
      enabled: false,
      image: '',
      width: 400,
      height: 160,
      trailColor: 'rgba(255, 150, 50, 0.6)'
    },
    victoryEffects: {
      winEffect: 'fireworks',
      loseEffect: 'rain',
      winColors: ['#ffd700', '#ff6b6b', '#4ecdc4', '#a855f7', '#00ff00'],
      loseColors: ['#4a90d9', '#6ba3e0', '#87b5e8', '#a0c4ed']
    }
  },

  christmas: {
    id: 'christmas',
    name: 'Weihnachten',
    background: '/images/christmas.png',
    flyingAnimation: {
      enabled: true,
      image: '/images/santa-sleigh.png',
      width: 400,
      height: 160,
      trailColor: 'rgba(255, 150, 50, 0.6)'
    },
    victoryEffects: {
      winEffect: 'snow',
      loseEffect: 'hail',
      winColors: ['#ffffff', '#e0f0ff', '#c0e0ff', '#a0d0ff'],
      loseColors: ['#b0c4de', '#87ceeb', '#add8e6', '#dcdcdc']
    }
  },

  newyear: {
    id: 'newyear',
    name: 'Silvester',
    background: '/images/background1.png',
    flyingAnimation: {
      enabled: true,
      image: '/images/rocket.png',
      width: 300,
      height: 150,
      trailColor: 'rgba(255, 200, 50, 0.8)'
    },
    victoryEffects: {
      winEffect: 'fireworks',
      loseEffect: 'rain',
      winColors: ['#ffd700', '#ff6b6b', '#4ecdc4', '#a855f7', '#ffffff'],
      loseColors: ['#4a90d9', '#6ba3e0', '#555555', '#444444']
    }
  },

  halloween: {
    id: 'halloween',
    name: 'Halloween',
    background: '/images/backgrounds/halloween.png',
    flyingAnimation: {
      enabled: true,
      image: '/images/seasonal/witch.png',
      width: 350,
      height: 200,
      trailColor: 'rgba(138, 43, 226, 0.6)'
    },
    victoryEffects: {
      winEffect: 'sparkles',
      loseEffect: 'ashes',
      winColors: ['#ff6600', '#8b00ff', '#00ff00', '#ffff00'],
      loseColors: ['#333333', '#444444', '#555555', '#222222']
    }
  },

  easter: {
    id: 'easter',
    name: 'Ostern',
    background: '/images/backgrounds/easter.png',
    flyingAnimation: {
      enabled: true,
      image: '/images/seasonal/bunny.png',
      width: 250,
      height: 200,
      trailColor: 'rgba(255, 192, 203, 0.6)'
    },
    victoryEffects: {
      winEffect: 'petals',
      loseEffect: 'rain',
      winColors: ['#ff69b4', '#98fb98', '#87ceeb', '#ffff00', '#dda0dd'],
      loseColors: ['#4a90d9', '#6ba3e0', '#888888', '#666666']
    }
  },

  summer: {
    id: 'summer',
    name: 'Sommer',
    background: '/images/backgrounds/summer.png',
    flyingAnimation: {
      enabled: true,
      image: '/images/seasonal/ufo.png',
      width: 300,
      height: 150,
      trailColor: 'rgba(0, 255, 150, 0.6)'
    },
    victoryEffects: {
      winEffect: 'confetti',
      loseEffect: 'rain',
      winColors: ['#ffdd00', '#ff6b35', '#00d4ff', '#7fff00', '#ff69b4'],
      loseColors: ['#4a90d9', '#6ba3e0', '#888888', '#666666']
    }
  }
}

/**
 * Holt das aktive Season Theme basierend auf VITE_SEASON env variable
 */
export function getActiveTheme(): SeasonTheme {
  const seasonId = (import.meta.env.VITE_SEASON as SeasonId) || 'default'
  return themes[seasonId] || themes.default
}

/**
 * Holt ein spezifisches Theme
 */
export function getTheme(seasonId: SeasonId): SeasonTheme {
  return themes[seasonId] || themes.default
}

/**
 * Liste aller verfügbaren Themes
 */
export function getAllThemes(): SeasonTheme[] {
  return Object.values(themes)
}

/**
 * Prüft ob ein Theme existiert
 */
export function isValidSeason(seasonId: string): seasonId is SeasonId {
  return seasonId in themes
}

// Export des aktiven Themes für einfachen Zugriff
export const activeTheme = getActiveTheme()
