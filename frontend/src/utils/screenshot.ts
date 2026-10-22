// Screenshot für eine Meldung: auf höchstens 1600 px (lange Seite) verkleinern und als JPEG neu kodieren.
// Das Neukodieren entfernt nebenbei Metadaten wie den Aufnahmeort von Handyfotos.

/** Größte Datei, die wir überhaupt annehmen (vor dem Verkleinern) */
export const SCREENSHOT_MAX_FILE = 20 * 1024 * 1024
/** Wie der Server (tickets::MAX_IMAGES) */
export const MAX_SCREENSHOTS = 3
/** Wie der Server (tickets::MAX_IMAGE_BYTES) */
const MAX_BYTES = 1536 * 1024
const MAX_SIDE = 1600

/** Base64 (ohne `data:`-Präfix) und eine Vorschau-URL (zum Freigeben mit `URL.revokeObjectURL`) */
export async function prepareScreenshot(file: File): Promise<{ data: string; url: string }> {
  if (file.size > SCREENSHOT_MAX_FILE) throw new Error('zu groß')
  const bitmap = await createImageBitmap(file)
  let blob: Blob | null = null
  // erst normal, dann kleiner und stärker komprimiert, bis es unter die Grenze passt
  for (const [side, quality] of [
    [MAX_SIDE, 0.85],
    [1280, 0.75],
    [960, 0.65],
  ] as const) {
    const scale = Math.min(1, side / Math.max(bitmap.width, bitmap.height))
    const canvas = document.createElement('canvas')
    canvas.width = Math.round(bitmap.width * scale)
    canvas.height = Math.round(bitmap.height * scale)
    const ctx = canvas.getContext('2d')
    if (!ctx) throw new Error('kein Canvas')
    ctx.imageSmoothingQuality = 'high'
    ctx.drawImage(bitmap, 0, 0, canvas.width, canvas.height)
    blob = await new Promise<Blob | null>((ok) => canvas.toBlob(ok, 'image/jpeg', quality))
    if (blob && blob.size <= MAX_BYTES) break
  }
  bitmap.close()
  if (!blob || blob.size > MAX_BYTES) throw new Error('nicht umwandelbar')
  const dataUrl = await new Promise<string>((ok, fail) => {
    const reader = new FileReader()
    reader.onload = () => ok(String(reader.result))
    reader.onerror = () => fail(reader.error)
    reader.readAsDataURL(blob)
  })
  return { data: dataUrl.slice(dataUrl.indexOf(',') + 1), url: URL.createObjectURL(blob) }
}
