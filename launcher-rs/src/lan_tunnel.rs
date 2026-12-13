//! Relay-туннели для LAN-мира (аналог `launcher/lan_tunnel.py`).
//!
//! Кадр релея поверх WebSocket: `[cmd: u8][stream_id: u32 (BE)][payload...]`,
//! команды: `OPEN=1`, `DATA=2`, `CLOSE=3`, `PING=4`, `PONG=5`
//! (аналог `struct.Struct("!BI")` из Python).
//!
//! - [`LanHostTunnel`] — хост: принимает релей-потоки от друзей и проксирует
//!   их на локальный LAN-порт Minecraft;
//! - [`LanGuestTunnel`] — гость: выставляет удалённый LAN-комнаты друга как
//!   `127.0.0.1:<local_port>` и опционально шлёт multicast-бродкаст;
//! - [`LanBroadcaster`] — discovery-датаграмма `[MOTD]...[/AD]` на
//!   `224.0.2.60:4445` каждые 1.5 с.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use bytes::Bytes;
use futures_util::{SinkExt, StreamExt};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::tcp::{OwnedReadHalf, OwnedWriteHalf};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{mpsc, Mutex, Notify};
use tokio::task::JoinSet;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::Message;

use crate::errors::{self, Result};

/// Команды кадра релея (аналог `CMD_OPEN`/`CMD_DATA`/`CMD_CLOSE`/`CMD_PING`/`CMD_PONG`).
pub const CMD_OPEN: u8 = 1;
pub const CMD_DATA: u8 = 2;
pub const CMD_CLOSE: u8 = 3;
pub const CMD_PING: u8 = 4;
pub const CMD_PONG: u8 = 5;

/// Размер заголовка кадра: `cmd` (1 байт) + `stream_id` (4 байта, big-endian).
pub const HEADER_SIZE: usize = 5;

const READ_CHUNK: usize = 32 * 1024;
const PING_INTERVAL: Duration = Duration::from_secs(15);
const BROADCAST_INTERVAL: Duration = Duration::from_millis(1500);
const BROADCAST_ADDR: &str = "224.0.2.60:4445";

type WsStream = tokio_tungstenite::WebSocketStream<
    tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
>;
type WsSink = futures_util::stream::SplitSink<WsStream, Message>;
type WsReader = futures_util::stream::SplitStream<WsStream>;

/// Останов: флаг + `Notify` для мгновенного пробуждения спящих задач.
#[derive(Default)]
struct StopFlag {
    stopped: AtomicBool,
    notify: Notify,
}

