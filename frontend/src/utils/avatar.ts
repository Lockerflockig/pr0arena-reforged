// Profilbild vorbereiten: quadratisch aus der Mitte schneiden und auf 256 × 256 verkleinern.
// Animationen (GIF, animiertes WebP) gehen unverändert an den Server, der jedes Bild einzeln
// verkleinert (Animation bleibt). Erkannt am Inhalt – viele „GIFs“ aus Chats sind in Wahrheit WebP.

/** Größte Datei, die wir überhaupt annehmen (vor dem Verkleinern) */
export const AVATAR_MAX_FILE = 5 * 1024 * 1024
const SIZE = 256

/** Bild als Base64 (ohne `data:`-Präfix), WebP wenn der Browser es kann, sonst PNG */
export async function prepareAvatar(file: File): Promise<string> {
  if (isAnimation(new Uint8Array(await file.slice(0, 32).arrayBuffer()))) return toBase64(file)
  const bitmap = await createImageBitmap(file)
  const side = Math.min(bitmap.width, bitmap.height)
  const canvas = document.createElement('canvas')
  canvas.width = SIZE
  canvas.height = SIZE
  const ctx = canvas.getContext('2d')
  if (!ctx) throw new Error('kein Canvas')
  ctx.imageSmoothingQuality = 'high'
  ctx.drawImage(bitmap, (bitmap.width - side) / 2, (bitmap.height - side) / 2, side, side, 0, 0, SIZE, SIZE)
  bitmap.close()
  const blob = await new Promise<Blob | null>((ok) => canvas.toBlob(ok, 'image/webp', 0.85))
  if (!blob) throw new Error('nicht umwandelbar')
  return toBase64(blob)
}

const ascii = (b: Uint8Array, from: number, to: number) => String.fromCharCode(...b.subarray(from, to))

/** GIF (auch einbildrig) oder WebP mit Animations-Bit im erweiterten Kopf (VP8X) */
export function isAnimation(head: Uint8Array): boolean {
  if (ascii(head, 0, 4) === 'GIF8') return true
  return ascii(head, 0, 4) === 'RIFF' && ascii(head, 8, 16) === 'WEBPVP8X' && ((head[20] ?? 0) & 0x02) !== 0
}

async function toBase64(blob: Blob): Promise<string> {
  const url = await new Promise<string>((ok, fail) => {
    const reader = new FileReader()
    reader.onload = () => ok(String(reader.result))
    reader.onerror = () => fail(reader.error)
    reader.readAsDataURL(blob)
  })
  return url.slice(url.indexOf(',') + 1)
}

/** Eigenes (hochgeladenes) Bild statt dem von pr0data */
export const isOwnAvatar = (url: string | undefined) => !!url?.startsWith('/avatars/')
