import { useEffect, useState, type FormEvent } from "react";
import { PxIcon } from "../components/PxIcon";
import { useLauncherStore } from "../state/useLauncherStore";

const RAM_PRESETS = [
  { mb: 4096, label: "4 ГБ" },
  { mb: 6144, label: "6 ГБ" },
  { mb: 8192, label: "8 ГБ" },
  { mb: 12288, label: "12 ГБ" },
];

export function SettingsScreen(): React.ReactElement {
  const activeView = useLauncherStore((s) => s.activeView);
  const snapshot = useLauncherStore((s) => s.snapshot);
  const systemInfo = useLauncherStore((s) => s.systemInfo);

  const closeAllViews = useLauncherStore((s) => s.closeAllViews);
  const saveSettings = useLauncherStore((s) => s.saveSettings);
  const testServer = useLauncherStore((s) => s.testServer);
  const openDataDir = useLauncherStore((s) => s.openDataDir);
  const showToast = useLauncherStore((s) => s.showToast);

  const [ramMb, setRamMb] = useState(4096);
  const [jvmArgs, setJvmArgs] = useState("");
  const [javaOverride, setJavaOverride] = useState("");
  const [serverUrl, setServerUrl] = useState("");
  const [autoLan, setAutoLan] = useState(false);
  const [lanBroadcast, setLanBroadcast] = useState(true);

  useEffect(() => {
    if (!snapshot) return;
    setRamMb(snapshot.ram_mb || 4096);
    setJvmArgs(snapshot.jvm_args || "");
    setJavaOverride(snapshot.java_override || "");
    setServerUrl(snapshot.server_url || "");
    setAutoLan(!!snapshot.auto_lan_share);
    setLanBroadcast(snapshot.lan_broadcast !== false);
  }, [snapshot]);

  const ratio = Math.max(0, Math.min(1, (ramMb - 1024) / (16384 - 1024)));
  const filledSegs = Math.max(1, Math.round(ratio * 12));

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault();
    void saveSettings({
      ram_mb: ramMb,
      server_url: serverUrl.trim(),
      auto_lan_share: autoLan,
      lan_broadcast: lanBroadcast,
      jvm_args: jvmArgs.trim(),
      java_override: javaOverride.trim(),
    });
  };

  return (
    <section
      id="view-settings"
      className={activeView === "settings" ? "full-view" : "full-view hidden"}
    >
      <header className="topbar view-topbar">
        <span className="tb-back-wrap">
          <button
            className="tb-back back-to-lobby-btn"
            type="button"
            onClick={closeAllViews}
          >
            <PxIcon name="chev-l" size={18} />
            Лобби
          </button>
        </span>

        <div className="view-heading">
          <h2>Настройки и Система</h2>
          <div className="meta-text">
            Память ОЗУ, параметры Java и подключение к серверу Stellaria
          </div>
        </div>

        <div className="view-topbar-spacer" />
      </header>

      <form id="settings-form" className="settings-full-grid" onSubmit={handleSubmit}>
        <div className="pad-panel px-box stack">
          <div className="row-between">
            <h3>Память и Java</h3>
            <span id="sys-total-ram" className="badge gold">
              {systemInfo
                ? `На ПК: ${(systemInfo.total_ram_mb / 1024).toFixed(1)} ГБ`
                : "На ПК: — ГБ"}
            </span>
          </div>

          <label className="field">
            <span>
              Выделено для Minecraft:{" "}
              <strong id="ram-value-label">{`${ramMb} МБ (${(ramMb / 1024).toFixed(1)} ГБ)`}</strong>
            </span>
            <input
              type="range"
              id="set-ram-range"
              min={1024}
              max={16384}
              step={512}
              value={ramMb}
              onChange={(e) => setRamMb(parseInt(e.target.value, 10))}
            />
          </label>

          <div id="ram-segments-bar" className="px-seg-bar lg">
            {Array.from({ length: 12 }, (_, idx) => (
              <i key={idx} className={idx < filledSegs ? "on" : ""} />
            ))}
          </div>

          <div className="row-actions">
            {RAM_PRESETS.map((p) => (
              <button
                key={p.mb}
                type="button"
                className="mc-btn mc-btn-dark btn-xs ram-preset-btn"
                data-ram={p.mb}
                onClick={() => setRamMb(p.mb)}
              >
                {p.label}
              </button>
            ))}
          </div>

          <label className="field">
            <span>Аргументы JVM</span>
            <div className="inline-field">
              <input
                type="text"
                id="set-jvm-args"
                className="mc-input"
                placeholder="-XX:+UseG1GC"
                value={jvmArgs}
                onChange={(e) => setJvmArgs(e.target.value)}
              />
              <button
                type="button"
                id="apply-g1gc-btn"
                className="mc-btn mc-btn-dark btn-sm"
                onClick={() => {
                  setJvmArgs(
                    "-XX:+UseG1GC -XX:+UnlockExperimentalVMOptions -XX:G1NewSizePercent=20 -XX:MaxGCPauseMillis=50"
                  );
                  showToast("Подставлены оптимальные флаги G1GC");
                }}
              >
                Оптим. G1GC
              </button>
            </div>
          </label>

          <label className="field">
            <span>Свой путь к javaw.exe (пусто = авто-установка нужной Java)</span>
            <input
              type="text"
              id="set-java-override"
              className="mc-input"
              placeholder="Автоматически"
              value={javaOverride}
              onChange={(e) => setJavaOverride(e.target.value)}
            />
          </label>
        </div>

        <div className="pad-panel px-box stack">
          <div className="row-between">
            <h3>Сервер и Локальная сеть</h3>
            <span
              id="server-ping-badge"
              className={
                systemInfo?.server_online ? "badge cyan" : "badge gold"
              }
            >
              {systemInfo
                ? systemInfo.server_online
                  ? `Онлайн · ${systemInfo.ping_ms ?? 1} мс`
                  : "Сервер недоступен"
                : "Проверка..."}
            </span>
          </div>

          <label className="field">
            <span>URL сервера Stellaria</span>
            <div className="inline-field">
              <input
                type="url"
                id="set-server-url"
                className="mc-input"
                value={serverUrl}
                onChange={(e) => setServerUrl(e.target.value)}
              />
              <button
                type="button"
                id="test-server-btn"
                className="mc-btn mc-btn-dark btn-sm"
                onClick={() => void testServer(serverUrl.trim())}
              >
                Пинг
              </button>
            </div>
          </label>

          <label className="toggle-row">
            <input
              type="checkbox"
              id="set-auto-lan"
              checked={autoLan}
              onChange={(e) => setAutoLan(e.target.checked)}
            />
            <span>
              Автоматически открывать комнату при нажатии «Открыть для сети» в игре
            </span>
          </label>

          <label className="toggle-row">
            <input
              type="checkbox"
              id="set-lan-broadcast"
              checked={lanBroadcast}
              onChange={(e) => setLanBroadcast(e.target.checked)}
            />
            <span>Показывать миры друзей в «Сетевой игре (LAN)» Minecraft</span>
          </label>

          <div className="block-box row-between">
            <div className="meta-text" style={{ minWidth: 0, overflowWrap: "anywhere" }}>
              Папка данных: <span id="set-data-dir">{snapshot?.data_dir || ""}</span>
            </div>
            <button
              type="button"
              id="open-data-dir-btn"
              className="mc-btn mc-btn-dark btn-xs"
              onClick={() => void openDataDir()}
            >
              Открыть папку
            </button>
          </div>

          <div style={{ flex: 1 }} />
          <button type="submit" className="mc-btn mc-btn-emerald btn-full">
            ✓ Сохранить настройки
          </button>
        </div>
      </form>
    </section>
  );
}