impl StopFlag {
    fn is_set(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    fn set(&self) {
        self.stopped.store(true, Ordering::Relaxed);
        self.notify.notify_waiters();
    }
}

/// Сон с ранним выходом по остановке.
async fn sleep_or_stop(stop: &Arc<StopFlag>, dur: Duration) {
    tokio::select! {
        _ = tokio::time::sleep(dur) => {}
        _ = stop.notify.notified() => {}
    }
}

/// Состояние релей-потоков туннеля (аналог `_streams`/`_pending_buffers`/`_pending_closed`).
#[derive(Default)]
struct TunnelState {
    streams: HashMap<u32, Arc<Mutex<OwnedWriteHalf>>>,
    /// Кадры `DATA`, пришедшие до открытия локального TCP-соединения.
    pending_buffers: HashMap<u32, Vec<Bytes>>,
    pending_closed: HashSet<u32>,
}

/// Задача-писатель: забирает кадры из канала и отправляет в WebSocket.
async fn writer_task(mut ws: WsSink, mut rx: mpsc::UnboundedReceiver<Bytes>) {
    while let Some(frame) = rx.recv().await {
        if ws.send(Message::Binary(frame.to_vec())).await.is_err() {
            break;
        }
    }
    let _ = ws.close().await;
}

/// Пинг-цикл: каждые 15 с шлём `PING` (аналог `_ping_loop`).
async fn ping_loop(stop: Arc<StopFlag>, ws_tx: mpsc::UnboundedSender<Bytes>) {
    loop {
        sleep_or_stop(&stop, PING_INTERVAL).await;
        if stop.is_set() {
            break;
        }
        let _ = ws_tx.send(Bytes::from(pack_frame(CMD_PING, 0, &[])));
    }
}

/// Выделить `stream_id` по циклу `1..=u32::MAX` (аналог арифметики Python).
fn alloc_stream_id(next: &AtomicU32) -> u32 {
    let id = next.fetch_add(1, Ordering::Relaxed);
    if id.wrapping_add(1) == 0 {
        next.store(1, Ordering::Relaxed);
    }
    id
}

/// Payload multicast-бродкаста (аналог сборки в `LanBroadcaster._loop`).
pub fn lan_motd_payload(motd: &str, port: u16) -> String {
    format!("[MOTD]{motd}[/MOTD][AD]{port}[/AD]")
}

/// Собрать кадр релея (аналог `pack_frame`).
pub fn pack_frame(cmd: u8, stream_id: u32, payload: &[u8]) -> Vec<u8> {
    let mut buf = Vec::with_capacity(HEADER_SIZE + payload.len());
    buf.push(cmd);
    buf.extend_from_slice(&stream_id.to_be_bytes());
    buf.extend_from_slice(payload);
    buf
}

/// Разобрать кадр релея (аналог `unpack_frame`): ошибка, если кадр короче заголовка.
pub fn unpack_frame(data: &[u8]) -> Result<(u8, u32, &[u8])> {
    if data.len() < HEADER_SIZE {
        return Err(errors::Error::msg("Frame too short"));
    }
    let cmd = data[0];
    let stream_id = u32::from_be_bytes([data[1], data[2], data[3], data[4]]);
    Ok((cmd, stream_id, &data[HEADER_SIZE..]))
}

/// `http(s)://...` → `ws(s)://...`; слэши справа срезаны (аналог `http_to_ws_url`).
pub fn http_to_ws_url(http_url: &str) -> String {
    let url = http_url.trim().trim_end_matches('/');
    if let Some(rest) = url.strip_prefix("https://") {
        format!("wss://{rest}")
    } else if let Some(rest) = url.strip_prefix("http://") {
        format!("ws://{rest}")
    } else {
        url.to_string()
    }
}
/// Хост-туннель: проксирует входящие релей-потоки от друзей на локальный
/// LAN-порт Minecraft (аналог `LanHostTunnel`).
pub struct LanHostTunnel {
    ws_url: String,
    #[allow(dead_code)]
    room_id: String,
    target_host: String,
    target_port: u16,
    on_disconnect: Option<Arc<dyn Fn(String) + Send + Sync>>,
    stop: Arc<StopFlag>,
    state: Arc<Mutex<TunnelState>>,
    ws_tx: Option<mpsc::UnboundedSender<Bytes>>,
    tasks: JoinSet<()>,
}

impl LanHostTunnel {
    pub fn new(server_url: &str, room_id: &str, token: &str, target_port: u16) -> Self {
        Self {
            ws_url: format!(
                "{}/ws/relay/host/{}?token={}",
                http_to_ws_url(server_url),
                room_id,
                token
            ),
            room_id: room_id.to_string(),
            target_host: "127.0.0.1".to_string(),
            target_port,
            on_disconnect: None,
            stop: Arc::new(StopFlag::default()),
            state: Arc::new(Mutex::new(TunnelState::default())),
            ws_tx: None,
            tasks: JoinSet::new(),
        }
    }

    /// Заместить целевой хост (по умолчанию `127.0.0.1`, как в Python).
    pub fn with_target_host(mut self, host: &str) -> Self {
        self.target_host = host.to_string();
        self
    }

    /// Колбэк на разрыв соединения с релеем (аналог `on_disconnect`).
    pub fn with_on_disconnect(mut self, cb: impl Fn(String) + Send + Sync + 'static) -> Self {
        self.on_disconnect = Some(Arc::new(cb));
        self
    }

    /// Подключиться к релею и запустить фоновые задачи (аналог `start`).
    pub async fn start(&mut self) -> Result<()> {
        let ws = connect_ws(&self.ws_url).await?;
        let (ws_write, ws_read) = ws.split();
        let (tx, rx) = mpsc::unbounded_channel();
        self.tasks.spawn(writer_task(ws_write, rx));
        self.tasks.spawn(ping_loop(self.stop.clone(), tx.clone()));
        self.ws_tx = Some(tx.clone());
        self.tasks.spawn(host_read_loop(
            ws_read,
            tx,
            self.state.clone(),
            self.stop.clone(),
            self.target_host.clone(),
            self.target_port,
            self.on_disconnect.clone(),
        ));
        Ok(())
    }

