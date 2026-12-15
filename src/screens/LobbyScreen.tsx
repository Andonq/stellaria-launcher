import { useEffect, useRef, useState } from "react";
import {
  IconArrowRight,
  IconBox,
  IconChevronLeft,
  IconChevronRight,
  IconFolder,
  IconPlay,
  IconSettings,
  IconStop,
  IconTrash,
} from "../components/Icons";
import { SkinStage } from "../components/SkinStage";
import { fmtBytes, fmtPlaytime, fmtShortDate } from "../lib/api";
import {
  getSelectedPackFromState,
  HOME_POSE_LABELS,
  useLauncherStore,
} from "../state/useLauncherStore";
import type { NewsItem } from "../types/api";

const HOME_SKIN_FRAME = { fillY: 0.78, offsetY: 0.0 };

interface DisplayNewsItem extends NewsItem {
  shortDate?: string;
}

const FALLBACK_NEWS: DisplayNewsItem[] = [
  {
    id: 101,
    tag: "ОБНОВЛЕНИЕ",
    title: "Глобальное обновление 1.21.4: новые механики и оптимизация",
    body: "В обновлении 1.21.4 добавлены новые игровые механики, улучшенная генерация миров и оптимизация производительности клиента.",
    shortDate: "14 дек",
  },
  {
    id: 102,
    tag: "ИВЕНТ",
    title: "Старт Зимнего Сезона Stellaria: квесты и новые награды",
    body: "Участвуйте в сезонных заданиях вместе с друзьями и открывайте новые награды в профиле.",
    shortDate: "08 дек",
  },
  {
    id: 103,
    tag: "СБОРКИ",
    title: "Новые сборки модов в каталоге: популярные паки",
    body: "В каталоге появились свежие технологические, приключенческие и оптимизированные сборки для версий 1.20.1 и 1.21.1.",
    shortDate: "03 дек",
  },
  {
    id: 104,
    tag: "КОНКУРС",
    title: "Турнир PvP 2x2 · Призовой фонд и регистрация",
    body: "Соберите команду из двух игроков и подайте заявку на участие в турнире Stellaria.",
    shortDate: "29 ноя",
  },
];

function HeroAirshipArtwork(): React.ReactElement {
  return (
    <svg viewBox="0 0 520 220" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
      <defs>
        <linearGradient id="ha-sky" x1="0" y1="0" x2="1" y2="1">
          <stop offset="0%" stopColor="#12141a" />
          <stop offset="55%" stopColor="#1b1c22" />
          <stop offset="100%" stopColor="#26201b" />
        </linearGradient>
      </defs>
      <rect width="520" height="220" fill="url(#ha-sky)" />
      {/* Subtle clouds */}
      <rect x="60" y="168" width="140" height="18" fill="#181920" opacity="0.7" />
      <rect x="330" y="156" width="160" height="22" fill="#1a1a21" opacity="0.65" />
      {/* Voxel airship balloon */}
      <rect x="196" y="22" width="188" height="72" rx="4" fill="#3a3d46" />
      <rect x="212" y="14" width="156" height="14" fill="#474b56" />
      <rect x="212" y="88" width="156" height="14" fill="#2b2d35" />
      <rect x="184" y="34" width="16" height="48" fill="#32353e" />
      <rect x="380" y="34" width="16" height="48" fill="#32353e" />
      {/* Balloon ribs */}
      <rect x="242" y="18" width="6" height="78" fill="#22242b" />
      <rect x="288" y="16" width="6" height="82" fill="#22242b" />
      <rect x="334" y="18" width="6" height="78" fill="#22242b" />
      {/* Rigging */}
      <line x1="226" y1="100" x2="246" y2="138" stroke="#52525b" strokeWidth="2" />
      <line x1="290" y1="100" x2="290" y2="138" stroke="#52525b" strokeWidth="2" />
      <line x1="354" y1="100" x2="334" y2="138" stroke="#52525b" strokeWidth="2" />
      {/* Wooden ship hull */}
      <rect x="220" y="138" width="144" height="32" fill="#5e412c" />
      <rect x="202" y="132" width="26" height="14" fill="#735036" />
      <rect x="358" y="128" width="30" height="24" fill="#4b3321" />
      <rect x="234" y="166" width="114" height="12" fill="#3c281a" />
      {/* Warm brass portholes / gears */}
      <rect x="252" y="146" width="10" height="10" fill="#d99b52" opacity="0.85" />
      <rect x="284" y="146" width="10" height="10" fill="#d99b52" opacity="0.85" />
      <rect x="316" y="146" width="10" height="10" fill="#d99b52" opacity="0.85" />
      <circle cx="372" cy="140" r="7" stroke="#9f7443" strokeWidth="2.5" fill="none" />
    </svg>
  );
}

