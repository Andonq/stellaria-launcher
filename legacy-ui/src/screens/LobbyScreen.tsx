import { useEffect, useRef, useState } from "react";
import { PixelHeadCanvas, PxIcon } from "../components/PxIcon";
import { SkinStage } from "../components/SkinStage";
import { fmtBytes, fmtShortDate, newsTagClass } from "../lib/api";
import {
  POSE_LABELS,
  getSelectedPackFromState,
  useLauncherStore,
} from "../state/useLauncherStore";

export function LobbyScreen(): React.ReactElement {
  const authenticated = useLauncherStore((s) => s.authenticated);
  const elyAuthenticated = useLauncherStore((s) => s.elyAuthenticated);
  const elyLoginBusy = useLauncherStore((s) => s.elyLoginBusy);
  const elySkinUrl = useLauncherStore((s) => s.elySkinUrl);
  const elyCapeUrl = useLauncherStore((s) => s.elyCapeUrl);
  const elySlim = useLauncherStore((s) => s.elySlim);
  const activeView = useLauncherStore((s) => s.activeView);
  const activeTileId = useLauncherStore((s) => s.activeTileId);
  const consoleOpen = useLauncherStore((s) => s.consoleOpen);
  const newsModalItem = useLauncherStore((s) => s.newsModalItem);
  const snapshot = useLauncherStore((s) => s.snapshot);
  const modpacks = useLauncherStore((s) => s.modpacks);
  const selectedPackId = useLauncherStore((s) => s.selectedPackId);
  const rooms = useLauncherStore((s) => s.rooms);
  const news = useLauncherStore((s) => s.news);
  const skinSeen = useLauncherStore((s) => s.skinSeen);
  const serverStatusText = useLauncherStore((s) => s.serverStatusText);
  const pose = useLauncherStore((s) => s.pose);
  const lobbyYaw = useLauncherStore((s) => s.lobbyYaw);

  const setActiveView = useLauncherStore((s) => s.setActiveView);
  const setModpacksMode = useLauncherStore((s) => s.setModpacksMode);
  const openAuthModal = useLauncherStore((s) => s.openAuthModal);
  const refreshElySkin = useLauncherStore((s) => s.refreshElySkin);
  const markSkinSeen = useLauncherStore((s) => s.markSkinSeen);
  const loadModpacks = useLauncherStore((s) => s.loadModpacks);
  const inspectModpack = useLauncherStore((s) => s.inspectModpack);
  const loadRooms = useLauncherStore((s) => s.loadRooms);
  const loadNews = useLauncherStore((s) => s.loadNews);
  const refreshSystemInfo = useLauncherStore((s) => s.refreshSystemInfo);
  const openNewsModal = useLauncherStore((s) => s.openNewsModal);
  const setConsoleOpen = useLauncherStore((s) => s.setConsoleOpen);
  const selectPack = useLauncherStore((s) => s.selectPack);
  const playPack = useLauncherStore((s) => s.playPack);
  const syncPack = useLauncherStore((s) => s.syncPack);
  const stopGame = useLauncherStore((s) => s.stopGame);
  const openPackFolder = useLauncherStore((s) => s.openPackFolder);
  const startHosting = useLauncherStore((s) => s.startHosting);
  const logout = useLauncherStore((s) => s.logout);
  const cyclePose = useLauncherStore((s) => s.cyclePose);
  const setPose = useLauncherStore((s) => s.setPose);
  const showToast = useLauncherStore((s) => s.showToast);

  const [accountMenuOpen, setAccountMenuOpen] = useState(false);
  const [popoverOpen, setPopoverOpen] = useState(false);

  const accWrapRef = useRef<HTMLDivElement | null>(null);
  const popoverRef = useRef<HTMLDivElement | null>(null);
  const dockPackIconRef = useRef<HTMLDivElement | null>(null);
  const dockChangeBtnRef = useRef<HTMLButtonElement | null>(null);

  useEffect(() => {
    const onDocClick = (e: MouseEvent) => {
      const target = e.target as Node | null;
      if (
        popoverOpen &&
        popoverRef.current &&
        !popoverRef.current.contains(target) &&
        !dockPackIconRef.current?.contains(target) &&
        !dockChangeBtnRef.current?.contains(target)
      ) {
        setPopoverOpen(false);
      }
      if (accountMenuOpen && accWrapRef.current && !accWrapRef.current.contains(target)) {
        setAccountMenuOpen(false);
      }
    };
    document.addEventListener("click", onDocClick);
    return () => document.removeEventListener("click", onDocClick);
  }, [popoverOpen, accountMenuOpen]);

  const pack = getSelectedPackFromState({ modpacks, selectedPackId });
  const baseUrl = (snapshot?.server_url || "").replace(/\/$/, "");
  const user = snapshot?.auth?.user;
  // Единые поля скина: elySkinUrl/elyCapeUrl/elySlim заполняются и скином из
  // Ely.by, и скином, загруженным на сервер Stellaria (applyStellariaSkin).
  // null => персонаж Steve. Гейт по elyAuthenticated ломал скин у Stellaria.
  const stageSkinUrl = elySkinUrl;
  const stageCapeUrl = elyCapeUrl;
  const stageSlim = elySlim;
  const running = !!snapshot?.game_running;

  const packIconUrl = pack?.icon_url
    ? `${baseUrl}${pack.icon_url}?t=${encodeURIComponent(pack.updated_at || String(pack.revision))}`
    : "/static/assets/pack_default.png";

  const detPort = snapshot?.detected_lan_port;
  const hostRoom = snapshot?.host_room;
  const guestRoom = snapshot?.guest_room;
  const showDetected = !!detPort && !hostRoom;
  const hasLanAlert = showDetected || rooms.length > 0;
  const showLanRing = hasLanAlert || !!hostRoom || !!guestRoom;

  const progressPct = Number(snapshot?.progress?.percent || 0);
  const progressMsg = snapshot?.progress?.message || "";
  const isInstalling = !!progressMsg && progressPct > 0 && progressPct < 100;

  let dockStatusLine = "Откройте /admin для загрузки сборок";
  let hudUpdateText = "Сборок на сервере пока нет";
  let playSubLabel = "Авто-Java";
  let playMiniWidth = "70%";

  if (running) {
    dockStatusLine = "● Minecraft запущен";
    hudUpdateText = "Игра запущена · Логи активны";
    playSubLabel = "Остановить";
    playMiniWidth = "100%";
  } else if (isInstalling) {
    dockStatusLine = progressMsg;
    hudUpdateText = `${progressMsg} (${progressPct}%)`;
    playSubLabel = pack ? fmtBytes(pack.total_size) : `${progressPct}%`;
    playMiniWidth = `${progressPct}%`;
  } else if (pack) {
    if (pack.needs_update) {
      dockStatusLine = "⬇ Доступно обновление сборки";
      hudUpdateText = `Доступно обновление rev.${pack.revision}`;
    } else if (pack.installed) {
      dockStatusLine = "✓ Сборка готова к запуску";
      hudUpdateText = `Сборка актуальна · rev.${pack.revision}`;
    } else {
      dockStatusLine = "⬇ Скачается автоматически при старте";
      hudUpdateText = `Готова к установке (${fmtBytes(pack.total_size)})`;
    }
    playSubLabel = pack.installed ? pack.mc_version : fmtBytes(pack.total_size);
    playMiniWidth = pack.installed ? "100%" : "35%";
  }

  const openModpacks = async (mode: "library" | "mods") => {
    setModpacksMode(mode);
    setActiveView("modpacks", mode === "mods" ? "tile-catalog-mods" : "tile-modpacks");
    await loadModpacks();
    const cur = getSelectedPackFromState(useLauncherStore.getState());
    if (cur) void inspectModpack(cur.id);
  };

  const openWardrobe = () => {
    markSkinSeen();
    setActiveView("skin", "tile-skin");
  };

  const openLan = async () => {
    setActiveView("lan", "tile-lan");
    await loadRooms();
  };

  const openSettings = async () => {
    setAccountMenuOpen(false);
    setActiveView("settings");
    await refreshSystemInfo();
  };

  const sourceTagText =
    pack?.source_type === "modrinth"
      ? "👑 Modrinth"
      : pack?.source_type === "curseforge"
        ? "👑 CurseForge"
        : "👑 Stellaria";

  const copyGuestAddress = () => {
    const addr = guestRoom?.address;
    if (!addr) return;
    void navigator.clipboard.writeText(addr);
    showToast(`Скопировано: ${addr}`);
  };

  const pauseLobbyStage =
    activeView !== "lobby" || consoleOpen || !!newsModalItem || running;

  return (
    <div id="launcher-shell" className="lobby-shell">
      <main id="view-lobby" className="lobby-stage">
        {/* Left Layered HubTiles */}
        <nav className="lobby-left nav-stack" aria-label="Разделы">
          <button
            id="tile-modpacks"
            className={`ht ht-packs feature-tile ${activeTileId === "tile-modpacks" ? "active" : ""}`}
            type="button"
            onClick={() => void openModpacks("library")}
          >
            <span className="ht-frame">
              <span className="ht-plate">
                <span className="ht-edge-t" />
                <span className="ht-rays" />
              </span>
            </span>
            <span className="ht-artbox">
              <img className="ht-art" src="/static/assets/tile_packs.png" alt="" />
            </span>
            <span className="ht-band">
              <b className="ht-title">Сборки</b>
              <span id="tile-packs-sub" className="ht-sub">
                {pack ? `${pack.name} · v${pack.revision}` : "Добавьте сборку"}
              </span>
            </span>
          </button>

          <button
            id="tile-skin"
            className={`ht ht-wardrobe feature-tile ${!skinSeen ? "is-hot" : ""} ${activeTileId === "tile-skin" ? "active" : ""}`}
            type="button"
            onClick={() => void openWardrobe()}
          >
            <span
              id="tile-skin-badge"
              className={skinSeen ? "ht-gift hidden" : "ht-gift"}
              aria-hidden="true"
            >
              !
            </span>
            <span className="ht-frame">
              <span className="ht-plate">
                <span className="ht-edge-t" />
                <span className="ht-rays" />
              </span>
            </span>
            <span className="ht-artbox">
              <img className="ht-art" src="/static/assets/tile_skin.png" alt="" />
            </span>
            <span className="ht-band">
              <b className="ht-title">Мой скин</b>
              <span className="ht-sub">
                {!authenticated
                  ? "Войти через Ely.by"
                  : elyAuthenticated
                    ? "Скин из Ely.by"
                    : elySkinUrl
                      ? "Скин загружен"
                      : "Скин не выбран"}
              </span>
            </span>
          </button>

          <button
            id="tile-lan"
            className={`ht ht-lan feature-tile ${activeTileId === "tile-lan" ? "active" : ""}`}
            type="button"
            onClick={() => void openLan()}
          >
            <span
              id="tile-lan-badge"
              className={hasLanAlert ? "ht-gift" : "ht-gift hidden"}
              aria-hidden="true"
            >
              !
            </span>
            <span
              id="tile-lan-ring"
              className={showLanRing ? "px-run-ring ht-run" : "px-run-ring ht-run hidden"}
              aria-hidden="true"
            />
            <span className="ht-ribbon">Без VPN</span>
            <span className="ht-frame">
              <span className="ht-plate">
                <span className="ht-edge-t" />
                <span className="ht-rays" />
              </span>
            </span>
            <span className="ht-artbox">
              <img className="ht-art" src="/static/assets/tile_friends.png" alt="" />
            </span>
            <span className="ht-band">
              <b className="ht-title">С друзьями</b>
              <span id="tile-lan-sub" className="ht-sub">
                {rooms.length ? `Онлайн миров: ${rooms.length}` : "Локальные миры"}
              </span>
            </span>
          </button>

          <button
            id="tile-catalog-mods"
            className={`ht ht-catalog feature-tile ${activeTileId === "tile-catalog-mods" ? "active" : ""}`}
            type="button"
            onClick={() => void openModpacks("mods")}
          >
            <span id="tile-mods-pill" className="ht-ribbon">
              {pack ? `✦ ${pack.file_count || 0} файлов` : "✦ Состав"}
            </span>
            <span className="ht-frame">
              <span className="ht-plate">
                <span className="ht-edge-t" />
                <span className="ht-rays" />
              </span>
            </span>
            <span className="ht-artbox">
              <img className="ht-art" src="/static/assets/tile_mods.png" alt="" />
            </span>
            <span className="ht-band">
              <b className="ht-title">Моды</b>
              <span className="ht-sub-row">
                <span id="tile-mods-sub" className="ht-sub">
                  {pack ? pack.loader : "Состав сборки"}
                </span>
                <b id="tile-mods-count" className="ht-count">
                  {pack ? String(pack.file_count || 0) : "0"}
                </b>
              </span>
            </span>
          </button>
        </nav>

        {/* Top-Right HUD Bar */}
        <div className="lobby-hud-top topbar is-lobby">
          <div className="lb-btns">
            <button
              id="hud-online-btn"
              className="lb-btn lb-friends"
              type="button"
              title="Миры друзей в сети"
              onClick={() => void openLan()}
            >
              <div
                id="hud-heads-wrap"
                className={rooms.length === 0 ? "lb-heads off" : "lb-heads"}
              >
                <PixelHeadCanvas
                  id="hud-head-steve"
                  className="lb-head"
                  width={8}
                  height={8}
                  skinUrl={null}
                  fallbackType="steve"
                />
                <PixelHeadCanvas
                  id="hud-head-alex"
                  className="lb-head"
                  width={8}
                  height={8}
                  skinUrl={null}
                  fallbackType="alex"
                />
              </div>
              <span className="lb-txt">
                <b id="hud-rooms-count">{rooms.length}</b>
                <i>в сети</i>
              </span>
            </button>

            {!authenticated ? (
              <button
                id="hud-ely-login-btn"
                className="lb-btn lb-play"
                style={{
                  minHeight: "42px",
                  padding: "0 14px",
                  fontSize: "12px",
                  borderRadius: "10px",
                }}
                type="button"
                disabled={elyLoginBusy}
                onClick={() => openAuthModal("ely", "login")}
              >
                <span className="lb-play-shine" />
                <span className="lb-play-label">
                  {elyLoginBusy ? "Ожидание..." : "Войти / Ely.by"}
                </span>
              </button>
            ) : null}

            <div className="account-dropdown-wrap" ref={accWrapRef}>
              <button
                id="hud-user-card"
                className="lb-btn lb-acc"
                type="button"
                title={authenticated ? "Профиль игрока" : "Аккаунт и вход"}
                onClick={() => setAccountMenuOpen((o) => !o)}
              >
                <div className="ava">
                  <PixelHeadCanvas
                    id="sidebar-face"
                    className="face-avatar"
                    width={8}
                    height={8}
                    skinUrl={stageSkinUrl}
                    fallbackType="steve"
                  />
                </div>
                <div className="lb-acc-txt">
                  <div className="acc-nick-row">
                    <b id="sidebar-username" className="acc-nick">
                      {authenticated && user?.username ? user.username : "Steve"}
                    </b>
                    <span
                      id="hud-skin-count"
                      className="acc-streak"
                      title="Сборки Stellaria"
                    >
                      <PxIcon name="flame" size={11} />
                      <span id="user-pack-count">{Math.max(1, modpacks.length)}</span>
                    </span>
                  </div>
                  <i id="server-status-text">{serverStatusText}</i>
                </div>
                <PxIcon name="chev-d" size={12} className="acc-chev" />
              </button>

              <div
                id="account-menu"
                className={accountMenuOpen ? "acc-menu px-box-sm" : "acc-menu px-box-sm hidden"}
              >
                {!authenticated ? (
                  <>
                    <button
                      id="menu-ely-login-btn"
                      className="account-menu-item"
                      type="button"
                      onClick={() => {
                        setAccountMenuOpen(false);
                        openAuthModal("ely", "login");
                      }}
                    >
                      <PxIcon name="sparkles" size={14} /> Войти в Ely.by
                    </button>
                    <button
                      id="menu-ely-register-btn"
                      className="account-menu-item"
                      type="button"
                      onClick={() => {
                        setAccountMenuOpen(false);
                        openAuthModal("ely", "register");
                      }}
                    >
                      <PxIcon name="rocket" size={14} /> Регистрация в Ely.by
                    </button>
                    <button
                      id="menu-local-auth-btn"
                      className="account-menu-item"
                      type="button"
                      onClick={() => {
                        setAccountMenuOpen(false);
                        openAuthModal("stellaria", "login");
                      }}
                    >
                      <PxIcon name="users" size={14} /> Аккаунт Stellaria
                    </button>
                  </>
                ) : (
                  <>
                    <button
                      id="menu-open-skin-btn"
                      className="account-menu-item"
                      type="button"
                      onClick={() => {
                        setAccountMenuOpen(false);
                        openWardrobe();
                      }}
                    >
                      <PxIcon name="sparkles" size={14} /> Персонаж и скин
                    </button>
                    {elyAuthenticated ? (
                      <button
                        id="menu-refresh-ely-skin-btn"
                        className="account-menu-item"
                        type="button"
                        onClick={() => {
                          setAccountMenuOpen(false);
                          void refreshElySkin();
                        }}
                      >
                        <PxIcon name="download" size={14} /> Обновить скин с Ely.by
                      </button>
                    ) : null}
                  </>
                )}
                <button
                  id="menu-open-settings-btn"
                  className="account-menu-item"
                  type="button"
                  onClick={() => void openSettings()}
                >
                  <PxIcon name="gear" size={14} /> Память RAM и Java
                </button>
                {authenticated ? (
                  <button
                    id="logout-btn"
                    className="account-menu-item danger"
                    type="button"
                    onClick={() => {
                      setAccountMenuOpen(false);
                      void logout();
                    }}
                  >
                    <PxIcon name="x" size={14} /> Выйти из аккаунта
                  </button>
                ) : null}
              </div>
            </div>

            <button
              id="toggle-console-btn"
              className="lb-btn lb-probe is-live"
              type="button"
              title="Телеметрия и консоль Minecraft"
              onClick={() => setConsoleOpen(true)}
            >
              <PxIcon name="probe" size={24} />
              <span
                id="running-dot"
                className={running ? "live-dot" : "live-dot hidden"}
              />
            </button>

            <button
              id="open-settings-btn"
              className="lb-btn lb-gear"
              type="button"
              title="Настройки"
              onClick={() => void openSettings()}
            >
              <PxIcon name="gear" size={22} />
            </button>
          </div>
        </div>

        {/* Live LAN / Tunnel Pill */}
        <div
          id="lan-live-pill"
          className={!showDetected && !guestRoom ? "lan-live-pill px-box-sm hidden" : "lan-live-pill px-box-sm"}
        >
          <div
            id="lan-live-detected"
            className={showDetected ? "lan-live-row" : "lan-live-row hidden"}
          >
            <span>
              Обнаружен мир на порту <strong id="detected-port-value">{detPort ?? ""}</strong>
            </span>
            <button
              id="quick-share-lan-btn"
              className="mc-btn mc-btn-emerald btn-xs"
              type="button"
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
          </div>
          <div
            id="lan-live-guest"
            className={guestRoom ? "lan-live-row" : "lan-live-row hidden"}
          >
            <span>
              Туннель: <code id="live-guest-addr">{guestRoom?.address || ""}</code>
            </span>
            <button
              id="copy-live-addr-btn"
              className="mc-btn mc-btn-dark btn-xs"
              type="button"
              onClick={copyGuestAddress}
            >
              Копировать
            </button>
            <button
              id="quick-launch-room-btn"
              className="mc-btn mc-btn-crimson btn-xs"
              type="button"
              onClick={() => {
                const pid = guestRoom?.modpack_id || pack?.id;
                if (!pid) {
                  showToast("Нет доступной сборки для запуска");
                  return;
                }
                void playPack(pid, guestRoom?.address || "");
              }}
            >
              Войти в игру
            </button>
          </div>
        </div>

        {/* Center Full-Body 3D Steve Stage (Millida mine3d) */}
        <div className="lobby-char-stage">
          <SkinStage
            canvasId="skin-3d-canvas"
            canvasClassName="skin-3d-canvas"
            hostClassName="lobby-skin-host"
            skinUrl={stageSkinUrl}
            capeUrl={stageCapeUrl}
            slim={stageSlim}
            pose={pose}
            targetYaw={lobbyYaw}
            paused={pauseLobbyStage}
            nick={user?.username || "Steve"}
            variant="lobby"
            onBodyClick={() => openWardrobe()}
            onPoseChange={setPose}
          />
        </div>

        {/* Right Cosmic News & Changelog Card (.lobby-right-card wraps .lrec-card!) */}
        <aside id="lobby-news-card" className="lobby-right-card">
          <div className="lrec-card px-box">
            <div className="lrec-top-strip">
              <span className="lrec-kicker">
                <PxIcon name="sparkles" size={14} />
                <span id="hud-update-text" className="update-bar-text">
                  {hudUpdateText}
                </span>
              </span>
              <div className="lrec-top-actions">
                <button
                  id="quick-sync-btn"
                  className="lrec-mini-btn"
                  type="button"
                  title="Проверить обновления сборки"
                  onClick={async () => {
                    await loadModpacks();
                    const cur = getSelectedPackFromState(useLauncherStore.getState());
                    if (!cur) {
                      showToast("Список сборок обновлён");
                      return;
                    }
                    await syncPack(cur.id);
                  }}
                >
                  <PxIcon name="refresh" size={12} />
                </button>
                <button
                  id="refresh-lobby-news-btn"
                  className="lrec-mini-btn"
                  type="button"
                  title="Обновить ленту новостей"
                  onClick={async () => {
                    await loadNews();
                    showToast("Лента новостей обновлена");
                  }}
                >
                  <PxIcon name="refresh" size={12} />
                </button>
              </div>
            </div>

            <div className="lrec-content-wrap">
              <div id="lobby-news-list" className="news-feed-list">
                {!news.length ? (
                  <div className="news-item-card tag-info">
                    <div className="news-item-meta">
                      <span className="news-tag-pill">STELLARIA ORBIT</span>
                      <span className="news-date">2026</span>
                    </div>
                    <div className="news-item-title">Орбитальный хаб готов</div>
                    <div className="news-item-body">
                      Выбери сборку внизу или настрой 3D-скин с объёмными слоями.
                    </div>
                  </div>
                ) : (
                  news.map((item) => (
                    <button
                      key={item.id + item.title}
                      type="button"
                      className={`news-item-card ${newsTagClass(item.tag)}`}
                      onClick={() => openNewsModal(item)}
                    >
                      <div className="news-item-meta">
                        <span className="news-tag-pill">
                          {item.pinned ? "★ " : ""}
                          {item.tag || "ОБНОВЛЕНИЕ"}
                        </span>
                        <span className="news-date">{fmtShortDate(item.created_at)}</span>
                      </div>
                      <div className="news-item-title">{item.title}</div>
                      {item.body ? <div className="news-item-body">{item.body}</div> : null}
                    </button>
                  ))
                )}
              </div>
            </div>

            <div id="lobby-news-title" style={{ display: "none" }} />
            <div id="lobby-news-dots" className="lrec-dots" aria-hidden="true">
              {Array.from(
                { length: Math.min(5, Math.max(1, news.length || 1)) },
                (_, i) => (
                  <span key={i} className={i === 0 ? "on" : ""} />
                )
              )}
            </div>
          </div>
        </aside>

        {/* Bottom Centered Launch Dock & Action Chips */}
        <footer className="launch-dock-wrap lobby-side">
          <div className="lobby-who">
            <div className="lobby-chips hero-quick-row">
              <button
                id="hero-find-rooms-btn"
                className="lchip"
                type="button"
                onClick={() => void openLan()}
              >
                <PxIcon name="search" size={15} />
                <b>Миры друзей</b>
              </button>

              <button
                id="hero-host-world-btn"
                className="lchip"
                type="button"
                onClick={() => void openLan()}
              >
                <PxIcon name="users" size={15} />
                <b>Позвать друга</b>
              </button>

              <button
                id="hero-pose-btn"
                className="lchip lchip-pose"
                type="button"
                title="Сменить 3D-позу персонажа (или двойной клик по Стиву)"
                onClick={cyclePose}
              >
                <b id="hero-pose-label">{POSE_LABELS[pose]}</b>
              </button>
            </div>
          </div>

          <div className="dock-anchor">
            <div
              id="dock-pack-popover"
              ref={popoverRef}
              className={popoverOpen ? "dock-popover px-box" : "dock-popover px-box hidden"}
            >
              <div className="popover-head">
                <span>Быстрая смена сборки</span>
                <button
                  id="dock-open-library-btn"
                  className="popover-lib-link"
                  type="button"
                  onClick={() => {
                    setPopoverOpen(false);
                    void openModpacks("library");
                  }}
                >
                  Открыть библиотеку →
                </button>
              </div>
              <div id="dock-popover-list" className="popover-list">
                {!modpacks.length ? (
                  <div className="meta-text">
                    Сборок пока нет. Загрузите сборку в веб-админке.
                  </div>
                ) : (
                  modpacks.map((p) => {
                    const imgUrl = p.icon_url
                      ? `${baseUrl}${p.icon_url}?t=${encodeURIComponent(p.updated_at || String(p.revision))}`
                      : "/static/assets/pack_default.png";
                    const isSel = p.id === pack?.id;
                    return (
                      <button
                        key={p.id}
                        type="button"
                        className={isSel ? "popover-item active" : "popover-item"}
                        onClick={() => {
                          selectPack(p.id);
                          setPopoverOpen(false);
                        }}
                      >
                        <div className="popover-item-icon">
                          <img src={imgUrl} alt="" />
                        </div>
                        <div style={{ flex: 1, minWidth: 0 }}>
                          <div style={{ fontWeight: 900, fontSize: 14 }}>{p.name}</div>
                          <div className="meta-text">
                            {p.mc_version} · {p.loader} · {p.file_count} файлов
                          </div>
                        </div>
                        <span
                          style={{
                            fontWeight: 900,
                            color: isSel ? "#facc15" : "#9ca3af",
                          }}
                        >
                          {isSel ? "✓ Выбрана" : "Выбрать"}
                        </span>
                      </button>
                    );
                  })
                )}
              </div>
            </div>

            <div className="launch-dock lobby-row">
              <div id="selected-pack-card" className="dock-pack-card lobby-mode-card">
                <div
                  id="dock-pack-icon"
                  ref={dockPackIconRef}
                  className="dock-pack-icon lobby-mode-art"
                  title="Нажмите, чтобы сменить сборку"
                  onClick={() => setPopoverOpen((o) => !o)}
                >
                  <img id="dock-pack-img" src={packIconUrl} alt="" />
                  <span id="dock-pack-letter" className="hidden">
                    S
                  </span>
                  <span id="dock-source-tag" className="source-tag">
                    {sourceTagText}
                  </span>
                </div>

                <div className="dock-pack-body lobby-mode-body">
                  <div className="dock-eyebrow lobby-mode-lab">СЕГОДНЯ ИГРАЕМ</div>
                  <b id="dock-pack-name" className="dock-pack-name">
                    {pack ? pack.name : "Нет сборок"}
                  </b>
                  <div id="dock-pack-meta" className="dock-pack-meta">
                    {pack ? `${pack.mc_version} · ${pack.loader}` : "Добавьте сборку в веб-админке"}
                  </div>
                  <div className="dock-change-row">
                    <button
                      id="dock-change-pack-btn"
                      ref={dockChangeBtnRef}
                      className="dock-change-link"
                      type="button"
                      onClick={() => setPopoverOpen((o) => !o)}
                    >
                      Сменить сборку ▸
                    </button>
                    <span className="dock-status-sep">·</span>
                    <span id="dock-status-line" className="dock-status-inline">
                      {dockStatusLine}
                    </span>
                    <span
                      id="progress-pct"
                      className={isInstalling ? "dock-pct" : "dock-pct hidden"}
                    >
                      {progressPct}%
                    </span>
                  </div>
                </div>

                <div className="dock-progress-track">
                  <div
                    id="progress-bar"
                    className="dock-progress-fill"
                    style={{ width: `${progressPct}%` }}
                  />
                </div>
              </div>

              <div className="play-col">
                <button
                  id="main-play-btn"
                  className={running ? "px-play-huge is-running" : "px-play-huge"}
                  type="button"
                  onClick={() => {
                    if (running) {
                      void stopGame();
                      return;
                    }
                    if (!pack) {
                      showToast("Нет доступных сборок — загрузите в веб-админке");
                      return;
                    }
                    void playPack(pack.id);
                  }}
                >
                  <PxIcon name={running ? "stop" : "play"} size={28} className="play-tri" />
                  <div className="play-text-wrap">
                    <span id="main-play-label" className="play-main">
                      {running ? "В игре" : "Играть"}
                    </span>
                    <div className="play-sub-row">
                      <span id="play-sub-label" className="play-sub">
                        {playSubLabel}
                      </span>
                      <span className="play-mini-meter">
                        <i id="play-mini-fill" style={{ width: playMiniWidth }} />
                      </span>
                    </div>
                  </div>
                </button>
              </div>
            </div>
          </div>
        </footer>

        {/* Bottom-Right Corner Utilities */}
        <div className="lobby-corner-tools">
          <button
            id="dock-ram-btn"
            className="corner-chip"
            type="button"
            title="Настройки ОЗУ и Java"
            onClick={() => void openSettings()}
          >
            <PxIcon name="ram" size={14} />
            <b id="dock-ram-label">{`${((snapshot?.ram_mb || 4096) / 1024).toFixed(1)} ГБ`}</b>
          </button>

          <button
            id="tile-folder"
            className="corner-square"
            type="button"
            title="Открыть папку сборки"
            onClick={() => {
              if (!pack) {
                showToast("Сначала выберите сборку");
                return;
              }
              void openPackFolder(pack.slug);
            }}
          >
            <PxIcon name="folder" size={18} />
          </button>
        </div>
      </main>
    </div>
  );
}
