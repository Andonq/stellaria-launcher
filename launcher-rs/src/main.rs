//! Точка входа Stellaria Launcher (Rust).
//!
//! Локальный сервер лаунчера слушает порт 18765 (`PREFERRED_PORT`,
//! переопределяется через STELLARIA_PORT), локальный бэкенд Stellaria
//! (Rust `stellaria-backend.exe` на порту 8765) запускается автоматически
//! при необходимости, а UI открывается в нативном окне WebView2 (`wry` + `winit`).
//! Закрытие окна завершает процесс — сервер и запущенный нами бэкенд
//! останавливаются вместе с ним.
//!
//! На Windows процесс работает как GUI-приложение (`windows_subsystem`):
//! консольное окно не показывается, все логи пишутся в файл
//! `<data_dir>\logs\launcher.log` (вместе с выводом автозапущенного бэкенда).

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use stellaria_launcher::config;
use stellaria_launcher::server;

/// Предпочитаемый порт локального сервера лаунчера (зеркало `PREFERRED_PORT`
/// в `launcher/app.py`). Порт 8765 занят игровым бэкендом Stellaria!
const PREFERRED_PORT: u16 = 18765;

fn main() {
    // В GUI-режиме консоли нет — весь вывод (включая логи бэкенда) уходит
    // в файл `<data_dir>\logs\launcher.log`. Если файл недоступен, фолбэк
    // на stderr (полезно при запуске из терминала для отладки).
    let log_file = open_log_file();
    let env_filter = tracing_subscriber::EnvFilter::try_from_default_env()
        .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info"));
    match log_file.as_ref().and_then(|f| f.try_clone().ok()) {
        Some(f) => {
            tracing_subscriber::fmt()
                .with_env_filter(env_filter)
                .with_ansi(false)
                .with_writer(move || f.try_clone().expect("не удалось дублировать лог-файл"))
                .init();
        }
        None => {
            tracing_subscriber::fmt()
                .with_env_filter(env_filter)
                .init();
        }
    }

    // Тихое удаление сборки — вызывается из «Параметры Windows» → «Приложения
    // и возможности»: `stellaria-launcher.exe --uninstall-modpack <slug>`.
    //GUI-окно не создаём: удалили каталог инстанса и вышли.
    if let Some(slug) = uninstall_arg() {
        match stellaria_launcher::uninstall::delete_instance(&slug) {
            Ok(()) => {
                tracing::info!("Сборка удалена: {slug}");
                std::process::exit(0);
            }
            Err(e) => {
                tracing::error!("Не удалось удалить сборку {slug}: {e}");
                std::process::exit(1);
            }
        }
    }

    let cfg = config::load_config();
    tracing::info!("Stellaria Launcher (Rust)");
    tracing::info!("  Data dir : {}", config::get_data_dir().display());
    tracing::info!("  Server   : {}", cfg.server_url);
    tracing::info!("  RAM (MB) : {}", cfg.ram_mb);

    // Порт локального сервера лаунчера (зеркало `_choose_launcher_port`).
    let preferred_port: u16 = std::env::var("STELLARIA_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(PREFERRED_PORT);

    // Если лаунчер уже запущен — просто открываем окно к его адресу и выходим
    // (зеркало `_is_stellaria_launcher_running` + ранний return в `main`).
    if is_launcher_running(preferred_port) {
        let url = format!("http://127.0.0.1:{preferred_port}");
        tracing::info!("Лаунчер уже запущен: {url}");
        #[cfg(windows)]
        run_window(&url);
        #[cfg(not(windows))]
        {
            let _ = open::that(&url);
        }
        return;
    }

    // Автозапуск локального бэкенда Stellaria (зеркало `_maybe_autostart_local_backend`).
    let mut backend = maybe_autostart_local_backend(&cfg.server_url, &log_file);

    // Если предпочитаемый порт занят чужим процессом — берём свободный
    // (зеркало `OSError → _find_free_port`).
    let port = if is_port_free(preferred_port) {
        preferred_port
    } else {
        find_free_port().unwrap_or(preferred_port)
    };
    let url = format!("http://127.0.0.1:{port}");

    // Сервер — в фоновом потоке (аналог блокирующего `uvicorn.run`).
    std::thread::spawn(move || {
        if let Err(e) = server::run_server(port) {
            tracing::error!("Сервер остановлен с ошибкой: {e}");
            std::process::exit(1);
        }
    });

    // Ждём, пока сервер начнёт слушать порт (иначе окно покажет «site can't
    // be reached»). До 15 секунд — обычно занимает доли секунды.
    if !wait_for_server(port, std::time::Duration::from_secs(15)) {
        tracing::error!("Сервер не ответил на {url} за 15 секунд");
        kill_backend(&mut backend);
        std::process::exit(1);
    }

    #[cfg(windows)]
    run_window(&url);

    // Фолбэк для не-Windows платформ: как в Python-версии, открываем
    // страницу в системном браузере и живём, пока процесс не убьют.
    #[cfg(not(windows))]
    {
        if let Err(e) = open::that(&url) {
            tracing::error!("Не удалось открыть {url} в браузере: {e}");
        }
        tracing::info!("UI открыт в браузере: {url} (Ctrl+C — выход)");
        loop {
            std::thread::park();
        }
    }

    // После закрытия окна останавливаем бэкенд, если запускали его сами
    // (зеркало `backend_srv.should_exit = True`).
    kill_backend(&mut backend);
}

/// Аргумент `--uninstall-modpack <slug>` (тихое удаление сборки из
/// «Приложения и возможности» Windows).
fn uninstall_arg() -> Option<String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let idx = args.iter().position(|a| a == "--uninstall-modpack")?;
    args.get(idx + 1)
        .filter(|s| !s.is_empty())
        .cloned()
}

