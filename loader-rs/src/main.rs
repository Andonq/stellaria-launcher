//! Точка входа Stellaria Loader:
//! показывает космическое окно с выбором папки установки и прогрессом обновления,
//! скачивает `StellariaLauncher-win64.zip` с GitHub Releases и запускает лаунчер.

#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

use std::path::{Path, PathBuf};
use std::process::Command;

use stellaria_loader::{
    create_shortcuts, ensure_latest_launcher, get_data_dir, loader_config_path,
    read_shortcut_opts, save_install_dir, DEFAULT_DIRECT_DOWNLOAD_URL, DEFAULT_RELEASES_API_URL,
    LAUNCHER_EXE_NAME,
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
    FolderPicked(String),
    Progress { msg: String, pct: u8 },
    Ready(PathBuf),
    Error(String),
}

#[cfg(windows)]
fn pick_folder_dialog(initial_dir: &Path) -> Option<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows::core::PCWSTR;
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{
        FileOpenDialog, IFileOpenDialog, SHCreateItemFromParsingName, IShellItem,
        FOS_FORCEFILESYSTEM, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, SIGDN_FILESYSPATH,
    };

    unsafe {
        let hr_init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let should_uninit = hr_init.is_ok();

        let result = (|| -> Option<PathBuf> {
            let dialog: IFileOpenDialog =
                CoCreateInstance(&FileOpenDialog, None, CLSCTX_ALL).ok()?;
            let opts = dialog.GetOptions().ok()?;
            dialog
                .SetOptions(opts | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_PATHMUSTEXIST)
                .ok()?;

            let title: Vec<u16> = "Выберите папку для установки Stellaria Launcher\0"
                .encode_utf16()
                .collect();
            let _ = dialog.SetTitle(PCWSTR(title.as_ptr()));

            if initial_dir.exists() {
                let mut wide: Vec<u16> = initial_dir.as_os_str().encode_wide().collect();
                wide.push(0);
                if let Ok(item) =
                    SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wide.as_ptr()), None)
                {
                    let _ = dialog.SetFolder(&item);
                }
            }

            dialog.Show(None).ok()?;
            let item = dialog.GetResult().ok()?;
            let raw_ptr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let mut len = 0usize;
            while *raw_ptr.0.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(raw_ptr.0, len);
            let path = PathBuf::from(OsString::from_wide(slice));
            CoTaskMemFree(Some(raw_ptr.0 as *const _));
            Some(path)
        })();

        if should_uninit {
            CoUninitialize();
        }
        result
    }
}

