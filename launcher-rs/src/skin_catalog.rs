//! Каталог скинов и плащей (аналог `launcher/skin_catalog.py`).
//!
//! Пресеты скинов рисуются процедурно в PNG 64×64, плащи — 64×32 (зеркало
//! `_render_skin_png` / `_render_cape_png`, в Python — на PIL). Плюс поиск
//! скина по нику через API Mojang с фолбэком на Ely.by
//! (`lookup_skin_by_nickname`).

use std::collections::HashMap;
use std::sync::OnceLock;

use base64::engine::general_purpose::STANDARD as B64;
use base64::Engine;
use image::{ImageEncoder, Rgba, RgbaImage};
use parking_lot::Mutex;
use regex::Regex;

use crate::errors;
use crate::errors::Result;

/// Проверка ника (зеркало `NICKNAME_RE = re.compile(r"^[A-Za-z0-9_]{3,16}$")`).
fn nickname_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[A-Za-z0-9_]{3,16}$").expect("valid nickname regex"))
}

/// Пресет скина (зеркало элемента списка `CATALOG_SKINS`).
#[derive(Debug, Clone, Copy)]
pub struct SkinSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub model: &'static str,
    pub skin: &'static str,
    pub hair: &'static str,
    pub eyes: &'static str,
    pub shirt: &'static str,
    pub shirt_accent: &'static str,
    pub pants: &'static str,
    pub boots: &'static str,
    pub hat: &'static str,
    pub hat_color: &'static str,
    /// Моб-оверрайд лица (`creeper` / `enderman` / `steve`; `alex` также
    /// проходит условие 2-го слоя, как в Python). `None` — обычный скин.
    pub mob: Option<&'static str>,
}

/// Пресет плаща (зеркало элемента списка `CATALOG_CAPES`).
#[derive(Debug, Clone, Copy)]
pub struct CapeSpec {
    pub id: &'static str,
    pub name: &'static str,
    pub bg: &'static str,
    pub border: &'static str,
    pub motif: &'static str,
    pub fg: &'static str,
    pub fg2: &'static str,
}

