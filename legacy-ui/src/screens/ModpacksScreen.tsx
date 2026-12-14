import { useRef, useState } from "react";
import { PxIcon } from "../components/PxIcon";
import { fmtBytes } from "../lib/api";
import { getSelectedPackFromState, useLauncherStore } from "../state/useLauncherStore";

export function ModpacksScreen(): React.ReactElement {
  const activeView = useLauncherStore((s) => s.activeView);
  const modpacksMode = useLauncherStore((s) => s.modpacksMode);
  const snapshot = useLauncherStore((s) => s.snapshot);
  const modpacks = useLauncherStore((s) => s.modpacks);
  const selectedPackId = useLauncherStore((s) => s.selectedPackId);
  const inspectedPackId = useLauncherStore((s) => s.inspectedPackId);
  const inspectedDetails = useLauncherStore((s) => s.inspectedDetails);
  const detailsLoading = useLauncherStore((s) => s.detailsLoading);
  const detailsError = useLauncherStore((s) => s.detailsError);

  const closeAllViews = useLauncherStore((s) => s.closeAllViews);
  const setModpacksMode = useLauncherStore((s) => s.setModpacksMode);
  const loadModpacks = useLauncherStore((s) => s.loadModpacks);
  const inspectModpack = useLauncherStore((s) => s.inspectModpack);
  const selectPack = useLauncherStore((s) => s.selectPack);
  const playPack = useLauncherStore((s) => s.playPack);
  const syncPack = useLauncherStore((s) => s.syncPack);
  const openPackFolder = useLauncherStore((s) => s.openPackFolder);
  const showToast = useLauncherStore((s) => s.showToast);

  const [modsSearch, setModsSearch] = useState("");
  const searchInputRef = useRef<HTMLInputElement | null>(null);

  const isVisible = activeView === "modpacks";
  const isModsMode = modpacksMode === "mods";
  const baseUrl = (snapshot?.server_url || "").replace(/\/$/, "");
  const activeInspectId =
    inspectedPackId || getSelectedPackFromState({ modpacks, selectedPackId })?.id || "";
  const pack = modpacks.find((p) => p.id === activeInspectId) || null;

  const modsItems = inspectedDetails
    ? inspectedDetails.mods.length
      ? inspectedDetails.mods
      : inspectedDetails.files
    : [];
  const q = modsSearch.trim().toLowerCase();
  const filteredMods = q
    ? modsItems.filter((f) => f.path.toLowerCase().includes(q))
    : modsItems;

  return (
    <section
      id="view-modpacks"
      className={
        isVisible
          ? isModsMode
            ? "full-view mods-mode"
            : "full-view"
          : isModsMode
            ? "full-view mods-mode hidden"
            : "full-view hidden"
      }
    >
      <header className="topbar view-topbar has-tabs">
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

        <div className="tb-tabs" role="tablist" aria-label="Сборки">
          <button
            id="hub-tab-library"
            role="tab"
            aria-selected={!isModsMode}
            className={!isModsMode ? "mc-btn tb-tab active" : "mc-btn tb-tab"}
            type="button"
            onClick={() => setModpacksMode("library")}
          >
            <PxIcon name="ws-library" size={20} />
            Библиотека
          </button>
          <button
            id="hub-tab-mods"
            role="tab"
            aria-selected={isModsMode}
            className={isModsMode ? "mc-btn tb-tab active" : "mc-btn tb-tab"}
            type="button"
            onClick={() => {
              setModpacksMode("mods");
              setTimeout(() => searchInputRef.current?.focus(), 40);
            }}
          >
            <PxIcon name="ws-catalog" size={20} />
            Состав сборки
          </button>
        </div>

        <div className="tb-right">
          <button
            id="refresh-packs-btn"
            className="mc-btn mc-btn-dark btn-sm"
            type="button"
            onClick={() => void loadModpacks()}
          >
            <PxIcon name="refresh" size={14} />
            Обновить
          </button>
        </div>
      </header>

      <div className="modpacks-split">
        <div id="modpacks-grid" className="packs-sidebar-list">
          {!modpacks.length ? (
            <div className="block-box meta-text">
              Админ ещё не добавил ни одной сборки.
            </div>
          ) : (
            modpacks.map((p) => {
              const iconSrc = p.icon_url
                ? `${baseUrl}${p.icon_url}?t=${encodeURIComponent(p.updated_at || String(p.revision))}`
                : "/static/assets/pack_default.png";
              return (
                <button
                  key={p.id}
                  type="button"
                  className={p.id === activeInspectId ? "pack-list-item active" : "pack-list-item"}
                  onClick={() => void inspectModpack(p.id)}
                >
                  <div className="pack-icon">
                    <img src={iconSrc} alt="" />
                  </div>
                  <div style={{ flex: 1, minWidth: 0 }}>
                    <div
                      style={{
                        fontWeight: 900,
                        fontSize: 14.5,
                        whiteSpace: "nowrap",
                        overflow: "hidden",
                        textOverflow: "ellipsis",
                      }}
                    >
                      {p.name}
                    </div>
                    <div className="meta-text">
                      {p.mc_version} · {p.loader}
                    </div>
                    <div className="meta-text">
                      {p.needs_update
                        ? "⬇ Есть обновление"
                        : p.installed
                          ? "✓ Установлена"
                          : fmtBytes(p.total_size)}
                    </div>
                  </div>
                </button>
              );
            })
          )}
        </div>

        <div className="pack-detail-pane px-box">
          <div
            id="pack-detail-empty"
            className={pack ? "meta-text hidden" : "meta-text"}
          >
            Выбери сборку слева, чтобы посмотреть её моды и статистику.
          </div>

          <div
            id="pack-detail-panel"
            className={pack ? "stack" : "stack hidden"}
          >
            {pack ? (
              <>
                <div className="detail-hero">
                  <div id="detail-cover" className="detail-cover">
                    <img
                      src={
                        pack.icon_url
                          ? `${baseUrl}${pack.icon_url}?t=${encodeURIComponent(pack.updated_at || String(pack.revision))}`
                          : "/static/assets/pack_default.png"
                      }
                      alt=""
                    />
                  </div>
                  <div className="detail-hero-info">
                    <h2 id="detail-name">{pack.name}</h2>
                    <p id="detail-desc" className="meta-text">
                      {pack.description || "Готовая сборка от администратора Stellaria."}
                    </p>
                    <div id="detail-badges" className="badges">
                      <span className="badge purple">MC {pack.mc_version}</span>
                      <span className="badge">{pack.loader}</span>
                      <span className="badge cyan">LAN: {pack.lan_mod}</span>
                      {pack.source_type === "modrinth" ? (
                        <span className="badge cyan">Modrinth</span>
                      ) : pack.source_type === "curseforge" ? (
                        <span className="badge gold">CurseForge</span>
                      ) : (
                        <span className="badge">Stellaria</span>
                      )}
                      <span className="badge">rev.{pack.revision}</span>
                    </div>
                  </div>
                </div>

                <div className="row-actions">
                  <button
                    id="detail-play-btn"
                    className="mc-btn mc-btn-emerald"
                    type="button"
                    onClick={() => void playPack(pack.id)}
                  >
                    ▶ Играть
                  </button>
                  <button
                    id="detail-select-btn"
                    className="mc-btn mc-btn-gold"
                    type="button"
                    onClick={() => {
                      selectPack(pack.id);
                      showToast(`Выбрана сборка «${pack.name}»`);
                    }}
                  >
                    ✓ Выбрать для лобби
                  </button>
                  <button
                    id="detail-sync-btn"
                    className="mc-btn mc-btn-dark"
                    type="button"
                    onClick={() => void syncPack(pack.id)}
                  >
                    ↻ Проверить обновления
                  </button>
                  <button
                    id="detail-folder-btn"
                    className="mc-btn mc-btn-dark"
                    type="button"
                    onClick={() => void openPackFolder(pack.slug)}
                  >
                    📁 Папка сборки
                  </button>
                </div>

                <div className="stats-row">
                  <div className="stat-box">
                    <span className="meta-text">Всего файлов</span>
                    <strong id="detail-stat-files">
                      {inspectedDetails
                        ? inspectedDetails.files.length
                        : pack.file_count || 0}
                    </strong>
                  </div>
                  <div className="stat-box">
                    <span className="meta-text">Модов (.jar)</span>
                    <strong id="detail-stat-mods">
                      {detailsLoading ? "..." : inspectedDetails?.mods.length ?? 0}
                    </strong>
                  </div>
                  <div className="stat-box">
                    <span className="meta-text">Твои миры</span>
                    <strong id="detail-stat-worlds">
                      {detailsLoading ? "..." : inspectedDetails?.worlds.length ?? 0}
                    </strong>
                  </div>
                  <div className="stat-box">
                    <span className="meta-text">Скриншоты</span>
                    <strong id="detail-stat-shots">
                      {detailsLoading
                        ? "..."
                        : inspectedDetails?.screenshots_count ?? 0}
                    </strong>
                  </div>
                </div>

                <div className="mods-list-header">
                  <h4>Состав сборки (моды и файлы)</h4>
                  <input
                    type="text"
                    id="pack-mods-search"
                    ref={searchInputRef}
                    className="mc-input"
                    placeholder="Поиск мода..."
                    style={{ maxWidth: 260 }}
                    value={modsSearch}
                    onChange={(e) => setModsSearch(e.target.value)}
                  />
                </div>
                <div id="pack-mods-list" className="mods-scroll-list">
                  {detailsLoading ? (
                    <div className="meta-text">Загрузка состава сборки...</div>
                  ) : detailsError ? (
                    <div className="meta-text">
                      Ошибка загрузки состава: {detailsError}
                    </div>
                  ) : !filteredMods.length ? (
                    <div className="meta-text">Файлы не найдены.</div>
                  ) : (
                    filteredMods.slice(0, 200).map((f) => (
                      <div key={f.path} className="mod-row">
                        <span>{f.name || f.path}</span>
                        <span className="meta-text">
                          {fmtBytes(f.size)} · {f.source === "cdn" ? "CDN" : "Сервер"}
                        </span>
                      </div>
                    ))
                  )}
                </div>
              </>
            ) : null}
          </div>
        </div>
      </div>
    </section>
  );
}
