from __future__ import annotations

import base64
import io
import json
import re
from typing import Any

import httpx
from PIL import Image, ImageDraw

NICKNAME_RE = re.compile(r"^[A-Za-z0-9_]{3,16}$")

CATALOG_SKINS: list[dict[str, Any]] = [
    {
        "id": "stellaria-astronaut",
        "name": "Астронавт Stellaria",
        "category": "stellaria",
        "model": "classic",
        "skin": "#e8be9e",
        "hair": "#2d1f47",
        "eyes": "#22d3ee",
        "shirt": "#e2e8f0",
        "shirt_accent": "#7c3aed",
        "pants": "#cbd5e1",
        "boots": "#334155",
        "hat": "visor",
        "hat_color": "#22d3ee",
    },
    {
        "id": "stellaria-mage",
        "name": "Звёздный Маг",
        "category": "stellaria",
        "model": "classic",
        "skin": "#e3b38f",
        "hair": "#312e81",
        "eyes": "#a855f7",
        "shirt": "#3b176e",
        "shirt_accent": "#fde047",
        "pants": "#1e1b4b",
        "boots": "#0f172a",
        "hat": "hood",
        "hat_color": "#4c1d95",
    },
    {
        "id": "stellaria-nebula",
        "name": "Страж Туманности",
        "category": "stellaria",
        "model": "classic",
        "skin": "#1e1b4b",
        "hair": "#0f172a",
        "eyes": "#38bdf8",
        "shirt": "#1e293b",
        "shirt_accent": "#22d3ee",
        "pants": "#0f172a",
        "boots": "#7c3aed",
        "hat": "crown",
        "hat_color": "#38bdf8",
    },
    {
        "id": "stellaria-pilot",
        "name": "Неоновый Пилот",
        "category": "stellaria",
        "model": "slim",
        "skin": "#f0c6a6",
        "hair": "#06b6d4",
        "eyes": "#a855f7",
        "shirt": "#171a33",
        "shirt_accent": "#ec4899",
        "pants": "#1e293b",
        "boots": "#06b6d4",
        "hat": "visor",
        "hat_color": "#f472b6",
    },
    {
        "id": "fantasy-paladin",
        "name": "Алмазный Паладин",
        "category": "fantasy",
        "model": "classic",
        "skin": "#dfb08d",
        "hair": "#5c3c24",
        "eyes": "#22d3ee",
        "shirt": "#38bdf8",
        "shirt_accent": "#facc15",
        "pants": "#0284c7",
        "boots": "#475569",
        "hat": "crown",
        "hat_color": "#fde047",
    },
    {
        "id": "fantasy-knight",
        "name": "Тёмный Рыцарь",
        "category": "fantasy",
        "model": "classic",
        "skin": "#c99b7c",
        "hair": "#1f2937",
        "eyes": "#ef4444",
        "shirt": "#334155",
        "shirt_accent": "#ef4444",
        "pants": "#1e293b",
        "boots": "#0f172a",
        "hat": "visor",
        "hat_color": "#94a3b8",
    },
    {
        "id": "fantasy-elf",
        "name": "Лесной Эльф",
        "category": "fantasy",
        "model": "slim",
        "skin": "#f2cdb1",
        "hair": "#fde047",
        "eyes": "#22c55e",
        "shirt": "#15803d",
        "shirt_accent": "#a16207",
        "pants": "#3f2e1d",
        "boots": "#14532d",
        "hat": "crown",
        "hat_color": "#4ade80",
    },
    {
        "id": "fantasy-pyro",
        "name": "Огненный Чародей",
        "category": "fantasy",
        "model": "classic",
        "skin": "#d6a07b",
        "hair": "#7c2d12",
        "eyes": "#fb923c",
        "shirt": "#991b1b",
        "shirt_accent": "#f97316",
        "pants": "#450a0a",
        "boots": "#facc15",
        "hat": "hood",
        "hat_color": "#b91c1c",
    },
    {
        "id": "modern-gamer",
        "name": "Фиолетовый Геймер",
        "category": "modern",
        "model": "classic",
        "skin": "#e5b694",
        "hair": "#271b14",
        "eyes": "#8b5cf6",
        "shirt": "#6d28d9",
        "shirt_accent": "#22d3ee",
        "pants": "#1e293b",
        "boots": "#ffffff",
        "hat": "headphones",
        "hat_color": "#22d3ee",
    },
    {
        "id": "modern-ninja",
        "name": "Кибер-Ниндзя",
        "category": "modern",
        "model": "classic",
        "skin": "#d9a986",
        "hair": "#0f172a",
        "eyes": "#22d3ee",
        "shirt": "#111827",
        "shirt_accent": "#06b6d4",
        "pants": "#090d16",
        "boots": "#06b6d4",
        "hat": "hood",
        "hat_color": "#1f2937",
    },
    {
        "id": "modern-hoodie",
        "name": "Стритвир Худи",
        "category": "modern",
        "model": "slim",
        "skin": "#ecc1a1",
        "hair": "#78350f",
        "eyes": "#3b82f6",
        "shirt": "#f43f5e",
        "shirt_accent": "#ffffff",
        "pants": "#1f2937",
        "boots": "#f43f5e",
        "hat": "headphones",
        "hat_color": "#f43f5e",
    },
    {
        "id": "modern-streamer",
        "name": "Алый Стример",
        "category": "modern",
        "model": "classic",
        "skin": "#e3b38f",
        "hair": "#1c1917",
        "eyes": "#ef4444",
        "shirt": "#18181b",
        "shirt_accent": "#ef4444",
        "pants": "#27272a",
        "boots": "#ef4444",
        "hat": "headphones",
        "hat_color": "#ef4444",
    },
    {
        "id": "mobs-enderman",
        "name": "Эндермен в костюме",
        "category": "mobs",
        "model": "classic",
        "skin": "#141418",
        "hair": "#0a0a0d",
        "eyes": "#d946ef",
        "shirt": "#1f2937",
        "shirt_accent": "#a855f7",
        "pants": "#111827",
        "boots": "#09090b",
        "hat": "none",
        "hat_color": "#d946ef",
        "mob": "enderman",
    },
    {
        "id": "mobs-creeper",
        "name": "Крипер в худи",
        "category": "mobs",
        "model": "classic",
        "skin": "#22c55e",
        "hair": "#16a34a",
        "eyes": "#050505",
        "shirt": "#1e293b",
        "shirt_accent": "#4ade80",
        "pants": "#0f172a",
        "boots": "#16a34a",
        "hat": "hood",
        "hat_color": "#334155",
        "mob": "creeper",
    },
    {
        "id": "mobs-steve",
        "name": "Классический Стив",
        "category": "mobs",
        "model": "classic",
        "skin": "#c6906d",
        "hair": "#2f2013",
        "eyes": "#493b7f",
        "shirt": "#00a8a8",
        "shirt_accent": "#009595",
        "pants": "#3d399c",
        "boots": "#6b6b6b",
        "hat": "none",
        "hat_color": "#2f2013",
        "mob": "steve",
    },
    {
        "id": "mobs-alex",
        "name": "Классическая Алекс",
        "category": "mobs",
        "model": "slim",
        "skin": "#f0c3a0",
        "hair": "#d97724",
        "eyes": "#3b823e",
        "shirt": "#5ca63e",
        "shirt_accent": "#48882f",
        "pants": "#4a3326",
        "boots": "#6b6b6b",
        "hat": "none",
        "hat_color": "#d97724",
    },
]

