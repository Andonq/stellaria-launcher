use std::collections::HashMap;
use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post};
use axum::{Json, Router};
use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use serde_json::{json, Value};
use tokio::sync::{mpsc, Mutex};
use uuid::Uuid;

use crate::auth::{current_user, ApiResult};
use crate::error::ApiError;
use crate::AppState;

pub const CMD_OPEN: u8 = 1;
pub const CMD_DATA: u8 = 2;
pub const CMD_CLOSE: u8 = 3;
pub const CMD_PING: u8 = 4;
pub const CMD_PONG: u8 = 5;

fn now_secs() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

pub fn pack_frame(cmd: u8, stream_id: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(5 + payload.len());
    out.push(cmd);
    out.extend_from_slice(&stream_id.to_be_bytes());
    out.extend_from_slice(payload);
    out
}

pub fn unpack_frame(raw: &[u8]) -> Option<(u8, u32, &[u8])> {
    if raw.len() < 5 {
        return None;
    }
    let cmd = raw[0];
    let sid = u32::from_be_bytes([raw[1], raw[2], raw[3], raw[4]]);
    Some((cmd, sid, &raw[5..]))
}

pub struct LanRoom {
    pub room_id: String,
    pub name: String,
    pub host_user_id: i64,
    pub host_username: String,
    pub host_uuid: String,
    pub modpack_id: String,
    pub modpack_name: String,
    pub mc_version: String,
    pub max_players: i64,
    pub created_at: f64,
    pub host_tx: Option<mpsc::UnboundedSender<Vec<u8>>>,
    pub streams: HashMap<u32, mpsc::UnboundedSender<(u8, Vec<u8>)>>,
    pub guest_count: usize,
    pub next_stream_id: u32,
}

impl LanRoom {
    pub fn to_json(&self) -> Value {
        json!({
            "room_id": self.room_id,
            "name": self.name,
            "host_username": self.host_username,
            "host_uuid": self.host_uuid,
            "modpack_id": self.modpack_id,
            "modpack_name": self.modpack_name,
            "mc_version": self.mc_version,
            "max_players": self.max_players,
            "players_count": self.guest_count,
            "host_connected": self.host_tx.is_some(),
            "created_at": self.created_at,
        })
    }
}

#[derive(Default)]
pub struct RoomManager {
    pub rooms: Mutex<HashMap<String, Arc<Mutex<LanRoom>>>>,
}

impl RoomManager {
    async fn prune_stale(&self) {
        let now = now_secs();
        let mut map = self.rooms.lock().await;
        let keys: Vec<String> = map.keys().cloned().collect();
        for k in keys {
            if let Some(room_arc) = map.get(&k) {
                let r = room_arc.lock().await;
                if r.host_tx.is_none() && (now - r.created_at) > 120.0 {
                    drop(r);
                    map.remove(&k);
                }
            }
        }
    }
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/api/rooms", post(create_room).get(list_rooms))
        .route("/api/rooms/{room_id}", delete(delete_room))
        .route("/ws/relay/host/{room_id}", get(ws_relay_host))
        .route("/ws/relay/join/{room_id}", get(ws_relay_join))
}

#[derive(Deserialize)]
struct CreateRoomBody {
    name: String,
    #[serde(default)]
    modpack_id: Option<String>,
    #[serde(default)]
    modpack_name: Option<String>,
    #[serde(default)]
    mc_version: Option<String>,
    #[serde(default = "default_max_players")]
    max_players: i64,
}

fn default_max_players() -> i64 {
    8
}

#[derive(Deserialize)]
struct ListRoomsQuery {
    #[serde(default)]
    include_pending: bool,
}

#[derive(Deserialize)]
struct WsTokenQuery {
    #[serde(default)]
    token: Option<String>,
}