/// Каталог скинов (зеркало `CATALOG_SKINS` из `skin_catalog.py`).
pub const CATALOG_SKINS: &[SkinSpec] = &[
    SkinSpec {
        id: "stellaria-astronaut", name: "Астронавт Stellaria", category: "stellaria",
        model: "classic", skin: "#e8be9e", hair: "#2d1f47", eyes: "#22d3ee",
        shirt: "#e2e8f0", shirt_accent: "#7c3aed", pants: "#cbd5e1", boots: "#334155",
        hat: "visor", hat_color: "#22d3ee", mob: None,
    },
    SkinSpec {
        id: "stellaria-mage", name: "Звёздный Маг", category: "stellaria",
        model: "classic", skin: "#e3b38f", hair: "#312e81", eyes: "#a855f7",
        shirt: "#3b176e", shirt_accent: "#fde047", pants: "#1e1b4b", boots: "#0f172a",
        hat: "hood", hat_color: "#4c1d95", mob: None,
    },
    SkinSpec {
        id: "stellaria-nebula", name: "Страж Туманности", category: "stellaria",
        model: "classic", skin: "#1e1b4b", hair: "#0f172a", eyes: "#38bdf8",
        shirt: "#1e293b", shirt_accent: "#22d3ee", pants: "#0f172a", boots: "#7c3aed",
        hat: "crown", hat_color: "#38bdf8", mob: None,
    },
    SkinSpec {
        id: "stellaria-pilot", name: "Неоновый Пилот", category: "stellaria",
        model: "slim", skin: "#f0c6a6", hair: "#06b6d4", eyes: "#a855f7",
        shirt: "#171a33", shirt_accent: "#ec4899", pants: "#1e293b", boots: "#06b6d4",
        hat: "visor", hat_color: "#f472b6", mob: None,
    },
    SkinSpec {
        id: "fantasy-paladin", name: "Алмазный Паладин", category: "fantasy",
        model: "classic", skin: "#dfb08d", hair: "#5c3c24", eyes: "#22d3ee",
        shirt: "#38bdf8", shirt_accent: "#facc15", pants: "#0284c7", boots: "#475569",
        hat: "crown", hat_color: "#fde047", mob: None,
    },
    SkinSpec {
        id: "fantasy-knight", name: "Тёмный Рыцарь", category: "fantasy",
        model: "classic", skin: "#c99b7c", hair: "#1f2937", eyes: "#ef4444",
        shirt: "#334155", shirt_accent: "#ef4444", pants: "#1e293b", boots: "#0f172a",
        hat: "visor", hat_color: "#94a3b8", mob: None,
    },
    SkinSpec {
        id: "fantasy-elf", name: "Лесной Эльф", category: "fantasy",
        model: "slim", skin: "#f2cdb1", hair: "#fde047", eyes: "#22c55e",
        shirt: "#15803d", shirt_accent: "#a16207", pants: "#3f2e1d", boots: "#14532d",
        hat: "crown", hat_color: "#4ade80", mob: None,
    },
    SkinSpec {
        id: "fantasy-pyro", name: "Огненный Чародей", category: "fantasy",
        model: "classic", skin: "#d6a07b", hair: "#7c2d12", eyes: "#fb923c",
        shirt: "#991b1b", shirt_accent: "#f97316", pants: "#450a0a", boots: "#facc15",
        hat: "hood", hat_color: "#b91c1c", mob: None,
    },
    SkinSpec {
        id: "modern-gamer", name: "Фиолетовый Геймер", category: "modern",
        model: "classic", skin: "#e5b694", hair: "#271b14", eyes: "#8b5cf6",
        shirt: "#6d28d9", shirt_accent: "#22d3ee", pants: "#1e293b", boots: "#ffffff",
        hat: "headphones", hat_color: "#22d3ee", mob: None,
    },
    SkinSpec {
        id: "modern-ninja", name: "Кибер-Ниндзя", category: "modern",
        model: "classic", skin: "#d9a986", hair: "#0f172a", eyes: "#22d3ee",
        shirt: "#111827", shirt_accent: "#06b6d4", pants: "#090d16", boots: "#06b6d4",
        hat: "hood", hat_color: "#1f2937", mob: None,
    },
    SkinSpec {
        id: "modern-hoodie", name: "Стритвир Худи", category: "modern",
        model: "slim", skin: "#ecc1a1", hair: "#78350f", eyes: "#3b82f6",
        shirt: "#f43f5e", shirt_accent: "#ffffff", pants: "#1f2937", boots: "#f43f5e",
        hat: "headphones", hat_color: "#f43f5e", mob: None,
    },
    SkinSpec {
        id: "modern-streamer", name: "Алый Стример", category: "modern",
        model: "classic", skin: "#e3b38f", hair: "#1c1917", eyes: "#ef4444",
        shirt: "#18181b", shirt_accent: "#ef4444", pants: "#27272a", boots: "#ef4444",
        hat: "headphones", hat_color: "#ef4444", mob: None,
    },
    SkinSpec {
        id: "mobs-enderman", name: "Эндермен в костюме", category: "mobs",
        model: "classic", skin: "#141418", hair: "#0a0a0d", eyes: "#d946ef",
        shirt: "#1f2937", shirt_accent: "#a855f7", pants: "#111827", boots: "#09090b",
        hat: "none", hat_color: "#d946ef", mob: Some("enderman"),
    },
    SkinSpec {
        id: "mobs-creeper", name: "Крипер в худи", category: "mobs",
        model: "classic", skin: "#22c55e", hair: "#16a34a", eyes: "#050505",
        shirt: "#1e293b", shirt_accent: "#4ade80", pants: "#0f172a", boots: "#16a34a",
        hat: "hood", hat_color: "#334155", mob: Some("creeper"),
    },
    SkinSpec {
        id: "mobs-steve", name: "Классический Стив", category: "mobs",
        model: "classic", skin: "#c6906d", hair: "#2f2013", eyes: "#493b7f",
        shirt: "#00a8a8", shirt_accent: "#009595", pants: "#3d399c", boots: "#6b6b6b",
        hat: "none", hat_color: "#2f2013", mob: Some("steve"),
    },
    SkinSpec {
        id: "mobs-alex", name: "Классическая Алекс", category: "mobs",
        model: "slim", skin: "#f0c3a0", hair: "#d97724", eyes: "#3b823e",
        shirt: "#5ca63e", shirt_accent: "#48882f", pants: "#4a3326", boots: "#6b6b6b",
        hat: "none", hat_color: "#d97724", mob: Some("alex"),
    },
];