    /// Остановить туннель и закрыть все потоки (аналог `stop`).
    pub async fn stop(&mut self) {
        self.stop.set();
        // Дропаем отправителя: writer-задача закроет WebSocket.
        self.ws_tx = None;
        {
            let mut st = self.state.lock().await;
            for (_, w) in st.streams.drain() {
                let _ = w.lock().await.shutdown().await;
            }
            st.pending_buffers.clear();
            st.pending_closed.clear();
        }
        self.tasks.abort_all();
        while self.tasks.join_next().await.is_some() {}
    }
}

/// Подключение к WebSocket релея без лимита размера сообщения
/// (аналог `websockets.connect(url, max_size=None, ping_interval=None)`).
async fn connect_ws(url: &str) -> Result<WsStream> {
    let cfg = WebSocketConfig {
        max_message_size: None,
        max_frame_size: None,
        ..Default::default()
    };
    tokio_tungstenite::connect_async_with_config(url, Some(cfg), false)
        .await
        .map(|(ws, _resp)| ws)
        .map_err(|e| errors::Error::msg(format!("ws connect failed: {e}")))
}
/// Читающий цикл хоста (аналог `_run`): кадры `OPEN`/`DATA`/`CLOSE` от релея.
async fn host_read_loop(
    mut ws_read: WsReader,
    ws_tx: mpsc::UnboundedSender<Bytes>,
    state: Arc<Mutex<TunnelState>>,
    stop: Arc<StopFlag>,
    target_host: String,
    target_port: u16,
    on_disconnect: Option<Arc<dyn Fn(String) + Send + Sync>>,
) {
    let mut stream_tasks: JoinSet<()> = JoinSet::new();
    let mut reason = "stopped".to_string();
    let mut abnormal = false;
    loop {
        if stop.is_set() {
            break;
        }
        tokio::select! {
            msg = ws_read.next() => {
                match msg {
                    None => break,
                    Some(Err(e)) => {
                        reason = e.to_string();
                        abnormal = true;
                        break;
                    }
                    Some(Ok(Message::Binary(data))) => {
                        let Ok((cmd, stream_id, payload)) = unpack_frame(&data) else {
                            continue;
                        };
                        match cmd {
                            CMD_OPEN => {
                                {
                                    let mut st = state.lock().await;
                                    st.pending_buffers.entry(stream_id).or_default();
                                    st.pending_closed.remove(&stream_id);
                                }
                                let (st, tx, stop2, th) = (
                                    state.clone(),
                                    ws_tx.clone(),
                                    stop.clone(),
                                    target_host.clone(),
                                );
                                stream_tasks.spawn(async move {
                                    open_local_stream(st, tx, stop2, th, target_port, stream_id).await;
                                });
                            }
                            CMD_DATA => {
                                // Снимаем `Arc`-клон и отпускаем внешний лок перед записью.
                                let writer = state.lock().await.streams.get(&stream_id).cloned();
                                if let Some(w) = writer {
                                    let mut guard = w.lock().await;
                                    let _ = guard.write_all(payload).await;
                                } else {
                                    let mut st = state.lock().await;
                                    if let Some(buf) = st.pending_buffers.get_mut(&stream_id) {
                                        buf.push(Bytes::from(payload.to_vec()));
                                    }
                                }
                            }
                            CMD_CLOSE => {
                                let writer = state.lock().await.streams.remove(&stream_id);
                                if let Some(w) = writer {
                                    let _ = w.lock().await.shutdown().await;
                                } else {
                                    state.lock().await.pending_closed.insert(stream_id);
                                }
                            }
                            // `PING`/`PONG` на этой стороне игнорируются (как в Python).
                            _ => {}
                        }
                    }
                    // Текстовые кадры и служебные сообщения игнорируем.
                    Some(Ok(_)) => {}
                }
            }
            _ = stop.notify.notified() => break,
        }
    }
    // Аналог finally: закрыть потоки, отменить задачи, вызвать on_disconnect.
    {
        let mut st = state.lock().await;
        for (_, w) in st.streams.drain() {
            let _ = w.lock().await.shutdown().await;
        }
    }
    stream_tasks.abort_all();
    while stream_tasks.join_next().await.is_some() {}
    if let Some(cb) = &on_disconnect {
        if !stop.is_set() {
            let reason = if abnormal { reason } else { "stopped".to_string() };
            cb(reason);
        }
    }
}

/// Открыть локальный TCP-поток к цели и проксировать его в WebSocket
/// (аналог `_open_local_stream`).
async fn open_local_stream(
    state: Arc<Mutex<TunnelState>>,
    ws_tx: mpsc::UnboundedSender<Bytes>,
    stop: Arc<StopFlag>,
    target_host: String,
    target_port: u16,
    stream_id: u32,
) {
    let res: std::io::Result<()> = async {
        let mut stream = TcpStream::connect((target_host.as_str(), target_port)).await?;
        let buffered = state
            .lock()
            .await
            .pending_buffers
            .remove(&stream_id)
            .unwrap_or_default();
        for chunk in &buffered {
            stream.write_all(chunk).await?;
        }
        let (mut reader, writer) = stream.into_split();
        let closed = {
            let mut st = state.lock().await;
            let was_closed = st.pending_closed.remove(&stream_id);
            st.streams.insert(stream_id, Arc::new(Mutex::new(writer)));
            was_closed
        };
        if closed {
            // `return` выходит из async-блока; finally ниже почистит состояние:
            // `reader` закроется по drop, `writer` удалится из карты.
            return Ok(());
        }
        let mut buf = vec![0u8; READ_CHUNK];
        while !stop.is_set() {
            tokio::select! {
                n = reader.read(&mut buf) => {
                    match n {
                        Ok(0) => break,
                        Ok(n) => {
                            let _ = ws_tx.send(Bytes::from(pack_frame(CMD_DATA, stream_id, &buf[..n])));
                        }
                        Err(_) => break,
                    }
                }
                _ = stop.notify.notified() => break,
            }
        }
        Ok(())
    }
    .await;
    let _ = res;
    // Аналог finally: почистить состояние и сообщить релею о закрытии потока.
    {
        let mut st = state.lock().await;
        st.pending_buffers.remove(&stream_id);
        st.pending_closed.remove(&stream_id);
        st.streams.remove(&stream_id);
    }
    let _ = ws_tx.send(Bytes::from(pack_frame(CMD_CLOSE, stream_id, &[])));
}

/// MOTD гостевого бродкаста (аналог сборки в `LanGuestTunnel.start`).
pub fn guest_motd(room_name: &str, host_username: &str) -> String {
    if host_username.is_empty() {
        format!("✦ Stellaria: {room_name}")
    } else {
        format!("✦ Stellaria: {room_name} ({host_username})")
    }
}

/// Широковещатель discovery-датаграммы Minecraft LAN на `224.0.2.60:4445`
/// (аналог `LanBroadcaster`).
pub struct LanBroadcaster {
    motd: String,
    port: u16,
    stop: Arc<StopFlag>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl LanBroadcaster {
    pub fn new(motd: &str, port: u16) -> Self {
        Self {
            motd: motd.to_string(),
            port,
            stop: Arc::new(StopFlag::default()),
            task: None,
        }
    }

    /// Запустить цикл рассылки в фоновой задаче (аналог `start`).
    pub fn start(&mut self) {
        let motd = self.motd.clone();
        let port = self.port;
        let stop = self.stop.clone();
        self.task = Some(tokio::spawn(async move {
            broadcast_loop(motd, port, stop).await;
        }));
    }

    /// Остановить рассылку и дождаться завершения задачи (аналог `stop`).
    pub async fn stop(&mut self) {
        self.stop.set();
        if let Some(t) = self.task.take() {
            let _ = t.await;
        }
    }
}

/// Цикл multicast-рассылки. Датаграммы крошечные, поэтому используем
/// `std::net::UdpSocket` (у него есть `set_multicast_ttl` — аналог
/// `IP_MULTICAST_TTL` из Python; у `tokio`-сокета такого метода нет).
async fn broadcast_loop(motd: String, port: u16, stop: Arc<StopFlag>) {
    let socket = match std::net::UdpSocket::bind("0.0.0.0:0") {
        Ok(s) => s,
        Err(_) => return,
    };
    let _ = socket.set_multicast_ttl_v4(2);
    let payload = lan_motd_payload(&motd, port);
    while !stop.is_set() {
        // Ошибки рассылки молча игнорируем (аналог contextlib.suppress).
        let _ = socket.send_to(payload.as_bytes(), BROADCAST_ADDR);
        sleep_or_stop(&stop, BROADCAST_INTERVAL).await;
    }
}
/// Гостевой туннель: выставляет удалённый LAN-комнаты друга как
/// `127.0.0.1:<local_port>` (аналог `LanGuestTunnel`).
pub struct LanGuestTunnel {
    ws_url: String,
    #[allow(dead_code)]
    room_id: String,
    room_name: String,
    host_username: String,
    broadcast: bool,
    on_disconnect: Option<Arc<dyn Fn(String) + Send + Sync>>,
    stop: Arc<StopFlag>,
    state: Arc<Mutex<TunnelState>>,
    next_stream_id: Arc<AtomicU32>,
    local_port: u16,
    ws_tx: Option<mpsc::UnboundedSender<Bytes>>,
    tasks: JoinSet<()>,
    broadcaster: Option<LanBroadcaster>,
}

impl LanGuestTunnel {
    pub fn new(server_url: &str, room_id: &str, token: &str) -> Self {
        Self {
            ws_url: format!(
                "{}/ws/relay/join/{}?token={}",
                http_to_ws_url(server_url),
                room_id,
                token
            ),
            room_id: room_id.to_string(),
            room_name: "Мир друга".to_string(),
            host_username: String::new(),
            broadcast: true,
            on_disconnect: None,
            stop: Arc::new(StopFlag::default()),
            state: Arc::new(Mutex::new(TunnelState::default())),
            next_stream_id: Arc::new(AtomicU32::new(1)),
            local_port: 0,
            ws_tx: None,
            tasks: JoinSet::new(),
            broadcaster: None,
        }
    }