async fn create_room(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(body): Json<CreateRoomBody>,
) -> ApiResult {
    let user = current_user(&state, &headers, None)?;
    if user.is_banned {
        return Err(ApiError::forbidden("Аккаунт заблокирован"));
    }

    let (modpack_id, mut modpack_name, mut mc_version) = (
        body.modpack_id.clone().unwrap_or_default(),
        body.modpack_name.clone().unwrap_or_default(),
        body.mc_version.clone().unwrap_or_default(),
    );
    if !modpack_id.is_empty() {
        let found: Option<(String, String)> = state.db.with(|conn| {
            conn.query_row(
                "SELECT name, mc_version FROM modpacks WHERE id = ?1",
                rusqlite::params![modpack_id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .ok()
        });
        if let Some((n, v)) = found {
            if modpack_name.is_empty() {
                modpack_name = n;
            }
            if mc_version.is_empty() {
                mc_version = v;
            }
        }
    }

    let room_id = Uuid::new_v4().simple().to_string()[..10].to_uppercase();
    let room_name = {
        let trimmed = body.name.trim();
        let fallback = format!("Мир {}", user.username);
        if trimmed.is_empty() {
            fallback
        } else {
            trimmed.chars().take(64).collect()
        }
    };

    let room = LanRoom {
        room_id: room_id.clone(),
        name: room_name,
        host_user_id: user.id,
        host_username: user.username.clone(),
        host_uuid: user.uuid.clone(),
        modpack_id,
        modpack_name,
        mc_version,
        max_players: body.max_players.clamp(2, 32),
        created_at: now_secs(),
        host_tx: None,
        streams: HashMap::new(),
        guest_count: 0,
        next_stream_id: 1,
    };
    let room_json = room.to_json();

    {
        let mut map = state.rooms.rooms.lock().await;
        // Close any previous rooms owned by the same host user
        let mut to_remove = Vec::new();
        for (rid, r_arc) in map.iter() {
            let mut r = r_arc.lock().await;
            if r.host_user_id == user.id {
                r.host_tx = None;
                for (_, stx) in r.streams.drain() {
                    let _ = stx.send((CMD_CLOSE, Vec::new()));
                }
                to_remove.push(rid.clone());
            }
        }
        for rid in to_remove {
            map.remove(&rid);
        }
        map.insert(room_id, Arc::new(Mutex::new(room)));
    }

    Ok(Json(json!({ "room": room_json })).into_response())
}

async fn list_rooms(
    State(state): State<AppState>,
    Query(q): Query<ListRoomsQuery>,
) -> ApiResult {
    state.rooms.prune_stale().await;
    let map = state.rooms.rooms.lock().await;
    let arcs: Vec<Arc<Mutex<LanRoom>>> = map.values().cloned().collect();
    drop(map);

    let mut out = Vec::new();
    for r_arc in arcs {
        let r = r_arc.lock().await;
        if r.host_tx.is_some() || q.include_pending {
            out.push(r.to_json());
        }
    }
    Ok(Json(json!({ "rooms": out })).into_response())
}

async fn delete_room(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(room_id): Path<String>,
) -> ApiResult {
    let user = current_user(&state, &headers, None)?;
    let room_arc = {
        let map = state.rooms.rooms.lock().await;
        map.get(&room_id)
            .cloned()
            .ok_or_else(|| ApiError::not_found("Комната не найдена"))?
    };
    {
        let mut r = room_arc.lock().await;
        if r.host_user_id != user.id && !user.is_admin {
            return Err(ApiError::forbidden("Только хост или админ может закрыть комнату"));
        }
        r.host_tx = None;
        for (_, stx) in r.streams.drain() {
            let _ = stx.send((CMD_CLOSE, Vec::new()));
        }
    }
    state.rooms.rooms.lock().await.remove(&room_id);
    Ok(Json(json!({ "ok": true })).into_response())
}

async fn ws_relay_host(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(room_id): Path<String>,
    Query(q): Query<WsTokenQuery>,
) -> Response {
    let user = match current_user(&state, &headers, q.token) {
        Ok(u) => u,
        Err(e) => return e.into_response(),
    };
    let room_arc = {
        let map = state.rooms.rooms.lock().await;
        match map.get(&room_id) {
            Some(r) => r.clone(),
            None => return ApiError::not_found("Room not found").into_response(),
        }
    };
    {
        let r = room_arc.lock().await;
        if r.host_user_id != user.id {
            return ApiError::forbidden("Not room owner").into_response();
        }
    }

    ws.on_upgrade(move |socket| handle_host_socket(socket, state, room_id, room_arc))
}

async fn handle_host_socket(
    socket: WebSocket,
    state: AppState,
    room_id: String,
    room_arc: Arc<Mutex<LanRoom>>,
) {
    let (mut ws_sink, mut ws_stream) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();

    {
        let mut r = room_arc.lock().await;
        r.host_tx = Some(tx.clone());
    }

    let writer = tokio::spawn(async move {
        while let Some(frame) = rx.recv().await {
            if ws_sink.send(Message::Binary(frame.into())).await.is_err() {
                break;
            }
        }
    });

    while let Some(msg_res) = ws_stream.next().await {
        let Ok(msg) = msg_res else { break };
        match msg {
            Message::Binary(raw) => {
                let Some((cmd, sid, payload)) = unpack_frame(&raw) else {
                    continue;
                };
                if cmd == CMD_PING {
                    let _ = tx.send(pack_frame(CMD_PONG, 0, payload));
                    continue;
                }
                let mut r = room_arc.lock().await;
                if let Some(guest_tx) = r.streams.get(&sid).cloned() {
                    let _ = guest_tx.send((cmd, payload.to_vec()));
                    if cmd == CMD_CLOSE {
                        r.streams.remove(&sid);
                    }
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }

    writer.abort();
    {
        let mut r = room_arc.lock().await;
        r.host_tx = None;
        for (_, stx) in r.streams.drain() {
            let _ = stx.send((CMD_CLOSE, Vec::new()));
        }
    }
    state.rooms.rooms.lock().await.remove(&room_id);
}

async fn ws_relay_join(
    ws: WebSocketUpgrade,
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(room_id): Path<String>,
    Query(q): Query<WsTokenQuery>,
) -> Response {
    let user = match current_user(&state, &headers, q.token) {
        Ok(u) => u,
        Err(e) => return e.into_response(),
    };
    if user.is_banned {
        return ApiError::forbidden("User banned").into_response();
    }
    let room_arc = {
        let map = state.rooms.rooms.lock().await;
        match map.get(&room_id) {
            Some(r) => r.clone(),
            None => return ApiError::not_found("Room not found").into_response(),
        }
    };
    {
        let mut r = room_arc.lock().await;
        if r.host_tx.is_none() {
            return ApiError::gone("Host offline").into_response();
        }
        if r.guest_count as i64 >= r.max_players {
            return ApiError::new(axum::http::StatusCode::TOO_MANY_REQUESTS, "Room is full")
                .into_response();
        }
        r.guest_count += 1;
    }

    ws.on_upgrade(move |socket| handle_guest_socket(socket, room_arc))
}

impl ApiError {
    pub fn gone(detail: impl Into<String>) -> Self {
        Self::new(axum::http::StatusCode::GONE, detail)
    }
}

async fn handle_guest_socket(socket: WebSocket, room_arc: Arc<Mutex<LanRoom>>) {
    let (mut ws_sink, mut ws_stream) = socket.split();
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Vec<u8>>();

    let writer = tokio::spawn(async move {
        while let Some(frame) = out_rx.recv().await {
            if ws_sink.send(Message::Binary(frame.into())).await.is_err() {
                break;
            }
        }
    });

    // Maps local guest stream_id <-> global room stream_id
    let local_to_global: Arc<Mutex<HashMap<u32, u32>>> = Arc::new(Mutex::new(HashMap::new()));

    while let Some(msg_res) = ws_stream.next().await {
        let Ok(msg) = msg_res else { break };
        match msg {
            Message::Binary(raw) => {
                let Some((cmd, local_sid, payload)) = unpack_frame(&raw) else {
                    continue;
                };
                if cmd == CMD_PING {
                    let _ = out_tx.send(pack_frame(CMD_PONG, 0, payload));
                    continue;
                }
                if cmd == CMD_OPEN {
                    let (global_sid, host_tx_opt) = {
                        let mut r = room_arc.lock().await;
                        let gsid = r.next_stream_id;
                        r.next_stream_id = r.next_stream_id.wrapping_add(1).max(1);
                        let (stx, mut srx) = mpsc::unbounded_channel::<(u8, Vec<u8>)>();
                        r.streams.insert(gsid, stx);
                        let htx = r.host_tx.clone();
                        let out_tx_clone = out_tx.clone();
                        let l2g_clone = local_to_global.clone();
                        tokio::spawn(async move {
                            while let Some((rcmd, rdata)) = srx.recv().await {
                                let _ = out_tx_clone.send(pack_frame(rcmd, local_sid, &rdata));
                                if rcmd == CMD_CLOSE {
                                    l2g_clone.lock().await.remove(&local_sid);
                                    break;
                                }
                            }
                        });
                        (gsid, htx)
                    };
                    local_to_global.lock().await.insert(local_sid, global_sid);
                    if let Some(htx) = host_tx_opt {
                        let _ = htx.send(pack_frame(CMD_OPEN, global_sid, payload));
                    }
                } else if cmd == CMD_DATA {
                    let gsid_opt = local_to_global.lock().await.get(&local_sid).copied();
                    if let Some(gsid) = gsid_opt {
                        let htx_opt = room_arc.lock().await.host_tx.clone();
                        if let Some(htx) = htx_opt {
                            let _ = htx.send(pack_frame(CMD_DATA, gsid, payload));
                        }
                    }
                } else if cmd == CMD_CLOSE {
                    let gsid_opt = local_to_global.lock().await.remove(&local_sid);
                    if let Some(gsid) = gsid_opt {
                        let htx_opt = {
                            let mut r = room_arc.lock().await;
                            r.streams.remove(&gsid);
                            r.host_tx.clone()
                        };
                        if let Some(htx) = htx_opt {
                            let _ = htx.send(pack_frame(CMD_CLOSE, gsid, &[]));
                        }
                    }
                }
            }
            Message::Close(_) => break,
            _ => {}
        }
    }

    writer.abort();
    let remaining: Vec<u32> = local_to_global.lock().await.drain().map(|(_, g)| g).collect();
    let mut r = room_arc.lock().await;
    r.guest_count = r.guest_count.saturating_sub(1);
    let htx = r.host_tx.clone();
    for gsid in remaining {
        r.streams.remove(&gsid);
        if let Some(ref tx) = htx {
            let _ = tx.send(pack_frame(CMD_CLOSE, gsid, &[]));
        }
    }
}
