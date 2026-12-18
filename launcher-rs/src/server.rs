//! Локальный сервер лаунчера (зеркало `launcher/local_server.py`).
//!
//! axum-сервер, отдающий UI (`launcher/ui`) и проксирующий API Stellaria:
//! auth/скины/плащи/каталог, modpack'ы и запуск игры, LAN-комнаты и туннели,
//! настройки, системная информация и лента новостей. Состояние рантайма —
//! [`LauncherRuntime`] (зеркало `LauncherRuntime` из Python) с SSE-шинованием
//! событий (`/api/events`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::body::Body;
use axum::extract::multipart::Multipart;
use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::api_client::StellariaApiClient;
use crate::config::{self, AuthData, LauncherConfig};
use crate::ely;
use crate::errors;
use crate::lan_tunnel::{LanGuestTunnel, LanHostTunnel};
use crate::mc_engine::modpack::{self, LaunchOpts};

/// Максимум строк в кольцевом буфере логов (зеркало `deque(maxlen=300)`).
const MAX_LOGS: usize = 300;
/// Pure-Rust RFC 1321 MD5 для офлайн-UUID Minecraft (`OfflinePlayer:<nick>`).
fn md5_digest(input: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22,
        5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20,
        4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23,
        6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76aa478, 0xe8c7b756, 0x242070db, 0xc1bdceee, 0xf57c0faf, 0x4787c62a, 0xa8304613, 0xfd469501,
        0x698098d8, 0x8b44f7af, 0xffff5bb1, 0x895cd7be, 0x6b901122, 0xfd987193, 0xa679438e, 0x49b40821,
        0xf61e2562, 0xc040b340, 0x265e5a51, 0xe9b6c7aa, 0xd62f105d, 0x02441453, 0xd8a1e681, 0xe7d3fbc8,
        0x21e1cde6, 0xc33707d6, 0xf4d50d87, 0x455a14ed, 0xa9e3e905, 0xfcefa3f8, 0x676f02d9, 0x8d2a4c8a,
        0xfffa3942, 0x8771f681, 0x6d9d6122, 0xfde5380c, 0xa4beea44, 0x4bdecfa9, 0xf6bb4b60, 0xbebfbc70,
        0x289b7ec6, 0xeaa127fa, 0xd4ef3085, 0x04881d05, 0xd9d4d039, 0xe6db99e5, 0x1fa27cf8, 0xc4ac5665,
        0xf4292244, 0x432aff97, 0xab9423a7, 0xfc93a039, 0x655b59c3, 0x8f0ccc92, 0xffeff47d, 0x85845dd1,
        0x6fa87e4f, 0xfe2ce6e0, 0xa3014314, 0x4e0811a1, 0xf7537e82, 0xbd3af235, 0x2ad7d2bb, 0xeb86d391,
    ];

    let mut msg = input.to_vec();
    let bit_len = (input.len() as u64).wrapping_mul(8);
    msg.push(0x80);
    while (msg.len() % 64) != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());

    let mut a0: u32 = 0x67452301;
    let mut b0: u32 = 0xefcdab89;
    let mut c0: u32 = 0x98badcfe;
    let mut d0: u32 = 0x10325476;

    for chunk in msg.chunks_exact(64) {
        let mut m = [0u32; 16];
        for (i, w) in m.iter_mut().enumerate() {
            let j = i * 4;
            *w = u32::from_le_bytes([chunk[j], chunk[j + 1], chunk[j + 2], chunk[j + 3]]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            let sum = a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]);
            b = b.wrapping_add(sum.rotate_left(S[i]));
            a = temp;
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }

    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

/// Стандартный UUIDv3 Minecraft для офлайн-игрока (`OfflinePlayer:<username>`).
fn offline_player_uuid(username: &str) -> String {
    let input = format!("OfflinePlayer:{username}");
    let mut hash = md5_digest(input.as_bytes());
    hash[6] = (hash[6] & 0x0f) | 0x30;
    hash[8] = (hash[8] & 0x3f) | 0x80;
    format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        hash[0], hash[1], hash[2], hash[3],
        hash[4], hash[5],
        hash[6], hash[7],
        hash[8], hash[9],
        hash[10], hash[11], hash[12], hash[13], hash[14], hash[15]
    )
}

fn playtime_file_path() -> PathBuf {
    config::get_data_dir().join("playtime.json")
}

fn load_playtime_map() -> HashMap<String, u64> {
    let path = playtime_file_path();
    let Ok(text) = fs::read_to_string(&path) else {
        return HashMap::new();
    };
    let Ok(Value::Object(obj)) = serde_json::from_str::<Value>(&text) else {
        return HashMap::new();
    };
    obj.into_iter()
        .filter_map(|(k, v)| v.as_u64().map(|secs| (k, secs)))
        .collect()
}

fn save_playtime_map(map: &HashMap<String, u64>) {
    let path = playtime_file_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let val = serde_json::to_value(map).unwrap_or_else(|_| json!({}));
    if let Ok(pretty) = serde_json::to_string_pretty(&val) {
        let _ = fs::write(&path, pretty);
    }
}

fn record_playtime_seconds(slug: &str, added_secs: u64) {
    if slug.is_empty() || added_secs == 0 {
        return;
    }
    let mut map = load_playtime_map();
    let cur = map.get(slug).copied().unwrap_or(0);
    map.insert(slug.to_string(), cur.saturating_add(added_secs));
    save_playtime_map(&map);
}

/// Прочитать реальное наигранное время из `saves/*/stats/*.json` (20 тиков = 1 сек).
fn read_world_stats_seconds(instance_dir: &std::path::Path) -> u64 {
    let saves_dir = instance_dir.join("saves");
    let Ok(worlds) = fs::read_dir(&saves_dir) else {
        return 0;
    };
    let mut total_ticks: u64 = 0;
    for world_entry in worlds.flatten() {
        let world_path = world_entry.path();
        if !world_path.is_dir() {
            continue;
        }
        let stats_dir = world_path.join("stats");
        let Ok(stat_files) = fs::read_dir(&stats_dir) else {
            continue;
        };
        for file_entry in stat_files.flatten() {
            let fp = file_entry.path();
            if fp.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let Ok(text) = fs::read_to_string(&fp) else {
                continue;
            };
            let Ok(v) = serde_json::from_str::<Value>(&text) else {
                continue;
            };
            let ticks = v
                .pointer("/stats/minecraft:custom/minecraft:play_time")
                .and_then(|x| x.as_u64())
                .or_else(|| {
                    v.pointer("/stats/minecraft:custom/minecraft:play_one_minute")
                        .and_then(|x| x.as_u64())
                })
                .or_else(|| v.get("stat.playOneMinute").and_then(|x| x.as_u64()))
                .unwrap_or(0);
            total_ticks = total_ticks.saturating_add(ticks);
        }
    }
    total_ticks / 20
}

fn effective_pack_playtime(slug: &str, stored_map: &HashMap<String, u64>) -> u64 {
    if slug.is_empty() {
        return 0;
    }
    let stored = stored_map.get(slug).copied().unwrap_or(0);
    let inst = config::get_instances_dir().join(slug);
    let mc_secs = read_world_stats_seconds(&inst);
    stored.max(mc_secs)
}

fn collect_all_playtime() -> HashMap<String, u64> {
    let stored = load_playtime_map();
    let mut slugs: HashSet<String> = stored.keys().cloned().collect();
    if let Ok(entries) = fs::read_dir(config::get_instances_dir()) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    slugs.insert(name.to_string());
                }
            }
        }
    }
    let mut out = HashMap::new();
    for slug in slugs {
        out.insert(slug.clone(), effective_pack_playtime(&slug, &stored));
    }
    out
}

/// Значение `max_players` при создании LAN-комнаты (зеркало дефолта
/// `create_room(..., max_players=8)` в `api_client.py`).
const DEFAULT_MAX_PLAYERS: i64 = 8;

/// Ошибка HTTP с телом `{"detail": ...}` (зеркало `HTTPException`).
#[derive(Debug)]
pub struct HttpError {
    pub status: StatusCode,
    pub detail: String,
}

impl HttpError {
    pub fn new(status: StatusCode, detail: impl Into<String>) -> Self {
        Self {
            status,
            detail: detail.into(),
        }
    }
}

impl std::fmt::Display for HttpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.detail)
    }
}

/// Маппинг ошибки лаунчера: `ApiError` сохраняет свой статус (зеркало
/// `_handle_api_err`), прочие — 500.
impl From<errors::Error> for HttpError {
    fn from(e: errors::Error) -> Self {
        match e {
            errors::Error::Api {
                message,
                status_code,
            } => HttpError {
                status: StatusCode::from_u16(status_code).unwrap_or(StatusCode::BAD_REQUEST),
                detail: message,
            },
            other => HttpError::new(StatusCode::INTERNAL_SERVER_ERROR, other.to_string()),
        }
    }
}

impl IntoResponse for HttpError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({ "detail": self.detail }))).into_response()
    }
}

