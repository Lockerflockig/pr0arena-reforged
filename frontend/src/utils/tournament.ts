import type { TournamentView } from '../protocol'
import { t } from '../i18n'

/** Woher die Decks kommen: eigene Decks, ein Draft für alle oder Draft vor jedem Match */
export function deckSource(x: TournamentView): string {
  return x.own_decks ? t('tournament.ownDecks') : x.draft_once ? t('tournament.draftOnce') : t('tournament.draftPerMatch')
}

/** „KO · Best of 1, Finale Best of 3“ bzw. „Best of 3“ bei 2 Spielern */
export function tournamentFormat(x: TournamentView): string {
  if (x.max_players === 2) return t('tournament.bestOf', { n: x.best_of_two })
  if (x.best_of_rounds === x.best_of_final) return t('tournament.ko', { n: x.best_of_rounds })
  return t('tournament.koFinal', { n: x.best_of_rounds, f: x.best_of_final })
}