CATALOG_CAPES: list[dict[str, Any]] = [
    {"id": "cape-stellaria", "name": "Звезда Stellaria", "bg": "#2e1065", "border": "#7c3aed", "motif": "star", "fg": "#22d3ee", "fg2": "#fde047"},
    {"id": "cape-creeper", "name": "Золотой Крипер", "bg": "#78350f", "border": "#f59e0b", "motif": "creeper", "fg": "#fde047", "fg2": "#1c1917"},
    {"id": "cape-ender", "name": "Око Эндера", "bg": "#090d16", "border": "#9333ea", "motif": "eye", "fg": "#d946ef", "fg2": "#f8fafc"},
    {"id": "cape-nether", "name": "Пламя Незера", "bg": "#450a0a", "border": "#ef4444", "motif": "flame", "fg": "#fb923c", "fg2": "#fde047"},
    {"id": "cape-diamond", "name": "Алмазный Орден", "bg": "#0c4a6e", "border": "#38bdf8", "motif": "diamond", "fg": "#67e8f9", "fg2": "#ffffff"},
    {"id": "cape-sakura", "name": "Сакура", "bg": "#500724", "border": "#f472b6", "motif": "cross", "fg": "#fbcfe8", "fg2": "#f472b6"},
    {"id": "cape-emerald", "name": "Изумрудный Щит", "bg": "#052e16", "border": "#22c55e", "motif": "diamond", "fg": "#4ade80", "fg2": "#bbf7d0"},
    {"id": "cape-royal", "name": "Королевский Алый", "bg": "#7f1d1d", "border": "#facc15", "motif": "crown", "fg": "#fde047", "fg2": "#fef08a"},
    {"id": "cape-cyber", "name": "Кибер-Неон", "bg": "#09090b", "border": "#06b6d4", "motif": "stripes", "fg": "#22d3ee", "fg2": "#ec4899"},
    {"id": "cape-night", "name": "Ночное Небо", "bg": "#0f172a", "border": "#6366f1", "motif": "star", "fg": "#e2e8f0", "fg2": "#818cf8"},
]