/// Каталог плащей (зеркало `CATALOG_CAPES` из `skin_catalog.py`).
pub const CATALOG_CAPES: &[CapeSpec] = &[
    CapeSpec { id: "cape-stellaria", name: "Звезда Stellaria", bg: "#2e1065", border: "#7c3aed", motif: "star", fg: "#22d3ee", fg2: "#fde047" },
    CapeSpec { id: "cape-creeper", name: "Золотой Крипер", bg: "#78350f", border: "#f59e0b", motif: "creeper", fg: "#fde047", fg2: "#1c1917" },
    CapeSpec { id: "cape-ender", name: "Око Эндера", bg: "#090d16", border: "#9333ea", motif: "eye", fg: "#d946ef", fg2: "#f8fafc" },
    CapeSpec { id: "cape-nether", name: "Пламя Незера", bg: "#450a0a", border: "#ef4444", motif: "flame", fg: "#fb923c", fg2: "#fde047" },
    CapeSpec { id: "cape-diamond", name: "Алмазный Орден", bg: "#0c4a6e", border: "#38bdf8", motif: "diamond", fg: "#67e8f9", fg2: "#ffffff" },
    CapeSpec { id: "cape-sakura", name: "Сакура", bg: "#500724", border: "#f472b6", motif: "cross", fg: "#fbcfe8", fg2: "#f472b6" },
    CapeSpec { id: "cape-emerald", name: "Изумрудный Щит", bg: "#052e16", border: "#22c55e", motif: "diamond", fg: "#4ade80", fg2: "#bbf7d0" },
    CapeSpec { id: "cape-royal", name: "Королевский Алый", bg: "#7f1d1d", border: "#facc15", motif: "crown", fg: "#fde047", fg2: "#fef08a" },
    CapeSpec { id: "cape-cyber", name: "Кибер-Неон", bg: "#09090b", border: "#06b6d4", motif: "stripes", fg: "#22d3ee", fg2: "#ec4899" },
    CapeSpec { id: "cape-night", name: "Ночное Небо", bg: "#0f172a", border: "#6366f1", motif: "star", fg: "#e2e8f0", fg2: "#818cf8" },
];

/// Разложить "#rrggbb" в RGBA (зеркало `_hex_rgba`).
fn hex_rgba(hex_color: &str) -> [u8; 4] {
    let h = hex_color.trim_start_matches('#');
    [
        u8::from_str_radix(h.get(0..2).unwrap_or("00"), 16).unwrap_or(0),
        u8::from_str_radix(h.get(2..4).unwrap_or("00"), 16).unwrap_or(0),
        u8::from_str_radix(h.get(4..6).unwrap_or("00"), 16).unwrap_or(0),
        255,
    ]
}

/// Осветлить/затемнить цвет на `delta` с клампингом (зеркало `_shade`).
fn shade(hex_color: &str, delta: i32) -> [u8; 4] {
    let [r, g, b, a] = hex_rgba(hex_color);
    [
        (i32::from(r) + delta).clamp(0, 255) as u8,
        (i32::from(g) + delta).clamp(0, 255) as u8,
        (i32::from(b) + delta).clamp(0, 255) as u8,
        a,
    ]
}

/// Залить прямоугольник `[x0, y0, x1, y1]` включительно (зеркало `d.rectangle`).
fn rect(img: &mut RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32, color: [u8; 4]) {
    for y in y0..=y1 {
        for x in x0..=x1 {
            img.put_pixel(x, y, Rgba(color));
        }
    }
}

/// Поставить одну точку (зеркало `d.point`).
fn point(img: &mut RgbaImage, x: u32, y: u32, color: [u8; 4]) {
    img.put_pixel(x, y, Rgba(color));
}

/// Контур прямоугольника `[x0, y0, x1, y1]` (зеркало `d.rectangle(outline=...)`).
fn outline(img: &mut RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32, color: [u8; 4]) {
    for x in x0..=x1 {
        point(img, x, y0, color);
        point(img, x, y1, color);
    }
    for y in y0..=y1 {
        point(img, x0, y, color);
        point(img, x1, y, color);
    }
}