    pub fn with_room_name(mut self, name: &str) -> Self {
        self.room_name = name.to_string();
        self
    }

    pub fn with_host_username(mut self, username: &str) -> Self {
        self.host_username = username.to_string();
        self
    }

    /// Выключить multicast-бродкаст (аналог `broadcast=False`).
    pub fn with_broadcast(mut self, enabled: bool) -> Self {
        self.broadcast = enabled;
        self
    }

    pub fn with_on_disconnect(mut self, cb: impl Fn(String) + Send + Sync + 'static) -> Self {
        self.on_disconnect = Some(Arc::new(cb));
        self
    }

    /// Подключиться к релею, поднять локальный TCP-сервер и запустить задачи.
    /// Возвращает локальный порт (аналог `start`).
    pub async fn start(&mut self) -> Result<u16> {
        let ws = connect_ws(&self.ws_url).await?;
        let (ws_write, ws_read) = ws.split();
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        self.local_port = listener.local_addr()?.port();

        let (tx, rx) = mpsc::unbounded_channel();
        self.tasks.spawn(writer_task(ws_write, rx));
        self.tasks.spawn(ping_loop(self.stop.clone(), tx.clone()));
        self.ws_tx = Some(tx.clone());
        self.tasks.spawn(accept_loop(
            listener,
            self.state.clone(),
            self.next_stream_id.clone(),
            tx.clone(),
            self.stop.clone(),
        ));
        self.tasks.spawn(guest_read_loop(
            ws_read,
            self.state.clone(),
            self.stop.clone(),
            self.on_disconnect.clone(),
        ));

        if self.broadcast {
            let motd = guest_motd(&self.room_name, &self.host_username);
            let mut b = LanBroadcaster::new(&motd, self.local_port);
            b.start();
            self.broadcaster = Some(b);
        }
        Ok(self.local_port)
    }

