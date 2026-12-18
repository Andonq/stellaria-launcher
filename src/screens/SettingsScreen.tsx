import { useEffect, useState, type FormEvent } from "react";
import { IconCpu, IconFolder, IconGlobe, IconSliders } from "../components/Icons";
import { resolveWinterActive } from "../lib/winter";
import { useLauncherStore } from "../state/useLauncherStore";

type SettingsCategory = "game" | "java" | "network" | "system";

const RAM_PRESETS = [
  { mb: 4096, label: "4 ГБ" },
  { mb: 6144, label: "6 ГБ" },
  { mb: 8192, label: "8 ГБ" },
  { mb: 12288, label: "12 ГБ" },
];

export function SettingsScreen(): React.ReactElement | null {
  const activeView = useLauncherStore((s) => s.activeView);
  const backendReachable = useLauncherStore((s) => s.backendReachable);
  const snapshot = useLauncherStore((s) => s.snapshot);
  const systemInfo = useLauncherStore((s) => s.systemInfo);

  const saveSettings = useLauncherStore((s) => s.saveSettings);
  const testServer = useLauncherStore((s) => s.testServer);
  const openDataDir = useLauncherStore((s) => s.openDataDir);
  const closeAllViews = useLauncherStore((s) => s.closeAllViews);
  const showToast = useLauncherStore((s) => s.showToast);
  const winterThemeMode = useLauncherStore((s) => s.winterThemeMode);
  const snowfallEnabled = useLauncherStore((s) => s.snowfallEnabled);
  const toggleWinterTheme = useLauncherStore((s) => s.toggleWinterTheme);
  const setSnowfallEnabled = useLauncherStore((s) => s.setSnowfallEnabled);

  const winterActive = resolveWinterActive(winterThemeMode);

  const [category, setCategory] = useState<SettingsCategory>("game");
  const [ramMb, setRamMb] = useState(4096);
  const [jvmArgs, setJvmArgs] = useState("-XX:+UseG1GC");
  const [javaOverride, setJavaOverride] = useState("");
  const [serverUrl, setServerUrl] = useState("http://127.0.0.1:8765");
  const [autoLan, setAutoLan] = useState(false);
  const [lanBroadcast, setLanBroadcast] = useState(true);
  const [autoUpdate, setAutoUpdate] = useState(true);

  useEffect(() => {
    if (!snapshot) return;
    setRamMb(snapshot.ram_mb || 4096);
    setJvmArgs(snapshot.jvm_args || "");
    setJavaOverride(snapshot.java_override || "");
    setServerUrl(snapshot.server_url || "");
    setAutoLan(!!snapshot.auto_lan_share);
    setLanBroadcast(snapshot.lan_broadcast !== false);
  }, [snapshot]);

  if (activeView !== "settings") {
    return null;
  }

  const handleSubmit = (e: FormEvent) => {
    e.preventDefault();
    if (!backendReachable) {
      showToast("Настройки сохранены (локальный режим)");
      closeAllViews();
      return;
    }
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
    <section id="view-settings" className="page-wrap">
      <header className="page-header">
        <div className="page-header-left">
          <h1 className="page-title">Настройки</h1>
          <span className="mono" style={{ fontSize: 12, color: "#71717A" }}>
            {systemInfo
              ? `ПК: ${(systemInfo.total_ram_mb / 1024).toFixed(1)} ГБ ОЗУ`
              : "Параметры клиента"}
          </span>
        </div>
      </header>

      <form id="settings-form" className="settings-grid" onSubmit={handleSubmit}>
        <nav className="settings-cats" aria-label="Категории настроек">
          <button
            type="button"
            className={`settings-cat-btn ${category === "game" ? "active" : ""}`}
            onClick={() => setCategory("game")}
          >
            <IconSliders size={14} />
            <span>Игра и память</span>
          </button>
          <button
            type="button"
            className={`settings-cat-btn ${category === "java" ? "active" : ""}`}
            onClick={() => setCategory("java")}
          >
            <IconCpu size={14} />
            <span>Java и запуск</span>
          </button>
          <button
            type="button"
            className={`settings-cat-btn ${category === "network" ? "active" : ""}`}
            onClick={() => setCategory("network")}
          >
            <IconGlobe size={14} />
            <span>Сеть и LAN</span>
          </button>
          <button
            type="button"
            className={`settings-cat-btn ${category === "system" ? "active" : ""}`}
            onClick={() => setCategory("system")}
          >
            <IconFolder size={14} />
            <span>Система</span>
          </button>
        </nav>

        <div className="surface-card">
          <div className="panel-scroll" style={{ paddingTop: 14 }}>
            {category === "game" ? (
              <>
                <div className="settings-row">
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                    <div>
                      <div className="settings-label">Выделенная память (RAM)</div>
                      <div className="settings-hint">
                        Объём оперативной памяти для Minecraft
                      </div>
                    </div>
                    <strong id="ram-value-label" className="mono" style={{ fontSize: 13 }}>
                      {ramMb} МБ ({(ramMb / 1024).toFixed(1)} ГБ)
                    </strong>
                  </div>

                  <input
                    id="set-ram-range"
                    type="range"
                    className="clean-range"
                    min={1024}
                    max={16384}
                    step={512}
                    value={ramMb}
                    onChange={(e) => setRamMb(parseInt(e.target.value, 10))}
                  />

                  <div style={{ display: "flex", gap: 6 }}>
                    {RAM_PRESETS.map((p) => (
                      <button
                        key={p.mb}
                        type="button"
                        className={`btn-secondary btn-sm ram-preset-btn`}
                        style={
                          ramMb === p.mb
                            ? { borderColor: "rgba(255,255,255,0.28)", background: "#1f1f25" }
                            : undefined
                        }
                        onClick={() => setRamMb(p.mb)}
                      >
                        {p.label}
                      </button>
                    ))}
                  </div>
                </div>

                <div className="settings-row-inline">
                  <div>
                    <div className="settings-label">Автообновления сборок</div>
                    <div className="settings-hint">
                      Проверять ревизии сборок перед запуском игры
                    </div>
                  </div>
                  <button
                    type="button"
                    role="switch"
                    aria-checked={autoUpdate}
                    aria-label="Автообновления сборок"
                    className={`ui-switch ${autoUpdate ? "on" : ""}`}
                    onClick={() => setAutoUpdate((v) => !v)}
                  />
                </div>
              </>
            ) : null}

            {category === "java" ? (
              <>
                <div className="settings-row">
                  <div className="settings-label">Путь к исполняемому файлу Java</div>
                  <div className="settings-hint">
                    Оставьте пустым для автоматического выбора подходящей версии
                  </div>
                  <input
                    id="set-java-override"
                    type="text"
                    className="field-input mono"
                    placeholder="Автоматически"
                    value={javaOverride}
                    onChange={(e) => setJavaOverride(e.target.value)}
                  />
                </div>

                <div className="settings-row">
                  <div className="settings-label">Аргументы JVM</div>
                  <div className="settings-hint">Дополнительные флаги запуска виртуальной машины</div>
                  <div style={{ display: "flex", gap: 8 }}>
                    <input
                      id="set-jvm-args"
                      type="text"
                      className="field-input mono"
                      placeholder="-XX:+UseG1GC"
                      value={jvmArgs}
                      onChange={(e) => setJvmArgs(e.target.value)}
                    />
                    <button
                      id="apply-g1gc-btn"
                      type="button"
                      className="btn-secondary btn-sm"
                      onClick={() => {
                        setJvmArgs(
                          "-XX:+UseG1GC -XX:+UnlockExperimentalVMOptions -XX:G1NewSizePercent=20 -XX:MaxGCPauseMillis=50"
                        );
                        showToast("Подставлены флаги G1GC");
                      }}
                    >
                      G1GC
                    </button>
                  </div>
                </div>
              </>
            ) : null}

            {category === "network" ? (
              <>
                <div className="settings-row">
                  <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
                    <div>
                      <div className="settings-label">Адрес сервера Stellaria</div>
                      <div className="settings-hint">Основной узел синхронизации сборок и LAN</div>
                    </div>
                    <span id="server-ping-badge" className="mono" style={{ fontSize: 11.5, color: "#A1A1AA" }}>
                      {systemInfo
                        ? systemInfo.server_online
                          ? `Онлайн · ${systemInfo.ping_ms ?? 1} мс`
                          : "Недоступен"
                        : "Локально"}
                    </span>
                  </div>
                  <div style={{ display: "flex", gap: 8 }}>
                    <input
                      id="set-server-url"
                      type="url"
                      className="field-input mono"
                      value={serverUrl}
                      onChange={(e) => setServerUrl(e.target.value)}
                    />
                    <button
                      id="test-server-btn"
                      type="button"
                      className="btn-secondary btn-sm"
                      onClick={() => {
                        if (backendReachable) {
                          void testServer(serverUrl.trim());
                        } else {
                          showToast("Проверка сервера доступна при запущенном клиенте");
                        }
                      }}
                    >
                      Пинг
                    </button>
                  </div>
                </div>

                <div className="settings-row-inline">
                  <div>
                    <div className="settings-label">Авто-открытие LAN-комнаты</div>
                    <div className="settings-hint">
                      Автоматически создавать туннель при открытии мира для сети
                    </div>
                  </div>
                  <button
                    id="set-auto-lan"
                    type="button"
                    role="switch"
                    aria-checked={autoLan}
                    aria-label="Авто-открытие LAN-комнаты"
                    className={`ui-switch ${autoLan ? "on" : ""}`}
                    onClick={() => setAutoLan((v) => !v)}
                  />
                </div>

                <div className="settings-row-inline">
                  <div>
                    <div className="settings-label">Показывать миры друзей в LAN</div>
                    <div className="settings-hint">
                      Транслировать активные комнаты в меню «Сетевая игра»
                    </div>
                  </div>
                  <button
                    id="set-lan-broadcast"
                    type="button"
                    role="switch"
                    aria-checked={lanBroadcast}
                    aria-label="Показывать миры друзей в LAN"
                    className={`ui-switch ${lanBroadcast ? "on" : ""}`}
                    onClick={() => setLanBroadcast((v) => !v)}
                  />
                </div>
              </>
            ) : null}

            {category === "system" ? (
              <>
                <div className="settings-row-inline">
                  <div>
                    <div className="settings-label">Зимняя тема</div>
                    <div className="settings-hint">
                      {winterThemeMode === "auto"
                        ? "Включается автоматически зимой (декабрь–февраль)"
                        : winterActive
                          ? "Включена вручную"
                          : "Выключена вручную"}
                    </div>
                  </div>
                  <button
                    id="set-winter-theme"
                    type="button"
                    role="switch"
                    aria-checked={winterActive}
                    aria-label="Зимняя тема"
                    className={`ui-switch ${winterActive ? "on" : ""}`}
                    onClick={toggleWinterTheme}
                  />
                </div>

                {winterActive ? (
                  <div className="settings-row-inline">
                    <div>
                      <div className="settings-label">Снегопад</div>
                      <div className="settings-hint">
                        Мягкий фоновый снег · можно отключить для экономии ресурсов
                      </div>
                    </div>
                    <button
                      id="set-snowfall"
                      type="button"
                      role="switch"
                      aria-checked={snowfallEnabled}
                      aria-label="Снегопад"
                      className={`ui-switch ${snowfallEnabled ? "on" : ""}`}
                      onClick={() => setSnowfallEnabled(!snowfallEnabled)}
                    />
                  </div>
                ) : null}

                <div className="settings-row">
                <div className="settings-label">Папка данных лаунчера</div>
                <div className="settings-hint">
                  Расположение сборок, профилей и кеша Java
                </div>
                <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: 12 }}>
                  <code id="set-data-dir" className="mono" style={{ fontSize: 12, color: "#A1A1AA", overflowWrap: "anywhere" }}>
                    {snapshot?.data_dir || "%APPDATA%\\StellariaLauncher"}
                  </code>
                  <button
                    id="open-data-dir-btn"
                    type="button"
                    className="btn-secondary btn-sm"
                    onClick={() => {
                      if (backendReachable) {
                        void openDataDir();
                      } else {
                        showToast("Открытие папки доступно в нативном окне");
                      }
                    }}
                  >
                    Открыть папку
                  </button>
                </div>
                </div>
              </>
            ) : null}
          </div>

          <div className="settings-foot">
            <button type="button" className="btn-secondary" onClick={closeAllViews}>
              Отмена
            </button>
            <button type="submit" className="btn-primary">
              Сохранить
            </button>
          </div>
        </div>
      </form>
    </section>
  );
}