type ApiResult<T = Value> = std::result::Result<Json<T>, HttpError>;

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Разрешение каталога UI (зеркало `_resolve_ui_dir`; `_MEIPASS` заменён на
/// приоритет: env `STELLARIA_UI_DIR` → кандидаты рядом с исполняемым файлом
/// → корень репозитория на этапе компиляции).
fn resolve_ui_dir() -> PathBuf {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Ok(dir) = std::env::var("STELLARIA_UI_DIR") {
        if !dir.trim().is_empty() {
            candidates.push(PathBuf::from(dir));
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(exe_dir) = exe.parent() {
            candidates.push(exe_dir.join("ui"));
            candidates.push(exe_dir.join("launcher").join("ui"));
            candidates.push(exe_dir.join("..").join("launcher").join("ui"));
            candidates.push(exe_dir.join("..").join("..").join("launcher").join("ui"));
            candidates.push(exe_dir.join("..").join("..").join("..").join("launcher").join("ui"));
        }
    }
    candidates.push(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("launcher")
            .join("ui"),
    );
    for c in &candidates {
        if c.join("index.html").is_file() {
            return c.clone();
        }
    }
    candidates
        .first()
        .cloned()
        .unwrap_or_else(|| PathBuf::from("launcher/ui"))
}
/// Состояние рантайма лаунчера (зеркало `LauncherRuntime` из `local_server.py`).
pub struct LauncherRuntime {
    /// Каталог UI (кэш [`resolve_ui_dir`]).
    pub ui_dir: PathBuf,
    cfg: RwLock<LauncherConfig>,
    subscribers: Mutex<Vec<mpsc::UnboundedSender<Value>>>,
    logs: Mutex<VecDeque<String>>,
    game_pid: Mutex<Option<u32>>,
    game_exit_code: Mutex<Option<Arc<std::sync::atomic::AtomicI32>>>,
    running_pack: Mutex<Option<Value>>,
    game_started_ms: AtomicU64,
    detected_lan_port: Mutex<Option<u16>>,
    host_tunnel: Mutex<Option<LanHostTunnel>>,
    host_room: Mutex<Option<Value>>,
    guest_tunnel: Mutex<Option<LanGuestTunnel>>,
    guest_room: Mutex<Option<Value>>,
    busy: AtomicBool,
    progress_message: Mutex<String>,
    progress_pct: AtomicU64,
    last_ui_seen_ms: AtomicU64,
    oauth_state: Mutex<Option<String>>,
    listen_port: AtomicU16,
}

fn empty_auth() -> AuthData {
    AuthData {
        provider: String::new(),
        access_token: String::new(),
        refresh_token: String::new(),
        client_token: String::new(),
        user: Value::Null,
    }
}

impl LauncherRuntime {
    pub fn new() -> Self {
        Self {
            ui_dir: resolve_ui_dir(),
            cfg: RwLock::new(config::load_config()),
            subscribers: Mutex::new(Vec::new()),
            logs: Mutex::new(VecDeque::new()),
            game_pid: Mutex::new(None),
            game_exit_code: Mutex::new(None),
            running_pack: Mutex::new(None),
            game_started_ms: AtomicU64::new(0),
            detected_lan_port: Mutex::new(None),
            host_tunnel: Mutex::new(None),
            host_room: Mutex::new(None),
            guest_tunnel: Mutex::new(None),
            guest_room: Mutex::new(None),
            busy: AtomicBool::new(false),
            progress_message: Mutex::new(String::new()),
            progress_pct: AtomicU64::new(0),
            last_ui_seen_ms: AtomicU64::new(now_ms()),
            oauth_state: Mutex::new(None),
            listen_port: AtomicU16::new(18765),
        }
    }

    pub fn set_listen_port(&self, port: u16) {
        self.listen_port.store(port, Ordering::SeqCst);
    }

    pub fn listen_port(&self) -> u16 {
        self.listen_port.load(Ordering::SeqCst)
    }

    /// Клон актуального конфига (чтобы не держать лок через `.await`).
    pub fn cfg_snapshot(&self) -> LauncherConfig {
        self.cfg.read().unwrap().clone()
    }

    /// API-клиент с текущим токеном (зеркало `runtime.api()`).
    pub fn api(&self) -> StellariaApiClient {
        let cfg = self.cfg_snapshot();
        StellariaApiClient::new(&cfg.server_url, &cfg.auth.access_token)
    }

    pub fn touch_ui(&self) {
        self.last_ui_seen_ms.store(now_ms(), Ordering::SeqCst);
    }

    /// Миллисекунды с момента последней активности UI.
    pub fn millis_since_ui_seen(&self) -> u64 {
        now_ms().saturating_sub(self.last_ui_seen_ms.load(Ordering::SeqCst))
    }

    pub fn subscriber_count(&self) -> usize {
        self.subscribers.lock().unwrap().len()
    }

    /// Рассылка события всем подписчикам SSE; мёртвые каналы отбрасываются
    /// (зеркало цикла `for q in self.subscribers` с удалением `dead`).
    pub fn emit(&self, event_type: &str, data: Value) {
        let payload = json!({ "type": event_type, "data": data });
        let mut subs = self.subscribers.lock().unwrap();
        subs.retain(|tx| tx.send(payload.clone()).is_ok());
    }

    /// Новый подписчик SSE (зеркало `asyncio.Queue(maxsize=200)` + append;
    /// `tokio::sync::mpsc` не имеет ограничения ёмкости — поведение для
    /// лаунчера эквивалентно: подписчик отбрасывается при закрытом канале).
    pub fn add_subscriber(&self) -> mpsc::UnboundedReceiver<Value> {
        let (tx, rx) = mpsc::unbounded_channel();
        self.subscribers.lock().unwrap().push(tx);
        rx
    }

    pub fn push_progress(&self, msg: &str, pct: u64) {
        // Подсистемы установки (Java, authlib, загрузчик) исторически шлют
        // абсолютные проценты своих фаз — не даём полосе откатываться назад:
        // сообщение обновляем всегда, процент — только вверх.
        let current = self.progress_pct.load(Ordering::SeqCst);
        let effective = pct.max(current);
        *self.progress_message.lock().unwrap() = msg.to_string();
        self.progress_pct.store(effective, Ordering::SeqCst);
        self.emit("progress", json!({ "message": msg, "percent": effective }));
    }

    /// Ошибка операции: сбрасываем полосу и показываем текст (обходит
    /// монотонный фильтр `push_progress`).
    pub fn push_error(&self, msg: &str) {
        *self.progress_message.lock().unwrap() = msg.to_string();
        self.progress_pct.store(0, Ordering::SeqCst);
        self.emit("progress", json!({ "message": msg, "percent": 0 }));
    }

    /// Сброс перед новой операцией (запуск/синхронизация), чтобы полоса
    /// начинала с нуля, а не с 100% прошлой операции.
    pub fn reset_progress(&self) {
        *self.progress_message.lock().unwrap() = String::new();
        self.progress_pct.store(0, Ordering::SeqCst);
        self.emit("progress", json!({ "message": "", "percent": 0 }));
    }

    pub fn push_log(&self, line: &str) {
        {
            let mut logs = self.logs.lock().unwrap();
            logs.push_back(line.to_string());
            while logs.len() > MAX_LOGS {
                logs.pop_front();
            }
        }
        self.emit("log", json!({ "line": line }));
    }

    pub fn clear_logs(&self) {
        self.logs.lock().unwrap().clear();
    }

    pub fn set_busy(&self, busy: bool) {
        self.busy.store(busy, Ordering::SeqCst);
        self.emit("busy", json!({ "busy": busy }));
    }

    pub fn is_busy(&self) -> bool {
        self.busy.load(Ordering::SeqCst)
    }

    pub fn set_detected_lan_port(&self, port: Option<u16>) {
        *self.detected_lan_port.lock().unwrap() = port;
    }

    /// Игра запущена и ещё не завершилась (зеркало
    /// `game_proc is not None and game_proc.poll() is None`).
    pub fn game_running(&self) -> bool {
        let has_pid = self.game_pid.lock().unwrap().is_some();
        let code = self
            .game_exit_code
            .lock()
            .unwrap()
            .as_ref()
            .map(|c| c.load(Ordering::SeqCst));
        has_pid && code == Some(modpack::GAME_RUNNING)
    }

    pub fn set_game_running(
        &self,
        pid: u32,
        exit_code: Arc<std::sync::atomic::AtomicI32>,
        pack: Value,
    ) {
        *self.game_pid.lock().unwrap() = Some(pid);
        *self.game_exit_code.lock().unwrap() = Some(exit_code);
        *self.running_pack.lock().unwrap() = Some(pack);
        self.game_started_ms.store(now_ms(), Ordering::SeqCst);
    }

    pub fn clear_game(&self) {
        *self.game_pid.lock().unwrap() = None;
        *self.game_exit_code.lock().unwrap() = None;
        *self.running_pack.lock().unwrap() = None;
        self.game_started_ms.store(0, Ordering::SeqCst);
    }

    pub fn game_pid(&self) -> Option<u32> {
        *self.game_pid.lock().unwrap()
    }

    /// Забрать host-туннель (останавливать без удержания лока через await).
    pub fn take_host_tunnel(&self) -> Option<LanHostTunnel> {
        self.host_tunnel.lock().unwrap().take()
    }

    /// Забрать guest-туннель.
    pub fn take_guest_tunnel(&self) -> Option<LanGuestTunnel> {
        self.guest_tunnel.lock().unwrap().take()
    }

    pub fn has_host_tunnel(&self) -> bool {
        self.host_tunnel.lock().unwrap().is_some()
    }

    /// Снимок состояния (зеркало `state_snapshot`).
    pub fn state_snapshot(&self) -> Value {
        let cfg = self.cfg_snapshot();
        let logs: Vec<String> = self.logs.lock().unwrap().iter().cloned().collect();
        let guest_local_port = {
            let t = self.guest_tunnel.lock().unwrap();
            t.as_ref().map(|t| t.local_port())
        };
        let ely_secret = cfg.effective_ely_client_secret();
        let ely_has_secret = !ely_secret.is_empty() && ely_secret != config::DEFAULT_ELY_CLIENT_SECRET;
        let started = self.game_started_ms.load(Ordering::SeqCst);
        let playtime_by_slug = collect_all_playtime();
        json!({
            "launcher_version": env!("CARGO_PKG_VERSION"),
            "server_url": cfg.server_url,
            "ram_mb": cfg.ram_mb,
            "jvm_args": cfg.jvm_args,
            "auto_lan_share": cfg.auto_lan_share,
            "lan_broadcast": cfg.lan_broadcast,
            "java_override": cfg.java_override,
            "ely_configured": cfg.is_ely_configured(),
            "ely_client_id": cfg.effective_ely_client_id(),
            "ely_has_secret": ely_has_secret,
            "ely_redirect_uri": cfg.effective_ely_redirect_uri_for_port(self.listen_port()),
            "data_dir": config::get_data_dir().display().to_string(),
            "auth": serde_json::to_value(&cfg.auth).unwrap_or(Value::Null),
            "busy": self.is_busy(),
            "progress": {
                "message": self.progress_message.lock().unwrap().clone(),
                "percent": self.progress_pct.load(Ordering::SeqCst),
            },
            "game_running": self.game_running(),
            "running_pack": self.running_pack.lock().unwrap().clone(),
            "game_started_ms": if self.game_running() && started > 0 { json!(started) } else { Value::Null },
            "playtime_by_slug": playtime_by_slug,
            "detected_lan_port": *self.detected_lan_port.lock().unwrap(),
            "host_room": self.host_room.lock().unwrap().clone(),
            "guest_room": self.guest_room.lock().unwrap().clone(),
            "guest_local_port": guest_local_port,
            "logs": logs,
        })
    }

    /// Останов всех туннелей (зеркало `shutdown_tunnels`).
    pub async fn shutdown_tunnels(&self) {
        if let Some(mut t) = self.take_host_tunnel() {
            t.stop().await;
        }
        *self.host_room.lock().unwrap() = None;
        if let Some(mut t) = self.take_guest_tunnel() {
            t.stop().await;
        }
        *self.guest_room.lock().unwrap() = None;
    }

    fn persist_auth_provider(
        &self,
        provider: &str,
        access_token: &str,
        refresh_token: &str,
        client_token: &str,
        user: Value,
    ) {
        {
            let mut cfg = self.cfg.write().unwrap();
            cfg.auth = AuthData {
                provider: provider.to_string(),
                access_token: access_token.to_string(),
                refresh_token: refresh_token.to_string(),
                client_token: client_token.to_string(),
                user,
            };
        }
        let cfg = self.cfg_snapshot();
        config::save_config(&cfg);
        let auth_value = serde_json::to_value(&self.cfg_snapshot().auth).unwrap_or(Value::Null);
        self.emit("auth", auth_value);
    }

    fn persist_auth(&self, access_token: &str, client_token: &str, user: Value) {
        self.persist_auth_provider("stellaria", access_token, "", client_token, user);
    }

    /// Сохранить `user` из ответа (скины/плащи) + рассылка `auth`.
    fn persist_user(&self, res: &Value) {
        {
            let mut cfg = self.cfg.write().unwrap();
            cfg.auth.user = res.get("user").cloned().unwrap_or(Value::Null);
        }
        let cfg = self.cfg_snapshot();
        config::save_config(&cfg);
        let auth_value = serde_json::to_value(&self.cfg_snapshot().auth).unwrap_or(Value::Null);
        self.emit("auth", auth_value);
    }

    /// Колбэк `lan_port_cb` (зеркало `_on_lan_port_detected`).
    pub fn on_lan_port_detected(self: &Arc<Self>, port: u16) {
        self.set_detected_lan_port(Some(port));
        self.emit("lan_port_detected", json!({ "port": port }));
        let auto = self.cfg_snapshot().auto_lan_share;
        if auto && !self.has_host_tunnel() {
            let rt = self.clone();
            tokio::spawn(async move {
                rt.auto_share_lan(port).await;
            });
        }
    }

    /// Авто-шаринг LAN (зеркало `_auto_share_lan`).
    async fn auto_share_lan(self: &Arc<Self>, port: u16) {
        let pack = self
            .running_pack
            .lock()
            .unwrap()
            .clone()
            .unwrap_or(Value::Object(Default::default()));
        let user = self.cfg_snapshot().auth.user;
        let username = user
            .get("username")
            .and_then(|v| v.as_str())
            .unwrap_or("Игрок");
        let result = start_host_tunnel(
            self,
            &format!("Мир {username}"),
            port,
            pack.get("id").and_then(|v| v.as_str()).unwrap_or(""),
            pack.get("name").and_then(|v| v.as_str()).unwrap_or("Сборка"),
            pack.get("mc_version").and_then(|v| v.as_str()).unwrap_or(""),
        )
        .await;
        if let Err(e) = result {
            self.push_log(&format!(
                "[Stellaria LAN] Не удалось автоматически открыть комнату: {e}"
            ));
        }
    }

    /// Колбэк `on_exit_cb` (зеркало `_on_game_exit`).
    pub fn on_game_exit(self: &Arc<Self>, code: i32) {
        let slug = self
            .running_pack
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|p| p.get("slug"))
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let started = self.game_started_ms.swap(0, Ordering::SeqCst);
        let elapsed_secs = if started > 0 {
            now_ms().saturating_sub(started) / 1000
        } else {
            0
        };
        if !slug.is_empty() && elapsed_secs > 0 {
            record_playtime_seconds(&slug, elapsed_secs);
        }
        let updated_playtime = if !slug.is_empty() {
            let stored = load_playtime_map();
            Some(effective_pack_playtime(&slug, &stored))
        } else {
            None
        };
        self.clear_game();
        self.set_detected_lan_port(None);
        self.emit(
            "game_state",
            json!({
                "running": false,
                "exit_code": code,
                "slug": slug,
                "playtime_seconds": updated_playtime,
            }),
        );
    }
}

/// Создать/перезапустить host-туннель (зеркало `_start_host_tunnel`).
async fn start_host_tunnel(
    rt: &Arc<LauncherRuntime>,
    name: &str,
    port: u16,
    modpack_id: &str,
    modpack_name: &str,
    mc_version: &str,
) -> Result<Value, HttpError> {
    if let Some(mut old) = rt.take_host_tunnel() {
        old.stop().await;
    }
    *rt.host_room.lock().unwrap() = None;

    let server_url = rt.cfg_snapshot().server_url;
    let created = rt
        .api()
        .create_room(name, modpack_id, modpack_name, mc_version, DEFAULT_MAX_PLAYERS)
        .await
        .map_err(HttpError::from)?;
    let mut host_room = created
        .get("room")
        .cloned()
        .unwrap_or(Value::Object(Default::default()));
    // Rust-бэкенд возвращает `{"room": {...}}` (без host_secret): room_id
    // берём из вложенного объекта, а хост авторизуем токеном пользователя.
    let room_id = host_room
        .get("room_id")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();
    if room_id.is_empty() {
        return Err(HttpError::new(
            StatusCode::BAD_GATEWAY,
            "Сервер не вернул room_id созданной комнаты",
        ));
    }
    let host_token = rt.cfg_snapshot().auth.access_token;
    if host_token.is_empty() {
        return Err(HttpError::new(StatusCode::UNAUTHORIZED, "Не авторизован"));
    }

    let rt2 = rt.clone();
    let on_disconnect = move |_reason: String| {
        *rt2.host_tunnel.lock().unwrap() = None;
        *rt2.host_room.lock().unwrap() = None;
        rt2.emit("lan_state", json!({ "host_room": null }));
    };

    let mut tunnel =
        LanHostTunnel::new(&server_url, &room_id, &host_token, port).with_on_disconnect(on_disconnect);
    tunnel.start().await.map_err(HttpError::from)?;

    if let Value::Object(map) = &mut host_room {
        map.insert("local_port".to_string(), json!(port));
    }
    *rt.host_tunnel.lock().unwrap() = Some(tunnel);
    *rt.host_room.lock().unwrap() = Some(host_room.clone());
    rt.emit("lan_state", json!({ "host_room": host_room }));
    Ok(host_room)
}

// ---------------------------------------------------------------------------
// Базовые хендлеры (зеркало публичных FastAPI-роутов).
// ---------------------------------------------------------------------------

/// Middleware активности UI (зеркало `_ui_activity_middleware`).
pub async fn ui_activity_middleware(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    // State в рантайме недоступен (middleware живёт до `.with_state`), но
    // каждый хендлер сам вызывает `touch_ui()` — поведение эквивалентно.
    next.run(req).await
}

async fn launcher_ping(State(rt): State<Arc<LauncherRuntime>>) -> Json<Value> {
    rt.touch_ui();
    Json(json!({ "stellaria_launcher": true, "ok": true }))
}

async fn index(State(rt): State<Arc<LauncherRuntime>>) -> Response {
    rt.touch_ui();
    let disk_index = rt.ui_dir.join("index.html");
    match fs::read(&disk_index) {
        Ok(bytes) => Response::builder()
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .header(header::CACHE_CONTROL, "no-cache")
            .body(Body::from(bytes))
            .unwrap_or_else(|_| Response::new(Body::empty())),
        Err(_) => Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Body::from("UI не найден (проверьте наличие папки ui/)"))
            .unwrap_or_else(|_| Response::new(Body::empty())),
    }
}

