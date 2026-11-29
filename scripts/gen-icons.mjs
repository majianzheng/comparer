// Generates application icons without any image dependency.
// Draws a rounded-square "diff" glyph and encodes PNG / ICO by hand.
import { deflateSync } from 'node:zlib'
import { mkdirSync, writeFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const root = resolve(dirname(fileURLToPath(import.meta.url)), '..')

const CRC_TABLE = (() => {
  const t = new Int32Array(256)
  for (let n = 0; n < 256; n++) {
    let c = n
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1
    t[n] = c
  }
  return t
})()

function crc32(buf) {
  let c = -1
  for (let i = 0; i < buf.length; i++) c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8)
  return (c ^ -1) >>> 0
}

function chunk(type, data) {
  const len = Buffer.alloc(4)
  len.writeUInt32BE(data.length, 0)
  const body = Buffer.concat([Buffer.from(type, 'ascii'), data])
  const crc = Buffer.alloc(4)
  crc.writeUInt32BE(crc32(body), 0)
  return Buffer.concat([len, body, crc])
}

function encodePng(width, height, rgba) {
  const ihdr = Buffer.alloc(13)
  ihdr.writeUInt32BE(width, 0)
  ihdr.writeUInt32BE(height, 4)
  ihdr[8] = 8 // bit depth
  ihdr[9] = 6 // RGBA
  const raw = Buffer.alloc((width * 4 + 1) * height)
  for (let y = 0; y < height; y++) {
    raw[y * (width * 4 + 1)] = 0
    rgba.copy(raw, y * (width * 4 + 1) + 1, y * width * 4, (y + 1) * width * 4)
  }
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', deflateSync(raw, { level: 9 })),
    chunk('IEND', Buffer.alloc(0))
  ])
}

function mix(c1, c2, t) {
  return [c1[0] + (c2[0] - c1[0]) * t, c1[1] + (c2[1] - c1[1]) * t, c1[2] + (c2[2] - c1[2]) * t]
}

// Signed distance of a rounded rect; <=0 inside
function roundRectDist(px, py, x0, y0, x1, y1, r) {
  const cx = (x0 + x1) / 2
  const cy = (y0 + y1) / 2
  const hx = (x1 - x0) / 2 - r
  const hy = (y1 - y0) / 2 - r
  const dx = Math.abs(px - cx) - hx
  const dy = Math.abs(py - cy) - hy
  const ox = Math.max(dx, 0)
  const oy = Math.max(dy, 0)
  return Math.sqrt(ox * ox + oy * oy) + Math.min(Math.max(dx, dy), 0) - r
}

function render(size) {
  const buf = Buffer.alloc(size * size * 4)
  const S = size
  const pad = S * 0.035
  const radius = S * 0.24
  const top = [0x4f, 0x9c, 0xff]
  const bottom = [0x1b, 0x62, 0xd6]

  // bars: left column (removed) and right column (added)
  const barH = S * 0.085
  const barR = barH / 2
  const leftX0 = S * 0.19
  const leftX1 = S * 0.53
  const rightX0 = S * 0.47
  const rightX1 = S * 0.81
  const ys = [0.26, 0.455, 0.65].map((v) => S * v)

  const ss = 3 // supersampling
  for (let y = 0; y < S; y++) {
    for (let x = 0; x < S; x++) {
      let r = 0, g = 0, b = 0, a = 0
      for (let sy = 0; sy < ss; sy++) {
        for (let sx = 0; sx < ss; sx++) {
          const px = x + (sx + 0.5) / ss
          const py = y + (sy + 0.5) / ss
          // background plate
          const bgD = roundRectDist(px, py, pad, pad, S - pad, S - pad, radius)
          let cr = 0, cg = 0, cb = 0, ca = 0
          if (bgD <= 0) {
            const c = mix(top, bottom, Math.min(1, Math.max(0, (px / S) * 0.65 + (py / S) * 0.55)))
            cr = c[0]; cg = c[1]; cb = c[2]; ca = 255
          }
          // glyph bars
          for (let i = 0; i < ys.length; i++) {
            const cy = ys[i]
            const isMid = i === 1
            const l = roundRectDist(px, py, leftX0, cy - barH / 2, isMid ? leftX1 - S * 0.1 : leftX1, cy + barH / 2, barR)
            const rr = roundRectDist(px, py, isMid ? rightX0 + S * 0.1 : rightX0, cy - barH / 2, rightX1, cy + barH / 2, barR)
            if (l <= 0) { cr = 255; cg = 255; cb = 255; ca = 255 }
            else if (rr <= 0) { cr = 0xf2; cg = 0xf8; cb = 0xff; ca = 255 }
          }
          r += cr; g += cg; b += cb; a += ca
        }
      }
      const n = ss * ss
      const i = (y * S + x) * 4
      buf[i] = Math.round(r / n)
      buf[i + 1] = Math.round(g / n)
      buf[i + 2] = Math.round(b / n)
      buf[i + 3] = Math.round(a / n)
    }
  }
  return buf
}

function ico(pngs) {
  const count = pngs.length
  const header = Buffer.alloc(6)
  header.writeUInt16LE(0, 0)
  header.writeUInt16LE(1, 2)
  header.writeUInt16LE(count, 4)
  const entries = Buffer.alloc(16 * count)
  let offset = 6 + 16 * count
  const blobs = []
  pngs.forEach((p, idx) => {
    const e = idx * 16
    entries[e] = p.w >= 256 ? 0 : p.w
    entries[e + 1] = p.h >= 256 ? 0 : p.h
    entries[e + 2] = 0
    entries[e + 3] = 0
    entries.writeUInt16LE(1, e + 4)
    entries.writeUInt16LE(32, e + 6)
    entries.writeUInt32LE(p.data.length, e + 8)
    entries.writeUInt32LE(offset, e + 12)
    offset += p.data.length
    blobs.push(p.data)
  })
  return Buffer.concat([header, entries, ...blobs])
}

const outDir = resolve(root, 'src-tauri/icons')
mkdirSync(outDir, { recursive: true })

const sizes = [16, 24, 32, 48, 64, 128, 256, 512]
const pngs = new Map()
for (const s of sizes) pngs.set(s, encodePng(s, s, render(s)))

writeFileSync(resolve(outDir, '32x32.png'), pngs.get(32))
writeFileSync(resolve(outDir, '128x128.png'), pngs.get(128))
writeFileSync(resolve(outDir, '128x128@2x.png'), pngs.get(256))
writeFileSync(resolve(outDir, 'icon.png'), pngs.get(512))
writeFileSync(
  resolve(outDir, 'icon.ico'),
  ico([16, 24, 32, 48, 64, 128, 256].map((s) => ({ w: s, h: s, data: pngs.get(s) })))
)

// a small copy for the in-app title bar
mkdirSync(resolve(root, 'src/assets'), { recursive: true })
writeFileSync(resolve(root, 'src/assets/logo.png'), pngs.get(128))

console.log('icons written to src-tauri/icons')
