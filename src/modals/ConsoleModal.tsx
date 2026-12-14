import { useEffect, useRef } from "react";
import { IconX } from "../components/Icons";
import { useLauncherStore } from "../state/useLauncherStore";

const EMPTY_LOGS: string[] = [];

export function ConsoleModal(): React.ReactElement | null {
  const consoleOpen = useLauncherStore((s) => s.consoleOpen);
  const logs = useLauncherStore((s) => s.snapshot?.logs ?? EMPTY_LOGS);
  const running = useLauncherStore((s) => !!s.snapshot?.game_running);
  const setConsoleOpen = useLauncherStore((s) => s.setConsoleOpen);
  const stopGame = useLauncherStore((s) => s.stopGame);
  const clearConsoleLogs = useLauncherStore((s) => s.clearConsoleLogs);

  const preRef = useRef<HTMLPreElement | null>(null);

  useEffect(() => {
    if (consoleOpen && preRef.current) {
      preRef.current.scrollTop = preRef.current.scrollHeight;
    }
  }, [consoleOpen, logs.length]);

  if (!consoleOpen) return null;

  return (
    <div
      id="console-modal"
      className="modal-backdrop"
      onClick={(e) => {
        if (e.target === e.currentTarget) setConsoleOpen(false);
      }}
    >
      <div className="modal-card">
        <div className="modal-head">
          <div>
            <h3 className="modal-title">Консоль Minecraft</h3>
            <div className="settings-hint">Логи запуска и обнаружения локальных портов</div>
          </div>
          <div style={{ display: "flex", alignItems: "center", gap: 8 }}>
            {running ? (
              <button
                id="stop-game-btn"
                type="button"
                className="btn-secondary btn-sm btn-danger-ghost"
                onClick={() => void stopGame()}
              >
                Остановить игру
              </button>
            ) : null}
            <button
              id="clear-console-btn"
              type="button"
              className="btn-secondary btn-sm"
              onClick={clearConsoleLogs}
            >
              Очистить
            </button>
            <button
              id="close-console-modal"
              type="button"
              className="btn-icon btn-sm"
              aria-label="Закрыть консоль"
              onClick={() => setConsoleOpen(false)}
            >
              <IconX size={14} />
            </button>
          </div>
        </div>
        <pre id="console-output" ref={preRef} className="console-pre">
          {logs.length ? logs.join("\n") : "Логи запуска пока пусты."}
        </pre>
      </div>
    </div>
  );
}
