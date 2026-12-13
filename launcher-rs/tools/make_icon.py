"""Генерирует иконку приложения из космического пиксель-логотипа Stellaria.

Создаёт:
  - `launcher-rs/assets/icon.png`    — 64×64, иконка окна/задачника (winit Icon);
  - `launcher-rs/assets/icon.ico`    — мультисайз 16–256, иконка exe-файла (build.rs/winres);
  - `launcher/ui/assets/favicon.png` — 32×32, favicon для веб-UI.

Только stdlib (zlib + struct), без Pillow. Запуск:
    python launcher-rs/tools/make_icon.py
"""

import struct
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]

# 16x16 Cosmic Stellaria ringed-planet badge with 1px stepped corner cuts
GRID = [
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
]

PALETTE = {
    ".": (0x00, 0x00, 0x00, 0x00),  # transparent stepped cut
    "k": (0x07, 0x08, 0x11, 0xFF),  # deep space outline
    "t": (0x2E, 0x25, 0x6E, 0xFF),  # top bevel highlight
    "b": (0x1B, 0x16, 0x42, 0xFF),  # cosmic indigo-violet body
    "d": (0x0F, 0x0C, 0x29, 0xFF),  # bottom bevel sole
    "c": (0x3B, 0xE2, 0xF5, 0xFF),  # starlight cyan planet
    "v": (0xA7, 0x8B, 0xFA, 0xFF),  # amethyst planet glow
    "y": (0xFD, 0xE0, 0x47, 0xFF),  # golden orbital ring
    "w": (0xFF, 0xFF, 0xFF, 0xFF),  # crisp pixel star
}


def pixel(x: int, y: int) -> tuple[int, int, int, int]:
    """Цвет логического пикселя сетки 16×16."""
    ch = GRID[y][x]
    return PALETTE.get(ch, (0x1B, 0x16, 0x42, 0xFF))


def make_png(size: int, scale: int) -> bytes:
    """PNG RGBA: логическая сетка 16×16, каждый пиксель — блок scale×scale."""
    raw = bytearray()
    for py in range(size):
        raw.append(0)  # filter type 0 (None)
        for px in range(size):
            r, g, b, a = pixel(px // scale, py // scale)
            raw += bytes((r, g, b, a))

    def chunk(tag: bytes, data: bytes) -> bytes:
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data))
        )

    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    png += chunk(b"IEND", b"")
    return png


def make_ico(sizes=(16, 32, 48, 64, 128, 256)) -> bytes:
    """ICO-файл с PNG-энтри (поддержка PNG внутри ICO — с Vista)."""
    blobs = [(s, make_png(s, s // 16)) for s in sizes]
    header = struct.pack("<HHH", 0, 1, len(blobs))
    entries = b""
    body = b""
    offset = 6 + 16 * len(blobs)
    for size, blob in blobs:
        dim = 0 if size >= 256 else size
        entries += struct.pack(
            "<BBBBHHII", dim, dim, 0, 0, 1, 32, len(blob), offset
        )
        offset += len(blob)
        body += blob
    return header + entries + body


def main() -> None:
    icon64 = make_png(64, 4)
    fav32 = make_png(32, 2)
    icon_ico = make_ico()
    p_icon = ROOT / "launcher-rs" / "assets" / "icon.png"
    p_ico = ROOT / "launcher-rs" / "assets" / "icon.ico"
    p_pub_fav = ROOT / "public" / "assets" / "favicon.png"
    p_ui_fav = ROOT / "launcher" / "ui" / "assets" / "favicon.png"
    p_icon.write_bytes(icon64)
    p_ico.write_bytes(icon_ico)
    p_pub_fav.parent.mkdir(parents=True, exist_ok=True)
    p_pub_fav.write_bytes(fav32)
    print(f"wrote {p_icon} ({len(icon64)} bytes)")
    print(f"wrote {p_ico} ({len(icon_ico)} bytes)")
    print(f"wrote {p_pub_fav} ({len(fav32)} bytes)")
    if p_ui_fav.parent.exists():
        p_ui_fav.write_bytes(fav32)
        print(f"wrote {p_ui_fav} ({len(fav32)} bytes)")


if __name__ == "__main__":
    main()
