// Laufzeit-Konfiguration aus /config.js (im Docker-Image beim Start erzeugt),
// damit dasselbe Image in jeder Umgebung läuft.

interface ArenaConfig {
  /** Wohin „Anmelden“ führt (pr0data bzw. devapi) */
  loginUrl?: string
}

const cfg: ArenaConfig = (window as unknown as { arenaConfig?: ArenaConfig }).arenaConfig ?? {}

export const loginUrl = cfg.loginUrl || 'https://tcg.pr0data.com'