fn mime_from_path(rel: &str) -> &'static str {
    let lower = rel.to_ascii_lowercase();
    if lower.ends_with(".html") {
        "text/html; charset=utf-8"
    } else if lower.ends_with(".js") || lower.ends_with(".mjs") {
        "application/javascript; charset=utf-8"
    } else if lower.ends_with(".css") {
        "text/css; charset=utf-8"
    } else if lower.ends_with(".png") {
        "image/png"
    } else if lower.ends_with(".jpg") || lower.ends_with(".jpeg") {
        "image/jpeg"
    } else if lower.ends_with(".svg") {
        "image/svg+xml"
    } else if lower.ends_with(".ico") {
        "image/x-icon"
    } else if lower.ends_with(".json") {
        "application/json"
    } else if lower.ends_with(".woff2") {
        "font/woff2"
    } else {
        "application/octet-stream"
    }
}

async fn serve_static_ui(
    State(rt): State<Arc<LauncherRuntime>>,
    Path(raw_path): Path<String>,
) -> Response {
    let clean = raw_path.trim_start_matches('/').replace('\\', "/");
    if clean.is_empty() || clean.split('/').any(|seg| seg == ".." || seg == ".") {
        return Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Body::empty())
            .unwrap_or_else(|_| Response::new(Body::empty()));
    }

    let disk_path = rt.ui_dir.join(&clean);
    if disk_path.is_file() {
        if let Ok(bytes) = fs::read(&disk_path) {
            return Response::builder()
                .status(StatusCode::OK)
                .header(header::CONTENT_TYPE, mime_from_path(&clean))
                .header(header::CACHE_CONTROL, "no-cache")
                .body(Body::from(bytes))
                .unwrap_or_else(|_| Response::new(Body::empty()));
        }
    }

    Response::builder()
        .status(StatusCode::NOT_FOUND)
        .body(Body::empty())
        .unwrap_or_else(|_| Response::new(Body::empty()))
}

async fn get_state(State(rt): State<Arc<LauncherRuntime>>) -> Response {
    Json(rt.state_snapshot()).into_response()
}

/// SSE-поток (зеркало `/api/events`: snapshot → события → keepalive каждые
/// 15 секунд).
async fn sse_events(State(rt): State<Arc<LauncherRuntime>>) -> Response {
    rt.touch_ui();
    let rx = rt.add_subscriber();
    let snapshot = rt.state_snapshot();
    let first_line = format!(
        "data: {}\n\n",
        serde_json::to_string(&json!({ "type": "snapshot", "data": snapshot }))
            .unwrap_or_default()
    );
    let rt_stream = rt.clone();
    let stream = futures_util::stream::once(async move { first_line })
        .chain(futures_util::stream::unfold(rx, move |mut rx| {
            let rt = rt_stream.clone();
            async move {
                tokio::select! {
                    msg = rx.recv() => match msg {
                        Some(v) => {
                            rt.touch_ui();
                            let line = format!(
                                "data: {}\n\n",
                                serde_json::to_string(&v).unwrap_or_default()
                            );
                            Some((line, rx))
                        }
                        None => None,
                    },
                    _ = tokio::time::sleep(Duration::from_secs(15)) => {
                        rt.touch_ui();
                        Some((String::from(": keepalive\n\n"), rx))
                    }
                }
            }
        }))
        .map(|item| Ok::<String, std::convert::Infallible>(item));
    let body = axum::body::Body::from_stream(stream);
    Response::builder()
        .header(header::CONTENT_TYPE, "text/event-stream; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-cache")
        .header(header::CONNECTION, "keep-alive")
        .body(body)
        .unwrap_or_else(|_| Response::new(Body::empty()))
}

// ---------------------------------------------------------------------------
// Автообновление (force update) — см. модуль `updater`.
// ---------------------------------------------------------------------------

async fn update_check() -> Json<crate::updater::UpdateCheckResult> {
    Json(crate::updater::check_update().await)
}

async fn update_download() -> Response {
    match crate::updater::start_download() {
        Ok(()) => Json(json!({ "ok": true })).into_response(),
        Err(err) => (StatusCode::BAD_REQUEST, Json(json!({ "error": err }))).into_response(),
    }
}

/// Перезапуск: отвечаем UI и откладываем spawn+exit на 300 мс.
async fn update_relaunch() -> Json<Value> {
    tokio::spawn(async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        crate::updater::relaunch_and_exit();
    });
    Json(json!({ "ok": true }))
}

/// SSE-поток событий обновления: `started` / `progress` / `finished` / `failed`.
async fn update_events() -> Response {
    let rx = crate::updater::subscribe();
    let stream = futures_util::stream::unfold(rx, move |mut rx| async move {
        tokio::select! {
            msg = rx.recv() => match msg {
                Ok(ev) => Some((
                    format!("data: {}\n\n", serde_json::to_string(&ev).unwrap_or_default()),
                    rx,
                )),
                Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                    Some((String::from(": keepalive\n\n"), rx))
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => None,
            },
            _ = tokio::time::sleep(Duration::from_secs(15)) => {
                Some((String::from(": keepalive\n\n"), rx))
            }
        }
    })
    .map(|item| Ok::<String, std::convert::Infallible>(item));
    let body = axum::body::Body::from_stream(stream);
    Response::builder()
        .header(header::CONTENT_TYPE, "text/event-stream; charset=utf-8")
        .header(header::CACHE_CONTROL, "no-cache")
        .header(header::CONNECTION, "keep-alive")
        .body(body)
        .unwrap_or_else(|_| Response::new(Body::empty()))
}

