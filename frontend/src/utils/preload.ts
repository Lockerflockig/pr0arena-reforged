// Ladebildschirm nach dem Login: Sounds, erster Musiktitel und Schriften vorab laden.
// Dauert es zu lange, geht es trotzdem weiter – Fehlendes lädt dann eben später nach.

import { preloadMusic, preloadSfx } from './audio'

const MAX_WAIT_MS = 10_000

export async function preloadAssets(onProgress: (share: number) => void): Promise<void> {
  const tasks: Promise<unknown>[] = [
    ...preloadSfx(),
    preloadMusic(),
    document.fonts.load('700 16px Orbitron'),
    document.fonts.load('16px "Space Grotesk Variable"'),
    document.fonts.load('400 16px "Space Mono"'),
  ]
  let done = 0
  onProgress(0)
  const tracked = tasks.map((t) =>
    t
      .catch(() => {})
      .finally(() => {
        done++
        onProgress(done / tasks.length)
      }),
  )
  await Promise.race([Promise.all(tracked), new Promise((r) => setTimeout(r, MAX_WAIT_MS))])
}