/// Открыть лог-файл `<data_dir>\logs\launcher.log` (дозапись). В GUI-режиме
/// (без консоли) это единственное место, куда попадают логи.
fn open_log_file() -> Option<std::fs::File> {
    let dir = config::get_data_dir().join("logs");
    if std::fs::create_dir_all(&dir).is_err() {
        return None;
    }
    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("launcher.log"))
        .ok()
}

/// Опрашивает `127.0.0.1:<port>` до первого успешного TCP-коннекта или таймаута.
fn wait_for_server(port: u16, timeout: std::time::Duration) -> bool {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let start = std::time::Instant::now();
    while start.elapsed() < timeout {
        if std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(250)).is_ok()
        {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

/// Порт открыт (зеркало `_is_port_open`).
fn is_port_open(port: u16) -> bool {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(400)).is_ok()
}

/// Порт свободен для бинда.
fn is_port_free(port: u16) -> bool {
    !is_port_open(port)
}

/// На этом порту уже работает лаунчер (зеркало `_is_stellaria_launcher_running`:
/// GET `/api/launcher-ping`, в ответе `"stellaria_launcher": true`).
fn is_launcher_running(port: u16) -> bool {
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let mut stream = match std::net::TcpStream::connect_timeout(
        &addr,
        std::time::Duration::from_millis(600),
    ) {
        Ok(s) => s,
        Err(_) => return false,
    };
    let _ = stream.set_read_timeout(Some(std::time::Duration::from_millis(600)));
    let req = format!(
        "GET /api/launcher-ping HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
    );
    if std::io::Write::write_all(&mut stream, req.as_bytes()).is_err() {
        return false;
    }
    let mut buf = String::new();
    if std::io::Read::read_to_string(&mut stream, &mut buf).is_err() {
        return false;
    }
    if !buf.starts_with("HTTP/1.1 200") && !buf.starts_with("HTTP/1.0 200") {
        return false;
    }
    let body = buf.split("\r\n\r\n").nth(1).unwrap_or("");
    serde_json::from_str::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("stellaria_launcher").and_then(|x| x.as_bool()))
        .unwrap_or(false)
}

/// Свободный эфемерный порт (зеркало `_find_free_port`).
fn find_free_port() -> Option<u16> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).ok()?;
    listener.local_addr().ok().map(|a| a.port())
}

/// Найти корень проекта или каталог с данными (`backend-rs` / `server/data`),
/// поднимаясь вверх от exe и от текущей директории.
fn find_root_dir() -> Option<std::path::PathBuf> {
    let mut starts: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(p) = exe.parent() {
            starts.push(p.to_path_buf());
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        starts.push(cwd);
    }
    for start in starts {
        let mut dir = Some(start.as_path());
        for _ in 0..6 {
            let d = dir?;
            if d.join("backend-rs").join("Cargo.toml").is_file()
                || d.join("server").join("data").is_dir()
                || d.join("data").is_dir()
            {
                return Some(d.to_path_buf());
            }
            dir = d.parent();
        }
    }
    None
}