// ---------------------------------------------------------------------------
// Auth (зеркало секции "Auth & Skins").
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct LoginBody {
    username: String,
    password: String,
    #[serde(default)]
    server_url: Option<String>,
}

#[derive(Deserialize)]
struct RegisterBody {
    username: String,
    password: String,
    #[serde(default)]
    invite_code: Option<String>,
    #[serde(default)]
    server_url: Option<String>,
}

/// Применить `server_url` из тела запроса (зеркало общих строк login/register).
fn maybe_override_server_url(rt: &LauncherRuntime, server_url: &Option<String>) {
    if let Some(url) = server_url {
        let t = url.trim();
        if !t.is_empty() {
            {
                let mut cfg = rt.cfg.write().unwrap();
                cfg.server_url = t.trim_end_matches('/').to_string();
            }
            let cfg = rt.cfg_snapshot();
            config::save_config(&cfg);
        }
    }
}

fn json_str(res: &Value, key: &str) -> String {
    res.get(key).and_then(|v| v.as_str()).unwrap_or("").to_string()
}

async fn auth_login(
    State(rt): State<Arc<LauncherRuntime>>,
    Json(body): Json<LoginBody>,
) -> ApiResult {
    maybe_override_server_url(&rt, &body.server_url);
    let res = rt
        .api()
        .login(&body.username, &body.password)
        .await
        .map_err(HttpError::from)?;
    rt.persist_auth(
        &json_str(&res, "access_token"),
        &json_str(&res, "client_token"),
        res.get("user").cloned().unwrap_or(Value::Null),
    );
    Ok(Json(res))
}

async fn auth_register(
    State(rt): State<Arc<LauncherRuntime>>,
    Json(body): Json<RegisterBody>,
) -> ApiResult {
    maybe_override_server_url(&rt, &body.server_url);
    let invite = body.invite_code.as_deref().unwrap_or("");
    let res = rt
        .api()
        .register(&body.username, &body.password, invite)
        .await
        .map_err(HttpError::from)?;
    rt.persist_auth(
        &json_str(&res, "access_token"),
        &json_str(&res, "client_token"),
        res.get("user").cloned().unwrap_or(Value::Null),
    );
    Ok(Json(res))
}

#[derive(Deserialize)]
struct OfflineAuthBody {
    username: String,
}

async fn auth_offline(
    State(rt): State<Arc<LauncherRuntime>>,
    Json(body): Json<OfflineAuthBody>,
) -> ApiResult {
    let name = body.username.trim();
    if name.len() < 2
        || name.len() > 24
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    {
        return Err(HttpError::new(
            StatusCode::BAD_REQUEST,
            "Ник должен быть от 2 до 24 символов: латиница, цифры и _",
        ));
    }
    let uuid = offline_player_uuid(name);
    let access_token = format!("offline_{}", uuid.replace('-', ""));
    let user = json!({
        "id": uuid,
        "username": name,
        "uuid": uuid,
        "provider": "offline",
    });
    rt.persist_auth_provider("offline", &access_token, "", "", user.clone());
    Ok(Json(json!({
        "provider": "offline",
        "access_token": access_token,
        "user": user,
    })))
}

async fn auth_logout(State(rt): State<Arc<LauncherRuntime>>) -> ApiResult {
    rt.shutdown_tunnels().await;
    let prev = rt.cfg_snapshot().auth;
    if prev.provider == "ely" && !prev.access_token.is_empty() && !prev.client_token.is_empty() {
        let ep = ely::ElyEndpoints::from_env();
        let client = ely::http_client();
        ely::invalidate_yggdrasil(&client, &ep, &prev.access_token, &prev.client_token).await;
    }
    {
        let mut cfg = rt.cfg.write().unwrap();
        cfg.auth = empty_auth();
    }
    let cfg = rt.cfg_snapshot();
    config::save_config(&cfg);
    rt.emit("auth", json!({}));
    Ok(Json(json!({ "ok": true })))
}

async fn auth_me(
    State(rt): State<Arc<LauncherRuntime>>,
    headers: axum::http::HeaderMap,
) -> ApiResult {
    let snap = rt.cfg_snapshot();
    let bearer = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer ").map(str::to_string))
        .unwrap_or_else(|| snap.auth.access_token.clone());
    if bearer.is_empty() {
        return Err(HttpError::new(StatusCode::UNAUTHORIZED, "Не авторизован"));
    }

    if snap.auth.provider == "ely" {
        let ep = ely::ElyEndpoints::from_env();
        let client = ely::http_client();

        // Прямая Yggdrasil-сессия (authserver.ely.by) имеет непустой client_token.
        if !snap.auth.client_token.is_empty() {
            if ely::validate_yggdrasil(&client, &ep, &bearer).await {
                let mut user = snap.auth.user.clone();
                if let Value::Object(ref mut m) = user {
                    m.entry("provider").or_insert_with(|| json!("ely"));
                }
                // Само-восстановление: при каждой валидной сессии зеркалируем
                // аккаунт в users, иначе он не появится в админ-панели.
                let uname = user
                    .get("username")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let uuid = user
                    .get("uuid")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                if !uname.is_empty() {
                    spawn_ely_sync(&rt, &uname, &uuid);
                }
                return Ok(Json(json!({ "provider": "ely", "user": user })));
            }
            match ely::refresh_yggdrasil(&client, &ep, &bearer, &snap.auth.client_token).await {
                Ok(sess) => {
                    let user = json!({
                        "id": sess.uuid,
                        "username": sess.username,
                        "uuid": sess.uuid,
                        "provider": "ely",
                    });
                    rt.persist_auth_provider(
                        "ely",
                        &sess.access_token,
                        "",
                        &sess.client_token,
                        user.clone(),
                    );
                    spawn_ely_sync(&rt, &sess.username, &sess.uuid);
                    return Ok(Json(json!({ "provider": "ely", "user": user })));
                }
                Err(e) => {
                    {
                        let mut cfg = rt.cfg.write().unwrap();
                        cfg.auth = empty_auth();
                    }
                    let cfg = rt.cfg_snapshot();
                    config::save_config(&cfg);
                    return Err(HttpError::from(e));
                }
            }
        }

        // Иначе OAuth 2.0 сессия (account.ely.by).
        match ely::fetch_account_info(&client, &ep, &bearer).await {
            Ok(info) => {
                let user = json!({
                    "id": info.id,
                    "username": info.username,
                    "uuid": info.uuid,
                    "provider": "ely",
                });
                {
                    let mut cfg = rt.cfg.write().unwrap();
                    cfg.auth.user = user.clone();
                }
                let cfg = rt.cfg_snapshot();
                config::save_config(&cfg);
                spawn_ely_sync(&rt, &info.username, &info.uuid);
                return Ok(Json(json!({ "provider": "ely", "user": user })));
            }
            Err(e) => {
                if let errors::Error::Api { status_code: 401, .. } = e {
                    if !snap.auth.refresh_token.is_empty() && snap.is_ely_configured() {
                        if let Ok(tok) = ely::refresh_oauth_token(
                            &client,
                            &ep,
                            &snap.effective_ely_client_id(),
                            &snap.effective_ely_client_secret(),
                            &snap.auth.refresh_token,
                        )
                        .await
                        {
                            if let Ok(info) =
                                ely::fetch_account_info(&client, &ep, &tok.access_token).await
                            {
                                let user = json!({
                                    "id": info.id,
                                    "username": info.username,
                                    "uuid": info.uuid,
                                    "provider": "ely",
                                });
                                let rt_tok = if tok.refresh_token.is_empty() {
                                    snap.auth.refresh_token.clone()
                                } else {
                                    tok.refresh_token
                                };
                                rt.persist_auth_provider(
                                    "ely",
                                    &tok.access_token,
                                    &rt_tok,
                                    "",
                                    user.clone(),
                                );
                                spawn_ely_sync(&rt, &info.username, &info.uuid);
                                return Ok(Json(json!({ "provider": "ely", "user": user })));
                            }
                        }
                    }
                    {
                        let mut cfg = rt.cfg.write().unwrap();
                        cfg.auth = empty_auth();
                    }
                    let cfg = rt.cfg_snapshot();
                    config::save_config(&cfg);
                }
                return Err(HttpError::from(e));
            }
        }
    }

    if snap.auth.provider == "offline" {
        let mut user = snap.auth.user.clone();
        if let Value::Object(ref mut m) = user {
            m.entry("provider").or_insert_with(|| json!("offline"));
        }
        return Ok(Json(json!({ "provider": "offline", "user": user })));
    }

    let client = StellariaApiClient::new(&snap.server_url, &bearer);
    match client.get_me().await {
        Ok(res) => {
            {
                let mut cfg = rt.cfg.write().unwrap();
                cfg.auth.user = res.get("user").cloned().unwrap_or(Value::Null);
            }
            let cfg = rt.cfg_snapshot();
            config::save_config(&cfg);
            Ok(Json(res))
        }
        Err(e) => {
            if let errors::Error::Api { status_code: 401, .. } = e {
                {
                    let mut cfg = rt.cfg.write().unwrap();
                    cfg.auth = empty_auth();
                }
                let cfg = rt.cfg_snapshot();
                config::save_config(&cfg);
            }
            Err(HttpError::from(e))
        }
    }
}

#[derive(Deserialize, Default)]
struct ElyStartBody {
    #[serde(default = "default_true_flag")]
    open_browser: bool,
}

fn default_true_flag() -> bool {
    true
}

async fn ely_oauth_start(
    State(rt): State<Arc<LauncherRuntime>>,
    body: Option<Json<ElyStartBody>>,
) -> ApiResult {
    let cfg = rt.cfg_snapshot();
    if !cfg.is_ely_configured() {
        return Err(HttpError::new(
            StatusCode::BAD_REQUEST,
            "Укажите ELY_CLIENT_ID и ELY_CLIENT_SECRET (в .env или в Настройках -> Ely.by OAuth)",
        ));
    }
    let ep = ely::ElyEndpoints::from_env();
    let client_id = cfg.effective_ely_client_id();
    let redirect_uri = cfg.effective_ely_redirect_uri_for_port(rt.listen_port());
    let state = format!(
        "{:016x}{:016x}",
        now_ms(),
        (now_ms().wrapping_mul(6364136223846793005)) ^ 0x517cc1b727220a95
    );
    *rt.oauth_state.lock().unwrap() = Some(state.clone());

    let auth_url = ely::build_authorize_url(&ep, &client_id, &redirect_uri, &state)
        .map_err(|e| HttpError::new(StatusCode::BAD_REQUEST, e.to_string()))?;

    let open_browser = body.map(|b| b.0.open_browser).unwrap_or(true);
    if open_browser {
        if let Err(e) = open::that(&auth_url) {
            tracing::warn!("Не удалось открыть системный браузер для Ely.by OAuth: {e}");
        }
    }
    Ok(Json(json!({
        "auth_url": auth_url,
        "redirect_uri": redirect_uri,
        "state": state,
    })))
}

#[derive(Deserialize)]
struct ElyCallbackQuery {
    #[serde(default)]
    code: Option<String>,
    #[serde(default)]
    state: Option<String>,
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
}

