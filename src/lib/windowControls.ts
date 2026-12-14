interface TauriInternals {
  invoke?: (cmd: string, args?: Record<string, unknown>) => Promise<unknown>;
}

interface TauriLegacyWindow {
  minimize?: () => Promise<void> | void;
  toggleMaximize?: () => Promise<void> | void;
  close?: () => Promise<void> | void;
}

interface HostWindowBridge extends Window {
  __TAURI_INTERNALS__?: TauriInternals;
  __TAURI__?: {
    window?: {
      appWindow?: TauriLegacyWindow;
      getCurrentWindow?: () => TauriLegacyWindow;
    };
  };
  ipc?: {
    postMessage?: (msg: string) => void;
  };
}

function getBridge(): HostWindowBridge {
  return window as HostWindowBridge;
}

export async function minimizeWindow(): Promise<void> {
  const w = getBridge();
  try {
    if (w.__TAURI_INTERNALS__?.invoke) {
      await w.__TAURI_INTERNALS__.invoke("plugin:window|minimize");
      return;
    }
    const legacy = w.__TAURI__?.window?.getCurrentWindow?.() ?? w.__TAURI__?.window?.appWindow;
    if (legacy?.minimize) {
      await legacy.minimize();
      return;
    }
    w.ipc?.postMessage?.("minimize");
  } catch {
    // Ignore when running outside Tauri/WebView host
  }
}

export async function toggleMaximizeWindow(): Promise<void> {
  const w = getBridge();
  try {
    if (w.__TAURI_INTERNALS__?.invoke) {
      await w.__TAURI_INTERNALS__.invoke("plugin:window|toggle_maximize");
      return;
    }
    const legacy = w.__TAURI__?.window?.getCurrentWindow?.() ?? w.__TAURI__?.window?.appWindow;
    if (legacy?.toggleMaximize) {
      await legacy.toggleMaximize();
      return;
    }
    if (document.fullscreenElement) {
      await document.exitFullscreen();
    } else if (document.documentElement.requestFullscreen) {
      await document.documentElement.requestFullscreen();
    }
  } catch {
    // Ignore fullscreen restrictions
  }
}

export async function closeWindow(): Promise<void> {
  const w = getBridge();
  try {
    if (w.__TAURI_INTERNALS__?.invoke) {
      await w.__TAURI_INTERNALS__.invoke("plugin:window|close");
      return;
    }
    const legacy = w.__TAURI__?.window?.getCurrentWindow?.() ?? w.__TAURI__?.window?.appWindow;
    if (legacy?.close) {
      await legacy.close();
      return;
    }
    window.close();
  } catch {
    // Ignore when browser blocks window.close()
  }
}
