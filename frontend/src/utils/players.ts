import { t } from '../i18n'

/** Anzeigename eines Spielers; KI ohne Namen heißt je nach Sprache „KI“ oder „AI“ */
export function playerName(p: { name: string; bot?: boolean }): string {
  return p.bot && !p.name ? t('common.ai') : p.name
}
