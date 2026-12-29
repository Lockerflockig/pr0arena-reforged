// Laufzeit-Konfiguration aus /config.js (im Docker-Image beim Start erzeugt),
// damit dasselbe Image in jeder Umgebung läuft.

interface ArenaConfig {
  /** Wohin „Mit pr0data anmelden“ führt (pr0data bzw. devapi); leer = Knopf aus */
  loginUrl?: string
  /** Eigene Konten (Name + Passwort): '1' = an */
  ownLogin?: string | boolean
}

const cfg: ArenaConfig = (window as unknown as { arenaConfig?: ArenaConfig }).arenaConfig ?? {}

export const loginUrl = cfg.loginUrl ?? 'https://tcg.pr0data.com'
export const ownLogin = cfg.ownLogin === true || cfg.ownLogin === '1'
/** Eigene Datenschutzerklärung nur mit eigenen Konten – sonst übernimmt pr0data das */
export const showPrivacy = ownLogin
/** Nur pr0data-Login: wer nicht angemeldet ist, wird direkt dorthin geschickt */
export const redirectToLogin = !ownLogin && !!loginUrl
