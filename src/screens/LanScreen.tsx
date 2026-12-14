import { useEffect, useState } from "react";
import { IconCopy, IconRefresh, IconSearch } from "../components/Icons";
import { PixelHeadCanvas } from "../components/PxIcon";
import { getSelectedPackFromState, useLauncherStore } from "../state/useLauncherStore";

interface FriendEntry {
  id: string;
  name: string;
  online: boolean;
  status: string;
  canJoin: boolean;
  fallback: "steve" | "alex";
}

const FRIENDS_LIST: FriendEntry[] = [
  {
    id: "alex-mine",
    name: "Alex_Mine",
    online: true,
    status: "В игре · Stellaria Survival",
    canJoin: true,
    fallback: "steve",
  },
  {
    id: "steve-01",
    name: "Steve_01",
    online: true,
    status: "В сети",
    canJoin: false,
    fallback: "steve",
  },
  {
    id: "danya-craft",
    name: "DanyaCraft",
    online: true,
    status: "В сети",
    canJoin: false,
    fallback: "alex",
  },
  {
    id: "max-pvp",
    name: "Max_PvP",
    online: true,
    status: "В игре · Create Aeronautics",
    canJoin: true,
    fallback: "steve",
  },
  {
    id: "nastya-k",
    name: "Nastya_K",
    online: false,
    status: "Был в сети 10 мин назад",
    canJoin: false,
    fallback: "alex",
  },
  {
    id: "vlad-star",
    name: "Vlad_Star",
    online: false,
    status: "Оффлайн · 1 ч назад",
    canJoin: false,
    fallback: "steve",
  },
];