/// Кодировать изображение в PNG в память.
fn encode_png(img: &RgbaImage) -> Result<Vec<u8>> {
    let mut cursor = std::io::Cursor::new(Vec::new());
    let encoder = image::codecs::png::PngEncoder::new(&mut cursor);
    encoder
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgba8,
        )
        .map_err(|e| errors::Error::msg(format!("PNG encode failed: {e}")))?;
    Ok(cursor.into_inner())
}
/// Процедурная отрисовка скина 64×64 (зеркало `_render_skin_png`).
pub fn render_skin_png(spec: &SkinSpec) -> Result<Vec<u8>> {
    let mut img = RgbaImage::from_pixel(64, 64, Rgba([0, 0, 0, 0]));

    let skin = hex_rgba(spec.skin);
    let skin_dark = shade(spec.skin, -18);
    let hair = hex_rgba(spec.hair);
    let hair_hi = shade(spec.hair, 18);
    let eyes = hex_rgba(spec.eyes);
    let shirt = hex_rgba(spec.shirt);
    let shirt_dark = shade(spec.shirt, -22);
    let accent = hex_rgba(spec.shirt_accent);
    let pants = hex_rgba(spec.pants);
    let pants_dark = shade(spec.pants, -18);
    let boots = hex_rgba(spec.boots);
    let hat_c = hex_rgba(spec.hat_color);
    let white = [255, 255, 255, 255];

    // ---- Head base ----
    rect(&mut img, 0, 0, 31, 15, skin);
    rect(&mut img, 0, 8, 7, 15, skin_dark);
    rect(&mut img, 16, 8, 23, 15, skin_dark);

    match spec.mob {
        Some("creeper") => {
            // Creeper face
            rect(&mut img, 8, 0, 15, 7, hair);
            rect(&mut img, 9, 10, 10, 11, eyes);
            rect(&mut img, 13, 10, 14, 11, eyes);
            rect(&mut img, 11, 12, 12, 13, eyes);
            rect(&mut img, 10, 13, 13, 14, eyes);
            rect(&mut img, 10, 14, 10, 15, eyes);
            rect(&mut img, 13, 14, 13, 15, eyes);
        }
        Some("enderman") => {
            rect(&mut img, 8, 12, 10, 12, [240, 170, 255, 255]);
            rect(&mut img, 13, 12, 15, 12, [240, 170, 255, 255]);
            point(&mut img, 9, 12, eyes);
            point(&mut img, 14, 12, eyes);
        }
        _ => {
            // Hair (top, back, sides, bangs)
            rect(&mut img, 8, 0, 15, 7, hair);
            rect(&mut img, 24, 8, 31, 14, hair);
            rect(&mut img, 0, 8, 7, 10, hair);
            rect(&mut img, 16, 8, 23, 10, hair);
            rect(&mut img, 0, 11, 1, 12, hair);
            rect(&mut img, 22, 11, 23, 12, hair);
            rect(&mut img, 8, 8, 15, 9, hair);
            point(&mut img, 8, 10, hair);
            point(&mut img, 15, 10, hair);
            rect(&mut img, 9, 1, 10, 2, hair_hi);
            rect(&mut img, 13, 3, 14, 4, hair_hi);
            // Eyes
            point(&mut img, 9, 12, white);
            point(&mut img, 14, 12, white);
            point(&mut img, 10, 12, eyes);
            point(&mut img, 13, 12, eyes);
            // Nose / mouth
            rect(&mut img, 11, 13, 12, 13, skin_dark);
            if spec.mob == Some("steve") {
                rect(&mut img, 10, 14, 10, 15, [116, 69, 43, 255]);
                rect(&mut img, 13, 14, 13, 15, [116, 69, 43, 255]);
                rect(&mut img, 11, 15, 12, 15, [116, 69, 43, 255]);
                rect(&mut img, 11, 14, 12, 14, [143, 86, 59, 255]);
            } else {
                rect(&mut img, 11, 14, 12, 14, shade(spec.skin, -35));
            }
        }
    }

    // ---- Head 2nd Layer (3D Hair Bangs + Visor / Crown / Headphones / Hood) ----
    let hat = if spec.hat.is_empty() { "none" } else { spec.hat };
    if spec.mob.is_none() || matches!(spec.mob, Some("steve") | Some("alex")) {
        // Natural 3D hair bangs & sideburns on 2nd layer
        rect(&mut img, 40, 8, 47, 9, hair);
        for &(x, y) in &[(40u32, 10u32), (42, 10), (45, 10), (47, 10)] {
            point(&mut img, x, y, hair_hi);
        }
        rect(&mut img, 32, 8, 34, 11, hair);
        rect(&mut img, 53, 8, 55, 11, hair);
        rect(&mut img, 56, 8, 63, 12, hair);
        rect(&mut img, 41, 1, 46, 6, hair);
    }

    match hat {
        "visor" => {
            rect(&mut img, 39, 11, 48, 13, hat_c);
            rect(&mut img, 40, 11, 47, 12, shade(spec.hat_color, 28));
            rect(&mut img, 40, 0, 47, 7, shade(spec.shirt, -10));
            rect(&mut img, 32, 8, 39, 10, shade(spec.shirt, -10));
            rect(&mut img, 48, 8, 55, 10, shade(spec.shirt, -10));
        }
        "hood" => {
            rect(&mut img, 40, 0, 47, 7, hat_c);
            rect(&mut img, 32, 8, 39, 15, hat_c);
            rect(&mut img, 48, 8, 55, 15, hat_c);
            rect(&mut img, 56, 8, 63, 15, hat_c);
            rect(&mut img, 40, 8, 47, 9, hat_c);
            rect(&mut img, 40, 10, 40, 15, hat_c);
            rect(&mut img, 47, 10, 47, 15, hat_c);
        }
        "crown" => {
            // Full 3D royal crown band + tall spikes + gems
            let crown_dark = shade(spec.hat_color, -28);
            rect(&mut img, 32, 10, 63, 10, crown_dark);
            rect(&mut img, 32, 9, 63, 9, hat_c);
            for sx in [33u32, 36, 38, 40, 43, 44, 47, 49, 52, 54, 57, 60, 62] {
                point(&mut img, sx, 8, hat_c);
            }
            for gx in [35u32, 41, 46, 51, 59] {
                point(&mut img, gx, 9, accent);
            }
        }
        "headphones" => {
            rect(&mut img, 40, 3, 47, 4, hat_c);
            rect(&mut img, 34, 10, 37, 13, hat_c);
            rect(&mut img, 50, 10, 53, 13, hat_c);
            rect(&mut img, 35, 11, 36, 12, white);
            rect(&mut img, 51, 11, 52, 12, white);
        }
        _ => {}
    }
    // ---- Torso & 3D Jacket Layer (16..39, 32..47) ----
    rect(&mut img, 16, 16, 39, 31, shirt);
    rect(&mut img, 20, 20, 21, 31, shirt_dark);
    rect(&mut img, 32, 20, 33, 31, shirt_dark);
    rect(&mut img, 16, 30, 39, 31, shirt_dark);
    // Collar + emblem/stripe
    rect(&mut img, 23, 20, 24, 21, skin);
    rect(&mut img, 23, 23, 24, 26, accent);
    rect(&mut img, 22, 24, 25, 25, accent);
    // 2nd layer 3D jacket shoulders, lapels, and bottom hem
    rect(&mut img, 20, 36, 21, 47, shirt_dark);
    rect(&mut img, 26, 36, 27, 47, shirt_dark);
    rect(&mut img, 16, 46, 39, 47, shirt_dark);
    rect(&mut img, 22, 36, 25, 37, accent);

    // ---- Arms & 3D Rolled Sleeve Cuffs ----
    let arm_w: u32 = if spec.model == "slim" { 3 } else { 4 };
    // Right arm (40, 16) + 2nd layer sleeve (40, 32)
    rect(&mut img, 40, 16, 55, 25, shirt);
    rect(&mut img, 40, 26, 55, 31, skin);
    rect(&mut img, 44, 24, 44 + arm_w - 1, 25, accent);
    rect(&mut img, 40, 36, 47 + arm_w * 2, 38, shirt);
    rect(&mut img, 40, 40, 47 + arm_w * 2, 41, accent);
    // Left arm (32, 48) + 2nd layer sleeve (48, 48)
    rect(&mut img, 32, 48, 47, 57, shirt);
    rect(&mut img, 32, 58, 47, 63, skin);
    rect(&mut img, 36, 56, 36 + arm_w - 1, 57, accent);
    rect(&mut img, 48, 52, 55 + arm_w * 2, 54, shirt);
    rect(&mut img, 48, 56, 55 + arm_w * 2, 57, accent);

    // ---- Legs & 3D Boot Cuffs ----
    rect(&mut img, 0, 16, 15, 29, pants);
    rect(&mut img, 4, 22, 5, 29, pants_dark);
    rect(&mut img, 0, 30, 15, 31, boots);
    // Right leg 2nd layer (0, 32): 3D pant cuff + sneaker tongue
    rect(&mut img, 0, 45, 15, 46, boots);
    rect(&mut img, 4, 44, 7, 44, accent);
    rect(&mut img, 16, 48, 31, 61, pants);
    rect(&mut img, 20, 54, 21, 61, pants_dark);
    rect(&mut img, 16, 62, 31, 63, boots);
    // Left leg 2nd layer (0, 48): 3D pant cuff + sneaker tongue
    rect(&mut img, 0, 61, 15, 62, boots);
    rect(&mut img, 4, 60, 7, 60, accent);

    encode_png(&img)
}