    /// Локальный порт, выданный туннелем (аналог `local_port`).
    pub fn local_port(&self) -> u16 {
        self.local_port
    }

    /// Остановить туннель: бродкаст, сервер, WebSocket и все потоки
    /// (аналог `stop`).
    pub async fn stop(&mut self) {
        self.stop.set();
        if let Some(mut b) = self.broadcaster.take() {
            b.stop().await;
        }
        self.ws_tx = None;
        {
            let mut st = self.state.lock().await;
            for (_, w) in st.streams.drain() {
                let _ = w.lock().await.shutdown().await;
            }
        }
        self.tasks.abort_all();
        while self.tasks.join_next().await.is_some() {}
    }
}
/// Цикл приёма локальных TCP-клиентов (аналог `asyncio.start_server` +
/// `_handle_client`): на каждое соединение — новый `stream_id` и кадры релея.
async fn accept_loop(
    listener: TcpListener,
    state: Arc<Mutex<TunnelState>>,
    next_stream_id: Arc<AtomicU32>,
    ws_tx: mpsc::UnboundedSender<Bytes>,
    stop: Arc<StopFlag>,
) {
    let mut tasks: JoinSet<()> = JoinSet::new();
    loop {
        if stop.is_set() {
            break;
        }
        tokio::select! {
            acc = listener.accept() => {
                match acc {
                    Ok((stream, _addr)) => {
                        let stream_id = alloc_stream_id(&next_stream_id);
                        // Половина чтения уходит в `handle_client_task`, запись — в карту `streams`.
                        let (reader, writer) = stream.into_split();
                        state.lock().await.streams.insert(stream_id, Arc::new(Mutex::new(writer)));
                        let _ = ws_tx.send(Bytes::from(pack_frame(CMD_OPEN, stream_id, &[])));
                        let (st, tx, stop2) = (state.clone(), ws_tx.clone(), stop.clone());
                        tasks.spawn(async move {
                            handle_client_task(reader, stream_id, st, tx, stop2).await;
                        });
                    }
                    Err(_) => break,
                }
            }
            _ = stop.notify.notified() => break,
        }
    }
    tasks.abort_all();
    while tasks.join_next().await.is_some() {}
}

/// Прокси одного локального клиента в WebSocket (аналог тела `_handle_client`).
async fn handle_client_task(
    mut reader: OwnedReadHalf,
    stream_id: u32,
    state: Arc<Mutex<TunnelState>>,
    ws_tx: mpsc::UnboundedSender<Bytes>,
    stop: Arc<StopFlag>,
) {
    let mut buf = vec![0u8; READ_CHUNK];
    loop {
        if stop.is_set() {
            break;
        }
        tokio::select! {
            n = reader.read(&mut buf) => {
                match n {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let _ = ws_tx.send(Bytes::from(pack_frame(CMD_DATA, stream_id, &buf[..n])));
                    }
                }
            }
            _ = stop.notify.notified() => break,
        }
    }
    state.lock().await.streams.remove(&stream_id);
    // Половина записи удалена из карты `streams` выше; чтение закроется по drop.
    let _ = ws_tx.send(Bytes::from(pack_frame(CMD_CLOSE, stream_id, &[])));
}

/// Читающий цикл гостя (аналог `_ws_loop`): кадры `DATA`/`CLOSE` от релея.
async fn guest_read_loop(
    mut ws_read: WsReader,
    state: Arc<Mutex<TunnelState>>,
    stop: Arc<StopFlag>,
    on_disconnect: Option<Arc<dyn Fn(String) + Send + Sync>>,
) {
    let mut reason = "stopped".to_string();
    let mut abnormal = false;
    loop {
        if stop.is_set() {
            break;
        }
        tokio::select! {
            msg = ws_read.next() => {
                match msg {
                    None => break,
                    Some(Err(e)) => {
                        reason = e.to_string();
                        abnormal = true;
                        break;
                    }
                    Some(Ok(Message::Binary(data))) => {
                        let Ok((cmd, stream_id, payload)) = unpack_frame(&data) else {
                            continue;
                        };
                        match cmd {
                            CMD_DATA => {
                                let writer = state.lock().await.streams.get(&stream_id).cloned();
                                if let Some(w) = writer {
                                    let mut guard = w.lock().await;
                                    let _ = guard.write_all(payload).await;
                                }
                            }
                            CMD_CLOSE => {
                                if let Some(w) = state.lock().await.streams.remove(&stream_id) {
                                    let _ = w.lock().await.shutdown().await;
                                }
                            }
                            _ => {}
                        }
                    }
                    Some(Ok(_)) => {}
                }
            }
            _ = stop.notify.notified() => break,
        }
    }
    // Аналог finally: закрыть все потоки и вызвать on_disconnect.
    {
        let mut st = state.lock().await;
        for (_, w) in st.streams.drain() {
            let _ = w.lock().await.shutdown().await;
        }
    }
    if let Some(cb) = &on_disconnect {
        if !stop.is_set() {
            let reason = if abnormal { reason } else { "stopped".to_string() };
            cb(reason);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;

    #[test]
    fn pack_unpack_frame_roundtrip() {
        let frame = pack_frame(CMD_DATA, 0xDEADBEEF, b"hello");
        assert_eq!(frame.len(), HEADER_SIZE + 5);
        assert_eq!(frame[0], CMD_DATA);
        // Заголовок big-endian, как в struct("!BI").
        assert_eq!(&frame[1..5], &[0xDE, 0xAD, 0xBE, 0xEF]);
        let (cmd, sid, payload) = unpack_frame(&frame).unwrap();
        assert_eq!(cmd, CMD_DATA);
        assert_eq!(sid, 0xDEADBEEF);
        assert_eq!(payload, b"hello");
    }

    #[test]
    fn unpack_frame_rejects_short_input() {
        // Меньше 5 байт — ошибка "Frame too short" (как ValueError в Python).
        assert!(unpack_frame(&[1, 2, 3]).is_err());
        assert!(unpack_frame(&[]).is_err());
        // Ровно заголовок — валидный пустой кадр.
        let ping = pack_frame(CMD_PING, 0, &[]);
        let (cmd, sid, payload) = unpack_frame(&ping).unwrap();
        assert_eq!(cmd, CMD_PING);
        assert_eq!(sid, 0);
        assert!(payload.is_empty());
    }

    #[test]
    fn http_to_ws_url_converts_schemes() {
        assert_eq!(http_to_ws_url("http://example.com"), "ws://example.com");
        assert_eq!(http_to_ws_url("https://example.com"), "wss://example.com");
        // Слэши справа срезаются (rstrip("/") в Python).
        assert_eq!(http_to_ws_url("http://example.com:8765/"), "ws://example.com:8765");
        // Пробелы по краям игнорируются.
        assert_eq!(http_to_ws_url("  http://h/  "), "ws://h");
        // Схема уже ws/wss — возвращается как есть.
        assert_eq!(http_to_ws_url("ws://example.com"), "ws://example.com");
    }

    #[test]
    fn alloc_stream_id_cycles_from_one() {
        let next = AtomicU32::new(1);
        assert_eq!(alloc_stream_id(&next), 1);
        assert_eq!(alloc_stream_id(&next), 2);
        assert_eq!(alloc_stream_id(&next), 3);
        // Достижение u32::MAX → следующий становится 1 (переполнение по кругу).
        next.store(u32::MAX, Ordering::Relaxed);
        assert_eq!(alloc_stream_id(&next), u32::MAX);
        assert_eq!(alloc_stream_id(&next), 1);
    }

    #[test]
    fn motd_payload_matches_python_format() {
        assert_eq!(
            lan_motd_payload("Мой мир", 25565),
            "[MOTD]Мой мир[/MOTD][AD]25565[/AD]"
        );
    }

    #[test]
    fn guest_motd_includes_username_when_present() {
        assert_eq!(guest_motd("Мир друга", ""), "✦ Stellaria: Мир друга");
        assert_eq!(
            guest_motd("Мир друга", "ivan"),
            "✦ Stellaria: Мир друга (ivan)"
        );
    }

    #[test]
    fn stop_flag_sets_and_wakes() {
        let stop = Arc::new(StopFlag::default());
        assert!(!stop.is_set());
        stop.set();
        assert!(stop.is_set());
    }
    /// Поднимает фейковый ws-релей на `127.0.0.1:0`: принимает одно
    /// ws-соединение, отправляет стартовые кадры из `initial`, затем
    /// ретранслирует: входящие кадры → `incoming`, кадры из `outgoing` → в ws.
    async fn spawn_fake_relay(
        initial: Vec<Vec<u8>>,
    ) -> (
        SocketAddr,
        mpsc::UnboundedReceiver<Vec<u8>>,
        mpsc::UnboundedSender<Vec<u8>>,
    ) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (incoming_tx, incoming_rx) = mpsc::unbounded_channel();
        let (outgoing_tx, mut outgoing_rx) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            let Ok((stream, _)) = listener.accept().await else {
                return;
            };
            let Ok(mut ws) = tokio_tungstenite::accept_async(stream).await else {
                return;
            };
            for frame in initial {
                if ws.send(Message::Binary(frame)).await.is_err() {
                    return;
                }
            }
            loop {
                tokio::select! {
                    msg = ws.next() => {
                        match msg {
                            Some(Ok(Message::Binary(data))) => {
                                if incoming_tx.send(data.to_vec()).is_err() {
                                    break;
                                }
                            }
                            None | Some(Err(_)) => break,
                            Some(Ok(_)) => {}
                        }
                    }
                    out = outgoing_rx.recv() => {
                        match out {
                            Some(frame) => {
                                if ws.send(Message::Binary(frame)).await.is_err() {
                                    break;
                                }
                            }
                            None => break,
                        }
                    }
                }
            }
        });
        (addr, incoming_rx, outgoing_tx)
    }