/// Найти бинарник Rust-бэкенда `stellaria-backend.exe` рядом с `stellaria-launcher.exe`
/// или в `target/{release,debug}`.
fn find_backend_binary(root: Option<&std::path::Path>) -> Option<std::path::PathBuf> {
    let exe_name = if cfg!(windows) {
        "stellaria-backend.exe"
    } else {
        "stellaria-backend"
    };
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join(exe_name));
            if let Some(up1) = dir.parent() {
                candidates.push(up1.join("release").join(exe_name));
                candidates.push(up1.join("debug").join(exe_name));
            }
        }
    }
    if let Some(r) = root {
        candidates.push(r.join("target").join("release").join(exe_name));
        candidates.push(r.join("target").join("debug").join(exe_name));
        candidates.push(r.join("backend-rs").join("target").join("release").join(exe_name));
        candidates.push(r.join("backend-rs").join("target").join("debug").join(exe_name));
        candidates.push(r.join(exe_name));
    }
    candidates.into_iter().find(|p| p.is_file())
}

/// Автозапуск локального Rust-бэкенда Stellaria (`stellaria-backend`):
/// только если конфиг указывает на локальные 8765 и порт закрыт.
/// Вывод бэкенда (stdout/stderr) добавляется в лог-файл лаунчера.
fn maybe_autostart_local_backend(
    server_url: &str,
    log_file: &Option<std::fs::File>,
) -> Option<std::process::Child> {
    let url = server_url.trim().trim_end_matches('/');
    if url != "http://127.0.0.1:8765" && url != "http://localhost:8765" {
        return None;
    }
    if is_port_open(8765) {
        return None;
    }
    let root = find_root_dir();
    let backend_bin = find_backend_binary(root.as_deref())?;
    let work_dir = root.unwrap_or_else(|| {
        backend_bin
            .parent()
            .unwrap_or_else(|| std::path::Path::new("."))
            .to_path_buf()
    });
    let mut cmd = std::process::Command::new(&backend_bin);
    cmd.env("STELLARIA_HOST", "0.0.0.0")
        .env("STELLARIA_PORT", "8765")
        .current_dir(&work_dir)
        .stdin(std::process::Stdio::null());
    // Логи бэкенда — в тот же лог-файл, что и лаунчер (append-режим).
    if let Some(f) = log_file {
        if let Ok(out) = f.try_clone() {
            cmd.stdout(std::process::Stdio::from(out));
        }
        if let Ok(err) = f.try_clone() {
            cmd.stderr(std::process::Stdio::from(err));
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // CREATE_NO_WINDOW — не показывать консольное окно бэкенда.
        cmd.creation_flags(0x0800_0000);
    }
    let child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("Не удалось автозапустить бэкенд {}: {e}", backend_bin.display());
            return None;
        }
    };
    tracing::info!("Автозапущен Rust-бэкенд: {}", backend_bin.display());
    // Ждём открытия порта до 3 секунд.
    for _ in 0..30 {
        if is_port_open(8765) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    Some(child)
}