/// Процедурная отрисовка плаща 64×32 (зеркало `_render_cape_png`).
pub fn render_cape_png(spec: &CapeSpec) -> Result<Vec<u8>> {
    let mut img = RgbaImage::from_pixel(64, 32, Rgba(hex_rgba(spec.bg)));

    // Front cape face is (1..10, 1..16), back is (12..21, 1..16)
    for x_off in [1u32, 12] {
        rect(&mut img, x_off, 1, x_off + 9, 16, hex_rgba(spec.bg));
        outline(&mut img, x_off, 1, x_off + 9, 16, hex_rgba(spec.border));
    }

    let fg = hex_rgba(spec.fg);
    let fg2 = hex_rgba(spec.fg2);
    match spec.motif {
        "star" => {
            rect(&mut img, 5, 4, 6, 12, fg);
            rect(&mut img, 3, 7, 8, 9, fg);
            rect(&mut img, 5, 7, 6, 9, fg2);
        }
        "creeper" => {
            rect(&mut img, 3, 4, 4, 6, fg2);
            rect(&mut img, 7, 4, 8, 6, fg2);
            rect(&mut img, 5, 7, 6, 9, fg2);
            rect(&mut img, 4, 8, 7, 11, fg2);
            rect(&mut img, 4, 11, 4, 12, fg2);
            rect(&mut img, 7, 11, 7, 12, fg2);
        }
        "eye" => {
            rect(&mut img, 2, 6, 9, 10, fg2);
            rect(&mut img, 4, 5, 7, 11, fg);
            rect(&mut img, 5, 7, 6, 9, [10, 10, 15, 255]);
        }
        "diamond" => {
            rect(&mut img, 5, 4, 6, 12, fg);
            rect(&mut img, 4, 5, 7, 11, fg);
            rect(&mut img, 3, 7, 8, 9, fg);
            rect(&mut img, 5, 6, 6, 9, fg2);
        }
        "flame" => {
            rect(&mut img, 4, 9, 7, 14, fg);
            rect(&mut img, 5, 6, 6, 13, fg2);
            rect(&mut img, 3, 11, 8, 14, fg);
        }
        "crown" => {
            rect(&mut img, 3, 9, 8, 11, fg);
            rect(&mut img, 3, 6, 3, 9, fg2);
            rect(&mut img, 5, 6, 6, 9, fg2);
            rect(&mut img, 8, 6, 8, 9, fg2);
        }
        "stripes" => {
            rect(&mut img, 2, 3, 9, 4, fg);
            rect(&mut img, 2, 8, 9, 9, fg2);
            rect(&mut img, 2, 13, 9, 14, fg);
        }
        _ => {
            rect(&mut img, 5, 4, 6, 12, fg);
            rect(&mut img, 3, 7, 8, 8, fg2);
        }
    }

    encode_png(&img)
}
/// Кэш отрисованных пресетов: id → PNG (зеркало `_SKIN_CACHE` / `_CAPE_CACHE`).
static SKIN_CACHE: OnceLock<Mutex<HashMap<&'static str, Vec<u8>>>> = OnceLock::new();
static CAPE_CACHE: OnceLock<Mutex<HashMap<&'static str, Vec<u8>>>> = OnceLock::new();

