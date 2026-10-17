// Profilbild vorbereiten: quadratisch aus der Mitte schneiden und auf 256 × 256 verkleinern.
// Der Server bekommt nur das kleine Bild (GIFs verlieren dabei die Animation).

/** Größte Datei, die wir überhaupt annehmen (vor dem Verkleinern) */
export const AVATAR_MAX_FILE = 5 * 1024 * 1024
const SIZE = 256

/** Bild als Base64 (ohne `data:`-Präfix), WebP wenn der Browser es kann, sonst PNG */
export async function prepareAvatar(file: File): Promise<string> {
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
