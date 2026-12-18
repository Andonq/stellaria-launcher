import { useEffect, useRef, useState, type ReactNode } from "react";
import { motion } from "framer-motion";
import { SPRING_SOFT } from "../lib/motion";
import { resolveWinterActive } from "../lib/winter";
import {
  getSelectedPackFromState,
  useLauncherStore,
} from "../state/useLauncherStore";
import {
  IconBell,
  IconBox,
  IconCheck,
  IconHanger,
  IconLogOut,
  IconPuzzle,
  IconRefresh,
  IconSettings,
  IconSparkle,
  IconTerminal,
  IconUsers,
} from "./Icons";
import { PixelHeadCanvas } from "./PxIcon";

interface AppShellProps {
  children: ReactNode;
  /** Интро завершено — сайдбар и топбар мягко въезжают после splash. */
  introDone?: boolean;
}

export function AppShell({ children, introDone = false }: AppShellProps): React.ReactElement {
  const authenticated = useLauncherStore((s) => s.authenticated);
  const elyAuthenticated = useLauncherStore((s) => s.elyAuthenticated);
  const elySkinUrl = useLauncherStore((s) => s.elySkinUrl);
  const backendReachable = useLauncherStore((s) => s.backendReachable);
  const activeView = useLauncherStore((s) => s.activeView);
  const modpacksMode = useLauncherStore((s) => s.modpacksMode);
  const snapshot = useLauncherStore((s) => s.snapshot);
  const rooms = useLauncherStore((s) => s.rooms);
  const skinSeen = useLauncherStore((s) => s.skinSeen);
  const winterThemeMode = useLauncherStore((s) => s.winterThemeMode);
  const snowfallEnabled = useLauncherStore((s) => s.snowfallEnabled);
  const setSnowfallEnabled = useLauncherStore((s) => s.setSnowfallEnabled);

  const setActiveView = useLauncherStore((s) => s.setActiveView);
  const closeAllViews = useLauncherStore((s) => s.closeAllViews);
  const setModpacksMode = useLauncherStore((s) => s.setModpacksMode);
  const openAuthModal = useLauncherStore((s) => s.openAuthModal);
  const refreshElySkin = useLauncherStore((s) => s.refreshElySkin);
  const markSkinSeen = useLauncherStore((s) => s.markSkinSeen);
  const loadModpacks = useLauncherStore((s) => s.loadModpacks);
  const inspectModpack = useLauncherStore((s) => s.inspectModpack);
  const loadRooms = useLauncherStore((s) => s.loadRooms);
  const loadNews = useLauncherStore((s) => s.loadNews);
  const refreshSystemInfo = useLauncherStore((s) => s.refreshSystemInfo);
  const setConsoleOpen = useLauncherStore((s) => s.setConsoleOpen);
  const logout = useLauncherStore((s) => s.logout);
  const showToast = useLauncherStore((s) => s.showToast);

  const [accountMenuOpen, setAccountMenuOpen] = useState(false);
  const [notifOpen, setNotifOpen] = useState(false);

  const accWrapRef = useRef<HTMLDivElement | null>(null);
  const notifWrapRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const onDocClick = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (accountMenuOpen && accWrapRef.current && !accWrapRef.current.contains(target)) {
        setAccountMenuOpen(false);
      }
      if (notifOpen && notifWrapRef.current && !notifWrapRef.current.contains(target)) {
        setNotifOpen(false);
      }
    };
    document.addEventListener("click", onDocClick);
    return () => document.removeEventListener("click", onDocClick);
  }, [accountMenuOpen, notifOpen]);

  const user = snapshot?.auth?.user;
  const running = !!snapshot?.game_running;
  const detPort = snapshot?.detected_lan_port;
  const hostRoom = snapshot?.host_room;
  const showDetected = !!detPort && !hostRoom;
  const progressPct = Number(snapshot?.progress?.percent || 0);
  const progressMsg = snapshot?.progress?.message || "";
  const isInstalling = !!progressMsg && progressPct > 0 && progressPct < 100;

  const displayUsername = user?.username || "Steve";
  const onlineSubtext = authenticated
    ? rooms.length > 0
      ? `В сети · ${rooms.length} миров`
      : "В сети"
    : "Гость";

  const openModpacks = async (mode: "library" | "mods") => {
    setModpacksMode(mode);
    setActiveView(
      "modpacks",
      mode === "mods" ? "tile-catalog-mods" : "tile-modpacks"
    );
    if (backendReachable) {
      await loadModpacks();
      const cur = getSelectedPackFromState(useLauncherStore.getState());
      if (cur) void inspectModpack(cur.id);
    }
  };

  const openWardrobe = () => {
    markSkinSeen();
    setActiveView("skin", "tile-skin");
  };

  const openLan = async () => {
    setActiveView("lan", "tile-lan");
    if (backendReachable) {
      await loadRooms();
    }
  };

  const openSettings = async () => {
    setAccountMenuOpen(false);
    setNotifOpen(false);
    setActiveView("settings", "");
    if (backendReachable) {
      await refreshSystemInfo();
    }
  };

  const activeNavIdx =
    activeView === "lobby"
      ? 0
      : activeView === "modpacks" && modpacksMode === "library"
        ? 1
        : activeView === "skin"
          ? 2
          : activeView === "lan"
            ? 3
            : activeView === "modpacks" && modpacksMode === "mods"
              ? 4
              : -1;

  const viewTransitionKey = `${activeView}-${activeView === "modpacks" ? modpacksMode : "main"}`;

  return (
    <div
      id="launcher-shell"
      className={`app-shell${introDone ? " shell-enter" : ""}`}
    >
      {/* Top Bar (40px, clean & restrained) */}
      <header className="topbar" data-tauri-drag-region>
        <div className="topbar-left">
          {running ? (
            <span className="topbar-live-note">
              <span className="status-dot" />
              Minecraft запущен
            </span>
          ) : isInstalling ? (
            <span className="topbar-live-note">
              {progressMsg} · {progressPct}%
            </span>
          ) : null}
        </div>

        <div className="topbar-right">
          {resolveWinterActive(winterThemeMode) ? (
            <button
              id="winter-snowfall-btn"
              type="button"
              className={`topbar-icon-btn ${snowfallEnabled ? "" : "winter-snow-off"}`}
              title={
                snowfallEnabled
                  ? "Зимняя тема · отключить снегопад"
                  : "Зимняя тема · включить снегопад"
              }
              aria-label="Снегопад"
              onClick={() => setSnowfallEnabled(!snowfallEnabled)}
            >
              <svg
                width="15"
                height="15"
                viewBox="0 0 24 24"
                fill="none"
                stroke="currentColor"
                strokeWidth="1.5"
                strokeLinecap="round"
                aria-hidden="true"
              >
                <path d="M12 3v18M4.2 7.5l15.6 9M19.8 7.5l-15.6 9" />
                <path d="M12 3l-1.8 2.2M12 3l1.8 2.2M12 21l-1.8-2.2M12 21l1.8-2.2M4.2 7.5l2.8.3M4.2 7.5l.5 2.7M19.8 16.5l-2.8-.3M19.8 16.5l-.5-2.7M19.8 7.5l-2.8.3M19.8 7.5l-.5 2.7M4.2 16.5l2.8-.3M4.2 16.5l.5-2.7" />
              </svg>
            </button>
          ) : null}

          <span className="topbar-status" title="Целостность файлов проверена">
            <IconCheck size={13} />
            <span>Файлы проверены</span>
          </span>

          <div className="popover-anchor" ref={notifWrapRef}>
            <button
              id="header-notifications-btn"
              type="button"
              className={`topbar-icon-btn ${notifOpen ? "active" : ""}`}
              title="Уведомления и консоль"
              aria-label="Уведомления"
              onClick={() => setNotifOpen((o) => !o)}
            >
              <IconBell size={15} />
              {running || showDetected ? <span className="topbar-notif-dot" /> : null}
            </button>

            {notifOpen ? (
              <div className="menu-popover top-right">
                <div className="menu-popover-head">
                  <span>События и телеметрия</span>
                </div>
                {showDetected ? (
                  <div className="menu-note">
                    Найден LAN-мир на порту <span className="mono">{detPort}</span>
                  </div>
                ) : (
                  <div className="menu-note">Все компоненты актуальны</div>
                )}
                <button
                  id="toggle-console-btn"
                  type="button"
                  className="menu-row"
                  onClick={() => {
                    setNotifOpen(false);
                    setConsoleOpen(true);
                  }}
                >
                  <IconTerminal size={14} />
                  <span>Консоль игры</span>
                </button>
                {backendReachable ? (
                  <button
                    type="button"
                    className="menu-row"
                    onClick={() => {
                      setNotifOpen(false);
                      void loadNews();
                      showToast("Лента обновлена");
                    }}
                  >
                    <IconRefresh size={14} />
                    <span>Обновить новости</span>
                  </button>
                ) : null}
              </div>
            ) : null}
          </div>

          <button
            id="open-settings-btn"
            type="button"
            className={`topbar-icon-btn ${activeView === "settings" ? "active" : ""}`}
            title="Настройки"
            aria-label="Настройки"
            onClick={() => void openSettings()}
          >
            <IconSettings size={15} />
          </button>
        </div>
        {isInstalling ? (
          <div className="global-progress" aria-hidden="true">
            <div
              className="global-progress-fill"
              style={{ width: `${progressPct}%` }}
            />
          </div>
        ) : null}
      </header>

      {/* Main Body: 220px Sidebar + Workspace */}
      <div className="app-body">
        <aside className="sidebar">
          <button
            id="header-brand-home"
            type="button"
            className="sidebar-brand"
            onClick={closeAllViews}
            title="На Главную"
          >
            <span className="sidebar-brand-mark">
              <IconSparkle size={20} />
            </span>
            <span className="sidebar-brand-text">
              <span className="sidebar-brand-title">STELLARIA</span>
              <span className="sidebar-brand-ver">
                v{snapshot?.launcher_version || "1.2.1"}
              </span>
            </span>
          </button>

          <nav className="sidebar-nav" aria-label="Разделы">
            <motion.span
              className="nav-sliding-pill"
              aria-hidden="true"
              animate={{
                y: Math.max(0, activeNavIdx) * 40,
                opacity: activeNavIdx >= 0 ? 1 : 0,
              }}
              transition={SPRING_SOFT}
            />

            <button
              id="nav-home"
              type="button"
              className={`nav-item ${activeNavIdx === 0 ? "active" : ""}`}
              onClick={closeAllViews}
            >
              <IconSparkle size={16} />
              <span>Главная</span>
            </button>

            <button
              id="tile-modpacks"
              type="button"
              className={`nav-item ${activeNavIdx === 1 ? "active" : ""}`}
              onClick={() => void openModpacks("library")}
            >
              <IconBox size={16} />
              <span>Сборки</span>
            </button>

            <button
              id="tile-skin"
              type="button"
              className={`nav-item ${activeNavIdx === 2 ? "active" : ""}`}
              onClick={openWardrobe}
            >
              <IconHanger size={16} />
              <span>Мой скин</span>
              {!skinSeen && activeNavIdx !== 2 ? (
                <span className="nav-item-badge" aria-hidden="true" />
              ) : null}
            </button>

            <button
              id="tile-lan"
              type="button"
              className={`nav-item ${activeNavIdx === 3 ? "active" : ""}`}
              onClick={() => void openLan()}
            >
              <IconUsers size={16} />
              <span>Друзья</span>
            </button>

            <button
              id="tile-catalog-mods"
              type="button"
              className={`nav-item ${activeNavIdx === 4 ? "active" : ""}`}
              onClick={() => void openModpacks("mods")}
            >
              <IconPuzzle size={16} />
              <span>Моды</span>
            </button>
          </nav>

          {/* Compact Profile Footer */}
          <div className="sidebar-footer" ref={accWrapRef}>
            <button
              id="hud-user-card"
              type="button"
              className="profile-trigger"
              onClick={() => setAccountMenuOpen((o) => !o)}
            >
              <span className="profile-avatar-box">
                <PixelHeadCanvas
                  id="sidebar-face"
                  className="pixel-head-img"
                  width={8}
                  height={8}
                  skinUrl={elySkinUrl}
                  fallbackType="steve"
                />
                <span className="profile-online-dot" aria-hidden="true" />
              </span>
              <span className="profile-meta">
                <span id="sidebar-username" className="profile-name">
                  {displayUsername}
                </span>
                <span className="profile-sub">{onlineSubtext}</span>
              </span>
            </button>

            <div
              id="account-menu"
              className={
                accountMenuOpen
                  ? "menu-popover bottom-left"
                  : "menu-popover bottom-left hidden"
              }
            >
              {!authenticated ? (
                <>
                  <button
                    id="menu-ely-login-btn"
                    type="button"
                    className="menu-row"
                    onClick={() => {
                      setAccountMenuOpen(false);
                      openAuthModal("ely", "login");
                    }}
                  >
                    <span>Войти в Ely.by</span>
                  </button>
                  <button
                    id="menu-ely-register-btn"
                    type="button"
                    className="menu-row"
                    onClick={() => {
                      setAccountMenuOpen(false);
                      openAuthModal("ely", "register");
                    }}
                  >
                    <span>Регистрация в Ely.by</span>
                  </button>
                  <button
                    id="menu-local-auth-btn"
                    type="button"
                    className="menu-row"
                    onClick={() => {
                      setAccountMenuOpen(false);
                      openAuthModal("stellaria", "login");
                    }}
                  >
                    <span>Аккаунт Stellaria</span>
                  </button>
                </>
              ) : (
                <>
                  <button
                    id="menu-open-skin-btn"
                    type="button"
                    className="menu-row"
                    onClick={() => {
                      setAccountMenuOpen(false);
                      openWardrobe();
                    }}
                  >
                    <IconHanger size={14} />
                    <span>Гардероб скинов</span>
                  </button>
                  {elyAuthenticated ? (
                    <button
                      id="menu-refresh-ely-skin-btn"
                      type="button"
                      className="menu-row"
                      onClick={() => {
                        setAccountMenuOpen(false);
                        void refreshElySkin();
                      }}
                    >
                      <IconRefresh size={14} />
                      <span>Обновить скин с Ely.by</span>
                    </button>
                  ) : null}
                </>
              )}
              <button
                id="menu-open-settings-btn"
                type="button"
                className="menu-row"
                onClick={() => void openSettings()}
              >
                <IconSettings size={14} />
                <span>Настройки</span>
              </button>
              {authenticated ? (
                <button
                  id="logout-btn"
                  type="button"
                  className="menu-row danger"
                  onClick={() => {
                    setAccountMenuOpen(false);
                    void logout();
                  }}
                >
                  <IconLogOut size={14} />
                  <span>Выйти</span>
                </button>
              ) : null}
            </div>
          </div>
        </aside>

        <main className="app-main">
          <div key={viewTransitionKey} className="view-stage">
            {children}
          </div>
        </main>
      </div>
    </div>
  );
}