fn skin_cache() -> &'static Mutex<HashMap<&'static str, Vec<u8>>> {
    SKIN_CACHE.get_or_init(Default::default)
}

fn cape_cache() -> &'static Mutex<HashMap<&'static str, Vec<u8>>> {
    CAPE_CACHE.get_or_init(Default::default)
}

/// Найти пресет скина по id.
pub fn find_skin(preset_id: &str) -> Option<&'static SkinSpec> {
    CATALOG_SKINS.iter().find(|spec| spec.id == preset_id)
}

/// Найти пресет плаща по id.
pub fn find_cape(cape_id: &str) -> Option<&'static CapeSpec> {
    CATALOG_CAPES.iter().find(|spec| spec.id == cape_id)
}

/// PNG пресета скина + модель модели (`classic`/`slim`); рендер с кэшированием.
pub fn get_preset_skin_png(preset_id: &str) -> errors::Result<(Vec<u8>, &'static str)> {
    let spec = find_skin(preset_id)
        .ok_or_else(|| errors::Error::msg(format!("Unknown skin preset: {preset_id}")))?;
    let cache = skin_cache();
    {
        let guard = cache.lock();
        if let Some(png) = guard.get(spec.id) {
            return Ok((png.clone(), spec.model));
        }
    }
    let png = render_skin_png(spec)?;
    cache.lock().insert(spec.id, png.clone());
    Ok((png, spec.model))
}

/// PNG пресета плаща; рендер с кэшированием.
pub fn get_preset_cape_png(cape_id: &str) -> errors::Result<Vec<u8>> {
    let spec = find_cape(cape_id)
        .ok_or_else(|| errors::Error::msg(format!("Unknown cape preset: {cape_id}")))?;
    let cache = cape_cache();
    {
        let guard = cache.lock();
        if let Some(png) = guard.get(spec.id) {
            return Ok(png.clone());
        }
    }
    let png = render_cape_png(spec)?;
    cache.lock().insert(spec.id, png.clone());
    Ok(png)
}

/// Результат поиска скина по нику (зеркало возвращаемого dict из
/// `lookup_skin_by_nickname`).
#[derive(Debug, Clone)]
pub struct SkinLookup {
    pub nickname: String,
    /// `classic` | `slim`.
    pub model: &'static str,
    pub skin_png: Vec<u8>,
    pub cape_png: Option<Vec<u8>>,
    /// Откуда получен скин: `"mojang"` или `"ely.by"`.
    pub source: &'static str,
}

/// Свойства скина/плаща из texture-профиля.
struct TextureUrls {
    skin: Option<String>,
    cape: Option<String>,
    slim: bool,
}