_SKIN_CACHE: dict[str, bytes] = {}
_CAPE_CACHE: dict[str, bytes] = {}


def _hex_rgba(hex_color: str, alpha: int = 255) -> tuple[int, int, int, int]:
    h = hex_color.lstrip("#")
    return (int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16), alpha)


def _shade(hex_color: str, delta: int) -> tuple[int, int, int, int]:
    r, g, b, a = _hex_rgba(hex_color)
    return (
        max(0, min(255, r + delta)),
        max(0, min(255, g + delta)),
        max(0, min(255, b + delta)),
        a,
    )


def _render_skin_png(spec: dict[str, Any]) -> bytes:
    img = Image.new("RGBA", (64, 64), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)

    skin = _hex_rgba(spec["skin"])
    skin_dark = _shade(spec["skin"], -18)
    hair = _hex_rgba(spec["hair"])
    hair_hi = _shade(spec["hair"], 18)
    eyes = _hex_rgba(spec["eyes"])
    shirt = _hex_rgba(spec["shirt"])
    shirt_dark = _shade(spec["shirt"], -22)
    accent = _hex_rgba(spec["shirt_accent"])
    pants = _hex_rgba(spec["pants"])
    pants_dark = _shade(spec["pants"], -18)
    boots = _hex_rgba(spec["boots"])
    hat_c = _hex_rgba(spec["hat_color"])

    # ---- Head base ----
    d.rectangle([0, 0, 31, 15], fill=skin)
    d.rectangle([0, 8, 7, 15], fill=skin_dark)
    d.rectangle([16, 8, 23, 15], fill=skin_dark)

    mob = spec.get("mob")
    if mob == "creeper":
        # Creeper face
        d.rectangle([8, 0, 15, 7], fill=hair)
        d.rectangle([9, 10, 10, 11], fill=eyes)
        d.rectangle([13, 10, 14, 11], fill=eyes)
        d.rectangle([11, 12, 12, 13], fill=eyes)
        d.rectangle([10, 13, 13, 14], fill=eyes)
        d.rectangle([10, 14, 10, 15], fill=eyes)
        d.rectangle([13, 14, 13, 15], fill=eyes)
    elif mob == "enderman":
        d.rectangle([8, 12, 10, 12], fill=(240, 170, 255, 255))
        d.rectangle([13, 12, 15, 12], fill=(240, 170, 255, 255))
        d.point((9, 12), fill=eyes)
        d.point((14, 12), fill=eyes)
    else:
        # Hair (top, back, sides, bangs)
        d.rectangle([8, 0, 15, 7], fill=hair)
        d.rectangle([24, 8, 31, 14], fill=hair)
        d.rectangle([0, 8, 7, 10], fill=hair)
        d.rectangle([16, 8, 23, 10], fill=hair)
        d.rectangle([0, 11, 1, 12], fill=hair)
        d.rectangle([22, 11, 23, 12], fill=hair)
        d.rectangle([8, 8, 15, 9], fill=hair)
        d.point((8, 10), fill=hair)
        d.point((15, 10), fill=hair)
        d.rectangle([9, 1, 10, 2], fill=hair_hi)
        d.rectangle([13, 3, 14, 4], fill=hair_hi)
        # Eyes
        d.point((9, 12), fill=(255, 255, 255, 255))
        d.point((14, 12), fill=(255, 255, 255, 255))
        d.point((10, 12), fill=eyes)
        d.point((13, 12), fill=eyes)
        # Nose / mouth
        d.rectangle([11, 13, 12, 13], fill=skin_dark)
        if mob == "steve":
            d.rectangle([10, 14, 10, 15], fill=(116, 69, 43, 255))
            d.rectangle([13, 14, 13, 15], fill=(116, 69, 43, 255))
            d.rectangle([11, 15, 12, 15], fill=(116, 69, 43, 255))
            d.rectangle([11, 14, 12, 14], fill=(143, 86, 59, 255))
        else:
            d.rectangle([11, 14, 12, 14], fill=_shade(spec["skin"], -35))

    # ---- Head 2nd Layer (3D Hair Bangs + Visor / Crown / Headphones / Hood) ----
    hat = spec.get("hat", "none")
    if not mob or mob in ("steve", "alex"):
        # Natural 3D hair bangs & sideburns on 2nd layer so hair has real 3D relief
        d.rectangle([40, 8, 47, 9], fill=hair)
        d.point([(40, 10), (42, 10), (45, 10), (47, 10)], fill=hair_hi)
        d.rectangle([32, 8, 34, 11], fill=hair)
        d.rectangle([53, 8, 55, 11], fill=hair)
        d.rectangle([56, 8, 63, 12], fill=hair)
        d.rectangle([41, 1, 46, 6], fill=hair)

    if hat == "visor":
        d.rectangle([39, 11, 48, 13], fill=hat_c)
        d.rectangle([40, 11, 47, 12], fill=_shade(spec["hat_color"], 28))
        d.rectangle([40, 0, 47, 7], fill=_shade(spec["shirt"], -10))
        d.rectangle([32, 8, 39, 10], fill=_shade(spec["shirt"], -10))
        d.rectangle([48, 8, 55, 10], fill=_shade(spec["shirt"], -10))
    elif hat == "hood":
        d.rectangle([40, 0, 47, 7], fill=hat_c)
        d.rectangle([32, 8, 39, 15], fill=hat_c)
        d.rectangle([48, 8, 55, 15], fill=hat_c)
        d.rectangle([56, 8, 63, 15], fill=hat_c)
        d.rectangle([40, 8, 47, 9], fill=hat_c)
        d.rectangle([40, 10, 40, 15], fill=hat_c)
        d.rectangle([47, 10, 47, 15], fill=hat_c)
    elif hat == "crown":
        # Full 3D royal crown band + tall spikes + gems (like King skin reference)
        crown_dark = _shade(spec["hat_color"], -28)
        d.rectangle([32, 10, 63, 10], fill=crown_dark)
        d.rectangle([32, 9, 63, 9], fill=hat_c)
        for sx in (33, 36, 38, 40, 43, 44, 47, 49, 52, 54, 57, 60, 62):
            d.point((sx, 8), fill=hat_c)
        for gx in (35, 41, 46, 51, 59):
            d.point((gx, 9), fill=accent)
    elif hat == "headphones":
        d.rectangle([40, 3, 47, 4], fill=hat_c)
        d.rectangle([34, 10, 37, 13], fill=hat_c)
        d.rectangle([50, 10, 53, 13], fill=hat_c)
        d.rectangle([35, 11, 36, 12], fill=(255, 255, 255, 255))
        d.rectangle([51, 11, 52, 12], fill=(255, 255, 255, 255))

    # ---- Torso & 3D Jacket Layer (16..39, 32..47) ----
    d.rectangle([16, 16, 39, 31], fill=shirt)
    d.rectangle([20, 20, 21, 31], fill=shirt_dark)
    d.rectangle([32, 20, 33, 31], fill=shirt_dark)
    d.rectangle([16, 30, 39, 31], fill=shirt_dark)
    # Collar + emblem/stripe
    d.rectangle([23, 20, 24, 21], fill=skin)
    d.rectangle([23, 23, 24, 26], fill=accent)
    d.rectangle([22, 24, 25, 25], fill=accent)
    # 2nd layer 3D jacket shoulders, lapels, and bottom hem
    d.rectangle([20, 36, 21, 47], fill=shirt_dark)
    d.rectangle([26, 36, 27, 47], fill=shirt_dark)
    d.rectangle([16, 46, 39, 47], fill=shirt_dark)
    d.rectangle([22, 36, 25, 37], fill=accent)

    # ---- Arms & 3D Rolled Sleeve Cuffs ----
    arm_w = 3 if spec["model"] == "slim" else 4
    # Right arm (40, 16) + 2nd layer sleeve (40, 32)
    d.rectangle([40, 16, 55, 25], fill=shirt)
    d.rectangle([40, 26, 55, 31], fill=skin)
    d.rectangle([44, 24, 44 + arm_w - 1, 25], fill=accent)
    d.rectangle([40, 36, 47 + arm_w * 2, 38], fill=shirt)
    d.rectangle([40, 40, 47 + arm_w * 2, 41], fill=accent)

    # Left arm (32, 48) + 2nd layer sleeve (48, 48)
    d.rectangle([32, 48, 47, 57], fill=shirt)
    d.rectangle([32, 58, 47, 63], fill=skin)
    d.rectangle([36, 56, 36 + arm_w - 1, 57], fill=accent)
    d.rectangle([48, 52, 55 + arm_w * 2, 54], fill=shirt)
    d.rectangle([48, 56, 55 + arm_w * 2, 57], fill=accent)

    # ---- Legs & 3D Boot Cuffs ----
    d.rectangle([0, 16, 15, 29], fill=pants)
    d.rectangle([4, 22, 5, 29], fill=pants_dark)
    d.rectangle([0, 30, 15, 31], fill=boots)
    # Right leg 2nd layer (0, 32): 3D pant cuff + sneaker tongue
    d.rectangle([0, 45, 15, 46], fill=boots)
    d.rectangle([4, 44, 7, 44], fill=accent)

    d.rectangle([16, 48, 31, 61], fill=pants)
    d.rectangle([20, 54, 21, 61], fill=pants_dark)
    d.rectangle([16, 62, 31, 63], fill=boots)
    # Left leg 2nd layer (0, 48): 3D pant cuff + sneaker tongue
    d.rectangle([0, 61, 15, 62], fill=boots)
    d.rectangle([4, 60, 7, 60], fill=accent)

    buf = io.BytesIO()
    img.save(buf, format="PNG")
    return buf.getvalue()