export function LobbyScreen(): React.ReactElement | null {
  const activeView = useLauncherStore((s) => s.activeView);
  const backendReachable = useLauncherStore((s) => s.backendReachable);
  const authenticated = useLauncherStore((s) => s.authenticated);
  const elySkinUrl = useLauncherStore((s) => s.elySkinUrl);
  const elyCapeUrl = useLauncherStore((s) => s.elyCapeUrl);
  const elySlim = useLauncherStore((s) => s.elySlim);
  const consoleOpen = useLauncherStore((s) => s.consoleOpen);
  const newsModalItem = useLauncherStore((s) => s.newsModalItem);
  const snapshot = useLauncherStore((s) => s.snapshot);
  const modpacks = useLauncherStore((s) => s.modpacks);
  const selectedPackId = useLauncherStore((s) => s.selectedPackId);
  const news = useLauncherStore((s) => s.news);
  const pose = useLauncherStore((s) => s.pose);
  const lobbyYaw = useLauncherStore((s) => s.lobbyYaw);

  const setActiveView = useLauncherStore((s) => s.setActiveView);
  const setModpacksMode = useLauncherStore((s) => s.setModpacksMode);
  const markSkinSeen = useLauncherStore((s) => s.markSkinSeen);
  const openAuthModal = useLauncherStore((s) => s.openAuthModal);
  const loadModpacks = useLauncherStore((s) => s.loadModpacks);
  const loadRooms = useLauncherStore((s) => s.loadRooms);
  const refreshSystemInfo = useLauncherStore((s) => s.refreshSystemInfo);
  const openNewsModal = useLauncherStore((s) => s.openNewsModal);
  const selectPack = useLauncherStore((s) => s.selectPack);
  const playPack = useLauncherStore((s) => s.playPack);
  const syncPack = useLauncherStore((s) => s.syncPack);
  const uninstallPack = useLauncherStore((s) => s.uninstallPack);
  const stopGame = useLauncherStore((s) => s.stopGame);
  const openPackFolder = useLauncherStore((s) => s.openPackFolder);
  const openDataDir = useLauncherStore((s) => s.openDataDir);
  const startHosting = useLauncherStore((s) => s.startHosting);
  const stepPose = useLauncherStore((s) => s.stepPose);
  const setPose = useLauncherStore((s) => s.setPose);
  const showToast = useLauncherStore((s) => s.showToast);

  const [packMenuOpen, setPackMenuOpen] = useState(false);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const packMenuRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    const onDocClick = (e: MouseEvent) => {
      if (
        packMenuOpen &&
        packMenuRef.current &&
        !packMenuRef.current.contains(e.target as Node)
      ) {
        setPackMenuOpen(false);
      }
    };
    document.addEventListener("click", onDocClick);
    return () => document.removeEventListener("click", onDocClick);
  }, [packMenuOpen]);

  // При смене выбранной сборки сбрасываем подтверждение удаления.
  useEffect(() => {
    setConfirmDelete(false);
  }, [selectedPackId]);

  if (activeView !== "lobby") {
    return null;
  }

  const pack = getSelectedPackFromState({ modpacks, selectedPackId });
  const baseUrl = (snapshot?.server_url || "").replace(/\/$/, "");
  const user = snapshot?.auth?.user;
  const running = !!snapshot?.game_running;
  const detPort = snapshot?.detected_lan_port;
  const hostRoom = snapshot?.host_room;
  const guestRoom = snapshot?.guest_room;
  const showDetected = !!detPort && !hostRoom;

  const progressPct = Number(snapshot?.progress?.percent || 0);
  const progressMsg = snapshot?.progress?.message || "";
  const isInstalling = !!progressMsg && progressPct > 0 && progressPct < 100;
  const playtimeSeconds = pack
    ? Number(snapshot?.playtime_by_slug?.[pack.slug] || 0)
    : 0;

  const packName = pack ? pack.name : "";
  const packVersion = pack ? pack.mc_version : "";
  const packLoader = pack ? pack.loader : "";
  const packIconUrl = pack?.icon_url
    ? `${baseUrl}${pack.icon_url}?t=${encodeURIComponent(pack.updated_at || String(pack.revision))}`
    : null;

  let statusText = "Готова к запуску";
  let statusTone: "ok" | "amber" = "ok";
  if (running) {
    statusText = "Игра запущена";
  } else if (isInstalling) {
    statusText = `${progressMsg} (${progressPct}%)`;
    statusTone = "amber";
  } else if (pack?.needs_update) {
    statusText = "Доступно обновление";
    statusTone = "amber";
  } else if (pack && !pack.installed) {
    statusText = "Не установлена";
    statusTone = "amber";
  }

  const installedOk = !!pack && pack.installed && !pack.needs_update;

  const handlePlay = () => {
    if (running) {
      void stopGame();
      return;
    }
    if (pack) {
      if (!installedOk) {
        showToast("Сборка не установлена — сначала нажмите «Установить»");
        return;
      }
      void playPack(pack.id);
      return;
    }
    if (backendReachable && !authenticated) {
      openAuthModal("ely", "login");
      return;
    }
    showToast("Выберите или загрузите сборку для запуска");
  };

  // Удаление сборки из лобби: два клика по мусорке (как в библиотеке сборок).
  const handleDeleteClick = () => {
    if (!pack || deleting) return;
    if (!confirmDelete) {
      setConfirmDelete(true);
      return;
    }
    setConfirmDelete(false);
    setDeleting(true);
    void uninstallPack(pack.slug, pack.name).finally(() => setDeleting(false));
  };

  const handleOpenFolder = () => {
    if (!backendReachable) {
      showToast("Папка сборки доступна при запущенном клиенте");
      return;
    }
    if (pack) {
      void openPackFolder(pack.slug);
    } else {
      void openDataDir();
    }
  };

  const openWardrobe = () => {
    markSkinSeen();
    setActiveView("skin", "tile-skin");
  };

  const openLan = async () => {
    setActiveView("lan", "tile-lan");
    if (backendReachable) await loadRooms();
  };

  const openSettings = async () => {
    setActiveView("settings", "");
    if (backendReachable) await refreshSystemInfo();
  };

  const openAllPacks = async () => {
    setPackMenuOpen(false);
    setModpacksMode("library");
    setActiveView("modpacks", "tile-modpacks");
    if (backendReachable) await loadModpacks();
  };

  const displayNews: DisplayNewsItem[] = news.length
    ? news.map((item) => ({
        ...item,
        shortDate: fmtShortDate(item.created_at) || "—",
      }))
    : FALLBACK_NEWS;

  const animLabel = HOME_POSE_LABELS[pose] ?? "Стойка";
  const pauseLobbyStage = consoleOpen || !!newsModalItem || running;

  return (
    <section id="view-lobby" className="home-grid">
      {/* Row 1: Full-Width Hero Active Modpack Card */}
      <div className="hero-card">
        <div className="hero-card-content">
          <div className="hero-eyebrow">
            {pack ? "СЕГОДНЯ ИГРАЕМ" : "STELLARIA"}
          </div>
          <h1 id="dock-pack-name" className="hero-title">
            {pack ? packName : "Во что сегодня играем?"}
          </h1>
          <div id="dock-pack-meta" className="hero-meta">
            {pack ? (
              <>
                <span>{packVersion}</span>
                <span>·</span>
                <span>{packLoader}</span>
                <span>·</span>
                <span>{fmtPlaytime(playtimeSeconds)} в игре</span>
                <span>·</span>
                <span id="dock-status-line" className="hero-meta-status">
                  <span className={`status-dot ${statusTone === "amber" ? "amber" : ""}`} />
                  <span>{statusText}</span>
                </span>
              </>
            ) : (
              <span>Выберите сборку в библиотеке, чтобы начать играть</span>
            )}
          </div>

          <div className="hero-actions" ref={packMenuRef}>
            {pack ? (
              <>
                {running ? (
                  <button
                    id="main-play-btn"
                    type="button"
                    className="btn-primary is-running"
                    onClick={handlePlay}
                  >
                    <IconStop size={13} />
                    <span id="main-play-label">Остановить</span>
                  </button>
                ) : isInstalling ? (
                  <button
                    id="main-install-btn"
                    type="button"
                    className="btn-primary"
                    disabled
                    title="Идёт установка сборки"
                  >
                    <IconArrowRight size={13} />
                    <span>Устанавливается… {progressPct}%</span>
                  </button>
                ) : !installedOk ? (
                  <button
                    id="main-install-btn"
                    type="button"
                    className="btn-primary"
                    onClick={() => void syncPack(pack.id)}
                  >
                    <IconArrowRight size={13} />
                    <span>{pack.needs_update ? "Обновить" : "Установить"}</span>
                  </button>
                ) : (
                  <>
                    <button
                      id="main-play-btn"
                      type="button"
                      className="btn-primary"
                      onClick={handlePlay}
                    >
                      <IconPlay size={13} />
                      <span id="main-play-label">Играть</span>
                    </button>
                    {backendReachable ? (
                      deleting ? (
                        <button
                          type="button"
                          className="btn-icon btn-sm"
                          disabled
                          title="Идёт удаление сборки"
                          aria-label="Идёт удаление сборки"
                        >
                          <IconTrash size={14} />
                        </button>
                      ) : confirmDelete ? (
                        <button
                          type="button"
                          className="btn-secondary btn-sm btn-danger-ghost"
                          title="Нажмите ещё раз, чтобы удалить сборку"
                          onClick={handleDeleteClick}
                        >
                          <IconTrash size={13} />
                          <span>Удалить?</span>
                        </button>
                      ) : (
                        <button
                          type="button"
                          className="btn-icon"
                          title="Удалить сборку (нужно два клика)"
                          aria-label={`Удалить ${packName}`}
                          onClick={handleDeleteClick}
                        >
                          <IconTrash size={15} />
                        </button>
                      )
                    ) : null}
                  </>
                )}

                <div className="popover-anchor">
                  <button
                    id="dock-change-pack-btn"
                    type="button"
                    className="btn-secondary"
                    onClick={() => {
                      const next = !packMenuOpen;
                      setPackMenuOpen(next);
                      if (next && backendReachable && !modpacks.length) {
                        void loadModpacks();
                      }
                    }}
                  >
                    Сменить сборку
                  </button>

                  {packMenuOpen ? (
                    <div id="dock-pack-popover" className="menu-popover above-left">
                      <div className="menu-popover-head">
                        <span>Выбор сборки</span>
                        <button
                          id="dock-open-library-btn"
                          type="button"
                          className="btn-ghost btn-sm"
                          onClick={() => void openAllPacks()}
                        >
                          Все сборки
                        </button>
                      </div>
                      {!modpacks.length ? (
                        <div className="menu-note">
                          Список пуст — загляните в библиотеку сборок
                        </div>
                      ) : (
                        modpacks.map((p) => (
                          <button
                            key={p.id}
                            type="button"
                            className="menu-row"
                            onClick={() => {
                              selectPack(p.id);
                              setPackMenuOpen(false);
                            }}
                          >
                            <span
                              className={`status-dot ${p.id === pack?.id ? "" : "muted"}`}
                            />
                            <span style={{ flex: 1 }}>{p.name}</span>
                            <span className="mono" style={{ fontSize: 11, color: "#71717A" }}>
                              {p.mc_version} · {fmtBytes(p.total_size)}
                            </span>
                          </button>
                        ))
                      )}
                    </div>
                  ) : null}
                </div>
              </>
            ) : (
              <button
                id="dock-choose-pack-btn"
                type="button"
                className="btn-primary"
                onClick={() => void openAllPacks()}
              >
                <IconBox size={13} />
                <span>Выбрать сборку</span>
              </button>
            )}

            <button
              id="hero-pack-settings-btn"
              type="button"
              className="btn-icon"
              title="Настройки сборки"
              aria-label="Настройки сборки"
              onClick={() => void openSettings()}
            >
              <IconSettings size={16} />
            </button>

            <button
              id="tile-folder"
              type="button"
              className="btn-icon"
              title="Открыть папку сборки"
              aria-label="Открыть папку сборки"
              onClick={handleOpenFolder}
            >
              <IconFolder size={16} />
            </button>
          </div>
        </div>

        <div className="hero-artwork" aria-hidden="true">
          {packIconUrl ? (
            <img src={packIconUrl} alt="" />
          ) : (
            <HeroAirshipArtwork />
          )}
          <div className="hero-artwork-mask" />
        </div>

        {isInstalling ? (
          <div className="hero-progress-line">
            <div
              id="progress-bar"
              className="hero-progress-fill"
              style={{ width: `${progressPct}%` }}
            />
          </div>
        ) : null}
      </div>

      {/* Row 2: 65% News Changelog / 35% Character Studio */}
      <div className="home-bottom">
        <div id="lobby-news-card" className="surface-card">
          <div className="card-head">
            <div className="card-title-group">
              <h2 className="card-title">Новости и обновления</h2>
              <span className="count-chip">{displayNews.length}</span>
            </div>
            {showDetected || guestRoom ? (
              <div className="lan-banner-strip">
                {showDetected ? (
                  <>
                    <span>
                      LAN-мир на порту <code className="mono">{detPort}</code>
                    </span>
                    <button
                      id="quick-share-lan-btn"
                      type="button"
                      className="btn-secondary btn-sm"
                      onClick={() => {
                        if (detPort) {
                          void startHosting({
                            name: `Мир ${user?.username || "Игрока"}`,
                            port: detPort,
                            packId: pack?.id || "",
                          });
                        }
                      }}
                    >
                      Открыть друзьям
                    </button>
                  </>
                ) : guestRoom ? (
                  <>
                    <span>
                      Туннель: <code className="mono">{guestRoom.address}</code>
                    </span>
                    <button
                      id="quick-launch-room-btn"
                      type="button"
                      className="btn-primary btn-sm"
                      onClick={() => {
                        const pid = guestRoom.modpack_id || pack?.id;
                        if (pid) void playPack(pid, guestRoom.address);
                      }}
                    >
                      Войти
                    </button>
                  </>
                ) : null}
              </div>
            ) : null}
          </div>

          <div id="lobby-news-list" className="news-list">
            {displayNews.map((item, idx) => {
              const tagUpper = String(item.tag || "ОБНОВЛЕНИЕ").toUpperCase();
              const tagCls = tagUpper.includes("ИВЕНТ")
                ? "news-tag is-event"
                : tagUpper.includes("ОБНОВ")
                  ? "news-tag is-update"
                  : "news-tag";
              return (
                <button
                  key={`${item.id}-${idx}`}
                  type="button"
                  className="news-row"
                  onClick={() => openNewsModal(item)}
                >
                  <span className="news-date">{item.shortDate}</span>
                  <span className="news-row-main">
                    <span className={tagCls}>{tagUpper}</span>
                    <span className="news-row-title">{item.title}</span>
                  </span>
                  <span className="news-row-arrow">
                    <IconArrowRight size={15} />
                  </span>
                </button>
              );
            })}
          </div>
        </div>

        <div className="surface-card">
          <div className="card-head">
            <h2 className="card-title">Персонаж</h2>
          </div>

          <div className="character-stage-wrap">
            <div className="studio-backlight" aria-hidden="true" />
            <SkinStage
              canvasId="skin-3d-canvas"
              canvasClassName="skin-3d-canvas"
              hostClassName="home-skin-host"
              skinUrl={elySkinUrl}
              capeUrl={elyCapeUrl}
              slim={elySlim}
              pose={pose}
              targetYaw={lobbyYaw}
              paused={pauseLobbyStage}
              nick={user?.username || "Steve"}
              variant="lobby"
              customFrame={HOME_SKIN_FRAME}
              showNametag={false}
              onBodyClick={openWardrobe}
              onPoseChange={setPose}
            />
          </div>

          <div className="character-controls">
            <div className="anim-switcher" role="group" aria-label="Анимация персонажа">
              <button
                id="hero-pose-prev-btn"
                type="button"
                className="anim-step-btn"
                aria-label="Предыдущая анимация"
                onClick={() => stepPose(-1)}
              >
                <IconChevronLeft size={14} />
              </button>
              <button
                id="hero-pose-btn"
                type="button"
                className="anim-label-btn"
                onClick={() => stepPose(1)}
              >
                <span id="hero-pose-label">{animLabel}</span>
              </button>
              <button
                id="hero-pose-next-btn"
                type="button"
                className="anim-step-btn"
                aria-label="Следующая анимация"
                onClick={() => stepPose(1)}
              >
                <IconChevronRight size={14} />
              </button>
            </div>

            <button
              id="hero-host-world-btn"
              type="button"
              className="btn-secondary btn-sm"
              onClick={() => void openLan()}
            >
              Пати
            </button>
          </div>
        </div>
      </div>
    </section>
  );
}