/// Разбор `textures` из профиля Mojang/Ely.by.
fn parse_textures(textures: &serde_json::Value) -> TextureUrls {
    let skin_obj = textures.get("SKIN");
    let skin = skin_obj.and_then(|s| s.get("url")).and_then(|u| u.as_str()).map(String::from);
    let cape = textures
        .get("CAPE")
        .and_then(|c| c.get("url"))
        .and_then(|u| u.as_str())
        .map(String::from);
    // metadata в Mojang — base64(JSON), в Ely.by — объект; поддерживаем оба.
    let slim = match skin_obj.and_then(|s| s.get("metadata")) {
        Some(serde_json::Value::String(meta_b64)) => serde_json::from_slice::<serde_json::Value>(
            &B64.decode(meta_b64).unwrap_or_default(),
        )
        .ok()
        .and_then(|m| {
            m.get("model")
                .and_then(|v| v.as_str().map(String::from))
        })
        .map(|m| m == "slim")
        .unwrap_or(false),
        Some(obj) => obj
            .get("model")
            .and_then(|v| v.as_str())
            .map(|m| m == "slim")
            .unwrap_or(false),
        None => false,
    };
    TextureUrls { skin, cape, slim }
}

async fn download_png(client: &reqwest::Client, url: &str) -> errors::Result<Vec<u8>> {
    let resp = client.get(url).send().await?;
    let status = resp.status();
    if !status.is_success() {
        return Err(errors::Error::Api {
            message: format!("Failed to download texture from {url}"),
            status_code: status.as_u16(),
        });
    }
    let bytes = resp.bytes().await?;
    Ok(bytes.to_vec())
}

