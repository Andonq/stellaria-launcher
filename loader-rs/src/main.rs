//! Точка входа Stellaria Loader:
//! показывает космическое окно загрузки с прогрессом обновления,
//! проверяет последнюю версию `StellariaLauncher.exe` на GitHub Releases
//! и запускает актуальный клиент лаунчера.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use std::path::PathBuf;
use std::process::Command;

use stellaria_loader::{
    ensure_latest_launcher, get_data_dir, DEFAULT_DIRECT_DOWNLOAD_URL, DEFAULT_RELEASES_API_URL,
};

fn spawn_launcher(exe_path: &PathBuf) -> Result<(), String> {
    let mut cmd = Command::new(exe_path);
    if let Some(parent) = exe_path.parent() {
        cmd.current_dir(parent);
    }
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("Не удалось запустить {}: {e}", exe_path.display()))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--check-only") {
        let data_dir = get_data_dir();
        match ensure_latest_launcher(
            &data_dir,
            DEFAULT_RELEASES_API_URL,
            DEFAULT_DIRECT_DOWNLOAD_URL,
            |msg, pct| {
                println!("[{pct:>3}%] {msg}");
            },
        ) {
            Ok(exe_path) => {
                println!("READY: {}", exe_path.display());
                return;
            }
            Err(err) => {
                eprintln!("ERROR: {err}");
                std::process::exit(1);
            }
        }
    }

    #[cfg(windows)]
    run_gui_loader();

    #[cfg(not(windows))]
    {
        let data_dir = get_data_dir();
        match ensure_latest_launcher(
            &data_dir,
            DEFAULT_RELEASES_API_URL,
            DEFAULT_DIRECT_DOWNLOAD_URL,
            |msg, pct| println!("[{pct:>3}%] {msg}"),
        ) {
            Ok(exe_path) => {
                let _ = spawn_launcher(&exe_path);
            }
            Err(err) => {
                eprintln!("Ошибка запуска Stellaria Loader: {err}");
                std::process::exit(1);
            }
        }
    }
}

#[cfg(windows)]
static APP_ICON_PNG: &[u8] = include_bytes!("../../launcher-rs/assets/icon.png");

#[cfg(windows)]
enum LoaderEvent {
    Progress { msg: String, pct: u8 },
    Ready(PathBuf),
    Error(String),
}

