//! Клиент автообновления для UI (force update splash screen).
//!
//! В dev-сборке (`MOCK_UPDATE`) проверка и скачивание симулируются локально —
//! без обращения к GitHub и без перезапуска лаунчера. Отключить можно параметром
//! `?mockUpdate=0`.

export type SplashPhase =
  | "init"
  | "checking"
  | "update_required"
  | "downloading"
  | "installing"
  | "ready"
  | "error";

export interface UpdateInfo {
  version: string;
  body: string | null;
  size: number;
}

export interface UpdateCheckResult {
  currentVersion: string;
  upToDate: boolean;
  latest: UpdateInfo | null;
}

/** События хода обновления (зеркало Rust `UpdateEvent`). */
export type UpdateEvent =
  | { type: "started"; total: number }
  | { type: "progress"; downloaded: number; total: number }
  | { type: "finished" }
  | { type: "failed"; message: string };

/** Mock-режим: в dev-сборке симулируем новый релиз без сервера обновлений. */
export const MOCK_UPDATE: boolean =
  import.meta.env.DEV &&
  new URLSearchParams(window.location.search).get("mockUpdate") !== "0";

function delay(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

/** Проверка обновлений: mock в dev, иначе POST /api/update/check. */
export async function checkForUpdate(): Promise<UpdateCheckResult> {
  if (MOCK_UPDATE) {
    await delay(900);
    return {
      currentVersion: "1.2.1",
      upToDate: false,
      latest: {
        version: "1.2.2",
        size: 46_800_000,
        body: "- Гардероб: удаление скина теперь полностью отражается в галерее и на сервере.\n- Обновлён splash screen и проверка обновлений.\n- Исправления мелких ошибок и ускорение работы.",
      },
    };
  }
  const resp = await fetch("/api/update/check", { method: "POST" });
  const text = await resp.text();
  let raw: {
    current_version: string;
    up_to_date: boolean;
    latest: { version: string; body: string | null; size: number } | null;
    error: string | null;
  };
  try {
    raw = JSON.parse(text) as typeof raw;
  } catch {
    // Бэкенд вернул не JSON (например, HTML-заглушку со старой версии exe).
    throw new Error(
      `Проверка обновлений не удалась: сервер вернул не JSON (HTTP ${resp.status}). ` +
        "Перезапустите лаунчер через StellariaLoader — он переустановит актуальную версию.",
    );
  }
  if (!resp.ok) {
    throw new Error(raw.error ?? `Проверка обновлений не удалась: HTTP ${resp.status}`);
  }
  if (raw.error) throw new Error(raw.error);
  return {
    currentVersion: raw.current_version,
    upToDate: raw.up_to_date,
    latest: raw.latest,
  };
}

/** Запустить скачивание обновления (реальный путь, события — через SSE). */
export async function startUpdateDownload(): Promise<void> {
  const resp = await fetch("/api/update/download", { method: "POST" });
  if (!resp.ok) {
    const body = (await resp
      .text()
      .then((t) => {
        try {
          return JSON.parse(t) as { error?: string };
        } catch {
          return null;
        }
      })
      .catch(() => null)) as { error?: string } | null;
    throw new Error(body?.error ?? `Не удалось начать обновление: HTTP ${resp.status}`);
  }
}

/** Запросить перезапуск лаунчера (сервер делает spawn + exit). */
export async function relaunchLauncher(): Promise<void> {
  await fetch("/api/update/relaunch", { method: "POST" }).catch(() => undefined);
}

/** Подписаться на SSE события обновления; возвращает функцию отписки. */
export function subscribeUpdateEvents(onEvent: (ev: UpdateEvent) => void): () => void {
  const es = new EventSource("/api/update/events");
  es.onmessage = (ev: MessageEvent<string>) => {
    try {
      onEvent(JSON.parse(ev.data) as UpdateEvent);
    } catch {
      // Пропускаем keepalive/мусор.
    }
  };
  return () => es.close();
}

/** Mock-скачивание: симулирует `started` → `progress` → `finished`. */
export function simulateUpdateDownload(onEvent: (ev: UpdateEvent) => void): () => void {
  const total = 46_800_000;
  const timers: number[] = [];
  let downloaded = 0;
  onEvent({ type: "started", total });
  const tick = window.setInterval(() => {
    downloaded = Math.min(total, downloaded + total * (0.05 + Math.random() * 0.09));
    onEvent({ type: "progress", downloaded: Math.round(downloaded), total });
    if (downloaded >= total) {
      window.clearInterval(tick);
      timers.push(window.setTimeout(() => onEvent({ type: "finished" }), 350));
    }
  }, 140);
  return () => {
    window.clearInterval(tick);
    for (const id of timers) window.clearTimeout(id);
  };
}