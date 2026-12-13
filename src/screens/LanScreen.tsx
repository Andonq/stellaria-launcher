import { useEffect, useState } from "react";
import { PxIcon } from "../components/PxIcon";
import { getSelectedPackFromState, useLauncherStore } from "../state/useLauncherStore";

function SegBar({ id, filled, total = 10 }: { id: string; filled: number; total?: number }) {
  return (
    <div id={id} className="px-seg-bar">
      {Array.from({ length: total }, (_, idx) => (
        <i key={idx} className={idx < filled ? "on" : ""} />
      ))}
    </div>
  );
}

export function LanScreen(): React.ReactElement {
  const activeView = useLauncherStore((s) => s.activeView);
  const snapshot = useLauncherStore((s) => s.snapshot);
  const modpacks = useLauncherStore((s) => s.modpacks);
  const selectedPackId = useLauncherStore((s) => s.selectedPackId);
  const rooms = useLauncherStore((s) => s.rooms);

  const closeAllViews = useLauncherStore((s) => s.closeAllViews);
  const loadRooms = useLauncherStore((s) => s.loadRooms);
  const startHosting = useLauncherStore((s) => s.startHosting);
  const stopHosting = useLauncherStore((s) => s.stopHosting);
  const joinRoom = useLauncherStore((s) => s.joinRoom);
  const leaveRoom = useLauncherStore((s) => s.leaveRoom);
  const showToast = useLauncherStore((s) => s.showToast);

  const [roomName, setRoomName] = useState("");
  const [portInput, setPortInput] = useState("");
  const [packIdInput, setPackIdInput] = useState("");

  const detPort = snapshot?.detected_lan_port ?? null;
  const hostRoom = snapshot?.host_room ?? null;
  const guestRoom = snapshot?.guest_room ?? null;
  const showDetected = !!detPort && !hostRoom;
  const selectedPack = getSelectedPackFromState({ modpacks, selectedPackId });

  useEffect(() => {
    if (detPort && !portInput) {
      setPortInput(String(detPort));
    }
  }, [detPort, portInput]);

  const activeTunnel = !!hostRoom || !!guestRoom;
  const kpiTunnel = hostRoom ? "Хост" : guestRoom ? "Подкл." : "Готов";
  const kpiPort = String(hostRoom?.local_port || detPort || "—");
  const kpiPack = selectedPack ? selectedPack.mc_version : "Авто";
  const heroTitle = hostRoom
    ? hostRoom.name
    : guestRoom
      ? guestRoom.name
      : "Орбитальный LAN-туннель";
  const heroAddr = guestRoom
    ? guestRoom.address
    : hostRoom
      ? `127.0.0.1:${hostRoom.local_port}`
      : detPort
        ? `127.0.0.1:${detPort}`
        : "Готов к подключению";

  const copyGuestAddress = () => {
    const addr = guestRoom?.address;
    if (!addr) return;
    void navigator.clipboard.writeText(addr);
    showToast(`Скопировано: ${addr}`);
  };

  return (
    <section
      id="view-lan"
      className={activeView === "lan" ? "full-view" : "full-view hidden"}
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
          <h2>Орбитальная сеть (LAN)</h2>
          <div className="meta-text">
            Встроенный туннель без Hamachi и Radmin VPN — работает на любых версиях
          </div>
        </div>

        <div className="tb-right">
          <button
            id="refresh-rooms-btn"
            className="mc-btn mc-btn-dark btn-sm"
            type="button"
            onClick={() => void loadRooms()}
          >
            <PxIcon name="refresh" size={14} />
            Обновить
          </button>
        </div>
      </header>

      <div className="lan-hero-wrap">
        <div className="lan-hero-main px-box">
          <div className="lan-hero-status">
            <span className="lan-status-dot" />
            <span>Stellaria Relay · WebSocket Tunnel</span>
          </div>
          <h3 id="lan-hero-title">{heroTitle}</h3>
          <div className="lan-hero-addr">
            <code id="lan-hero-addr-text">{heroAddr}</code>
          </div>
        </div>

        <div className="lan-kpi-grid">
          <div className="lan-kpi-card px-box-sm">
            <div className="lan-kpi-val">
              <b id="lan-kpi-rooms">{rooms.length}</b>
              <span> / 8</span>
            </div>
            <div className="lan-kpi-lbl">Миров онлайн</div>
            <SegBar id="lan-kpi-rooms-bar" filled={Math.min(10, rooms.length * 2)} />
          </div>

          <div className="lan-kpi-card px-box-sm">
            <div className="lan-kpi-val">
              <b id="lan-kpi-tunnel">{kpiTunnel}</b>
            </div>
            <div className="lan-kpi-lbl">Статус туннеля</div>
            <SegBar id="lan-kpi-tunnel-bar" filled={activeTunnel ? 10 : 4} />
          </div>

          <div className="lan-kpi-card px-box-sm">
            <div className="lan-kpi-val">
              <b id="lan-kpi-port">{kpiPort}</b>
            </div>
            <div className="lan-kpi-lbl">Порт мира</div>
            <SegBar id="lan-kpi-port-bar" filled={kpiPort !== "—" ? 8 : 0} />
          </div>

          <div className="lan-kpi-card px-box-sm">
            <div className="lan-kpi-val">
              <b id="lan-kpi-pack">{kpiPack}</b>
            </div>
            <div className="lan-kpi-lbl">Активная сборка</div>
            <SegBar id="lan-kpi-pack-bar" filled={selectedPack ? 9 : 2} />
          </div>
        </div>
      </div>

      <div
        id="detected-lan-banner"
        className={showDetected ? "lan-banner px-box-sm" : "lan-banner px-box-sm hidden"}
      >
        <span>
          Minecraft открыл мир на порту <strong id="detected-port-banner-val">{detPort ?? ""}</strong>!
        </span>
        <button
          id="banner-share-lan-btn"
          className="mc-btn mc-btn-emerald btn-sm"
          type="button"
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
          Открыть друзьям сейчас
        </button>
      </div>

      <div className="lan-full-grid">
        <div className="pad-panel px-box stack">
          <h3>Миры друзей онлайн</h3>
          <div id="rooms-list" className="rooms-stack">
            {!rooms.length ? (
              <div className="meta-text">Сейчас никто из друзей не открыл мир.</div>
            ) : (
              rooms.map((r) => (
                <div key={r.room_id} className="room-item">
                  <div>
                    <strong>{r.name}</strong>
                    <div className="meta-text">
                      Хост: {r.host_username} · {r.modpack_name || "Сборка"}{" "}
                      {r.mc_version ? `(${r.mc_version})` : ""}
                    </div>
                  </div>
                  <button
                    type="button"
                    className="mc-btn mc-btn-crimson btn-sm"
                    onClick={() => void joinRoom(r)}
                  >
                    Подключиться
                  </button>
                </div>
              ))
            )}
          </div>

          <div
            id="guest-active-box"
            className={guestRoom ? "active-tunnel-box cyan" : "active-tunnel-box cyan hidden"}
          >
            <div>
              <strong>
                Подключено:{" "}
                <span id="guest-room-title">
                  {guestRoom
                    ? `${guestRoom.name} (${guestRoom.host_username || "друг"})`
                    : ""}
                </span>
              </strong>
              <p className="meta-text">
                В Minecraft → Сетевая игра → Прямое подключение:{""}
                <code id="guest-local-addr">{guestRoom?.address || ""}</code>
              </p>
            </div>
            <div className="row-actions">
              <button
                id="copy-guest-addr-btn"
                className="mc-btn mc-btn-dark btn-xs"
                type="button"
                onClick={copyGuestAddress}
              >
                Скопировать
              </button>
              <button
                id="leave-room-btn"
                className="mc-btn mc-btn-danger btn-xs"
                type="button"
                onClick={() => void leaveRoom()}
              >
                Отключиться
              </button>
            </div>
          </div>
        </div>

        <div className="pad-panel px-box stack">
          <h3>Позвать друзей в свой мир</h3>
          <div className="steps-mini">
            <span className="step-chip">1. Запусти одиночный мир</span>
            <span className="step-chip">2. Esc → Открыть для сети</span>
            <span className="step-chip">3. Введи порт ниже</span>
          </div>

          <div
            id="host-active-box"
            className={hostRoom ? "active-tunnel-box" : "active-tunnel-box hidden"}
          >
            <div>
              <strong>
                Твой мир открыт: <span id="host-active-name">{hostRoom?.name || ""}</span>
              </strong>
              <p className="meta-text">
                Локальный порт: <span id="host-active-port">{hostRoom?.local_port || ""}</span> · Друзья видят комнату в списке
              </p>
            </div>
          </div>

          <label className="field">
            <span>Название комнаты</span>
            <input
              type="text"
              id="host-room-name"
              className="mc-input"
              placeholder="Выживание с друзьями"
              value={roomName}
              onChange={(e) => setRoomName(e.target.value)}
            />
          </label>

          <div className="grid-2">
            <label className="field">
              <span>Порт мира из чата</span>
              <input
                type="number"
                id="host-port-input"
                className="mc-input"
                placeholder="25565"
                min={1}
                max={65535}
                value={portInput}
                onChange={(e) => setPortInput(e.target.value)}
              />
            </label>
            <label className="field">
              <span>Сборка комнаты</span>
              <select
                id="host-pack-select"
                className="mc-input"
                value={packIdInput}
                onChange={(e) => setPackIdInput(e.target.value)}
              >
                <option value="">Любая / Без привязки</option>
                {modpacks.map((p) => (
                  <option key={p.id} value={p.id}>
                    {p.name} ({p.mc_version})
                  </option>
                ))}
              </select>
            </label>
          </div>

          <div className="row-actions">
            <button
              id="host-start-btn"
              className={hostRoom ? "mc-btn mc-btn-emerald hidden" : "mc-btn mc-btn-emerald"}
              type="button"
              onClick={() => {
                const port = parseInt(portInput, 10);
                if (!port) {
                  showToast("Укажите порт локального мира из чата Minecraft");
                  return;
                }
                void startHosting({ name: roomName, port, packId: packIdInput });
              }}
            >
              Открыть доступ друзьям
            </button>
            <button
              id="host-stop-btn"
              className={hostRoom ? "mc-btn mc-btn-danger" : "mc-btn mc-btn-danger hidden"}
              type="button"
              onClick={() => void stopHosting()}
            >
              Закрыть доступ
            </button>
          </div>
        </div>
      </div>
    </section>
  );
}