def _render_cape_png(spec: dict[str, Any]) -> bytes:
    img = Image.new("RGBA", (64, 32), _hex_rgba(spec["bg"]))
    d = ImageDraw.Draw(img)
    border = _hex_rgba(spec["border"])
    fg = _hex_rgba(spec["fg"])
    fg2 = _hex_rgba(spec["fg2"])

    # Front cape face is (1..10, 1..16), back is (12..21, 1..16)
    for x_off in (1, 12):
        d.rectangle([x_off, 1, x_off + 9, 16], outline=border, fill=_hex_rgba(spec["bg"]))

    motif = spec["motif"]
    if motif == "star":
        d.rectangle([5, 4, 6, 12], fill=fg)
        d.rectangle([3, 7, 8, 9], fill=fg)
        d.rectangle([5, 7, 6, 9], fill=fg2)
    elif motif == "creeper":
        d.rectangle([3, 4, 4, 6], fill=fg2)
        d.rectangle([7, 4, 8, 6], fill=fg2)
        d.rectangle([5, 7, 6, 9], fill=fg2)
        d.rectangle([4, 8, 7, 11], fill=fg2)
        d.rectangle([4, 11, 4, 12], fill=fg2)
        d.rectangle([7, 11, 7, 12], fill=fg2)
    elif motif == "eye":
        d.rectangle([2, 6, 9, 10], fill=fg2)
        d.rectangle([4, 5, 7, 11], fill=fg)
        d.rectangle([5, 7, 6, 9], fill=(10, 10, 15, 255))
    elif motif == "diamond":
        d.rectangle([5, 4, 6, 12], fill=fg)
        d.rectangle([4, 5, 7, 11], fill=fg)
        d.rectangle([3, 7, 8, 9], fill=fg)
        d.rectangle([5, 6, 6, 9], fill=fg2)
    elif motif == "flame":
        d.rectangle([4, 9, 7, 14], fill=fg)
        d.rectangle([5, 6, 6, 13], fill=fg2)
        d.rectangle([3, 11, 8, 14], fill=fg)
    elif motif == "crown":
        d.rectangle([3, 9, 8, 11], fill=fg)
        d.rectangle([3, 6, 3, 9], fill=fg2)
        d.rectangle([5, 6, 6, 9], fill=fg2)
        d.rectangle([8, 6, 8, 9], fill=fg2)
    elif motif == "stripes":
        d.rectangle([2, 3, 9, 4], fill=fg)
        d.rectangle([2, 8, 9, 9], fill=fg2)
        d.rectangle([2, 13, 9, 14], fill=fg)
    else:
        d.rectangle([5, 4, 6, 12], fill=fg)
        d.rectangle([3, 7, 8, 8], fill=fg2)

    buf = io.BytesIO()
    img.save(buf, format="PNG")
    return buf.getvalue()


