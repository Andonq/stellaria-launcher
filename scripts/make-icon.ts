// Generates the dark-minimalist Stellaria Launcher icon (obsidian squircle + white 4-point star).
// Outputs:
// - launcher-rs/assets/icon.png (64x64)
// - launcher-rs/assets/icon.ico (16, 32, 48, 64, 128, 256)
// - public/assets/favicon.png (32x32)
// - launcher/ui/assets/favicon.png (32x32, if directory exists)

import fs from "node:fs";
import path from "node:path";
import zlib from "node:zlib";
import { fileURLToPath } from "node:url";

const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const ROOT = path.resolve(__dirname, "..");

const CRC_TABLE = (() => {
  const table = new Uint32Array(256);
  for (let n = 0; n < 256; n++) {
    let c = n;
    for (let k = 0; k < 8; k++) {
      c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    }
    table[n] = c >>> 0;
  }
  return table;
})();

function crc32(buf: Buffer): number {
  let c = 0xffffffff;
  for (let i = 0; i < buf.length; i++) {
    c = CRC_TABLE[(c ^ buf[i]) & 0xff] ^ (c >>> 8);
  }
  return (c ^ 0xffffffff) >>> 0;
}

function pngChunk(type: string, data: Buffer): Buffer {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length, 0);
  const typeBuf = Buffer.from(type, "ascii");
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(Buffer.concat([typeBuf, data])), 0);
  return Buffer.concat([len, typeBuf, data, crc]);
}

function encodePngRgba(width: number, height: number, rgba: Uint8Array): Buffer {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(width, 0);
  ihdr.writeUInt32BE(height, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 6; // RGBA
  ihdr[10] = 0;
  ihdr[11] = 0;
  ihdr[12] = 0;

  const stride = width * 4 + 1;
  const raw = Buffer.alloc(stride * height);
  for (let y = 0; y < height; y++) {
    raw[y * stride] = 0;
    const srcOff = y * width * 4;
    Buffer.from(rgba.buffer, rgba.byteOffset + srcOff, width * 4).copy(raw, y * stride + 1);
  }

  const idat = zlib.deflateSync(raw, { level: 9 });
  const sig = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  return Buffer.concat([sig, pngChunk("IHDR", ihdr), pngChunk("IDAT", idat), pngChunk("IEND", Buffer.alloc(0))]);
}

function encodeIco(frames: Array<{ size: number; png: Buffer }>): Buffer {
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);
  header.writeUInt16LE(1, 2); // ICON
  header.writeUInt16LE(frames.length, 4);

  const dirEntries: Buffer[] = [];
  let offset = 6 + frames.length * 16;
  for (const frame of frames) {
    const entry = Buffer.alloc(16);
    entry[0] = frame.size >= 256 ? 0 : frame.size;
    entry[1] = frame.size >= 256 ? 0 : frame.size;
    entry[2] = 0;
    entry[3] = 0;
    entry.writeUInt16LE(1, 4);
    entry.writeUInt16LE(32, 6);
    entry.writeUInt32LE(frame.png.length, 8);
    entry.writeUInt32LE(offset, 12);
    dirEntries.push(entry);
    offset += frame.png.length;
  }

  return Buffer.concat([header, ...dirEntries, ...frames.map((f) => f.png)]);
}

function roundedBoxSdf(x: number, y: number, half: number, radius: number): number {
  const qx = Math.abs(x) - (half - radius);
  const qy = Math.abs(y) - (half - radius);
  const outDist = Math.hypot(Math.max(qx, 0), Math.max(qy, 0));
  const inDist = Math.min(Math.max(qx, qy), 0);
  return outDist + inDist - radius;
}

function blendOver(
  dstR: number,
  dstG: number,
  dstB: number,
  dstA: number,
  srcR: number,
  srcG: number,
  srcB: number,
  srcA: number
): [number, number, number, number] {
  const outA = srcA + dstA * (1 - srcA);
  if (outA <= 1e-6) return [0, 0, 0, 0];
  const r = (srcR * srcA + dstR * dstA * (1 - srcA)) / outA;
  const g = (srcG * srcA + dstG * dstA * (1 - srcA)) / outA;
  const b = (srcB * srcA + dstB * dstA * (1 - srcA)) / outA;
  return [r, g, b, outA];
}

