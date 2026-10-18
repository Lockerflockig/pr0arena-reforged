import { describe, expect, it } from 'vitest'
import { isAnimation } from '../avatar'

const bytes = (text: string, extra: number[] = []) => new Uint8Array([...text].map((c) => c.charCodeAt(0)).concat(extra))

describe('isAnimation', () => {
  it('erkennt GIFs am Inhalt', () => {
    expect(isAnimation(bytes('GIF89a'))).toBe(true)
    expect(isAnimation(bytes('GIF87a'))).toBe(true)
  })

  it('erkennt animiertes WebP am Animations-Bit', () => {
    const head = (flags: number) => bytes('RIFF\0\0\0\0WEBPVP8X\x0a\0\0\0', [flags, 0, 0, 0])
    expect(isAnimation(head(0x02))).toBe(true)
    expect(isAnimation(head(0x10))).toBe(false)
  })

  it('normale Bilder werden im Browser verkleinert', () => {
    expect(isAnimation(bytes('RIFF\0\0\0\0WEBPVP8 '))).toBe(false)
    expect(isAnimation(new Uint8Array([0x89, 0x50, 0x4e, 0x47]))).toBe(false)
    expect(isAnimation(new Uint8Array([]))).toBe(false)
  })
})