fn callback_html(title: &str, subtitle: &str, ok: bool) -> Html<String> {
    let color = if ok { "#3be2f5" } else { "#fb7185" };
    let auto_close = if ok {
        "<script>setTimeout(function(){ try { window.close(); } catch(e) {} }, 1200);</script>"
    } else {
        ""
    };
    Html(format!(
        r#"<!doctype html>
<html lang="ru">
<head>
<meta charset="utf-8" />
<title>Stellaria — Ely.by</title>
<style>
  body {{ margin:0; min-height:100vh; display:grid; place-items:center; background:#070811; color:#e2e8f0; font-family:system-ui,Segoe UI,sans-serif; }}
  .box {{ padding:28px 34px; border:2px solid {color}; border-radius:10px; background:#0f1326; text-align:center; max-width:440px; }}
  h1 {{ margin:0 0 10px; font-size:20px; color:{color}; }}
  p {{ margin:0 0 18px; font-size:14px; line-height:1.5; color:#94a3b8; }}
  button {{ padding:8px 16px; border-radius:8px; border:1px solid {color}; background:rgba(59,226,245,0.12); color:#e2e8f0; cursor:pointer; font-weight:600; }}
</style>
</head>
<body>
  <div class="box">
    <h1>{title}</h1>
    <p>{subtitle}</p>
    <button type="button" onclick="window.close()">Закрыть вкладку</button>
  </div>
  {auto_close}
</body>
</html>"#
    ))
}

async fn ely_oauth_callback(
    State(rt): State<Arc<LauncherRuntime>>,
    Query(q): Query<ElyCallbackQuery>,
) -> Response {
    if let Some(err) = q.error.filter(|s| !s.is_empty()) {
        let desc = q.error_description.unwrap_or(err);
        return (
            StatusCode::BAD_REQUEST,
            callback_html("Ошибка входа Ely.by", &desc, false),
        )
            .into_response();
    }
    let Some(code) = q.code.filter(|s| !s.trim().is_empty()) else {
        return (
            StatusCode::BAD_REQUEST,
            callback_html("Ошибка входа Ely.by", "Не получен код авторизации OAuth (code).", false),
        )
            .into_response();
    };
    let expected_state = rt.oauth_state.lock().unwrap().take();
    if let Some(expected) = expected_state {
        if q.state.as_deref() != Some(expected.as_str()) {
            return (
                StatusCode::BAD_REQUEST,
                callback_html("Ошибка проверки state", "Повторите вход из окна лаунчера Stellaria.", false),
            )
                .into_response();
        }
    }

    let cfg = rt.cfg_snapshot();
    let ep = ely::ElyEndpoints::from_env();
    let client = ely::http_client();
    let tok = match ely::exchange_code_for_token(
        &client,
        &ep,
        &cfg.effective_ely_client_id(),
        &cfg.effective_ely_client_secret(),
        &cfg.effective_ely_redirect_uri_for_port(rt.listen_port()),
        &code,
    )
    .await
    {
        Ok(t) => t,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                callback_html("Ошибка токена Ely.by", &e.to_string(), false),
            )
                .into_response();
        }
    };

    let info = match ely::fetch_account_info(&client, &ep, &tok.access_token).await {
        Ok(i) => i,
        Err(e) => {
            return (
                StatusCode::BAD_GATEWAY,
                callback_html("Ошибка профиля Ely.by", &e.to_string(), false),
            )
                .into_response();
        }
    };

    let user = json!({
        "id": info.id,
        "username": info.username,
        "uuid": info.uuid,
        "provider": "ely",
    });
    rt.persist_auth_provider("ely", &tok.access_token, &tok.refresh_token, "", user.clone());
    spawn_ely_sync(&rt, &info.username, &info.uuid);

    let textures = ely::fetch_textures_as_data_urls(&client, &ep, &info.username).await;
    rt.emit(
        "ely_textures",
        json!({
            "username": info.username,
            "textures": textures,
        }),
    );

    let msg = format!(
        "Вы вошли как {}. Можете закрыть эту вкладку и вернуться в Stellaria Launcher.",
        info.username
    );
    (StatusCode::OK, callback_html("Вход через Ely.by выполнен!", &msg, true)).into_response()
}

async fn get_ely_textures(Path(username): Path<String>) -> Json<Value> {
    let ep = ely::ElyEndpoints::from_env();
    let client = ely::http_client();
    let payload = ely::fetch_textures_as_data_urls(&client, &ep, &username).await;
    Json(serde_json::to_value(payload).unwrap_or_else(|_| {
        json!({ "skinUrl": null, "capeUrl": null, "slim": false })
    }))
}

#[derive(Deserialize)]
struct ElyDirectLoginBody {
    login: String,
    password: String,
    #[serde(default)]
    totp_code: Option<String>,
}

async fn ely_direct_login(
    State(rt): State<Arc<LauncherRuntime>>,
    Json(body): Json<ElyDirectLoginBody>,
) -> Response {
    if body.login.trim().is_empty() || body.password.is_empty() {
        return HttpError::new(
            StatusCode::BAD_REQUEST,
            "Введите логин (или E-mail) и пароль Ely.by",
        )
        .into_response();
    }

    let snap = rt.cfg_snapshot();
    let client_token = if !snap.auth.client_token.trim().is_empty() {
        snap.auth.client_token.clone()
    } else {
        format!(
            "{:016x}{:016x}",
            now_ms(),
            now_ms().wrapping_mul(6364136223846793005) ^ 0x9e3779b97f4a7c15
        )
    };

    let ep = ely::ElyEndpoints::from_env();
    let client = ely::http_client();
    let sess = match ely::authenticate_yggdrasil(
        &client,
        &ep,
        &body.login,
        &body.password,
        body.totp_code.as_deref(),
        &client_token,
    )
    .await
    {
        Ok(s) => s,
        Err(ely::ElyDirectLoginError::TotpRequired(msg)) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "detail": msg, "totp_required": true })),
            )
                .into_response();
        }
        Err(ely::ElyDirectLoginError::Api(e)) => {
            return HttpError::from(e).into_response();
        }
    };

    let user = json!({
        "id": sess.uuid,
        "username": sess.username,
        "uuid": sess.uuid,
        "provider": "ely",
    });
    rt.persist_auth_provider(
        "ely",
        &sess.access_token,
        "",
        &sess.client_token,
        user.clone(),
    );
    spawn_ely_sync(&rt, &sess.username, &sess.uuid);

    let textures = ely::fetch_textures_as_data_urls(&client, &ep, &sess.username).await;
    rt.emit(
        "ely_textures",
        json!({
            "username": sess.username,
            "textures": textures,
        }),
    );

    (
        StatusCode::OK,
        Json(json!({
            "ok": true,
            "provider": "ely",
            "user": user,
            "textures": textures,
        })),
    )
        .into_response()
}

#[derive(Deserialize)]
struct ElyOpenBrowserBody {
    target: String,
    #[serde(default = "default_true_flag")]
    open_browser: bool,
}

/// Лучший-effort синхронизация Ely-аккаунта с сервером Stellaria
/// (аккаунт появляется в админ-панели; ошибки не мешают входу).
fn spawn_ely_sync(rt: &Arc<LauncherRuntime>, username: &str, uuid: &str) {
    let user = username.to_string();
    let uid = uuid.to_string();
    let rt = rt.clone(); // Arc для 'static-спавна
    let api = {
        let cfg = rt.cfg_snapshot();
        StellariaApiClient::new(&cfg.server_url, &cfg.auth.access_token)
    };
    tokio::spawn(async move {
        if let Err(e) = api.ely_sync(&user, &uid).await {
            // Видимая ошибка: раньше глоталась на debug-уровне и молча
            // ломала зеркалирование Ely-аккаунтов в админ-панель.
            tracing::warn!("[Stellaria] ely-sync failed: {e}");
            rt.push_log(&format!(
                "[ely-sync] Не удалось зеркалировать аккаунт Ely.by \"{user}\" на сервер: {e}"
            ));
        }
    });
}

async fn ely_open_browser(Json(body): Json<ElyOpenBrowserBody>) -> ApiResult {
    let url = match body.target.trim() {
        "register" => "https://account.ely.by/register",
        "forgot" => "https://account.ely.by/forgot-password",
        "skins" => "https://ely.by/skins",
        "profile" => "https://account.ely.by/profile",
        _ => {
            return Err(HttpError::new(
                StatusCode::BAD_REQUEST,
                "Неизвестная страница Ely.by",
            ))
        }
    };
    if body.open_browser {
        if let Err(e) = open::that(url) {
            tracing::warn!("Не удалось открыть {url} в системном браузере: {e}");
        }
    }
    Ok(Json(json!({ "ok": true, "url": url })))
}

// ---------------------------------------------------------------------------
// Скины/плащи: загрузка, каталог, пресеты, lookup по нику.
// ---------------------------------------------------------------------------

async fn upload_skin(
    State(rt): State<Arc<LauncherRuntime>>,
    mut mp: Multipart,
) -> ApiResult {
    let (file_bytes, filename, model) = read_skin_multipart(&mut mp).await?;
    if file_bytes.is_empty() {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, "Файл не передан"));
    }
    let res = rt
        .api()
        .upload_skin(&file_bytes, &filename, &model)
        .await
        .map_err(HttpError::from)?;
    rt.persist_user(&res);
    Ok(Json(res))
}

/// Разбор multipart'а `{file, model}` (зеркало `UploadFile = File(...)`,
/// `model: str = Form("classic")`).
async fn read_skin_multipart(
    mp: &mut Multipart,
) -> std::result::Result<(Vec<u8>, String, String), HttpError> {
    let mut file_bytes: Vec<u8> = Vec::new();
    let mut filename = "skin.png".to_string();
    let mut model = "classic".to_string();
    while let Some(field) = mp
        .next_field()
        .await
        .map_err(|e| HttpError::new(StatusCode::BAD_REQUEST, e.to_string()))?
    {
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "file" => {
                if let Some(fn_) = field.file_name() {
                    filename = fn_.to_string();
                }
                file_bytes = field
                    .bytes()
                    .await
                    .map(|b| b.to_vec())
                    .map_err(|e| HttpError::new(StatusCode::BAD_REQUEST, e.to_string()))?;
            }
            "model" => {
                if let Ok(t) = field.text().await {
                    if !t.trim().is_empty() {
                        model = t.trim().to_string();
                    }
                }
            }
            _ => {
                let _ = field.bytes().await;
            }
        }
    }
    Ok((file_bytes, filename, model))
}

async fn delete_skin(State(rt): State<Arc<LauncherRuntime>>) -> ApiResult {
    let res = rt.api().delete_skin().await.map_err(HttpError::from)?;
    rt.persist_user(&res);
    Ok(Json(res))
}

async fn upload_cape(
    State(rt): State<Arc<LauncherRuntime>>,
    mut mp: Multipart,
) -> ApiResult {
    let mut file_bytes: Vec<u8> = Vec::new();
    let mut filename = "cape.png".to_string();
    while let Some(field) = mp
        .next_field()
        .await
        .map_err(|e| HttpError::new(StatusCode::BAD_REQUEST, e.to_string()))?
    {
        if field.name().unwrap_or("") == "file" {
            if let Some(fn_) = field.file_name() {
                filename = fn_.to_string();
            }
            file_bytes = field
                .bytes()
                .await
                .map(|b| b.to_vec())
                .map_err(|e| HttpError::new(StatusCode::BAD_REQUEST, e.to_string()))?;
        } else {
            let _ = field.bytes().await;
        }
    }
    if file_bytes.is_empty() {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, "Файл не передан"));
    }
    let res = rt
        .api()
        .upload_cape(&file_bytes, &filename)
        .await
        .map_err(HttpError::from)?;
    rt.persist_user(&res);
    Ok(Json(res))
}

