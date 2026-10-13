import { t } from '../i18n'

/** Anzeigename eines Spielers – die KI heißt je nach Sprache „KI“ oder „AI“ (der Server schickt immer „KI“) */
export function playerName(p: { name: string; bot?: boolean }): string {
  return p.bot ? t('common.ai') : p.name
}