def get_preset_skin_png(preset_id: str) -> tuple[bytes, str]:
    spec = next((s for s in CATALOG_SKINS if s["id"] == preset_id), None)
    if not spec:
        raise KeyError(f"Unknown skin preset: {preset_id}")
    if preset_id not in _SKIN_CACHE:
        _SKIN_CACHE[preset_id] = _render_skin_png(spec)
    return _SKIN_CACHE[preset_id], spec["model"]


def get_preset_cape_png(cape_id: str) -> bytes:
    spec = next((c for c in CATALOG_CAPES if c["id"] == cape_id), None)
    if not spec:
        raise KeyError(f"Unknown cape preset: {cape_id}")
    if cape_id not in _CAPE_CACHE:
        _CAPE_CACHE[cape_id] = _render_cape_png(spec)
    return _CAPE_CACHE[cape_id]


async def lookup_skin_by_nickname(nickname: str) -> dict[str, Any]:
    nick = nickname.strip()
    if not NICKNAME_RE.match(nick):
        raise ValueError("Ник должен состоять из 3–16 символов (латиница, цифры, _)")

    async with httpx.AsyncClient(follow_redirects=True, timeout=15.0) as client:
        # 1. Mojang API
        try:
            u_resp = await client.get(f"https://api.mojang.com/users/profiles/minecraft/{nick}")
            if u_resp.status_code == 200:
                prof_basic = u_resp.json()
                uid = prof_basic["id"]
                p_resp = await client.get(f"https://sessionserver.mojang.com/session/minecraft/profile/{uid}")
                if p_resp.status_code == 200:
                    prof = p_resp.json()
                    tex_prop = next((p for p in (prof.get("properties") or []) if p.get("name") == "textures"), None)
                    if tex_prop:
                        decoded = json.loads(base64.b64decode(tex_prop["value"]).decode("utf-8"))
                        textures = decoded.get("textures") or {}
                        skin_obj = textures.get("SKIN")
                        if skin_obj and skin_obj.get("url"):
                            skin_bytes = (await client.get(skin_obj["url"])).content
                            cape_b64 = ""
                            cape_obj = textures.get("CAPE")
                            if cape_obj and cape_obj.get("url"):
                                cape_bytes = (await client.get(cape_obj["url"])).content
                                cape_b64 = base64.b64encode(cape_bytes).decode("ascii")
                            model = "slim" if (skin_obj.get("metadata") or {}).get("model") == "slim" else "classic"
                            return {
                                "username": prof.get("name") or nick,
                                "model": model,
                                "source": "Mojang",
                                "skin_b64": base64.b64encode(skin_bytes).decode("ascii"),
                                "cape_b64": cape_b64,
                            }
        except Exception:
            pass

        # 2. Ely.by fallback
        try:
            e_resp = await client.get(f"http://skinsystem.ely.by/textures/{nick}")
            if e_resp.status_code == 200:
                textures = e_resp.json()
                skin_obj = textures.get("SKIN")
                if skin_obj and skin_obj.get("url"):
                    skin_bytes = (await client.get(skin_obj["url"])).content
                    cape_b64 = ""
                    cape_obj = textures.get("CAPE")
                    if cape_obj and cape_obj.get("url"):
                        cape_bytes = (await client.get(cape_obj["url"])).content
                        cape_b64 = base64.b64encode(cape_bytes).decode("ascii")
                    model = "slim" if (skin_obj.get("metadata") or {}).get("model") == "slim" else "classic"
                    return {
                        "username": nick,
                        "model": model,
                        "source": "Ely.by",
                        "skin_b64": base64.b64encode(skin_bytes).decode("ascii"),
                        "cape_b64": cape_b64,
                    }
        except Exception:
            pass

    raise ValueError("Игрок с таким ником не найден в базах Mojang и Ely.by")