async fn delete_cape(State(rt): State<Arc<LauncherRuntime>>) -> ApiResult {
    let res = rt.api().delete_cape().await.map_err(HttpError::from)?;
    rt.persist_user(&res);
    Ok(Json(res))
}

// ---------------------------------------------------------------------------
// Modpacks & запуск игры (зеркало секции "Modpacks & Game Launch").
// ---------------------------------------------------------------------------

async fn list_modpacks(State(rt): State<Arc<LauncherRuntime>>) -> ApiResult {
    let mut packs = rt.api().list_modpacks().await.map_err(HttpError::from)?;
    // Python мутирует элементы списка в цикле — mut + `packs[i]`.
    let instances_root = config::get_instances_dir();
    let stored_playtime = load_playtime_map();
    for p in packs.iter_mut() {
        let slug = p.get("slug").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let inst = instances_root.join(&slug);
        let marker = inst.join(".stellaria_managed.json");
        let installed = marker.is_file();
        p["installed"] = json!(installed);
        let mut local_rev = Value::Null;
        if installed {
            if let Ok(text) = fs::read_to_string(&marker) {
                local_rev = serde_json::from_str::<Value>(&text)
                    .map(|v| v.get("revision").cloned().unwrap_or(Value::Null))
                    .unwrap_or(Value::Null);
            }
        }
        p["local_revision"] = local_rev.clone();
        let remote_rev = p.get("revision").cloned().unwrap_or(Value::Null);
        p["needs_update"] = json!(installed && !local_rev.is_null() && local_rev != remote_rev);
        p["playtime_seconds"] = json!(effective_pack_playtime(&slug, &stored_playtime));
    }
    Ok(Json(json!({ "modpacks": packs })))
}

async fn get_modpack_details(
    State(rt): State<Arc<LauncherRuntime>>,
    Path(pack_id): Path<String>,
) -> ApiResult {
    let manifest = rt.api().get_manifest(&pack_id).await.map_err(HttpError::from)?;
    let pack = manifest.get("modpack").cloned().unwrap_or(Value::Null);
    let slug = pack.get("slug").and_then(|v| v.as_str()).unwrap_or("").to_string();

    let inst = config::get_instances_dir().join(&slug);
    let saves_dir = inst.join("saves");
    // Python: `sorted([d.name for d in saves_dir.iterdir() if d.is_dir()])`.
    let mut worlds: Vec<String> = Vec::new();
    if saves_dir.is_dir() {
        if let Ok(rd) = fs::read_dir(&saves_dir) {
            for entry in rd.flatten() {
                if entry.path().is_dir() {
                    if let Some(name) = entry.file_name().to_str() {
                        worlds.push(name.to_string());
                    }
                }
            }
        }
        worlds.sort();
    }
    let shots_dir = inst.join("screenshots");
    let mut screenshots_count = 0usize;
    if shots_dir.is_dir() {
        if let Ok(rd) = fs::read_dir(&shots_dir) {
            screenshots_count = rd
                .flatten()
                .filter(|e| e.path().extension().is_some_and(|ext| ext.eq_ignore_ascii_case("png")))
                .count();
        }
    }

    // merged_files: `files` (source=server) + `external_files` (source=cdn,
    // без дублей path), затем сортировка по path.
    let mut merged: Vec<Value> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for entry in manifest.get("files").and_then(|v| v.as_array()).unwrap_or(&Vec::new()) {
        if let Some(path) = entry.get("path").and_then(|v| v.as_str()) {
            seen.insert(path.to_string());
            merged.push(json!({
                "path": path,
                "size": entry.get("size").and_then(|v| v.as_i64()).unwrap_or(0),
                "source": "server",
            }));
        }
    }
    for entry in manifest
        .get("external_files")
        .and_then(|v| v.as_array())
        .unwrap_or(&Vec::new())
    {
        if let Some(path) = entry.get("path").and_then(|v| v.as_str()) {
            if !seen.contains(path) {
                merged.push(json!({
                    "path": path,
                    "size": entry.get("size").and_then(|v| v.as_i64()).unwrap_or(0),
                    "source": "cdn",
                }));
            }
        }
    }
    merged.sort_by(|a, b| {
        a.get("path")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .cmp(
                b.get("path")
                    .and_then(|v| v.as_str())
                    .unwrap_or(""),
            )
    });

    // mods: файлы `mods/*.jar`.
    let mods: Vec<Value> = merged
        .iter()
        .filter(|f| {
            let path = f.get("path").and_then(|v| v.as_str()).unwrap_or("");
            path.starts_with("mods/") && path.to_lowercase().ends_with(".jar")
        })
        .map(|f| {
            let path = f.get("path").and_then(|v| v.as_str()).unwrap_or("");
            json!({
                "name": std::path::Path::new(path).file_name().and_then(|n| n.to_str()).unwrap_or(""),
                "path": path,
                "size": f.get("size").and_then(|v| v.as_i64()).unwrap_or(0),
                "source": f.get("source").and_then(|v| v.as_str()).unwrap_or(""),
            })
        })
        .collect();

    Ok(Json(json!({
        "modpack": pack,
        "mods": mods,
        "files": merged,
        "worlds": worlds,
        "screenshots_count": screenshots_count,
    })))
}

#[derive(Deserialize)]
struct PlayBody {
    #[serde(default)]
    quick_join_address: Option<String>,
}

async fn play_modpack(
    State(rt): State<Arc<LauncherRuntime>>,
    Path(pack_id): Path<String>,
    body: Option<Json<PlayBody>>,
) -> ApiResult {
    if rt.is_busy() {
        return Err(HttpError::new(StatusCode::CONFLICT, "Лаунчер уже готовит запуск"));
    }
    if rt.game_running() {
        return Err(HttpError::new(StatusCode::CONFLICT, "Игра уже запущена"));
    }
    let auth = rt.cfg_snapshot().auth;
    let username = auth.user.get("username").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let user_uuid = auth.user.get("uuid").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let token = auth.access_token.clone();
    if username.is_empty() || token.is_empty() {
        return Err(HttpError::new(
            StatusCode::UNAUTHORIZED,
            "Сначала войдите в аккаунт",
        ));
    }

    rt.set_busy(true);
    rt.reset_progress();
    rt.set_detected_lan_port(None);
    rt.clear_logs();
    let quick_join = body
        .map(|b| b.0.quick_join_address.unwrap_or_default())
        .unwrap_or_default();

    let cfg = rt.cfg_snapshot();
    let rt_progress = rt.clone();
    let rt_log = rt.clone();
    let rt_lan = rt.clone();
    let rt_exit = rt.clone();
    let yggdrasil_url = if cfg.auth.provider == "ely" {
        "ely.by".to_string()
    } else if cfg.auth.provider == "offline" {
        "offline".to_string()
    } else {
        format!("{}/api/yggdrasil", cfg.server_url.trim_end_matches('/'))
    };
    let result = modpack::launch_modpack(
        &rt.api(),
        LaunchOpts {
            pack_id,
            server_url: cfg.server_url.clone(),
            yggdrasil_url,
            username,
            user_uuid,
            access_token: token,
            ram_mb: cfg.ram_mb as i64,
            extra_jvm_args: cfg.jvm_args.clone(),
            java_override: cfg.java_override.clone(),
            quick_join_address: quick_join,
        },
        Some(Arc::new(move |msg, pct| rt_progress.push_progress(msg, pct))),
        Some(Arc::new(move |line: &str| rt_log.push_log(line))),
        Some(Arc::new(move |port: u16| rt_lan.on_lan_port_detected(port))),
        Some(Arc::new(move |code: i32| rt_exit.on_game_exit(code))),
    )
    .await;

    rt.set_busy(false);
    match result {
        Ok(launch) => {
            let pack = launch.pack.clone();
            rt.set_game_running(launch.pid, launch.exit_code.clone(), pack.clone());
            rt.emit("game_state", json!({ "running": true, "pack": pack }));
            Ok(Json(json!({ "ok": true, "pack": pack })))
        }
        Err(e) => {
            // Python: ApiError → "Ошибка: ...", прочее → "Ошибка запуска: ...".
            let prefix = if matches!(e, errors::Error::Api { .. }) {
                "Ошибка"
            } else {
                "Ошибка запуска"
            };
            rt.push_error(&format!("{prefix}: {e}"));
            Err(HttpError::from(e))
        }
    }
}

async fn sync_only(
    State(rt): State<Arc<LauncherRuntime>>,
    Path(pack_id): Path<String>,
) -> ApiResult {
    if rt.is_busy() {
        return Err(HttpError::new(StatusCode::CONFLICT, "Лаунчер занят"));
    }
    rt.set_busy(true);
    rt.reset_progress();
    let pack_id_log = pack_id.clone();
    let cfg = rt.cfg_snapshot();
    let rt_progress = rt.clone();
    // Полная подготовка сборки: файлы modpack'а + Java + authlib + LAN-мод
    // + Minecraft с загрузчиком, библиотеками и ассетами. После «Установить»
    // игра готова к мгновенному старту — «Играть» ничего не догружает.
    let result = modpack::prepare_modpack(
        &rt.api(),
        modpack::PrepareOpts {
            pack_id,
            java_override: cfg.java_override.clone(),
            offline_mode: cfg.auth.provider == "offline",
        },
        Some(Arc::new(move |msg, pct| rt_progress.push_progress(msg, pct))),
    )
    .await;
    rt.set_busy(false);
    match result {
        Ok(info) => {
            // Финальные 100%: UI не зависает в «Устанавливается…» — это
            // состояние требует percent < 100 (см. LobbyScreen/AppShell).
            let pack_name = info
                .pack
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            rt.push_progress(&format!("Сборка «{pack_name}» готова к запуску"), 100);
            Ok(Json(json!({
                "ok": true,
                "downloaded_count": info.downloaded_count,
                "total_files": info.total_files,
            })))
        }
        Err(e) => {
            // Полная ошибка — в launcher.log: тост показывает только текст,
            // без строки в логе диагностику сбоя синхронизации не повторить.
            tracing::error!("sync failed for {pack_id_log}: {e}");
            rt.push_error(&format!("Ошибка установки: {e}"));
            Err(HttpError::from(e))
        }
    }
}

async fn open_pack_folder(Path(slug): Path<String>) -> ApiResult {
    let target = config::get_instances_dir().join(&slug);
    let _ = fs::create_dir_all(&target);
    let display = target.display().to_string();
    #[cfg(windows)]
    {
        // Аналог `os.startfile` — открыть папку в проводнике.
        let _ = std::process::Command::new("explorer").arg(&display).status();
    }
    Ok(Json(json!({ "ok": true, "path": display })))
}

async fn stop_game(State(rt): State<Arc<LauncherRuntime>>) -> ApiResult {
    if rt.game_running() {
        if let Some(pid) = rt.game_pid() {
            modpack::terminate_game(pid);
        }
    }
    Ok(Json(json!({ "ok": true })))
}

// ---------------------------------------------------------------------------
// LAN Rooms & Tunnels (зеркало секции "LAN Rooms & Tunnels").
// ---------------------------------------------------------------------------

