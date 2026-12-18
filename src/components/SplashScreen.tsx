import { useCallback, useEffect, useRef, useState } from "react";
import { IconSparkle } from "./Icons";
import {
  MOCK_UPDATE,
  checkForUpdate,
  relaunchLauncher,
  simulateUpdateDownload,
  startUpdateDownload,
  subscribeUpdateEvents,
} from "../lib/updateClient";
import type { SplashPhase, UpdateEvent, UpdateInfo } from "../lib/updateClient";

/** Полноэкранный splash screen: загрузка → проверка обновлений → force update.
 *  Жёстко блокирует UI до `ready`; при сетевой ошибке даёт «Повторить». */
export function SplashScreen({ onDone }: { onDone: () => void }): React.ReactElement {
  const [phase, setPhase] = useState<SplashPhase>("init");
  const [currentVersion, setCurrentVersion] = useState("");
  const [latest, setLatest] = useState<UpdateInfo | null>(null);
  const [downloaded, setDownloaded] = useState(0);
  const [total, setTotal] = useState(0);
  const [error, setError] = useState<string | null>(null);
  const [leaving, setLeaving] = useState(false);
  const cleanupRef = useRef<(() => void) | null>(null);
  const doneRef = useRef(false);

  const finish = useCallback(() => {
    if (doneRef.current) return;
    doneRef.current = true;
    setLeaving(true);
    window.setTimeout(onDone, 330);
  }, [onDone]);

  const runCheck = useCallback(async () => {
    cleanupRef.current?.();
    cleanupRef.current = null;
    setError(null);
    setPhase("checking");
    try {
      const res = await checkForUpdate();
      setCurrentVersion(res.currentVersion);
      if (res.upToDate || !res.latest) {
        setPhase("ready");
        finish();
        return;
      }
      setLatest(res.latest);
      setPhase("update_required");
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
      setPhase("error");
    }
  }, [finish]);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      void runCheck();
    }, 750);
    return () => window.clearTimeout(timer);
  }, [runCheck]);

  useEffect(
    () => () => {
      cleanupRef.current?.();
    },
    [],
  );

  const handleEvent = useCallback(
    (ev: UpdateEvent) => {
      switch (ev.type) {
        case "started":
          setDownloaded(0);
          setTotal(ev.total);
          break;
        case "progress":
          setDownloaded(ev.downloaded);
          setTotal(ev.total);
          break;
        case "finished":
          setPhase("installing");
          if (MOCK_UPDATE) {
            window.setTimeout(finish, 1200);
          } else {
            void relaunchLauncher();
          }
          break;
        case "failed":
          setError(ev.message);
          setPhase("error");
          break;
      }
    },
    [finish],
  );

  const startUpdate = useCallback(() => {
    setPhase("downloading");
    setDownloaded(0);
    setTotal(0);
    if (MOCK_UPDATE) {
      cleanupRef.current = simulateUpdateDownload(handleEvent);
      return;
    }
    startUpdateDownload()
      .then(() => {
        cleanupRef.current = subscribeUpdateEvents(handleEvent);
      })
      .catch((err: unknown) =>
        handleEvent({
          type: "failed",
          message: err instanceof Error ? err.message : String(err),
        }),
      );
  }, [handleEvent]);

  const percent = total > 0 ? Math.min(100, Math.round((downloaded / total) * 100)) : 0;
  const formatMb = (bytes: number): string => (bytes / (1024 * 1024)).toFixed(1);
  const showWelcome = phase === "init" || phase === "checking" || phase === "ready";
  const showCard =
    phase === "update_required" ||
    phase === "downloading" ||
    phase === "installing" ||
    phase === "error";

  return (
    <div
      className={`splash-overlay${leaving ? " is-leaving" : ""}`}
      role="status"
      aria-live="polite"
    >
      <div className="splash-inner">
        <div className="splash-star">
          <IconSparkle size={26} />
        </div>
        <div className="splash-wordmark">STELLARIA</div>
        {showWelcome ? <div className="splash-welcome">Добро пожаловать</div> : null}
        {phase === "init" ? <div className="splash-status">Инициализация...</div> : null}
        {phase === "checking" ? (
          <div className="splash-status">Проверка обновлений...</div>
        ) : null}
      </div>
      {showCard ? (
        <div className="splash-card">
          {phase === "update_required" ? (
            <>
              <div className="splash-card-title">Доступно обновление</div>
              <div className="splash-versions">
                <span className="splash-version-old">v{currentVersion}</span>
                <span className="splash-version-arrow">→</span>
                <span className="splash-version-new">v{latest?.version ?? ""}</span>
              </div>
              {latest?.body ? (
                <div className="splash-changelog">{latest.body}</div>
              ) : null}
              <div className="splash-actions">
                <button type="button" className="btn-primary" onClick={startUpdate}>
                  Обновить
                </button>
              </div>
            </>
          ) : null}
          {phase === "downloading" ? (
            <>
              <div className="splash-card-title">Скачивание обновления</div>
              <div className="splash-progress-track">
                <div className="splash-progress-fill" style={{ width: `${percent}%` }} />
              </div>
              <div className="splash-progress-meta">
                <span>
                  {formatMb(downloaded)} / {formatMb(total)} МБ
                </span>
                <span>{percent}%</span>
              </div>
            </>
          ) : null}
          {phase === "installing" ? (
            <>
              <div className="splash-card-title">Установка обновления</div>
              <div className="splash-status">
                {MOCK_UPDATE ? "Перезапуск..." : "Обновление установлено. Перезапуск..."}
              </div>
            </>
          ) : null}
          {phase === "error" ? (
            <>
              <div className="splash-card-title">Не удалось обновиться</div>
              <div className="splash-error">{error ?? "Неизвестная ошибка."}</div>
              <div className="splash-actions">
                <button type="button" className="btn-primary" onClick={() => void runCheck()}>
                  Повторить
                </button>
                <button type="button" className="btn-secondary" onClick={finish}>
                  Продолжить без обновления
                </button>
              </div>
            </>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}