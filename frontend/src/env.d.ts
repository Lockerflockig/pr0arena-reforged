/// <reference types="vite/client" />

interface ImportMetaEnv {
  /** Optional: anderer WebSocket-Server (Standard: gleiche Origin, `/ws`) */
  readonly VITE_WS_URL?: string
  readonly VITE_DEBUG?: string
  readonly VITE_LOG_LEVEL?: 'none' | 'error' | 'warn' | 'info' | 'debug'
  /** Saison-Theme: default, christmas, newyear, halloween, easter, summer */
  readonly VITE_SEASON?: string
}

interface ImportMeta {
  readonly env: ImportMetaEnv
}