function sampleIconPixel(nx: number, ny: number): [number, number, number, number] {
  // Coordinates centered around (0, 0) in [-0.5, 0.5]
  const outer = roundedBoxSdf(nx, ny, 0.445, 0.125);
  if (outer > 0) {
    return [0, 0, 0, 0];
  }

  // Deep obsidian vertical gradient
  const tY = Math.max(0, Math.min(1, ny + 0.5));
  let r = 22 - tY * 13; // #16 -> #09
  let g = 22 - tY * 13;
  let b = 28 - tY * 17; // #1C -> #0B
  let a = 1;

  // Crisp subtle 1px-feel rim border
  if (outer > -0.022) {
    const rimShade = 1 - tY * 0.4;
    const br = 54 * rimShade;
    const bg = 54 * rimShade;
    const bb = 64 * rimShade;
    [r, g, b, a] = blendOver(r, g, b, a, br, bg, bb, 0.92);
  }

  // Soft radial studio sheen behind the star (neutral cool white, opacity ~0.07)
  const dist = Math.hypot(nx, ny);
  if (dist < 0.36) {
    const glow = Math.pow(1 - dist / 0.36, 2) * 0.085;
    [r, g, b, a] = blendOver(r, g, b, a, 244, 244, 248, glow);
  }

  // Crisp 4-point Stellaria concave sparkle star: |x|^p + |y|^p <= R^p
  const starR = 0.255;
  const p = 0.54;
  const val = Math.pow(Math.abs(nx) / starR, p) + Math.pow(Math.abs(ny) / starR, p);
  if (val <= 1.0) {
    const shade = 1 - Math.max(0, ny + 0.25) * 0.14;
    const sr = 250 * shade;
    const sg = 250 * shade;
    const sb = 253 * shade;
    [r, g, b, a] = blendOver(r, g, b, a, sr, sg, sb, 1.0);
  }

  return [r, g, b, a];
}

function renderIcon(size: number): Buffer {
  const rgba = new Uint8Array(size * size * 4);
  const sub = 4; // 4x4 supersampling for crisp anti-aliasing
  const invSamples = 1 / (sub * sub);

  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      let accR = 0;
      let accG = 0;
      let accB = 0;
      let accA = 0;
      for (let sy = 0; sy < sub; sy++) {
        for (let sx = 0; sx < sub; sx++) {
          const px = x + (sx + 0.5) / sub;
          const py = y + (sy + 0.5) / sub;
          const nx = px / size - 0.5;
          const ny = py / size - 0.5;
          const [sr, sg, sb, sa] = sampleIconPixel(nx, ny);
          accR += sr * sa;
          accG += sg * sa;
          accB += sb * sa;
          accA += sa;
        }
      }
      const outA = accA * invSamples;
      const idx = (y * size + x) * 4;
      if (outA > 1e-6) {
        rgba[idx] = Math.min(255, Math.round(accR / accA));
        rgba[idx + 1] = Math.min(255, Math.round(accG / accA));
        rgba[idx + 2] = Math.min(255, Math.round(accB / accA));
        rgba[idx + 3] = Math.min(255, Math.round(outA * 255));
      }
    }
  }
  return encodePngRgba(size, size, rgba);
}

const icoSizes = [16, 32, 48, 64, 128, 256];
const frames = icoSizes.map((size) => ({ size, png: renderIcon(size) }));
const ico = encodeIco(frames);
const png64 = frames.find((f) => f.size === 64)!.png;
const png32 = frames.find((f) => f.size === 32)!.png;

const outAssets = path.join(ROOT, "launcher-rs", "assets");
fs.mkdirSync(outAssets, { recursive: true });
fs.writeFileSync(path.join(outAssets, "icon.ico"), ico);
fs.writeFileSync(path.join(outAssets, "icon.png"), png64);

const pubAssets = path.join(ROOT, "public", "assets");
fs.mkdirSync(pubAssets, { recursive: true });
fs.writeFileSync(path.join(pubAssets, "favicon.png"), png32);

const uiAssets = path.join(ROOT, "launcher", "ui", "assets");
if (fs.existsSync(uiAssets)) {
  fs.writeFileSync(path.join(uiAssets, "favicon.png"), png32);
}

console.log("Generated dark minimalist Stellaria icons:", {
  icoBytes: ico.length,
  png64Bytes: png64.length,
  png32Bytes: png32.length,
});
