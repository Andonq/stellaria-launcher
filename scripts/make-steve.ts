// Generates authentic 64x64 Classic (4px arm) Steve & Slim (3px arm) Alex skins.
// Ensures all Classic 4px arm pixels are opaque so mine3d detects Classic arms accurately.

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

function encodePng64(rgba: Uint8Array): Buffer {
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(64, 0);
  ihdr.writeUInt32BE(64, 4);
  ihdr[8] = 8;
  ihdr[9] = 6;
  const stride = 64 * 4 + 1;
  const raw = Buffer.alloc(stride * 64);
  for (let y = 0; y < 64; y++) {
    raw[y * stride] = 0;
    Buffer.from(rgba.buffer, rgba.byteOffset + y * 64 * 4, 64 * 4).copy(raw, y * stride + 1);
  }
  const idat = zlib.deflateSync(raw, { level: 9 });
  const sig = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  return Buffer.concat([sig, pngChunk("IHDR", ihdr), pngChunk("IDAT", idat), pngChunk("IEND", Buffer.alloc(0))]);
}

type RGB = [number, number, number];

class SkinCanvas {
  data = new Uint8Array(64 * 64 * 4);

  px(x: number, y: number, c: RGB, a = 255) {
    if (x < 0 || y < 0 || x >= 64 || y >= 64) return;
    const i = (y * 64 + x) * 4;
    this.data[i] = c[0];
    this.data[i + 1] = c[1];
    this.data[i + 2] = c[2];
    this.data[i + 3] = a;
  }

  fillRect(x: number, y: number, w: number, h: number, base: RGB, jitter = 4) {
    for (let yy = y; yy < y + h; yy++) {
      for (let xx = x; xx < x + w; xx++) {
        const n = (((xx * 37 + yy * 73) % 7) - 3) * (jitter / 3);
        const c: RGB = [
          Math.max(0, Math.min(255, Math.round(base[0] + n))),
          Math.max(0, Math.min(255, Math.round(base[1] + n))),
          Math.max(0, Math.min(255, Math.round(base[2] + n))),
        ];
        this.px(xx, yy, c, 255);
      }
    }
  }
}

function buildSteve(): Uint8Array {
  const c = new SkinCanvas();
  const SKIN: RGB = [201, 152, 118];
  const SKIN_DARK: RGB = [179, 130, 99];
  const HAIR: RGB = [59, 41, 27];
  const HAIR_LIGHT: RGB = [74, 52, 35];
  const BEARD: RGB = [91, 61, 41];
  const EYE_WHITE: RGB = [245, 245, 245];
  const EYE_BLUE: RGB = [72, 65, 168];
  const SHIRT: RGB = [0, 173, 178];
  const SHIRT_DARK: RGB = [0, 145, 151];
  const PANTS: RGB = [58, 52, 145];
  const PANTS_DARK: RGB = [44, 39, 118];
  const SHOES: RGB = [98, 98, 102];

  // Head base (8x8 faces inside 0..32, 0..16)
  c.fillRect(8, 0, 8, 8, HAIR, 6);        // Top
  c.fillRect(16, 0, 8, 8, SKIN_DARK, 4);  // Bottom
  c.fillRect(0, 8, 8, 8, SKIN, 4);         // Right
  c.fillRect(8, 8, 8, 8, SKIN, 4);         // Front
  c.fillRect(16, 8, 8, 8, SKIN, 4);        // Left
  c.fillRect(24, 8, 8, 8, HAIR, 6);        // Back

  // Hair fringe on front, left, right sides
  c.fillRect(8, 8, 8, 2, HAIR, 5);
  c.px(8, 10, HAIR);
  c.px(15, 10, HAIR);
  c.fillRect(0, 8, 8, 2, HAIR, 5);
  c.fillRect(0, 10, 4, 2, HAIR_LIGHT, 4);
  c.fillRect(16, 8, 8, 2, HAIR, 5);
  c.fillRect(20, 10, 4, 2, HAIR_LIGHT, 4);

  // Eyes (front y=12)
  c.px(9, 12, EYE_WHITE);
  c.px(10, 12, EYE_BLUE);
  c.px(13, 12, EYE_BLUE);
  c.px(14, 12, EYE_WHITE);

  // Nose & Steve goatee
  c.fillRect(11, 13, 2, 1, [166, 112, 82], 2);
  c.fillRect(10, 14, 4, 2, BEARD, 4);
  c.fillRect(11, 14, 2, 1, [175, 120, 92], 2);

  // Torso (16..40, 16..32)
  c.fillRect(20, 16, 8, 4, SHIRT, 4);       // Top
  c.fillRect(28, 16, 8, 4, SHIRT_DARK, 4);  // Bottom
  c.fillRect(16, 20, 4, 12, SHIRT_DARK, 5); // Right
  c.fillRect(20, 20, 8, 12, SHIRT, 6);      // Front
  c.fillRect(28, 20, 4, 12, SHIRT_DARK, 5); // Left
  c.fillRect(32, 20, 8, 12, SHIRT, 6);      // Back
  // Neck V-collar + shirt untuck accent
  c.fillRect(22, 20, 4, 1, SKIN_DARK, 2);
  c.fillRect(23, 21, 2, 1, SKIN_DARK, 2);
  c.fillRect(24, 30, 4, 2, SHIRT_DARK, 3);

  // Right Leg (0..16, 16..32)
  c.fillRect(4, 16, 4, 4, PANTS_DARK, 3);
  c.fillRect(8, 16, 4, 4, SHOES, 3);
  c.fillRect(0, 20, 16, 10, PANTS, 5);
  c.fillRect(0, 30, 16, 2, SHOES, 4);

  // Left Leg (16..32, 48..64)
  c.fillRect(20, 48, 4, 4, PANTS_DARK, 3);
  c.fillRect(24, 48, 4, 4, SHOES, 3);
  c.fillRect(16, 52, 16, 10, PANTS, 5);
  c.fillRect(16, 62, 16, 2, SHOES, 4);

  // Right Arm — FULL 4px Classic (40..56, 16..32)
  c.fillRect(44, 16, 4, 4, SHIRT, 4);       // Top (4x4)
  c.fillRect(48, 16, 4, 4, SKIN_DARK, 4);   // Bottom (4x4 -> covers classic cols 50..51!)
  c.fillRect(40, 20, 16, 4, SHIRT, 5);      // Sleeve (16x4 -> covers classic cols 54..55!)
  c.fillRect(40, 24, 16, 8, SKIN, 5);       // Forearm & hand

  // Left Arm — FULL 4px Classic (32..48, 48..64)
  c.fillRect(36, 48, 4, 4, SHIRT, 4);       // Top (4x4)
  c.fillRect(40, 48, 4, 4, SKIN_DARK, 4);   // Bottom (4x4 -> covers classic cols 42..43!)
  c.fillRect(32, 52, 16, 4, SHIRT, 5);      // Sleeve (16x4 -> covers classic cols 46..47!)
  c.fillRect(32, 56, 16, 8, SKIN, 5);       // Forearm & hand

  return c.data;
}