/// Остановить бэкенд, если мы его запустили.
fn kill_backend(backend: &mut Option<std::process::Child>) {
    if let Some(mut child) = backend.take() {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Встроенная иконка приложения — 64×64 PNG (пиксель-логотип Stellaria).
/// Генератор: `scripts/make-icon.ts`.
#[cfg(windows)]
static APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

/// Размер окна по умолчанию и минимум (логические пиксели).
#[cfg(windows)]
const DEFAULT_WINDOW_SIZE: (f64, f64) = (1240.0, 780.0);
#[cfg(windows)]
const MIN_WINDOW_SIZE: (f64, f64) = (920.0, 620.0);

/// Габариты окна для восстановления при следующем запуске: позиция внешнего
/// края + внутренний размер в физических пикселях.
#[cfg(windows)]
#[derive(serde::Serialize, serde::Deserialize)]
struct WindowBounds {
    x: i32,
    y: i32,
    width: u32,
    height: u32,
}

#[cfg(windows)]
fn window_bounds_path() -> std::path::PathBuf {
    config::get_data_dir().join("window_bounds.json")
}

#[cfg(windows)]
fn load_window_bounds() -> Option<WindowBounds> {
    let text = std::fs::read_to_string(window_bounds_path()).ok()?;
    serde_json::from_str(&text).ok()
}

#[cfg(windows)]
fn save_window_bounds(bounds: &WindowBounds) {
    if let Ok(json) = serde_json::to_string(bounds) {
        let _ = std::fs::write(window_bounds_path(), json);
    }
}

/// Позиция попадает в область основного монитора (с допуском на рамку/тень) —
/// иначе сохранённое окно может «уехать» за экран после смены мониторов.
#[cfg(windows)]
fn is_position_on_screen(
    event_loop: &winit::event_loop::ActiveEventLoop,
    pos: winit::dpi::PhysicalPosition<i32>,
) -> bool {
    match event_loop.primary_monitor() {
        Some(m) => {
            let mp = m.position();
            let ms = m.size();
            pos.x >= mp.x - 100
                && pos.y >= mp.y - 100
                && pos.x <= mp.x + ms.width as i32
                && pos.y <= mp.y + ms.height as i32
        }
        None => true,
    }
}

/// Нативное окно с WebView2 на главное окно (только Windows).
#[cfg(windows)]
fn run_window(url: &str) {
    use winit::{
        application::ApplicationHandler,
        event::WindowEvent,
        event_loop::{ActiveEventLoop, EventLoop},
        window::{Window, WindowId},
    };

    struct App {
        url: String,
        window: Option<Window>,
        webview: Option<wry::WebView>,
    }

    impl ApplicationHandler for App {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            let mut attrs = Window::default_attributes()
                .with_title("Stellaria Launcher")
                .with_theme(Some(winit::window::Theme::Dark))
                .with_inner_size(winit::dpi::LogicalSize::new(
                    DEFAULT_WINDOW_SIZE.0,
                    DEFAULT_WINDOW_SIZE.1,
                ))
                .with_min_inner_size(winit::dpi::LogicalSize::new(
                    MIN_WINDOW_SIZE.0,
                    MIN_WINDOW_SIZE.1,
                ))
                .with_visible(true);

            // Иконка окна и элемента задачника — из встроенного PNG.
            if let Ok(img) = image::load_from_memory(APP_ICON_PNG) {
                let rgba = img.to_rgba8();
                let (w, h) = (rgba.width(), rgba.height());
                if let Ok(icon) = winit::window::Icon::from_rgba(rgba.into_raw(), w, h) {
                    attrs = attrs.with_window_icon(Some(icon));
                }
            }

            // Восстанавливаем габариты прошлого окна, если его позиция всё
            // ещё на экране; иначе — дефолтный размер (позицию выберет ОС).
            if let Some(b) = load_window_bounds() {
                let scale = event_loop
                    .primary_monitor()
                    .map(|m| m.scale_factor())
                    .unwrap_or(1.0);
                let w = (b.width as f64 / scale).max(MIN_WINDOW_SIZE.0);
                let h = (b.height as f64 / scale).max(MIN_WINDOW_SIZE.1);
                let pos = winit::dpi::PhysicalPosition::new(b.x, b.y);
                if is_position_on_screen(event_loop, pos) {
                    attrs = attrs
                        .with_inner_size(winit::dpi::LogicalSize::new(w, h))
                        .with_position(winit::dpi::Position::Physical(pos));
                }
            }

            let window = match event_loop.create_window(attrs) {
                Ok(w) => w,
                Err(e) => {
                    tracing::error!("Не удалось создать окно: {e}");
                    event_loop.exit();
                    return;
                }
            };
            let webview = match wry::WebViewBuilder::new()
                .with_background_color((11, 13, 24, 255))
                .with_url(self.url.clone())
                .build(&window)
            {
                Ok(wv) => wv,
                Err(e) => {
                    // WebView2 runtime недоступен — фолбэк на системный браузер.
                    tracing::error!("WebView2 недоступен ({e}), открываю {} в браузере", self.url);
                    let _ = open::that(&self.url);
                    event_loop.exit();
                    return;
                }
            };
            self.window = Some(window);
            self.webview = Some(webview);
        }

        fn window_event(
            &mut self,
            event_loop: &ActiveEventLoop,
            _window_id: WindowId,
            event: WindowEvent,
        ) {
            // Закрытие по крестику/Alt+F4: сохраняем габариты окна, пока оно
            // ещё живо, и выходим из цикла.
            match event {
                WindowEvent::CloseRequested => {
                    if let Some(w) = self.window.as_ref() {
                        if let Ok(pos) = w.outer_position() {
                            let size = w.inner_size();
                            save_window_bounds(&WindowBounds {
                                x: pos.x,
                                y: pos.y,
                                width: size.width,
                                height: size.height,
                            });
                        }
                    }
                    event_loop.exit();
                }
                // В winit 0.30 закрытие окна приходит как `Destroyed`.
                WindowEvent::Destroyed => event_loop.exit(),
                _ => {}
            }
        }
    }

    let event_loop = match EventLoop::new() {
        Ok(el) => el,
        Err(e) => {
            tracing::error!("Не удалось создать event loop: {e}");
            return;
        }
    };
    let mut app = App {
        url: url.to_string(),
        window: None,
        webview: None,
    };
    if let Err(e) = event_loop.run_app(&mut app) {
        tracing::error!("Ошибка event loop: {e}");
    }
    // После закрытия окна main() выходит — фоновый поток с сервером
    // останавливается вместе с процессом.
}