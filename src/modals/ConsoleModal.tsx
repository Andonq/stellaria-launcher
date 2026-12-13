import { useEffect, useRef } from "react";
import { useLauncherStore } from "../state/useLauncherStore";

const EMPTY_LOGS: string[] = [];

export function ConsoleModal(): React.ReactElement {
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

  return (
    <div
      id="console-modal"
      className={consoleOpen ? "modal-backdrop" : "modal-backdrop hidden"}
      onClick={(e) => {
        if (e.target === e.currentTarget) setConsoleOpen(false);
      }}
    >
      <div className="modal-window px-box">
        <div className="modal-header">
          <div>
            <h3>Консоль Minecraft</h3>
            <div className="meta-text">
              Логи запуска игры и обнаружения локальных портов
            </div>
          </div>
          <div className="row-actions">
            <button
              id="stop-game-btn"
              className={running ? "mc-btn mc-btn-danger btn-sm" : "mc-btn mc-btn-danger btn-sm hidden"}
              type="button"
              onClick={() => void stopGame()}
            >
              ■ Остановить игру
            </button>
            <button
              id="clear-console-btn"
              className="mc-btn mc-btn-dark btn-sm"
              type="button"
              onClick={clearConsoleLogs}
            >
              Очистить
            </button>
            <button
              id="close-console-modal"
              className="mc-btn mc-btn-dark btn-sm"
              type="button"
              onClick={() => setConsoleOpen(false)}
            >
              ✕
            </button>
          </div>
        </div>
        <pre id="console-output" ref={preRef} className="console-output">
          {logs.join("\n")}
        </pre>
      </div>
    </div>
  );
}
