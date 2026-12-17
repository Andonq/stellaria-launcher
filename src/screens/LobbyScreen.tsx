import { useEffect, useRef, useState } from "react";
import {
  IconArrowRight,
  IconBox,
  IconCamera,
  IconChevronLeft,
  IconChevronRight,
  IconFolder,
  IconPlay,
  IconSettings,
  IconStop,
  IconTrash,
  IconX,
} from "../components/Icons";
import { ScreenshotsModal } from "../components/ScreenshotsModal";
import { SkinStage } from "../components/SkinStage";
import { fmtPlaytime, fmtShortDate } from "../lib/api";
import { heroParallaxMouseMove, spotlightMouseMove } from "../lib/motion";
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

/**
 * Герой-арт главного экрана: светящаяся звезда Stellaria в ночном небе
 * вместо дирижабля. Логотип мягко покачивается и тихо светится;
 * анимация отключается при prefers-reduced-motion.
 */
function HeroLogoArtwork(): React.ReactElement {
  return (
    <svg viewBox="0 0 520 220" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
      <defs>
        <linearGradient id="ha-sky" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stopColor="#151210" />
          <stop offset="55%" stopColor="#1c1712" />
          <stop offset="100%" stopColor="#26201b" />
        </linearGradient>
        <radialGradient id="ha-logo-glow" cx="50%" cy="50%" r="50%">
          <stop offset="0%" stopColor="#ffffff" stopOpacity="0.14" />
          <stop offset="100%" stopColor="#ffffff" stopOpacity="0" />
        </radialGradient>
      </defs>

      <rect width="520" height="220" fill="url(#ha-sky)" />

      {/* Неизменные звёзды на небе */}
      <g fill="#f7e7c4">
        <circle cx="42" cy="34" r="1.4" opacity="0.7" />
        <circle cx="96" cy="18" r="1" opacity="0.5" />
        <circle cx="150" cy="44" r="1.2" opacity="0.6" />
        <circle cx="210" cy="24" r="1" opacity="0.5" />
        <circle cx="262" cy="52" r="1.3" opacity="0.65" />
        <circle cx="318" cy="30" r="1" opacity="0.5" />
        <circle cx="372" cy="58" r="1.2" opacity="0.6" />
        <circle cx="428" cy="22" r="1" opacity="0.5" />
        <circle cx="474" cy="48" r="1.4" opacity="0.7" />
        <circle cx="64" cy="76" r="1" opacity="0.45" />
        <circle cx="188" cy="84" r="1" opacity="0.45" />
        <circle cx="342" cy="92" r="1" opacity="0.4" />
        <circle cx="492" cy="96" r="1" opacity="0.45" />
      </g>

      {/* Логотип Stellaria — мягко покачивается в небе и тихо светится */}
      <g transform="translate(292, 88)">
        <g className="hero-logo">
          <circle className="hero-logo-glow" r="56" fill="url(#ha-logo-glow)" />
          <path
            d="M12 3l1.9 6.1L20 11l-6.1 1.9L12 19l-1.9-6.1L4 11l6.1-1.9L12 3z"
            fill="#f6c453"
            stroke="#ffe6a1"
            strokeWidth="1.1"
            strokeLinejoin="round"
          />
          <path
            d="M12 6.4l1.4 4.5L18 12l-4.6 1.5L12 18l-1.4-4.5L6 12l4.6-1.6L12 6.4z"
            fill="#fff4cf"
          />
        </g>
      </g>

      {/* Маленькая акцентная искорка неподалёку */}
      <g transform="translate(212, 52)">
        <g className="hero-logo hero-logo-sm">
          <path
            d="M12 3l1.9 6.1L20 11l-6.1 1.9L12 19l-1.9-6.1L4 11l6.1-1.9L12 3z"
            fill="#f6c453"
            opacity="0.9"
          />
        </g>
      </g>

      {/* Дальние пиксельные холмы внизу */}
      <g opacity="0.9">
        <rect y="196" width="520" height="24" fill="#17130f" />
        <rect x="0" y="188" width="72" height="8" fill="#1d1813" />
        <rect x="88" y="180" width="56" height="16" fill="#1d1813" />
        <rect x="160" y="188" width="96" height="8" fill="#17130f" />
        <rect x="272" y="176" width="64" height="20" fill="#1d1813" />
        <rect x="352" y="186" width="88" height="10" fill="#17130f" />
        <rect x="456" y="180" width="64" height="16" fill="#1d1813" />
      </g>
    </svg>
  );
}

