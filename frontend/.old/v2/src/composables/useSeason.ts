/**
 * Composable für Season/Theme Zugriff
 */
import { computed } from 'vue'
import { activeTheme, getActiveTheme, type SeasonTheme } from '../config/seasons'

export function useSeason() {
  const theme = computed<SeasonTheme>(() => getActiveTheme())

  const background = computed(() => theme.value.background)
  const seasonId = computed(() => theme.value.id)
  const seasonName = computed(() => theme.value.name)
  const flyingAnimation = computed(() => theme.value.flyingAnimation)
  const victoryEffects = computed(() => theme.value.victoryEffects)

  // CSS Variable für Background
  const backgroundStyle = computed(() => ({
    backgroundImage: `url('${theme.value.background}')`
  }))

  return {
    theme,
    background,
    seasonId,
    seasonName,
    flyingAnimation,
    victoryEffects,
    backgroundStyle
  }
}

// Direkter Export des aktiven Themes
export { activeTheme }
