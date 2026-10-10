type LogLevel = 'none' | 'error' | 'warn' | 'info' | 'debug'

const LOG_LEVELS: Record<LogLevel, number> = {
  none: 0,
  error: 1,
  warn: 2,
  info: 3,
  debug: 4
}

function getLogLevel(): number {
  const level = (import.meta.env.VITE_LOG_LEVEL || 'info') as LogLevel
  return LOG_LEVELS[level] ?? LOG_LEVELS.info
}

function isDebugMode(): boolean {
  return import.meta.env.VITE_DEBUG === 'true'
}

const currentLevel = getLogLevel()

export const logger = {
  debug(...args: unknown[]) {
    if (currentLevel >= LOG_LEVELS.debug) {
      console.log('[DEBUG]', ...args)
    }
  },

  info(...args: unknown[]) {
    if (currentLevel >= LOG_LEVELS.info) {
      console.log('[INFO]', ...args)
    }
  },

  warn(...args: unknown[]) {
    if (currentLevel >= LOG_LEVELS.warn) {
      console.warn('[WARN]', ...args)
    }
  },

  error(...args: unknown[]) {
    if (currentLevel >= LOG_LEVELS.error) {
      console.error('[ERROR]', ...args)
    }
  },

  // Spezielle Log-Methoden für bestimmte Bereiche
  ws(...args: unknown[]) {
    if (currentLevel >= LOG_LEVELS.debug) {
      console.log('[WebSocket]', ...args)
    }
  },

  game(...args: unknown[]) {
    if (currentLevel >= LOG_LEVELS.debug) {
      console.log('[GameStore]', ...args)
    }
  },

  view(...args: unknown[]) {
    if (currentLevel >= LOG_LEVELS.debug) {
      console.log('[View]', ...args)
    }
  }
}

export { isDebugMode }