async fn list_rooms(State(rt): State<Arc<LauncherRuntime>>) -> ApiResult {
    let rooms = rt.api().list_rooms().await.map_err(HttpError::from)?;
    Ok(Json(json!({ "rooms": rooms })))
}

#[derive(Deserialize)]
struct HostStartBody {
    #[serde(default = "default_room_name")]
    name: String,
    port: u16,
    #[serde(default)]
    modpack_id: Option<String>,
    #[serde(default)]
    modpack_name: Option<String>,
    #[serde(default)]
    mc_version: Option<String>,
}

fn default_room_name() -> String {
    "Мой мир".to_string()
}

async fn lan_host_start(
    State(rt): State<Arc<LauncherRuntime>>,
    Json(body): Json<HostStartBody>,
) -> ApiResult {
    let auth = rt.cfg_snapshot().auth;
    if auth.access_token.is_empty() || auth.provider == "offline" {
        return Err(HttpError::new(
            StatusCode::UNAUTHORIZED,
            "Для LAN-релея войдите через Stellaria или Ely.by",
        ));
    }
    if body.port < 1 {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, "Некорректный порт"));
    }
    let room = start_host_tunnel(
        &rt,
        &body.name,
        body.port,
        body.modpack_id.as_deref().unwrap_or(""),
        body.modpack_name.as_deref().unwrap_or(""),
        body.mc_version.as_deref().unwrap_or(""),
    )
    .await?;
    Ok(Json(json!({ "room": room })))
}

async fn lan_host_stop(State(rt): State<Arc<LauncherRuntime>>) -> ApiResult {
    let room_id = {
        let room = rt.host_room.lock().unwrap();
        room.as_ref()
            .and_then(|r| r.get("room_id"))
            .and_then(|v| v.as_str())
            .map(String::from)
    };
    if let Some(mut t) = rt.take_host_tunnel() {
        t.stop().await;
    }
    *rt.host_room.lock().unwrap() = None;
    if let Some(id) = room_id {
        // Python: `try: close_room except Exception: pass`.
        let _ = rt.api().close_room(&id).await;
    }
    rt.emit("lan_state", json!({ "host_room": null }));
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct JoinRoomBody {
    room_id: String,
    #[serde(default = "default_guest_name")]
    name: String,
    #[serde(default)]
    host_username: Option<String>,
    #[serde(default)]
    modpack_id: Option<String>,
}

fn default_guest_name() -> String {
    "Мир друга".to_string()
}

async fn lan_join(
    State(rt): State<Arc<LauncherRuntime>>,
    Json(body): Json<JoinRoomBody>,
) -> ApiResult {
    let auth = rt.cfg_snapshot().auth;
    let token = auth.access_token;
    if token.is_empty() || auth.provider == "offline" {
        return Err(HttpError::new(
            StatusCode::UNAUTHORIZED,
            "Для LAN-релея войдите через Stellaria или Ely.by",
        ));
    }
    let cfg = rt.cfg_snapshot();
    let name = body.name.clone();
    let host_username = body.host_username.unwrap_or_default();
    let modpack_id = body.modpack_id.unwrap_or_default();

    if let Some(mut t) = rt.take_guest_tunnel() {
        t.stop().await;
    }

    let rt2 = rt.clone();
    let on_disconnect = move |_reason: String| {
        *rt2.guest_tunnel.lock().unwrap() = None;
        *rt2.guest_room.lock().unwrap() = None;
        rt2.emit(
            "lan_state",
            json!({ "guest_room": null, "guest_local_port": null }),
        );
    };

    let mut tunnel = LanGuestTunnel::new(&cfg.server_url, &body.room_id, &token)
        .with_room_name(&name)
        .with_host_username(&host_username)
        .with_broadcast(cfg.lan_broadcast)
        .with_on_disconnect(on_disconnect);
    let local_port = tunnel.start().await.map_err(HttpError::from)?;

    let guest_room = json!({
        "room_id": body.room_id,
        "name": name,
        "host_username": host_username,
        "modpack_id": modpack_id,
        "local_port": local_port,
        "address": format!("127.0.0.1:{local_port}"),
    });
    *rt.guest_tunnel.lock().unwrap() = Some(tunnel);
    *rt.guest_room.lock().unwrap() = Some(guest_room.clone());
    rt.emit(
        "lan_state",
        json!({ "guest_room": guest_room, "guest_local_port": local_port }),
    );
    Ok(Json(guest_room))
}

async fn lan_leave(State(rt): State<Arc<LauncherRuntime>>) -> ApiResult {
    if let Some(mut t) = rt.take_guest_tunnel() {
        t.stop().await;
    }
    *rt.guest_room.lock().unwrap() = None;
    rt.emit(
        "lan_state",
        json!({ "guest_room": null, "guest_local_port": null }),
    );
    Ok(Json(json!({ "ok": true })))
}

// ---------------------------------------------------------------------------
// Settings / System Info / News (зеркало соответствующих секций).
// ---------------------------------------------------------------------------

async fn get_settings(State(rt): State<Arc<LauncherRuntime>>) -> Json<Value> {
    Json(rt.state_snapshot())
}

#[derive(Deserialize)]
struct SettingsBody {
    #[serde(default)]
    server_url: Option<String>,
    #[serde(default)]
    ram_mb: Option<i64>,
    #[serde(default)]
    jvm_args: Option<String>,
    #[serde(default)]
    auto_lan_share: Option<bool>,
    #[serde(default)]
    lan_broadcast: Option<bool>,
    #[serde(default)]
    java_override: Option<String>,
    #[serde(default)]
    ely_client_id: Option<String>,
    #[serde(default)]
    ely_client_secret: Option<String>,
    #[serde(default)]
    ely_redirect_uri: Option<String>,
}

async fn update_settings(
    State(rt): State<Arc<LauncherRuntime>>,
    Json(body): Json<SettingsBody>,
) -> Json<Value> {
    if let Some(url) = &body.server_url {
        let t = url.trim();
        if !t.is_empty() {
            let mut cfg = rt.cfg.write().unwrap();
            cfg.server_url = t.trim_end_matches('/').to_string();
        }
    }
    if let Some(ram) = body.ram_mb {
        let clamped = ram.clamp(1024, 32768);
        let mut cfg = rt.cfg.write().unwrap();
        cfg.ram_mb = clamped as u32;
    }
    if let Some(args) = body.jvm_args {
        let mut cfg = rt.cfg.write().unwrap();
        cfg.jvm_args = args.trim().to_string();
    }
    if let Some(v) = body.auto_lan_share {
        let mut cfg = rt.cfg.write().unwrap();
        cfg.auto_lan_share = v;
    }
    if let Some(v) = body.lan_broadcast {
        let mut cfg = rt.cfg.write().unwrap();
        cfg.lan_broadcast = v;
    }
    if let Some(java) = body.java_override {
        let mut cfg = rt.cfg.write().unwrap();
        cfg.java_override = java.trim().to_string();
    }
    if let Some(cid) = body.ely_client_id {
        let mut cfg = rt.cfg.write().unwrap();
        cfg.ely_client_id = cid.trim().to_string();
    }
    if let Some(csec) = body.ely_client_secret {
        let t = csec.trim();
        if !t.is_empty() {
            let mut cfg = rt.cfg.write().unwrap();
            cfg.ely_client_secret = t.to_string();
        }
    }
    if let Some(uri) = body.ely_redirect_uri {
        let t = uri.trim();
        if !t.is_empty() {
            let mut cfg = rt.cfg.write().unwrap();
            cfg.ely_redirect_uri = t.to_string();
        }
    }
    let cfg = rt.cfg_snapshot();
    config::save_config(&cfg);
    Json(rt.state_snapshot())
}

#[derive(Deserialize)]
struct TestServerBody {
    server_url: String,
}

async fn test_server(Json(body): Json<TestServerBody>) -> ApiResult {
    let url = body.server_url.trim().trim_end_matches('/');
    let client = StellariaApiClient::new(url, "");
    match client.health().await {
        Ok(v) => Ok(Json(v)),
        Err(e) => {
            // Python: любое исключение → 502 "Сервер недоступен: ...".
            Err(HttpError::new(
                StatusCode::BAD_GATEWAY,
                format!("Сервер недоступен: {e}"),
            ))
        }
    }
}

async fn open_data_dir() -> ApiResult {
    let d = config::get_data_dir();
    let _ = fs::create_dir_all(&d);
    let display = d.display().to_string();
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(&display).status();
    }
    Ok(Json(json!({ "ok": true, "path": display })))
}

/// Открыть каталог `instances/` — туда пользователь складывает свои сборки.
/// Валидирует и создаёт каталог так же, как `open_data_dir`.
async fn open_instances_dir() -> ApiResult {
    let d = config::get_instances_dir();
    let _ = fs::create_dir_all(&d);
    let display = d.display().to_string();
    #[cfg(windows)]
    {
        let _ = std::process::Command::new("explorer").arg(&display).status();
    }
    Ok(Json(json!({ "ok": true, "path": display })))
}

/// Удалить установленную сборку: каталог `instances/<slug>`, запись о
/// наигранном времени и запись в «Приложения и возможности» Windows.
/// Отказывает, пока лаунчер занят установкой или сборка запущена.
async fn uninstall_modpack(
    State(rt): State<Arc<LauncherRuntime>>,
    Path(slug): Path<String>,
) -> ApiResult {
    if rt.is_busy() {
        return Err(HttpError::new(
            StatusCode::CONFLICT,
            "Лаунчер занят — дождитесь окончания установки",
        ));
    }
    if rt.game_running() {
        let running_slug = rt
            .running_pack
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|p| p.get("slug").and_then(|v| v.as_str()))
            .unwrap_or("")
            .to_string();
        if running_slug == slug {
            return Err(HttpError::new(
                StatusCode::CONFLICT,
                "Сборка сейчас запущена — сначала остановите игру",
            ));
        }
    }
    // Удаляем в blocking-пуле: стирание большого каталога и вызов reg.exe
    // не должны блокировать async-воркер axum.
    let slug_bg = slug.clone();
    tokio::task::spawn_blocking(move || crate::uninstall::delete_instance(&slug_bg))
        .await
        .map_err(|e| {
            HttpError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string())
        })?
        .map_err(|e| HttpError::new(StatusCode::INTERNAL_SERVER_ERROR, e))?;
    tracing::info!("Сборка удалена: {slug}");
    rt.push_progress(&format!("Сборка «{slug}» удалена"), 100);
    Ok(Json(json!({ "ok": true, "slug": slug })))
}

/// Общий объём RAM в МБ (зеркало `_detect_total_ram_mb`; fallback 16384).
fn detect_total_ram_mb() -> i64 {
    #[cfg(windows)]
    {
        let stat = unsafe {
            use windows_sys::Win32::System::SystemInformation::{
                GlobalMemoryStatusEx, MEMORYSTATUSEX,
            };
            let mut s: MEMORYSTATUSEX = std::mem::zeroed();
            s.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
            if GlobalMemoryStatusEx(&mut s) != 0 {
                std::cmp::max(2048, (s.ullTotalPhys / (1024 * 1024)) as i64)
            } else {
                16384
            }
        };
        return stat;
    }
    #[cfg(not(windows))]
    {
        16384
    }
}