    /// Запускает echo-сервер на случайном локальном порту; возвращает его порт.
    async fn spawn_echo_server() -> u16 {
        let echo = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = echo.local_addr().unwrap().port();
        tokio::spawn(async move {
            while let Ok((mut s, _)) = echo.accept().await {
                tokio::spawn(async move {
                    let mut buf = vec![0u8; 4096];
                    loop {
                        match s.read(&mut buf).await {
                            Ok(0) | Err(_) => break,
                            Ok(n) => {
                                if s.write_all(&buf[..n]).await.is_err() {
                                    break;
                                }
                            }
                        }
                    }
                });
            }
        });
        port
    }

    /// Ждёт в приёмнике кадра с заданными `cmd`/`stream_id`/`payload` (таймаут 5 с).
    async fn await_frame(
        rx: &mut mpsc::UnboundedReceiver<Vec<u8>>,
        cmd: u8,
        stream_id: u32,
        payload: &[u8],
    ) -> bool {
        tokio::time::timeout(Duration::from_secs(5), async {
            while let Some(frame) = rx.recv().await {
                if let Ok((c, sid, p)) = unpack_frame(&frame) {
                    if c == cmd && sid == stream_id && p == payload {
                        return true;
                    }
                }
            }
            false
        })
        .await
        .unwrap_or(false)
    }