/// Поиск скина по нику (зеркало `lookup_skin_by_nickname`): Mojang
/// `SessionServer` + `CapeServer`, при неудаче — Ely.by.
pub async fn lookup_skin_by_nickname(client: &reqwest::Client, nickname: &str) -> errors::Result<SkinLookup> {
    let nickname = nickname.trim();
    if !nickname_regex().is_match(nickname) {
        return Err(errors::Error::msg(
            "Nickname must be 3-16 chars: letters, digits or underscore",
        ));
    }

    // --- Mojang: profiles → sessionserver ---
    let mojang_err = async {
        let profile_resp = client
            .get(format!(
                "https://api.mojang.com/users/profiles/minecraft/{nickname}"
            ))
            .send()
            .await?;
        if !profile_resp.status().is_success() {
            return Err(errors::Error::msg(format!(
                "Mojang profile not found for '{nickname}'"
            )));
        }
        let profile: serde_json::Value = profile_resp.json().await?;
        let uuid = profile
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or_else(|| errors::Error::msg("Mojang profile has no id"))?;
        let session_resp = client
            .get(format!(
                "https://sessionserver.mojang.com/session/minecraft/profile/{uuid}"
            ))
            .send()
            .await?;
        let session: serde_json::Value = session_resp.json().await?;
        let textures_b64 = session
            .get("properties")
            .and_then(|p| p.as_array())
            .and_then(|props| {
                props.iter().find_map(|prop| {
                    (prop.get("name").and_then(|n| n.as_str()) == Some("textures"))
                        .then(|| prop.get("value").and_then(|v| v.as_str()).map(String::from))
                })?
            })
            .ok_or_else(|| errors::Error::msg("Profile has no textures property"))?;
        let decoded = B64
            .decode(textures_b64.trim_end_matches('\n'))
            .map_err(|e| errors::Error::msg(format!("Bad textures payload: {e}")))?;
        let textures: serde_json::Value = serde_json::from_slice(&decoded)?;
        let urls = parse_textures(&textures);
        let skin_url = urls.skin.ok_or_else(|| {
            errors::Error::msg("Player has no skin texture")
        })?;
        let skin_png = download_png(client, &skin_url).await?;
        let cape_png = match &urls.cape {
            Some(url) => download_png(client, url).await.ok(),
            None => None,
        };
        Ok::<_, errors::Error>(SkinLookup {
            nickname: nickname.to_string(),
            model: if urls.slim { "slim" } else { "classic" },
            skin_png,
            cape_png,
            source: "mojang",
        })
    }
    .await;

    if let Ok(found) = mojang_err {
        return Ok(found);
    }

    // --- Ely.by fallback ---
    let ely_resp = client
        .get(format!("https://skinsystem.ely.by/textures/{nickname}"))
        .send()
        .await?;
    if !ely_resp.status().is_success() {
        return Err(errors::Error::msg(format!(
            "Player '{nickname}' not found on Mojang or Ely.by"
        )));
    }
    let ely: serde_json::Value = ely_resp.json().await?;
    let urls = parse_textures(&ely);
    let skin_url = urls
        .skin
        .ok_or_else(|| errors::Error::msg(format!("Player '{nickname}' has no skin on Ely.by")))?;
    let skin_png = download_png(client, &skin_url).await?;
    let cape_png = match &urls.cape {
        Some(url) => download_png(client, url).await.ok(),
        None => None,
    };
    Ok(SkinLookup {
        nickname: nickname.to_string(),
        model: if urls.slim { "slim" } else { "classic" },
        skin_png,
        cape_png,
        source: "ely.by",
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_ids_unique() {
        let mut ids: Vec<&str> = CATALOG_SKINS.iter().map(|s| s.id).collect();
        let before = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), before, "duplicate skin ids in CATALOG_SKINS");

        let mut ids: Vec<&str> = CATALOG_CAPES.iter().map(|c| c.id).collect();
        let before = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), before, "duplicate cape ids in CATALOG_CAPES");
    }

    #[test]
    fn hex_rgba_parses_colors() {
        assert_eq!(hex_rgba("#ff8000"), [255, 128, 0, 255]);
        assert_eq!(hex_rgba("#000000"), [0, 0, 0, 255]);
    }

    #[test]
    fn shade_clamps() {
        // lighten/darken clamped to 0..=255 per channel.
        assert_eq!(shade("#000000", -18), [0, 0, 0, 255]);
        assert_eq!(shade("#ffffff", 18), [255, 255, 255, 255]);
        assert_eq!(shade("#808080", 20), [148, 148, 148, 255]);
    }

    #[test]
    fn nickname_regex_matches_python_re() {
        let re = nickname_regex();
        assert!(re.is_match("Steve"));
        assert!(re.is_match("abc"));
        assert!(re.is_match("Notch_123"));
        assert!(!re.is_match("ab")); // too short
        assert!(!re.is_match("a".repeat(17).as_str())); // too long
        assert!(!re.is_match("has space"));
        assert!(!re.is_match("Иван")); // кириллица отклоняется
    }

    #[test]
    fn all_skin_presets_render_png_64x64() {
        for spec in CATALOG_SKINS {
            let png = render_skin_png(spec).unwrap_or_else(|e| {
                panic!("skin '{}' failed to render: {e}", spec.id)
            });
            assert!(png.len() > 8, "empty PNG for {}", spec.id);
            // PNG magic bytes
            assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "bad PNG header for {}", spec.id);
            // IHDR width/height at bytes 16..24 (big endian)
            assert_eq!(&png[16..20], &64u32.to_be_bytes(), "width != 64 for {}", spec.id);
            assert_eq!(&png[20..24], &64u32.to_be_bytes(), "height != 64 for {}", spec.id);
        }
    }

    #[test]
    fn all_cape_presets_render_png_64x32() {
        for spec in CATALOG_CAPES {
            let png = render_cape_png(spec)
                .unwrap_or_else(|e| panic!("cape '{}' failed to render: {e}", spec.id));
            assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n", "bad PNG header for {}", spec.id);
            assert_eq!(&png[16..20], &64u32.to_be_bytes(), "width != 64 for {}", spec.id);
            assert_eq!(&png[20..24], &32u32.to_be_bytes(), "height != 32 for {}", spec.id);
        }
    }

    #[test]
    fn preset_pngs_cached() {
        let (png1, model1) = get_preset_skin_png(CATALOG_SKINS[0].id).unwrap();
        let (png2, model2) = get_preset_skin_png(CATALOG_SKINS[0].id).unwrap();
        assert_eq!(png1, png2);
        assert_eq!(model1, model2);
        assert!(!model1.is_empty());
        let cape1 = get_preset_cape_png(CATALOG_CAPES[0].id).unwrap();
        let cape2 = get_preset_cape_png(CATALOG_CAPES[0].id).unwrap();
        assert_eq!(cape1, cape2);
        assert!(get_preset_skin_png("nope").is_err());
        assert!(get_preset_cape_png("nope").is_err());
    }

    #[test]
    fn parse_textures_detects_slim_and_urls() {
        // Mojang-style: metadata is base64(JSON).
        let meta = B64.encode(r#"{"model":"slim"}"#);
        let json = serde_json::json!({
            "SKIN": {"url": "https://skins.example/skin.png", "metadata": meta},
            "CAPE": {"url": "https://skins.example/cape.png"},
        });
        let urls = parse_textures(&json);
        assert_eq!(urls.skin.as_deref(), Some("https://skins.example/skin.png"));
        assert_eq!(urls.cape.as_deref(), Some("https://skins.example/cape.png"));
        assert!(urls.slim);

        // Ely.by-style: metadata is an object.
        let json = serde_json::json!({
            "SKIN": {"url": "https://ely.example/skin.png", "metadata": {"model": "classic"}},
        });
        let urls = parse_textures(&json);
        assert!(!urls.slim);
        assert!(urls.cape.is_none());

        // No textures at all.
        let urls = parse_textures(&serde_json::json!({}));
        assert!(urls.skin.is_none());
        assert!(!urls.slim);
    }

    #[tokio::test]
    async fn lookup_rejects_bad_nicknames_without_network() {
        let client = reqwest::Client::new();
        for bad in ["", "ab", "a".repeat(17).as_str(), "has space", "иван"] {
            let err = lookup_skin_by_nickname(&client, bad).await.unwrap_err();
            assert!(err.to_string().contains("Nickname"), "unexpected error: {err}");
        }
    }
}