async fn get_system_info(State(rt): State<Arc<LauncherRuntime>>) -> Json<Value> {
    let total_ram_mb = detect_total_ram_mb();
    let t0 = std::time::Instant::now();
    let mut server_online = false;
    let mut ping_ms: Option<i64> = None;
    if rt.api().health().await.is_ok() {
        server_online = true;
        ping_ms = Some(std::cmp::max(1, t0.elapsed().as_millis() as i64));
    }
    Json(json!({
        "total_ram_mb": total_ram_mb,
        "server_online": server_online,
        "ping_ms": ping_ms,
    }))
}

async fn get_launcher_news(State(rt): State<Arc<LauncherRuntime>>) -> Json<Value> {
    match rt.api().list_news().await {
        Ok(items) => Json(json!({ "news": items })),
        Err(errors::Error::Api { status_code, .. }) if status_code == 404 => Json(json!({
            "news": [{
                "id": 0,
                "tag": "ОБНОВЛЕНИЕ",
                "title": "Stellaria Launcher обновлён",
                "body": "Добавлены объёмные 3D-слои скинов и лента новостей. Перезапустите start_server.bat, чтобы писать свои новости прямо из веб-админки (/admin).",
                "pinned": 1,
                "created_at": "",
            }]
        })),
        Err(_) => Json(json!({ "news": [] })),
    }
}

// ---------------------------------------------------------------------------
// Скриншоты сборки: instances/<slug>/screenshots.
// ---------------------------------------------------------------------------

fn screenshots_dir(slug: &str) -> PathBuf {
    config::get_instances_dir().join(slug).join("screenshots")
}

/// Список png-скриншотов сборки: newest first.
async fn list_screenshots(Path(slug): Path<String>) -> ApiResult {
    if slug.is_empty() || !slug.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, "Некорректный slug сборки"));
    }
    let dir = screenshots_dir(&slug);
    let mut shots: Vec<(String, u64, u64)> = Vec::new();
    let rd = match fs::read_dir(&dir) {
        Ok(rd) => rd,
        Err(_) => return Ok(Json(json!({ "screenshots": [] }))),
    };
    for entry in rd.flatten() {
        let path = entry.path();
        let is_png = path
            .extension()
            .map(|e| e.eq_ignore_ascii_case("png"))
            .unwrap_or(false);
        if !is_png || !path.is_file() {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let meta = match fs::metadata(&path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        let modified_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        shots.push((name, meta.len(), modified_ms));
    }
    shots.sort_by(|a, b| b.2.cmp(&a.2));
    let items: Vec<Value> = shots
        .into_iter()
        .map(|(name, size, modified_ms)| {
            json!({ "name": name, "size": size, "modified_ms": modified_ms })
        })
        .collect();
    Ok(Json(json!({ "screenshots": items })))
}

/// Отдача одного скриншота. Имя жёстко проверяется: только файлы в папке screenshots.
async fn serve_screenshot(
    Path((slug, name)): Path<(String, String)>,
) -> Result<Response, HttpError> {
    if slug.is_empty() || !slug.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, "Некорректный slug сборки"));
    }
    if name.is_empty()
        || name.contains("..")
        || name.contains('/')
        || name.contains('\\')
        || !name.chars().all(|c| c.is_ascii_alphanumeric() || "-._".contains(c))
    {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, "Некорректное имя файла"));
    }
    let path = screenshots_dir(&slug).join(name);
    if !path.is_file() {
        return Err(HttpError::new(StatusCode::NOT_FOUND, "Скриншот не найден"));
    }
    let bytes = fs::read(&path)
        .map_err(|e| HttpError::new(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    Ok((
        [(header::CONTENT_TYPE, "image/png")],
        [(header::CACHE_CONTROL, "no-cache")],
        Body::from(bytes),
    )
        .into_response())
}

// ---------------------------------------------------------------------------
// Сборка роутера и запуск (зеркало `app` + `uvicorn.run`).
// ---------------------------------------------------------------------------

/// Собрать приложение с полностью смонтированными роутами.
pub fn build_app(rt: Arc<LauncherRuntime>) -> Router<()> {
    let rt_api = rt.clone();
    let api = Router::new()
        // Базовое.
        .route("/launcher-ping", get(launcher_ping))
        .route("/state", get(get_state))
        .route("/events", get(sse_events))
        // Auth.
        .route("/auth/login", post(auth_login))
        .route("/auth/register", post(auth_register))
        .route("/auth/offline", post(auth_offline))
        .route("/auth/logout", post(auth_logout))
        .route("/auth/me", get(auth_me))
        .route("/auth/ely/start", post(ely_oauth_start))
        .route("/auth/ely/login", post(ely_direct_login))
        .route("/auth/ely/callback", get(ely_oauth_callback))
        .route("/ely/open-browser", post(ely_open_browser))
        .route("/ely/textures/{username}", get(get_ely_textures))
        // Скины/плащи (загрузка PNG для Stellaria-сервера).
        .route("/skins/upload", post(upload_skin))
        .route("/skins", delete(delete_skin))
        .route("/capes/upload", post(upload_cape))
        .route("/capes", delete(delete_cape))
        // Modpacks & запуск.
        .route("/modpacks", get(list_modpacks))
        .route("/modpacks/{pack_id}/details", get(get_modpack_details))
        .route("/modpacks/{pack_id}/play", post(play_modpack))
        .route("/modpacks/{pack_id}/sync", post(sync_only))
        .route("/modpacks/{slug}/open-folder", post(open_pack_folder))
        .route("/modpacks/{slug}/uninstall", post(uninstall_modpack))
        .route("/modpacks/{slug}/screenshots", get(list_screenshots))
        .route(
            "/modpacks/{slug}/screenshots/{name}",
            get(serve_screenshot),
        )
        .route("/game/stop", post(stop_game))
        // LAN.
        .route("/rooms", get(list_rooms))
        .route("/lan/host/start", post(lan_host_start))
        .route("/lan/host/stop", post(lan_host_stop))
        .route("/lan/join", post(lan_join))
        .route("/lan/leave", post(lan_leave))
        // Settings / система / новости.
        .route("/settings", get(get_settings).put(update_settings))
        .route("/settings/test-server", post(test_server))
        .route("/settings/open-data-dir", post(open_data_dir))
        .route("/settings/open-instances-dir", post(open_instances_dir))
        .route("/system-info", get(get_system_info))
        .route("/news", get(get_launcher_news))
        // Автообновление (force update).
        .route("/update/check", post(update_check))
        .route("/update/events", get(update_events))
        .route("/update/download", post(update_download))
        .route("/update/relaunch", post(update_relaunch))
        .with_state(rt_api);

    let _ui_dir = resolve_ui_dir();
    Router::<Arc<LauncherRuntime>>::new()
        .route("/", get(index))
        .route("/static/{*path}", get(serve_static_ui))
        .fallback(index)
        .nest("/api", api)
        .with_state(rt)
}

/// Запустить локальный сервер лаунчера на `127.0.0.1:port` (зеркало
/// `uvicorn.run(app, host="127.0.0.1", port=port)`); блокирующий вызов.
pub fn run_server(port: u16) -> std::io::Result<()> {
    let rt = Arc::new(LauncherRuntime::new());
    rt.set_listen_port(port);
    let app = build_app(rt.clone());
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    println!("Stellaria Launcher Core: http://127.0.0.1:{port}");
    // Lifespan-эквивалент Python: после остановки сервера — остановить
    // туннели (`await runtime.shutdown_tunnels()`).
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?
        .block_on(async move {
            axum::serve(tokio::net::TcpListener::bind(addr).await?, app)
                .await
                .map_err(|e| std::io::Error::other(e))?;
            rt.shutdown_tunnels().await;
            Ok(())
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_ui_dir_prefers_existing_index() {
        // В репозитории launcher/ui существует — резолвер обязан его найти
        // (хотя бы через CARGO_MANIFEST_DIR-кандидат).
        let dir = resolve_ui_dir();
        assert!(
            dir.join("index.html").is_file() || std::env::var("STELLARIA_UI_DIR").is_ok(),
            "ui dir без index.html: {}",
            dir.display()
        );
    }

    #[test]
    fn http_error_from_api_error_keeps_status() {
        let e = errors::Error::Api {
            message: "boom".to_string(),
            status_code: 409,
        };
        let h: HttpError = e.into();
        assert_eq!(h.status, StatusCode::CONFLICT);
        assert_eq!(h.detail, "boom");
    }

    #[test]
    fn http_error_from_other_maps_to_500() {
        let e = errors::Error::msg("внутренняя");
        let h: HttpError = e.into();
        assert_eq!(h.status, StatusCode::INTERNAL_SERVER_ERROR);
    }

    #[tokio::test]
    async fn emit_reaches_subscriber_and_drops_dead() {
        let rt = LauncherRuntime::new();
        let arc = Arc::new(rt);
        let mut rx = arc.add_subscriber();
        arc.emit("test", json!({ "x": 1 }));
        let msg = tokio::time::timeout(Duration::from_secs(2), rx.recv())
            .await
            .expect("event")
            .expect("sender alive");
        assert_eq!(msg["type"], "test");
        assert_eq!(msg["data"]["x"], 1);
        // Канал закрыт → следующий emit вычистит подписчика.
        drop(rx);
        arc.emit("test", json!({ "x": 2 }));
        assert_eq!(arc.subscriber_count(), 0);
    }

    #[tokio::test]
    async fn game_running_tracks_exit_code() {
        let rt = LauncherRuntime::new();
        assert!(!rt.game_running());
        let code = Arc::new(std::sync::atomic::AtomicI32::new(modpack::GAME_RUNNING));
        rt.set_game_running(42, code.clone(), json!({ "id": "p" }));
        assert!(rt.game_running());
        assert_eq!(rt.game_pid(), Some(42));
        code.store(0, Ordering::SeqCst);
        assert!(!rt.game_running());
    }

    #[tokio::test]
    async fn ui_dir_serves_steve_without_cache() {
        let dir = resolve_ui_dir();
        let steve_path = dir.join("assets").join("steve.png");
        assert!(steve_path.is_file(), "steve.png missing at {}", steve_path.display());
        let bytes = fs::read(&steve_path).unwrap();
        assert!(bytes.len() > 100 && bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    }

    #[test]
    fn md5_rfc1321_vectors() {
        let h_empty = md5_digest(b"");
        let s_empty: String = h_empty.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(s_empty, "d41d8cd98f00b204e9800998ecf8427e");

        let h_abc = md5_digest(b"abc");
        let s_abc: String = h_abc.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(s_abc, "900150983cd24fb0d6963f7d28e17f72");
    }

    #[test]
    fn offline_uuid_matches_minecraft_standard() {
        assert_eq!(offline_player_uuid("Notch"), "b50ad385-829d-3141-a216-7e7d7539ba7f");
    }

    #[test]
    fn world_stats_playtime_parses_ticks() {
        let tmp = std::env::temp_dir().join(format!("stellaria_stats_test_{}", std::process::id()));
        let stats_dir = tmp.join("saves").join("MyWorld").join("stats");
        fs::create_dir_all(&stats_dir).unwrap();
        fs::write(
            stats_dir.join("player.json"),
            r#"{"stats":{"minecraft:custom":{"minecraft:play_time":36000}}}"#,
        )
        .unwrap();
        assert_eq!(read_world_stats_seconds(&tmp), 1800);
        let _ = fs::remove_dir_all(&tmp);
    }
}