#[cfg(windows)]
fn loader_html(
    initial_dir: &Path,
    already_installed: bool,
    opt_desktop: bool,
    opt_taskbar: bool,
) -> String {
    use base64::Engine;
    let desk_attr = if opt_desktop { "checked" } else { "" };
    let task_attr = if opt_taskbar { "checked" } else { "" };
    let icon_b64 = base64::engine::general_purpose::STANDARD.encode(APP_ICON_PNG);
    let initial_json = serde_json::to_string(&initial_dir.display().to_string())
        .unwrap_or_else(|_| "\"\"".to_string());
    let btn_label = if already_installed {
        "Проверить обновления и запустить"
    } else {
        "Установить и запустить"
    };
    let hint_text = if already_installed {
        "Лаунчер найден в этой папке · Вы можете выбрать другую или запустить"
    } else {
        "В выбранную папку будут распакованы StellariaLauncher.exe и ui/"
    };

    format!(
        r#"<!doctype html>
<html lang="ru">
<head>
<meta charset="utf-8" />
<style>
  * {{ box-sizing: border-box; }}
  html, body {{
    margin: 0; width: 100%; height: 100%; overflow: hidden;
    background: radial-gradient(circle at 30% 15%, #192149 0%, #090b17 65%, #05060d 100%);
    color: #e2e8f0;
    font-family: "Segoe UI", system-ui, sans-serif;
  }}
  .frame {{
    width: 100%; height: 100%;
    padding: 20px 24px;
    border: 2px solid #2b386b;
    display: flex; flex-direction: column; justify-content: space-between;
  }}
  .head {{ display: flex; align-items: center; gap: 14px; }}
  .head img {{ width: 42px; height: 42px; image-rendering: pixelated; border-radius: 8px; }}
  .title {{ font-size: 17px; font-weight: 800; letter-spacing: 0.08em; color: #3be2f5; }}
  .sub {{ font-size: 12px; color: #94a3b8; margin-top: 2px; }}
  .field-label {{ font-size: 12px; font-weight: 600; color: #cbd5e1; margin-bottom: 6px; }}
  .path-row {{ display: flex; gap: 8px; }}
  input[type="text"] {{
    flex: 1; min-width: 0; padding: 8px 10px;
    border-radius: 6px; border: 1px solid #33468a;
    background: #0b1024; color: #f8fafc; font-size: 12px; outline: none;
  }}
  input[type="text"]:focus {{ border-color: #3be2f5; }}
  input[type="text"]:disabled {{ opacity: 0.6; }}
  .hint {{ font-size: 11px; color: #94a3b8; margin-top: 5px; }}
  .opts {{ display: flex; flex-direction: column; gap: 7px; margin-top: 10px; }}
  .opt {{ display: flex; align-items: center; gap: 8px; font-size: 12px; color: #cbd5e1; cursor: pointer; user-select: none; }}
  .opt input {{ accent-color: #3be2f5; width: 14px; height: 14px; }}
  .status-row {{ display: flex; justify-content: space-between; align-items: baseline; font-size: 12px; margin-bottom: 7px; gap: 10px; }}
  #status {{ color: #cbd5e1; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }}
  #pct {{ color: #3be2f5; font-weight: 700; font-variant-numeric: tabular-nums; flex-shrink: 0; }}
  .bar-wrap {{
    width: 100%; height: 10px; background: #0f152e;
    border: 1px solid #2d3e7a; border-radius: 6px; overflow: hidden;
  }}
  #bar {{
    width: 0%; height: 100%;
    background: linear-gradient(90deg, #06b6d4 0%, #3be2f5 60%, #34d399 100%);
    transition: width 0.18s ease;
  }}
  #err-box {{
    display: none; margin-top: 8px; padding: 8px 10px;
    background: rgba(244, 63, 94, 0.14); border: 1px solid #fb7185;
    border-radius: 8px; font-size: 11px; color: #fecdd3;
    max-height: 46px; overflow-y: auto;
  }}
  .actions {{ display: flex; gap: 8px; justify-content: flex-end; align-items: center; }}
  button {{
    padding: 8px 14px; border-radius: 6px; border: 1px solid #33468a;
    background: #13224a; color: #e2e8f0; font-size: 12px; font-weight: 600; cursor: pointer;
  }}
  button:hover:not(:disabled) {{ border-color: #3be2f5; }}
  button:disabled {{ opacity: 0.55; cursor: default; }}
  button.primary {{ background: #0891b2; border-color: #3be2f5; color: #fff; }}
</style>
</head>
<body>
  <div class="frame">
    <div class="head">
      <img src="data:image/png;base64,{icon_b64}" alt="" />
      <div>
        <div class="title">STELLARIA LOADER</div>
        <div class="sub">Установка и автообновление лаунчера</div>
      </div>
    </div>

    <div>
      <div class="field-label">Папка установки лаунчера:</div>
      <div class="path-row">
        <input id="install-dir" type="text" />
        <button id="browse-btn" type="button" onclick="onBrowse()">Обзор...</button>
      </div>
      <div class="hint" id="hint">{hint_text}</div>
      <div class="opts">
        <label class="opt"><input id="opt-desktop" type="checkbox" {desk_attr} /> Ярлык на рабочем столе</label>
        <label class="opt"><input id="opt-taskbar" type="checkbox" {task_attr} /> Закрепить на панели задач</label>
      </div>
    </div>

    <div>
      <div id="progress-block" style="display:none; margin-bottom:10px;">
        <div class="status-row">
          <span id="status">Подготовка...</span>
          <span id="pct">0%</span>
        </div>
        <div class="bar-wrap"><div id="bar"></div></div>
      </div>
      <div id="err-box"></div>
      <div class="actions">
        <button id="close-btn" type="button" onclick="window.ipc.postMessage('close')">Закрыть</button>
        <button id="start-btn" class="primary" type="button" onclick="onStart()">{btn_label}</button>
      </div>
    </div>
  </div>
<script>
  var dirInput = document.getElementById('install-dir');
  dirInput.value = {initial_json};

  function setBusy(busy) {{
    dirInput.disabled = busy;
    document.getElementById('browse-btn').disabled = busy;
    document.getElementById('start-btn').disabled = busy;
  }}

  function onBrowse() {{
    window.ipc.postMessage('browse:' + dirInput.value);
  }}

  function onStart() {{
    var p = dirInput.value.trim();
    if (!p) return;
    document.getElementById('err-box').style.display = 'none';
    document.getElementById('progress-block').style.display = 'block';
    setBusy(true);
    var d = document.getElementById('opt-desktop').checked ? '1' : '0';
    var t = document.getElementById('opt-taskbar').checked ? '1' : '0';
    window.ipc.postMessage('start:' + p + '|' + d + '|' + t);
  }}

  window.__setDir = function(p) {{
    if (p) dirInput.value = p;
  }};

  window.__setProgress = function(msg, pct) {{
    document.getElementById('err-box').style.display = 'none';
    document.getElementById('progress-block').style.display = 'block';
    document.getElementById('status').textContent = msg;
    document.getElementById('pct').textContent = pct + '%';
    document.getElementById('bar').style.width = pct + '%';
  }};

  window.__setError = function(msg) {{
    setBusy(false);
    document.getElementById('start-btn').textContent = 'Повторить';
    document.getElementById('progress-block').style.display = 'block';
    document.getElementById('status').textContent = 'Ошибка обновления';
    var eb = document.getElementById('err-box');
    eb.textContent = msg;
    eb.style.display = 'block';
  }};
</script>
</body>
</html>"#
    )
}

#[cfg(windows)]
fn start_update_worker(
    install_dir: PathBuf,
    desktop: bool,
    taskbar: bool,
    proxy: winit::event_loop::EventLoopProxy<LoaderEvent>,
) {
    std::thread::spawn(move || {
        let _ = save_install_dir(&install_dir, desktop, taskbar);
        let res = ensure_latest_launcher(
            &install_dir,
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
                // Ярлыки — best effort: ошибка не должна мешать запуску.
                let _ = create_shortcuts(&exe_path, desktop, taskbar);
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

    const W: f64 = 520.0;
    const H: f64 = 352.0;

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

            let initial_dir = get_data_dir();
            let already_installed = initial_dir.join(LAUNCHER_EXE_NAME).is_file()
                && initial_dir.join("ui").join("index.html").is_file();
            let (opt_desktop, opt_taskbar) = read_shortcut_opts(&loader_config_path());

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
                    if let Ok(exe) = ensure_latest_launcher(
                        &initial_dir,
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
                .with_html(loader_html(
                    &initial_dir,
                    already_installed,
                    opt_desktop,
                    opt_taskbar,
                ))
                .with_ipc_handler(move |req| {
                    let body = req.body().as_str();
                    if let Some(cur) = body.strip_prefix("browse:") {
                        let start_dir = PathBuf::from(cur.trim());
                        let proxy2 = ipc_proxy.clone();
                        std::thread::spawn(move || {
                            if let Some(chosen) = pick_folder_dialog(&start_dir) {
                                let final_dir = if chosen
                                    .file_name()
                                    .and_then(|n| n.to_str())
                                    .map(|s| s.eq_ignore_ascii_case("Stellaria"))
                                    .unwrap_or(false)
                                    || chosen.join(LAUNCHER_EXE_NAME).is_file()
                                {
                                    chosen
                                } else {
                                    chosen.join("Stellaria")
                                };
                                let _ = proxy2.send_event(LoaderEvent::FolderPicked(
                                    final_dir.display().to_string(),
                                ));
                            }
                        });
                    } else if let Some(rest) = body.strip_prefix("start:") {
                        let mut it = rest.split('|');
                        let chosen = PathBuf::from(it.next().unwrap_or("").trim());
                        let desk = it.next().map(|v| v.trim() == "1").unwrap_or(true);
                        let task = it.next().map(|v| v.trim() == "1").unwrap_or(true);
                        if !chosen.as_os_str().is_empty() {
                            let _ = ipc_proxy.send_event(LoaderEvent::Progress {
                                msg: "Проверка обновлений Stellaria...".to_string(),
                                pct: 5,
                            });
                            start_update_worker(chosen, desk, task, ipc_proxy.clone());
                        }
                    } else if body == "close" {
                        std::process::exit(0);
                    }
                })
                .build(&window)
            {
                Ok(wv) => wv,
                Err(_) => {
                    drop(window);
                    if let Ok(exe) = ensure_latest_launcher(
                        &initial_dir,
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
        }

        fn user_event(&mut self, event_loop: &ActiveEventLoop, event: LoaderEvent) {
            match event {
                LoaderEvent::FolderPicked(path_str) => {
                    if let Some(wv) = &self.webview {
                        let js_path =
                            serde_json::to_string(&path_str).unwrap_or_else(|_| "\"\"".into());
                        let _ = wv.evaluate_script(&format!(
                            "window.__setDir && window.__setDir({js_path});"
                        ));
                    }
                }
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