#[cfg(windows)]
fn loader_html() -> String {
    use base64::Engine;
    let icon_b64 = base64::engine::general_purpose::STANDARD.encode(APP_ICON_PNG);
    format!(
        r#"<!doctype html>
<html lang="ru">
<head>
<meta charset="utf-8" />
<style>
  * {{ box-sizing: border-box; user-select: none; }}
  html, body {{
    margin: 0; width: 100%; height: 100%; overflow: hidden;
    background: radial-gradient(circle at 30% 15%, #192149 0%, #090b17 65%, #05060d 100%);
    color: #e2e8f0;
    font-family: "Segoe UI", system-ui, sans-serif;
  }}
  .frame {{
    width: 100%; height: 100%;
    padding: 22px 24px;
    border: 2px solid #2b386b;
    display: flex; flex-direction: column; justify-content: space-between;
  }}
  .head {{ display: flex; align-items: center; gap: 14px; }}
  .head img {{ width: 42px; height: 42px; image-rendering: pixelated; border-radius: 8px; }}
  .title {{ font-size: 17px; font-weight: 800; letter-spacing: 0.08em; color: #3be2f5; }}
  .sub {{ font-size: 12px; color: #94a3b8; margin-top: 2px; }}
  .status-row {{ display: flex; justify-content: space-between; align-items: baseline; font-size: 12px; margin-bottom: 8px; gap: 10px; }}
  #status {{ color: #cbd5e1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }}
  #pct {{ color: #3be2f5; font-weight: 700; font-variant-numeric: tabular-nums; flex-shrink: 0; }}
  .bar-wrap {{
    width: 100%; height: 12px; background: #0f152e;
    border: 1px solid #2d3e7a; border-radius: 6px; overflow: hidden;
  }}
  #bar {{
    width: 8%; height: 100%;
    background: linear-gradient(90deg, #06b6d4 0%, #3be2f5 60%, #34d399 100%);
    transition: width 0.18s ease;
  }}
  #err-box {{
    display: none; margin-top: 10px; padding: 10px 12px;
    background: rgba(244, 63, 94, 0.14); border: 1px solid #fb7185;
    border-radius: 8px; font-size: 12px; color: #fecdd3;
  }}
  .actions {{ display: none; gap: 8px; margin-top: 10px; justify-content: flex-end; }}
  button {{
    padding: 6px 14px; border-radius: 6px; border: 1px solid #3be2f5;
    background: #13224a; color: #e2e8f0; font-size: 12px; font-weight: 600; cursor: pointer;
  }}
  button.primary {{ background: #0891b2; border-color: #3be2f5; color: #fff; }}
</style>
</head>
<body>
  <div class="frame">
    <div class="head">
      <img src="data:image/png;base64,{icon_b64}" alt="" />
      <div>
        <div class="title">STELLARIA LOADER</div>
        <div class="sub">Автообновление и запуск лаунчера</div>
      </div>
    </div>

    <div>
      <div class="status-row">
        <span id="status">Инициализация загрузчика...</span>
        <span id="pct">0%</span>
      </div>
      <div class="bar-wrap"><div id="bar"></div></div>
      <div id="err-box"></div>
      <div class="actions" id="actions">
        <button class="primary" type="button" onclick="window.ipc.postMessage('retry')">Повторить</button>
        <button type="button" onclick="window.ipc.postMessage('close')">Закрыть</button>
      </div>
    </div>
  </div>
<script>
  window.__setProgress = function(msg, pct) {{
    document.getElementById('err-box').style.display = 'none';
    document.getElementById('actions').style.display = 'none';
    document.getElementById('status').textContent = msg;
    document.getElementById('pct').textContent = pct + '%';
    document.getElementById('bar').style.width = pct + '%';
  }};
  window.__setError = function(msg) {{
    document.getElementById('status').textContent = 'Ошибка обновления';
    var eb = document.getElementById('err-box');
    eb.textContent = msg;
    eb.style.display = 'block';
    document.getElementById('actions').style.display = 'flex';
  }};
</script>
</body>
</html>"#
    )
}

#[cfg(windows)]
fn start_update_worker(proxy: winit::event_loop::EventLoopProxy<LoaderEvent>) {
    std::thread::spawn(move || {
        let data_dir = get_data_dir();
        let res = ensure_latest_launcher(
            &data_dir,
            DEFAULT_RELEASES_API_URL,
            DEFAULT_DIRECT_DOWNLOAD_URL,
            |msg, pct| {
                let _ = proxy.send_event(LoaderEvent::Progress {
                    msg: msg.to_string(),
                    pct,
                });
            },
        );
        match res {
            Ok(exe_path) => {
                let _ = proxy.send_event(LoaderEvent::Ready(exe_path));
            }
            Err(err) => {
                let _ = proxy.send_event(LoaderEvent::Error(err));
            }
        }
    });
}

#[cfg(windows)]
fn run_gui_loader() {
    use winit::{
        application::ApplicationHandler,
        event::WindowEvent,
        event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
        window::{Window, WindowId},
    };

    const W: f64 = 460.0;
    const H: f64 = 250.0;

    struct App {
        proxy: EventLoopProxy<LoaderEvent>,
        window: Option<Window>,
        webview: Option<wry::WebView>,
        started: bool,
    }

    impl ApplicationHandler<LoaderEvent> for App {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            if self.started {
                return;
            }
            self.started = true;

            let mut attrs = Window::default_attributes()
                .with_title("Stellaria Loader")
                .with_theme(Some(winit::window::Theme::Dark))
                .with_decorations(false)
                .with_resizable(false)
                .with_inner_size(winit::dpi::LogicalSize::new(W, H))
                .with_visible(true);

            if let Ok(img) = image::load_from_memory(APP_ICON_PNG) {
                let rgba = img.to_rgba8();
                let (w, h) = (rgba.width(), rgba.height());
                if let Ok(icon) = winit::window::Icon::from_rgba(rgba.into_raw(), w, h) {
                    attrs = attrs.with_window_icon(Some(icon));
                }
            }

            if let Some(m) = event_loop.primary_monitor() {
                let scale = m.scale_factor();
                let mp = m.position();
                let ms = m.size();
                let px_w = (W * scale) as i32;
                let px_h = (H * scale) as i32;
                let x = mp.x + ((ms.width as i32 - px_w) / 2).max(0);
                let y = mp.y + ((ms.height as i32 - px_h) / 2).max(0);
                attrs = attrs.with_position(winit::dpi::Position::Physical(
                    winit::dpi::PhysicalPosition::new(x, y),
                ));
            }

            let window = match event_loop.create_window(attrs) {
                Ok(w) => w,
                Err(_) => {
                    // Фолбэк без окна
                    if let Ok(exe) = ensure_latest_launcher(
                        &get_data_dir(),
                        DEFAULT_RELEASES_API_URL,
                        DEFAULT_DIRECT_DOWNLOAD_URL,
                        |_, _| {},
                    ) {
                        let _ = spawn_launcher(&exe);
                    }
                    event_loop.exit();
                    return;
                }
            };

            let ipc_proxy = self.proxy.clone();
            let webview = match wry::WebViewBuilder::new()
                .with_background_color((7, 8, 17, 255))
                .with_html(loader_html())
                .with_ipc_handler(move |req| {
                    let body = req.body().as_str();
                    if body == "retry" {
                        let _ = ipc_proxy.send_event(LoaderEvent::Progress {
                            msg: "Повторная проверка обновлений...".to_string(),
                            pct: 5,
                        });
                        start_update_worker(ipc_proxy.clone());
                    } else if body == "close" {
                        std::process::exit(0);
                    }
                })
                .build(&window)
            {
                Ok(wv) => wv,
                Err(_) => {
                    // Если на ПК нет WebView2 — всё равно тихо обновляем и запускаем лаунчер
                    drop(window);
                    if let Ok(exe) = ensure_latest_launcher(
                        &get_data_dir(),
                        DEFAULT_RELEASES_API_URL,
                        DEFAULT_DIRECT_DOWNLOAD_URL,
                        |_, _| {},
                    ) {
                        let _ = spawn_launcher(&exe);
                    }
                    event_loop.exit();
                    return;
                }
            };

            self.window = Some(window);
            self.webview = Some(webview);
            start_update_worker(self.proxy.clone());
        }

        fn user_event(&mut self, event_loop: &ActiveEventLoop, event: LoaderEvent) {
            match event {
                LoaderEvent::Progress { msg, pct } => {
                    if let Some(wv) = &self.webview {
                        let js_msg = serde_json::to_string(&msg).unwrap_or_else(|_| "\"\"".into());
                        let _ = wv.evaluate_script(&format!(
                            "window.__setProgress && window.__setProgress({js_msg}, {pct});"
                        ));
                    }
                }
                LoaderEvent::Ready(exe_path) => {
                    if let Err(err) = spawn_launcher(&exe_path) {
                        if let Some(wv) = &self.webview {
                            let js_err =
                                serde_json::to_string(&err).unwrap_or_else(|_| "\"Ошибка\"".into());
                            let _ = wv.evaluate_script(&format!(
                                "window.__setError && window.__setError({js_err});"
                            ));
                        }
                        return;
                    }
                    event_loop.exit();
                }
                LoaderEvent::Error(err) => {
                    if let Some(wv) = &self.webview {
                        let js_err =
                            serde_json::to_string(&err).unwrap_or_else(|_| "\"Ошибка\"".into());
                        let _ = wv.evaluate_script(&format!(
                            "window.__setError && window.__setError({js_err});"
                        ));
                    }
                }
            }
        }

        fn window_event(
            &mut self,
            event_loop: &ActiveEventLoop,
            _window_id: WindowId,
            event: WindowEvent,
        ) {
            match event {
                WindowEvent::CloseRequested | WindowEvent::Destroyed => event_loop.exit(),
                _ => {}
            }
        }
    }

    let Ok(event_loop) = EventLoop::<LoaderEvent>::with_user_event().build() else {
        if let Ok(exe) = ensure_latest_launcher(
            &get_data_dir(),
            DEFAULT_RELEASES_API_URL,
            DEFAULT_DIRECT_DOWNLOAD_URL,
            |_, _| {},
        ) {
            let _ = spawn_launcher(&exe);
        }
        return;
    };
    let proxy = event_loop.create_proxy();
    let mut app = App {
        proxy,
        window: None,
        webview: None,
        started: false,
    };
    let _ = event_loop.run_app(&mut app);
}