// Каскад появления главной играет один раз — сразу после splash-экрана.
let lobbyHasEntered = false;

export function LobbyScreen({ introDone = true }: { introDone?: boolean } = {}): React.ReactElement | null {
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
  const playPack = useLauncherStore((s) => s.playPack);
  const selectPack = useLauncherStore((s) => s.selectPack);
  const syncPack = useLauncherStore((s) => s.syncPack);
  const uninstallPack = useLauncherStore((s) => s.uninstallPack);
  const stopGame = useLauncherStore((s) => s.stopGame);
  const openPackFolder = useLauncherStore((s) => s.openPackFolder);
  const openDataDir = useLauncherStore((s) => s.openDataDir);
  const startHosting = useLauncherStore((s) => s.startHosting);
  const stepPose = useLauncherStore((s) => s.stepPose);
  const setPose = useLauncherStore((s) => s.setPose);
  const showToast = useLauncherStore((s) => s.showToast);
  const launch = useLauncherStore((s) => s.launch);
  const cancelLaunch = useLauncherStore((s) => s.cancelLaunch);

  const [confirmDelete, setConfirmDelete] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [shotsOpen, setShotsOpen] = useState(false);

  // При смене выбранной сборки сбрасываем подтверждение удаления.
  useEffect(() => {
    setConfirmDelete(false);
  }, [selectedPackId]);

  // Каскад блоков — только при первом входе на главную (после splash-экрана).
  // Ждём конца анимации ухода splash, чтобы сцена собиралась «под» уходящим затемнением.
  const cascadeEnter = introDone && !lobbyHasEntered;
  useEffect(() => {
    if (introDone) lobbyHasEntered = true;
  }, [introDone]);

  // Мягкий отклик 3D-сцены при переключении стойки/анимации.
  const [poseSettle, setPoseSettle] = useState(false);
  const firstPoseRef = useRef(true);
  useEffect(() => {
    if (firstPoseRef.current) {
      firstPoseRef.current = false;
      return;
    }
    setPoseSettle(true);
    const timer = window.setTimeout(() => setPoseSettle(false), 320);
    return () => window.clearTimeout(timer);
  }, [pose]);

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
  // Живой запуск: стадия и процент идут от SSE-событий бэкенда.
  const launching = !!launch && !running;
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

  // Сборка, в которую играли дольше всего — для карточки быстрого доступа.
  const playtimeMap = snapshot?.playtime_by_slug || {};
  let lastPlayed: (typeof modpacks)[number] | null = null;
  let lastPlayedSec = 0;
  for (const p of modpacks) {
    const sec = Number(playtimeMap[p.slug] || 0);
    if (sec > lastPlayedSec) {
      lastPlayedSec = sec;
      lastPlayed = p;
    }
  }

  return (
    <section
      id="view-lobby"
      className={`home-grid${cascadeEnter ? " cascade-enter" : ""}`}
    >
      {/* Row 1: Full-Width Hero Active Modpack Card */}
      <div className="hero-card spotlight" onMouseMove={heroParallaxMouseMove}>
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

          <div className="hero-actions">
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
                ) : launching && launch ? (
                  <>
                    <button
                      id="main-launch-btn"
                      type="button"
                      className="btn-primary is-launching"
                      disabled
                      title="Идёт запуск игры"
                    >
                      <IconArrowRight size={13} />
                      <span>
                        {launch.stage}… {launch.percent}%
                      </span>
                    </button>
                    <button
                      type="button"
                      className="btn-secondary btn-sm"
                      onClick={cancelLaunch}
                    >
                      Отмена
                    </button>
                  </>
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

                <button
                  id="dock-change-pack-btn"
                  type="button"
                  className="btn-icon"
                  title="Сменить сборку — открыть библиотеку сборок"
                  aria-label="Сменить сборку"
                  onClick={() => void openAllPacks()}
                >
                  <IconBox size={16} />
                </button>

                <button
                  id="dock-remove-pack-btn"
                  type="button"
                  className="btn-icon"
                  title="Убрать сборку с главного экрана"
                  aria-label={`Убрать сборку ${packName} с главного экрана`}
                  onClick={() => {
                    selectPack("");
                    showToast(`Сборка «${packName}» убрана с главного экрана`);
                  }}
                >
                  <IconX size={15} />
                </button>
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

                {pack && pack.installed ? (
                  <button
                    id="hero-screenshots-btn"
                    type="button"
                    className="btn-icon"
                    title="Скриншоты сборки"
                    aria-label="Скриншоты сборки"
                    onClick={() => setShotsOpen(true)}
                  >
                    <IconCamera size={16} />
                  </button>
                ) : null}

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
            <HeroLogoArtwork />
          )}
          <div className="hero-artwork-mask" />
        </div>

        {isInstalling || launching ? (
          <div className="hero-progress-line">
            <div
              id="progress-bar"
              className="hero-progress-fill"
              style={{
                width: `${launching && launch ? launch.percent : progressPct}%`,
              }}
            />
          </div>
        ) : null}
      </div>

      {/* Row 2: 65% News Changelog / 35% Character Studio */}
      <div className="home-bottom">
        <div
          id="lobby-news-card"
          className="surface-card spotlight stagger-rise"
          onMouseMove={spotlightMouseMove}
        >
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

          {/* Быстрый доступ: LAN-мир или прошлая сборка */}
          {hostRoom || lastPlayed ? (
            <div className="quick-access">
              {hostRoom ? (
                <>
                  <span className="quick-access-dot" aria-hidden="true" />
                  <div className="quick-access-main">
                    <span className="quick-access-title">Ваш LAN-мир онлайн</span>
                    <span className="quick-access-sub">
                      {hostRoom.name} · порт {hostRoom.local_port}
                    </span>
                  </div>
                  <button
                    type="button"
                    className="btn-secondary btn-sm"
                    onClick={() => void openLan()}
                  >
                    К комнате
                  </button>
                </>
              ) : lastPlayed ? (
                <>
                  <div className="quick-access-main">
                    <span className="quick-access-title">Недавно играли</span>
                    <span className="quick-access-sub">
                      {lastPlayed.name} · {fmtPlaytime(lastPlayedSec)} в игре
                    </span>
                  </div>
                  <button
                    type="button"
                    className="btn-primary btn-sm"
                    onClick={() => {
                      selectPack(lastPlayed.id);
                      void playPack(lastPlayed.id);
                    }}
                  >
                    <IconPlay size={12} />
                    <span>Играть</span>
                  </button>
                  <button
                    type="button"
                    className="btn-secondary btn-sm"
                    onClick={() => void openAllPacks()}
                  >
                    Сменить
                  </button>
                </>
              ) : null}
            </div>
          ) : null}
        </div>

        <div className="surface-card spotlight stagger-rise" onMouseMove={spotlightMouseMove}>
          <div className="card-head">
            <h2 className="card-title">Персонаж</h2>
          </div>

          <div className={`character-stage-wrap${poseSettle ? " pose-settle" : ""}`}>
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
                <span id="hero-pose-label" key={pose} className="pose-label-anim">
                  {animLabel}
                </span>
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

      {shotsOpen && pack ? (
        <ScreenshotsModal
          slug={pack.slug}
          packName={packName}
          onClose={() => setShotsOpen(false)}
        />
      ) : null}
    </section>
  );
}