    #[tokio::test]
    async fn host_tunnel_forwards_relay_frames_to_local_tcp() {
        // 1) Локальный echo-сервер — цель туннеля.
        let echo_port = spawn_echo_server().await;
        // 2) Фейковый релей: сразу шлёт OPEN(7), затем ретранслирует кадры.
        let (addr, mut incoming, outgoing) =
            spawn_fake_relay(vec![pack_frame(CMD_OPEN, 7, &[])]).await;

        // 3) Туннель-хост: релей → echo-сервер.
        let mut tunnel = LanHostTunnel::new(&format!("http://{addr}"), "room1", "tok", echo_port);
        tunnel.start().await.unwrap();
        // Даём хосту время подключиться и открыть локальный TCP-поток.
        tokio::time::sleep(Duration::from_millis(200)).await;

        // 4) Релей → DATA(7, "hi") → хост пишет в echo → эхо "hi" приходит
        //    обратно кадром DATA(7, "hi") от хоста к релею.
        let _ = outgoing.send(pack_frame(CMD_DATA, 7, b"hi"));
        assert!(
            await_frame(&mut incoming, CMD_DATA, 7, b"hi").await,
            "host tunnel did not forward the echoed frame"
        );

        tunnel.stop().await;
    }

    #[tokio::test]
    async fn guest_tunnel_exposes_remote_room_as_local_port() {
        // Релей принимает ws гостя; кадры гостя → incoming, команды теста → outgoing.
        let (addr, mut incoming, outgoing) = spawn_fake_relay(vec![]).await;

        let mut tunnel = LanGuestTunnel::new(&format!("http://{addr}"), "room2", "tok")
            .with_room_name("Мир теста")
            .with_host_username("ivan")
            // Без multicast-бродкаста — в тестах он только мешает.
            .with_broadcast(false);
        let local_port = tunnel.start().await.unwrap();
        assert_ne!(local_port, 0);

        // Локальный клиент подключается к выставленному порту → гость шлёт OPEN(1).
        let mut client = TcpStream::connect(("127.0.0.1", local_port)).await.unwrap();
        assert!(
            await_frame(&mut incoming, CMD_OPEN, 1, b"").await,
            "guest did not send OPEN frame"
        );

        // Релей → DATA(1, "pong") → гость пишет в локальный клиент.
        let _ = outgoing.send(pack_frame(CMD_DATA, 1, b"pong"));
        let mut buf = [0u8; 16];
        let n = tokio::time::timeout(Duration::from_secs(5), client.read(&mut buf))
            .await
            .expect("timeout waiting for data from guest")
            .unwrap();
        assert_eq!(&buf[..n], b"pong");

        // Релей → CLOSE(1) → гость закрывает поток → клиент читает EOF.
        let _ = outgoing.send(pack_frame(CMD_CLOSE, 1, &[]));
        let mut rest = [0u8; 16];
        let n = tokio::time::timeout(Duration::from_secs(5), client.read(&mut rest))
            .await
            .expect("timeout waiting for EOF after CLOSE")
            .unwrap();
        assert_eq!(n, 0, "expected EOF after CLOSE frame");

        tunnel.stop().await;
    }
}