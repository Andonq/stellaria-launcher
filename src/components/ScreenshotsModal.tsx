import { useEffect, useState } from "react";
import { IconCheck, IconCopy, IconX } from "./Icons";
import { api } from "../lib/api";
import { useLauncherStore } from "../state/useLauncherStore";

interface ShotItem {
  name: string;
  size: number;
  modified_ms: number;
}

export function screenshotUrl(slug: string, name: string): string {
  return `/api/modpacks/${encodeURIComponent(slug)}/screenshots/${encodeURIComponent(name)}`;
}

/**
 * Модалка «Скриншоты сборки»: сетка превью из instances/<slug>/screenshots.
 * Клик по миниатюре копирует картинку в буфер обмена (ClipboardItem)
 * и коротко показывает галочку «Скопировано».
 */
export function ScreenshotsModal({
  slug,
  packName,
  onClose,
}: {
  slug: string;
  packName: string;
  onClose: () => void;
}): React.ReactElement {
  const showToast = useLauncherStore((s) => s.showToast);
  const [shots, setShots] = useState<ShotItem[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copiedName, setCopiedName] = useState<string | null>(null);

  useEffect(() => {
    let alive = true;
    setShots(null);
    setError(null);
    api<{ screenshots: ShotItem[] }>(
      `/api/modpacks/${encodeURIComponent(slug)}/screenshots`
    )
      .then((res) => {
        if (alive) setShots(res.screenshots || []);
      })
      .catch((err) => {
        if (alive) setError(err instanceof Error ? err.message : String(err));
      });
    return () => {
      alive = false;
    };
  }, [slug]);

  // Esc закрывает модалку и не трогает остальные экраны (capture-фаза).
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      e.stopPropagation();
      onClose();
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [onClose]);

  const copyShot = async (shot: ShotItem) => {
    const url = screenshotUrl(slug, shot.name);
    try {
      const res = await fetch(url);
      const blob = await res.blob();
      if (typeof ClipboardItem === "undefined" || !navigator.clipboard?.write) {
        window.open(url, "_blank");
        showToast("Буфер обмена недоступен — открыл скриншот в новой вкладке");
        return;
      }
      await navigator.clipboard.write([
        new ClipboardItem({ "image/png": blob }),
      ]);
      setCopiedName(shot.name);
      window.setTimeout(
        () => setCopiedName((cur) => (cur === shot.name ? null : cur)),
        1500
      );
      showToast("Скриншот скопирован в буфер обмена");
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "error");
    }
  };

  return (
    <div
      className="shots-overlay"
      role="dialog"
      aria-modal="true"
      aria-label="Скриншоты сборки"
      onClick={onClose}
    >
      <div className="shots-modal" onClick={(e) => e.stopPropagation()}>
        <div className="card-head">
          <div className="card-title-group">
            <h2 className="card-title">Скриншоты</h2>
            <span className="settings-hint">{packName}</span>
          </div>
          <button
            type="button"
            className="btn-icon btn-sm"
            aria-label="Закрыть"
            onClick={onClose}
          >
            <IconX size={14} />
          </button>
        </div>

        <div className="shots-body">
          {error ? <div className="error-banner">{error}</div> : null}
          {!error && shots === null ? (
            <div className="shots-empty">Загрузка…</div>
          ) : null}
          {shots !== null && !shots.length ? (
            <div className="shots-empty">
              В этой сборке пока нет скриншотов — они появляются после игры.
            </div>
          ) : null}
          {shots !== null && shots.length ? (
            <div className="shots-grid">
              {shots.map((shot) => (
                <button
                  key={shot.name}
                  type="button"
                  className="shots-tile"
                  title={`${shot.name} — нажмите, чтобы скопировать`}
                  onClick={() => void copyShot(shot)}
                >
                  <img
                    src={screenshotUrl(slug, shot.name)}
                    alt={shot.name}
                    loading="lazy"
                  />
                  <span
                    className={`shots-tile-action${
                      copiedName === shot.name ? " done" : ""
                    }`}
                  >
                    {copiedName === shot.name ? (
                      <IconCheck size={12} />
                    ) : (
                      <IconCopy size={12} />
                    )}
                    <span>
                      {copiedName === shot.name ? "Скопировано" : "Копировать"}
                    </span>
                  </span>
                </button>
              ))}
            </div>
          ) : null}
        </div>
      </div>
    </div>
  );
}