function buildAlex(): Uint8Array {
  const c = new SkinCanvas();
  const SKIN: RGB = [235, 191, 160];
  const SKIN_DARK: RGB = [212, 167, 137];
  const HAIR: RGB = [208, 121, 56];
  const HAIR_DARK: RGB = [176, 95, 42];
  const EYE_WHITE: RGB = [248, 248, 248];
  const EYE_GREEN: RGB = [65, 139, 63];
  const TUNIC: RGB = [108, 146, 58];
  const TUNIC_DARK: RGB = [86, 118, 46];
  const BELT: RGB = [110, 74, 45];
  const PANTS: RGB = [76, 61, 49];
  const BOOTS: RGB = [86, 86, 92];

  // Head
  c.fillRect(8, 0, 8, 8, HAIR, 6);
  c.fillRect(16, 0, 8, 8, SKIN_DARK, 4);
  c.fillRect(0, 8, 8, 8, SKIN, 4);
  c.fillRect(8, 8, 8, 8, SKIN, 4);
  c.fillRect(16, 8, 8, 8, SKIN, 4);
  c.fillRect(24, 8, 8, 8, HAIR, 6);

  // Alex side-parted ginger hair
  c.fillRect(8, 8, 8, 2, HAIR, 5);
  c.fillRect(8, 10, 2, 2, HAIR_DARK, 4);
  c.fillRect(0, 8, 8, 3, HAIR, 5);
  c.fillRect(16, 8, 8, 3, HAIR, 5);
  c.fillRect(24, 16, 8, 8, HAIR_DARK, 4); // Ponytail subtle drape on outer layer? Keep inner clean.

  // Eyes
  c.px(9, 12, EYE_WHITE);
  c.px(10, 12, EYE_GREEN);
  c.px(13, 12, EYE_GREEN);
  c.px(14, 12, EYE_WHITE);
  c.fillRect(11, 14, 2, 1, [202, 142, 118], 2);

  // Torso
  c.fillRect(20, 16, 8, 4, TUNIC, 4);
  c.fillRect(28, 16, 8, 4, TUNIC_DARK, 4);
  c.fillRect(16, 20, 24, 12, TUNIC, 5);
  c.fillRect(16, 28, 24, 2, BELT, 4);
  c.fillRect(22, 20, 4, 1, SKIN_DARK, 2);

  // Right Leg
  c.fillRect(4, 16, 4, 4, PANTS, 3);
  c.fillRect(8, 16, 4, 4, BOOTS, 3);
  c.fillRect(0, 20, 16, 10, PANTS, 5);
  c.fillRect(0, 30, 16, 2, BOOTS, 4);

  // Left Leg
  c.fillRect(20, 48, 4, 4, PANTS, 3);
  c.fillRect(24, 48, 4, 4, BOOTS, 3);
  c.fillRect(16, 52, 16, 10, PANTS, 5);
  c.fillRect(16, 62, 16, 2, BOOTS, 4);

  // Right Arm — Slim 3px (40..54, 16..32; classic cols remain transparent)
  c.fillRect(44, 16, 3, 4, TUNIC, 4);
  c.fillRect(47, 16, 3, 4, SKIN_DARK, 4);
  c.fillRect(40, 20, 14, 4, TUNIC, 5);
  c.fillRect(40, 24, 14, 8, SKIN, 4);

  // Left Arm — Slim 3px (32..46, 48..64)
  c.fillRect(36, 48, 3, 4, TUNIC, 4);
  c.fillRect(39, 48, 3, 4, SKIN_DARK, 4);
  c.fillRect(32, 52, 14, 4, TUNIC, 5);
  c.fillRect(32, 56, 14, 8, SKIN, 4);

  return c.data;
}

const outDir = path.join(ROOT, "public", "assets");
fs.mkdirSync(outDir, { recursive: true });
const steveBuf = encodePng64(buildSteve());
const alexBuf = encodePng64(buildAlex());
fs.writeFileSync(path.join(outDir, "steve.png"), steveBuf);
fs.writeFileSync(path.join(outDir, "alex.png"), alexBuf);

console.log("Generated skins:", { steveBytes: steveBuf.length, alexBytes: alexBuf.length });