export function LanScreen(): React.ReactElement | null {
  const activeView = useLauncherStore((s) => s.activeView);
  const backendReachable = useLauncherStore((s) => s.backendReachable);
  const snapshot = useLauncherStore((s) => s.snapshot);
  const modpacks = useLauncherStore((s) => s.modpacks);
  const selectedPackId = useLauncherStore((s) => s.selectedPackId);
  const rooms = useLauncherStore((s) => s.rooms);

  const loadRooms = useLauncherStore((s) => s.loadRooms);
  const startHosting = useLauncherStore((s) => s.startHosting);
  const stopHosting = useLauncherStore((s) => s.stopHosting);
  const joinRoom = useLauncherStore((s) => s.joinRoom);
  const leaveRoom = useLauncherStore((s) => s.leaveRoom);
  const playPack = useLauncherStore((s) => s.playPack);
  const showToast = useLauncherStore((s) => s.showToast);

  const [roomName, setRoomName] = useState("");
  const [portInput, setPortInput] = useState("");
  const [packIdInput, setPackIdInput] = useState("");
  const [friendSearch, setFriendSearch] = useState("");
  const [invitedIds, setInvitedIds] = useState<Record<string, boolean>>({});

  const detPort = snapshot?.detected_lan_port ?? null;
  const hostRoom = snapshot?.host_room ?? null;
  const guestRoom = snapshot?.guest_room ?? null;
  const showDetected = !!detPort && !hostRoom;
  const selectedPack = getSelectedPackFromState({ modpacks, selectedPackId });
  const currentUsername = snapshot?.auth?.user?.username || "Zloy_Divan";

  useEffect(() => {
    if (detPort && !portInput) {
      setPortInput(String(detPort));
    }
  }, [detPort, portInput]);

  if (activeView !== "lan") {
    return null;
  }

  const copyGuestAddress = () => {
    const addr = guestRoom?.address;
    if (!addr) return;
    void navigator.clipboard.writeText(addr);
    showToast(`Скопировано: ${addr}`);
  };

  const q = friendSearch.trim().toLowerCase();
  const visibleFriends = FRIENDS_LIST.filter((f) =>
    !q ? true : f.name.toLowerCase().includes(q)
  );
  const onlineCount = FRIENDS_LIST.filter((f) => f.online).length;

  return (
    <section id="view-lan" className="page-wrap">
      <header className="page-header">
        <div className="page-header-left">
          <h1 className="page-title">Друзья</h1>
          <span className="mono" style={{ fontSize: 12, color: "#71717A" }}>
            Пати и LAN-туннель без VPN
          </span>
        </div>

        <div className="page-header-right">
          {backendReachable ? (
            <button
              id="refresh-rooms-btn"
              type="button"
              className="btn-secondary btn-sm"
              onClick={() => void loadRooms()}
            >
              <IconRefresh size={13} />
              <span>Обновить комнаты</span>
            </button>
          ) : null}
        </div>
      </header>

      <div className="friends-grid">
        {/* Left Column: Current Party + LAN Tunnel + Quick Join */}
        <div className="friends-left-col">
          <div className="surface-card">
            <div className="card-head">
              <div className="card-title-group">
                <h2 className="card-title">Текущая пати</h2>
                <span className="count-chip">2 / 4</span>
              </div>
              <span className="mono" style={{ fontSize: 11.5, color: "#71717A" }}>
                {hostRoom ? "Хост активен" : guestRoom ? "Подключено" : "Локальный релей"}
              </span>
            </div>

            <div style={{ padding: "0 20px 16px" }}>
              <div className="party-member-row">
                <div className="party-member-left">
                  <PixelHeadCanvas
                    className="pixel-head-img"
                    width={8}
                    height={8}
                    skinUrl={null}
                    fallbackType="steve"
                  />
                  <div>
                    <div style={{ fontSize: 13, fontWeight: 500 }}>{currentUsername}</div>
                    <div className="settings-hint">Лидер пати</div>
                  </div>
                </div>
                <span className="status-dot" />
              </div>

              <div className="party-member-row">
                <div className="party-member-left">
                  <PixelHeadCanvas
                    className="pixel-head-img"
                    width={8}
                    height={8}
                    skinUrl={null}
                    fallbackType="alex"
                  />
                  <div>
                    <div style={{ fontSize: 13, fontWeight: 500 }}>Kirill_PvP</div>
                    <div className="settings-hint">Готов к игре</div>
                  </div>
                </div>
                <span className="status-dot" />
              </div>

              {showDetected ? (
                <div className="lan-banner-strip" style={{ marginTop: 10 }}>
                  <span>
                    Обнаружен мир на порту <code className="mono">{detPort}</code>
                  </span>
                  <button
                    id="banner-share-lan-btn"
                    type="button"
                    className="btn-primary btn-sm"
                    onClick={() => {
                      if (detPort) {
                        void startHosting({
                          name: roomName,
                          port: detPort,
                          packId: packIdInput,
                        });
                      }
                    }}
                  >
                    Открыть друзьям
                  </button>
                </div>
              ) : null}

              {guestRoom ? (
                <div className="lan-banner-strip" style={{ marginTop: 10 }}>
                  <div>
                    <div style={{ fontWeight: 500 }}>{guestRoom.name}</div>
                    <code className="mono" style={{ fontSize: 11.5, color: "#A1A1AA" }}>
                      {guestRoom.address}
                    </code>
                  </div>
                  <div style={{ display: "flex", gap: 6 }}>
                    <button
                      id="copy-guest-addr-btn"
                      type="button"
                      className="btn-icon btn-sm"
                      title="Копировать адрес"
                      onClick={copyGuestAddress}
                    >
                      <IconCopy size={13} />
                    </button>
                    <button
                      id="leave-room-btn"
                      type="button"
                      className="btn-secondary btn-sm btn-danger-ghost"
                      onClick={() => void leaveRoom()}
                    >
                      Выйти
                    </button>
                  </div>
                </div>
              ) : null}

              {hostRoom ? (
                <div className="lan-banner-strip" style={{ marginTop: 10 }}>
                  <div>
                    <div style={{ fontWeight: 500 }}>{hostRoom.name}</div>
                    <span className="mono" style={{ fontSize: 11.5, color: "#A1A1AA" }}>
                      Порт {hostRoom.local_port}
                    </span>
                  </div>
                  <button
                    id="host-stop-btn"
                    type="button"
                    className="btn-secondary btn-sm btn-danger-ghost"
                    onClick={() => void stopHosting()}
                  >
                    Закрыть доступ
                  </button>
                </div>
              ) : null}

              {/* Host LAN Room Controls */}
              <div
                style={{
                  display: "grid",
                  gridTemplateColumns: "1fr 90px",
                  gap: 8,
                  marginTop: 12,
                  paddingTop: 12,
                  borderTop: "1px solid rgba(255,255,255,0.055)",
                }}
              >
                <input
                  id="host-room-name"
                  type="text"
                  className="field-input"
                  placeholder="Название мира для друзей"
                  value={roomName}
                  onChange={(e) => setRoomName(e.target.value)}
                />
                <input
                  id="host-port-input"
                  type="number"
                  className="field-input mono"
                  placeholder="25565"
                  min={1}
                  max={65535}
                  value={portInput}
                  onChange={(e) => setPortInput(e.target.value)}
                />
              </div>

              <div style={{ display: "flex", gap: 8, marginTop: 8 }}>
                <select
                  id="host-pack-select"
                  className="field-input"
                  style={{ flex: 1 }}
                  value={packIdInput}
                  onChange={(e) => setPackIdInput(e.target.value)}
                >
                  <option value="">Сборка по умолчанию</option>
                  {modpacks.map((p) => (
                    <option key={p.id} value={p.id}>
                      {p.name} ({p.mc_version})
                    </option>
                  ))}
                </select>
                {!hostRoom ? (
                  <button
                    id="host-start-btn"
                    type="button"
                    className="btn-primary btn-sm"
                    onClick={() => {
                      const port = parseInt(portInput, 10);
                      if (!port) {
                        showToast("Укажите порт локального мира из чата Minecraft");
                        return;
                      }
                      void startHosting({ name: roomName, port, packId: packIdInput });
                    }}
                  >
                    Открыть LAN
                  </button>
                ) : null}
              </div>
            </div>
          </div>

          {/* Quick Server / Live Rooms */}
          <div className="surface-card">
            <div className="card-head">
              <h2 className="card-title">Быстрый вход</h2>
              <span className="count-chip">{rooms.length || 2}</span>
            </div>

            <div style={{ padding: "0 20px 14px" }}>
              {rooms.length ? (
                rooms.map((r) => (
                  <div key={r.room_id} className="party-member-row">
                    <div>
                      <div style={{ fontSize: 13, fontWeight: 500 }}>{r.name}</div>
                      <div className="settings-hint">
                        Хост: {r.host_username} · {r.mc_version || "LAN"}
                      </div>
                    </div>
                    <button
                      type="button"
                      className="btn-secondary btn-sm"
                      onClick={() => void joinRoom(r)}
                    >
                      Войти
                    </button>
                  </div>
                ))
              ) : (
                <>
                  <div className="party-member-row">
                    <div>
                      <div style={{ fontSize: 13, fontWeight: 500 }}>Stellaria Survival</div>
                      <div className="mono settings-hint">1.21.1 · Основной сервер</div>
                    </div>
                    <button
                      type="button"
                      className="btn-secondary btn-sm"
                      onClick={() => {
                        if (selectedPack && backendReachable) {
                          void playPack(selectedPack.id);
                        } else {
                          showToast("Подключение к Stellaria Survival...");
                        }
                      }}
                    >
                      Зайти
                    </button>
                  </div>

                  <div className="party-member-row">
                    <div>
                      <div style={{ fontSize: 13, fontWeight: 500 }}>Create Aeronautics</div>
                      <div className="mono settings-hint">1.21.1 · NeoForge</div>
                    </div>
                    <button
                      type="button"
                      className="btn-secondary btn-sm"
                      onClick={() => {
                        if (selectedPack && backendReachable) {
                          void playPack(selectedPack.id);
                        } else {
                          showToast("Подключение к Create Aeronautics...");
                        }
                      }}
                    >
                      Зайти
                    </button>
                  </div>
                </>
              )}
            </div>
          </div>
        </div>

        {/* Right Column: Clean Friends List */}
        <div className="surface-card">
          <div className="card-head">
            <div className="card-title-group">
              <h2 className="card-title">Список друзей</h2>
              <span className="count-chip">{onlineCount} в сети</span>
            </div>

            <div className="search-box" style={{ width: 190 }}>
              <IconSearch size={14} />
              <input
                id="friends-search-input"
                type="text"
                className="field-input"
                placeholder="Поиск друга..."
                value={friendSearch}
                onChange={(e) => setFriendSearch(e.target.value)}
              />
            </div>
          </div>

          <div style={{ flex: 1, minHeight: 0, overflowY: "auto" }}>
            {!visibleFriends.length ? (
              <div style={{ padding: 20, color: "#71717A", fontSize: 13 }}>
                Друзья не найдены.
              </div>
            ) : (
              visibleFriends.map((friend) => {
                const invited = !!invitedIds[friend.id];
                return (
                  <div key={friend.id} className="friend-list-row">
                    <div className="party-member-left">
                      <PixelHeadCanvas
                        className="pixel-head-img"
                        width={8}
                        height={8}
                        skinUrl={null}
                        fallbackType={friend.fallback}
                      />
                      <div>
                        <div style={{ display: "flex", alignItems: "center", gap: 7 }}>
                          <span className={`status-dot ${friend.online ? "" : "muted"}`} />
                          <span style={{ fontSize: 13.5, fontWeight: 500 }}>
                            {friend.name}
                          </span>
                        </div>
                        <div className="settings-hint">{friend.status}</div>
                      </div>
                    </div>

                    {friend.online ? (
                      <button
                        type="button"
                        className="btn-secondary btn-sm friend-hover-action"
                        onClick={() => {
                          if (friend.canJoin) {
                            showToast(`Подключение к ${friend.name}...`);
                          } else {
                            setInvitedIds((prev) => ({ ...prev, [friend.id]: true }));
                            showToast(`Приглашение отправлено ${friend.name}`);
                          }
                        }}
                      >
                        {friend.canJoin
                          ? "Присоединиться"
                          : invited
                            ? "Приглашён"
                            : "Пригласить"}
                      </button>
                    ) : null}
                  </div>
                );
              })
            )}
          </div>
        </div>
      </div>
    </section>
  );
}
