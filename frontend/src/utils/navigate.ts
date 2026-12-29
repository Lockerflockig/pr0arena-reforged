/** Seite verlassen, ohne Eintrag im Verlauf („Zurück“ führt sonst wieder hierher und gleich wieder weg) */
export function leaveTo(url: string) {
  window.location.replace(url)
}
