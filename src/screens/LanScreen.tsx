import { useEffect, useState } from "react";
import { IconCheck, IconCopy, IconRefresh } from "../components/Icons";
import { PixelHeadCanvas } from "../components/PxIcon";
import { useLauncherStore } from "../state/useLauncherStore";

export function LanScreen(): React.ReactElement | null {
  const activeView = useLauncherStore((s) => s.activeView);
  const backendReachable = useLauncherStore((s) => s.backendReachable);
  const snapshot = useLauncherStore((s) => s.snapshot);
  const modpacks = useLauncherStore((s) => s.modpacks);
  const rooms = useLauncherStore((s) => s.rooms);

  const loadRooms = useLauncherStore((s) => s.loadRooms);
  const startHosting = useLauncherStore((s) => s.startHosting);
  const stopHosting = useLauncherStore((s) => s.stopHosting);
  const joinRoom = useLauncherStore((s) => s.joinRoom);
  const leaveRoom = useLauncherStore((s) => s.leaveRoom);
  const showToast = useLauncherStore((s) => s.showToast);

  const [roomName, setRoomName] = useState("");
  const [portInput, setPortInput] = useState("");
  const [packIdInput, setPackIdInput] = useState("");
  // Копирование адреса: иконка на мгновение превращается в галочку.
  const [addrCopied, setAddrCopied] = useState(false);

  const detPort = snapshot?.detected_lan_port ?? null;
  const hostRoom = snapshot?.host_room ?? null;
  const guestRoom = snapshot?.guest_room ?? null;
  const showDetected = !!detPort && !hostRoom;
  const currentUsername = snapshot?.auth?.user?.username || "Steve";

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
    setAddrCopied(true);
    window.setTimeout(() => setAddrCopied(false), 1600);
    showToast(`Скопировано: ${addr}`, "success");
  };

  return (
    <section id="view-lan" className="page-wrap">
      <header className="page-header">
        <div className="page-header-left">
          <h1 className="page-title">Друзья</h1>
          <span className="mono" style={{ fontSize: 12, color: "#71717A" }}>
            LAN-туннель без VPN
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
        <div className="friends-left-col">
          <div className="surface-card">
            <div className="card-head">
              <div className="card-title-group">
                <h2 className="card-title">Локальный мир</h2>
              </div>
              <span className="mono" style={{ fontSize: 11.5, color: "#71717A" }}>
                {hostRoom ? "Хост активен" : guestRoom ? "Подключено" : "Не подключено"}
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
                    <div className="settings-hint">
                      {hostRoom ? "Хост мира" : guestRoom ? "Гость" : "В сети"}
                    </div>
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
                      className={`btn-icon btn-sm${addrCopied ? " copied" : ""}`}
                      title={addrCopied ? "Скопировано" : "Копировать адрес"}
                      onClick={copyGuestAddress}
                    >
                      {addrCopied ? <IconCheck size={13} /> : <IconCopy size={13} />}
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

          {/* Live Rooms */}
          <div className="surface-card">
            <div className="card-head">
              <h2 className="card-title">Комнаты в сети</h2>
              <span className="count-chip">{rooms.length}</span>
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
                <div style={{ padding: "8px 0", color: "#71717A", fontSize: 13 }}>
                  Пока нет активных комнат.
                </div>
              )}
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
