/**
 * Generates application & UI icons from the Cosmic Stellaria 16x16 pixel emblem.
 *
 * Outputs:
 *   - launcher-rs/assets/icon.png
 *   - launcher-rs/assets/icon.ico
 *   - public/assets/favicon.png
 *   - launcher/ui/assets/favicon.png (if dist exists)
 *
 * Run:
 *   node --experimental-strip-types scripts/make-icon.ts
 */

import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { deflateSync } from "node:zlib";

const __dirname = dirname(fileURLToPath(import.meta.url));
const ROOT = resolve(__dirname, "..");

const GRID = [
  ".kkkkkkkkkkkkkk.",
  "kttttttttttttttk",
  "kbbbbbbbbbbwbbbk",
  "kbbbbbbbbwbbwbbk",
  "kbbbbbccccbbbyyk",
  "kbbbbccccccbyybk",
  "kbbbccvvcccyybbk",
  "kbbbcvvvvcyybbbk",
  "kbyyyvvccybbbbbk",
  "kyybbccccbbbbbbk",
  "kbbbbbbwbbbbbbbk",
  "kbbwbbbbbbbbbbbk",
  "kbbbbbbbbbbbwbwk",
  "kbbbbbbbbbbbbbbk",
  "kddddddddddddddk",
  ".kkkkkkkkkkkkkk.",
] as const;

type Rgba = readonly [number, number, number, number];

const PALETTE: Record<string, Rgba> = {
  ".": [0x00, 0x00, 0x00, 0x00],
  k: [0x07, 0x08, 0x11, 0xff],
  t: [0x2e, 0x25, 0x6e, 0xff],
  b: [0x1b, 0x16, 0x42, 0xff],
  d: [0x0f, 0x0c, 0x29, 0xff],
  c: [0x3b, 0xe2, 0xf5, 0xff],
  v: [0xa7, 0x8b, 0xfa, 0xff],
  y: [0xfd, 0xe0, 0x47, 0xff],
  w: [0xff, 0xff, 0xff, 0xff],
};

const CRC_TABLE = (() => {
  const t = new Uint32Array(256);
  for (let i = 0; i < 256; i++) {
    let c = i;
    for (let k = 0; k < 8; k++) {
      c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
    t[i] = c >>> 0;
  }
  return t;
})();

function crc32(buf: Uint8Array): number {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  }
  return (c ^ 0xffffffff) >>> 0;
}

function pngChunk(tag: string, data: Buffer): Buffer {
  const tagBuf = Buffer.from(tag, "ascii");
  const lenBuf = Buffer.alloc(4);
  lenBuf.writeUInt32BE(data.length, 0);
  const crcInput = Buffer.concat([tagBuf, data]);
  const crcBuf = Buffer.alloc(4);
  crcBuf.writeUInt32BE(crc32(crcInput), 0);
  return Buffer.concat([lenBuf, tagBuf, data, crcBuf]);
}

function pixel(x: number, y: number): Rgba {
  const ch = GRID[y]?.[x] ?? "b";
  return PALETTE[ch] ?? PALETTE.b;
}

function makePng(size: number, scale: number): Buffer {
  const stride = 1 + size * 4;
  const raw = Buffer.alloc(size * stride);
  for (let py = 0; py < size; py++) {
    const rowOff = py * stride;
    raw[rowOff] = 0;
    for (let px = 0; px < size; px++) {
      const [r, g, b, a] = pixel(Math.floor(px / scale), Math.floor(py / scale));
      const pOff = rowOff + 1 + px * 4;
      raw[pOff] = r;
      raw[pOff + 1] = g;
      raw[pOff + 2] = b;
      raw[pOff + 3] = a;
    }
  }
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  ihdr[10] = 0;
  ihdr[11] = 0;
  ihdr[12] = 0;

  const idat = deflateSync(raw, { level: 9 });
  const sig = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  return Buffer.concat([
    sig,
    pngChunk("IHDR", ihdr),
    pngChunk("IDAT", idat),
    pngChunk("IEND", Buffer.alloc(0)),
  ]);
}

function makeIco(sizes = [16, 32, 48, 64, 128, 256]): Buffer {
  const blobs = sizes.map((s) => ({ size: s, blob: makePng(s, s / 16) }));
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2);
  header.writeUInt16LE(blobs.length, 4);

  const entries: Buffer[] = [];
  let offset = 6 + 16 * blobs.length;
  for (const { size, blob } of blobs) {
    const dim = size >= 256 ? 0 : size;
    const entry = Buffer.alloc(16);
    entry[0] = dim;
    entry[1] = dim;
    entry[2] = 0;
    entry[3] = 0;
    entry.writeUInt16LE(1, 4);
    entry.writeUInt16LE(32, 6);
    entry.writeUInt32LE(blob.length, 8);
    entry.writeUInt32LE(offset, 12);
    entries.push(entry);
    offset += blob.length;
  }
  return Buffer.concat([header, ...entries, ...blobs.map((b) => b.blob)]);
}

function main(): void {
  const icon64 = makePng(64, 4);
  const fav32 = makePng(32, 2);
  const iconIco = makeIco();

  const pIcon = resolve(ROOT, "launcher-rs", "assets", "icon.png");
  const pIco = resolve(ROOT, "launcher-rs", "assets", "icon.ico");
  const pPubFav = resolve(ROOT, "public", "assets", "favicon.png");
  const pUiFav = resolve(ROOT, "launcher", "ui", "assets", "favicon.png");

  mkdirSync(dirname(pIcon), { recursive: true });
  mkdirSync(dirname(pPubFav), { recursive: true });
  writeFileSync(pIcon, icon64);
  writeFileSync(pIco, iconIco);
  writeFileSync(pPubFav, fav32);
  console.log(`wrote ${pIcon} (${icon64.length} bytes)`);
  console.log(`wrote ${pIco} (${iconIco.length} bytes)`);
  console.log(`wrote ${pPubFav} (${fav32.length} bytes)`);
  if (existsSync(dirname(pUiFav))) {
    writeFileSync(pUiFav, fav32);
    console.log(`wrote ${pUiFav} (${fav32.length} bytes)`);
  }
}

main();
