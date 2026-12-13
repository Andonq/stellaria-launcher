import { useRef, useState, type ChangeEvent, type DragEvent } from "react";
import { CapeFrontCanvas, PxIcon, SkinBodyCanvas } from "../components/PxIcon";
import { SkinStage } from "../components/SkinStage";
import { api } from "../lib/api";
import { useLauncherStore } from "../state/useLauncherStore";
import type { NicknameLookupResult, SkinCategory, SkinModel } from "../types/api";

const RARITY_META: Record<string, { cls: string; label: string }> = {
  stellaria: { cls: "rarity-cosmic", label: "Космос" },
  fantasy: { cls: "rarity-epic", label: "Эпик" },
  modern: { cls: "rarity-rare", label: "Редкий" },
  mobs: { cls: "rarity-common", label: "Классика" },
};

const POPULAR_NICKS = ["Notch", "jeb_", "Dream", "Technoblade"];

export function WardrobeScreen(): React.ReactElement {
  const activeView = useLauncherStore((s) => s.activeView);
  const wardrobeTab = useLauncherStore((s) => s.wardrobeTab);
  const skinCategory = useLauncherStore((s) => s.skinCategory);
  const snapshot = useLauncherStore((s) => s.snapshot);
  const catalogSkins = useLauncherStore((s) => s.catalogSkins);
  const catalogCapes = useLauncherStore((s) => s.catalogCapes);
  const pendingPreview = useLauncherStore((s) => s.pendingPreview);
  const previewSkinUrl = useLauncherStore((s) => s.previewSkinUrl);
  const previewCapeUrl = useLauncherStore((s) => s.previewCapeUrl);
  const previewSlim = useLauncherStore((s) => s.previewSlim);
  const wardrobeYaw = useLauncherStore((s) => s.wardrobeYaw);
  const pose = useLauncherStore((s) => s.pose);
  const nickLookupResult = useLauncherStore((s) => s.nickLookupResult);

  const closeAllViews = useLauncherStore((s) => s.closeAllViews);
  const setWardrobeTab = useLauncherStore((s) => s.setWardrobeTab);
  const setSkinCategory = useLauncherStore((s) => s.setSkinCategory);
  const setPose = useLauncherStore((s) => s.setPose);
  const toggleWardrobeBack = useLauncherStore((s) => s.toggleWardrobeBack);
  const previewCatalogSkin = useLauncherStore((s) => s.previewCatalogSkin);
  const applyCatalogSkin = useLauncherStore((s) => s.applyCatalogSkin);
  const previewCatalogCape = useLauncherStore((s) => s.previewCatalogCape);
  const applyCatalogCape = useLauncherStore((s) => s.applyCatalogCape);
  const previewBase64Skin = useLauncherStore((s) => s.previewBase64Skin);
  const applyBase64Skin = useLauncherStore((s) => s.applyBase64Skin);
  const applyPendingPreview = useLauncherStore((s) => s.applyPendingPreview);
  const cancelPendingPreview = useLauncherStore((s) => s.cancelPendingPreview);
  const uploadSkinFile = useLauncherStore((s) => s.uploadSkinFile);
  const uploadCapeFile = useLauncherStore((s) => s.uploadCapeFile);
  const resetSkin = useLauncherStore((s) => s.resetSkin);
  const removeCape = useLauncherStore((s) => s.removeCape);
  const setSkinModelLocal = useLauncherStore((s) => s.setSkinModelLocal);
  const setNickLookupResult = useLauncherStore((s) => s.setNickLookupResult);
  const showToast = useLauncherStore((s) => s.showToast);

  const [nickQuery, setNickQuery] = useState("");
  const [searchingNick, setSearchingNick] = useState(false);
  const [skinDragOver, setSkinDragOver] = useState(false);
  const [capeDragOver, setCapeDragOver] = useState(false);

  const nickInputRef = useRef<HTMLInputElement | null>(null);
  const skinFileRef = useRef<HTMLInputElement | null>(null);
  const capeFileRef = useRef<HTMLInputElement | null>(null);

  const isVisible = activeView === "skin";
  const user = snapshot?.auth?.user;
  const baseUrl = (snapshot?.server_url || "").replace(/\/$/, "");
  const userSkinUrl = user?.skin_url ? `${baseUrl}${user.skin_url}` : null;
  const userCapeUrl = user?.cape_url ? `${baseUrl}${user.cape_url}` : null;
  const skinModel: SkinModel = user?.skin_model === "slim" ? "slim" : "classic";

  const activeSkinUrl = pendingPreview ? previewSkinUrl ?? userSkinUrl : userSkinUrl;
  const activeCapeUrl = pendingPreview ? previewCapeUrl ?? userCapeUrl : userCapeUrl;
  const activeSlim =
    pendingPreview && previewSlim !== null ? previewSlim : skinModel === "slim";

  const filteredSkins =
    skinCategory === "all"
      ? catalogSkins
      : catalogSkins.filter((s) => s.category === skinCategory);

  const runNickSearch = async (nick: string) => {
    const clean = nick.trim();
    if (!clean) {
      showToast("Введите ник игрока");
      return;
    }
    setSearchingNick(true);
    try {
      const data = await api<NicknameLookupResult>(
        `/api/skins/lookup/${encodeURIComponent(clean)}`
      );
      setNickLookupResult(data);
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
      setNickLookupResult(null);
    } finally {
      setSearchingNick(false);
    }
  };

  const handleSkinInput = (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (file) void uploadSkinFile(file, skinModel);
  };

  const handleCapeInput = (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (file) void uploadCapeFile(file);
  };

  const handleDrop = (
    e: DragEvent<HTMLDivElement>,
    kind: "skin" | "cape"
  ) => {
    e.preventDefault();
    if (kind === "skin") setSkinDragOver(false);
    else setCapeDragOver(false);
    const file = e.dataTransfer?.files?.[0];
    if (!file) return;
    if (kind === "skin") void uploadSkinFile(file, skinModel);
    else void uploadCapeFile(file);
  };

  return (
    <section
      id="view-skin"
      className={isVisible ? "full-view" : "full-view hidden"}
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
          <h2>Гардероб и 3D-Каталог</h2>
          <div className="meta-text">Объёмные 3D-слои скинов и плащей Stellaria</div>
        </div>

        <div className="tb-right">
          <button
            id="top-nick-lookup-btn"
            className="mc-btn mc-btn-dark btn-sm"
            type="button"
            onClick={() => {
              setWardrobeTab("nick");
              setTimeout(() => nickInputRef.current?.focus(), 40);
            }}
          >
            <PxIcon name="download" size={14} />
            Импорт по нику
          </button>
          <button
            id="top-upload-skin-btn"
            className="mc-btn mc-btn-emerald btn-sm"
            type="button"
            onClick={() => {
              setWardrobeTab("upload");
              skinFileRef.current?.click();
            }}
          >
            <PxIcon name="upload" size={14} />
            Загрузить скин
          </button>
        </div>
      </header>

      <div className="wardrobe-layout">
        {/* Left Pedestal */}
        <div className="wardrobe-pedestal px-box">
          <div className="wardrobe-stage-box">
            <div className="wardrobe-sunburst" />
            {isVisible ? (
              <SkinStage
                canvasId="wardrobe-3d-canvas"
                canvasClassName="wardrobe-3d-canvas"
                hostClassName="wardrobe-skin-host"
                skinUrl={activeSkinUrl}
                capeUrl={activeCapeUrl}
                slim={activeSlim}
                pose={pose}
                targetYaw={wardrobeYaw}
                paused={false}
                variant="wardrobe"
                onPoseChange={setPose}
              />
            ) : (
              <canvas id="wardrobe-3d-canvas" />
            )}
          </div>

          <div
            id="wardrobe-preview-banner"
            className={pendingPreview ? "preview-apply-bar" : "preview-apply-bar hidden"}
          >
            <span>
              Примерка:{" "}
              <strong id="wardrobe-preview-label">
                {pendingPreview?.label ?? "—"}
              </strong>
            </span>
            <div className="row-actions">
              <button
                id="apply-preview-btn"
                className="mc-btn mc-btn-emerald btn-xs"
                type="button"
                onClick={() => void applyPendingPreview()}
              >
                Надеть
              </button>
              <button
                id="cancel-preview-btn"
                className="mc-btn mc-btn-dark btn-xs"
                type="button"
                onClick={cancelPendingPreview}
              >
                Отмена
              </button>
            </div>
          </div>

          <div className="pose-grid">
            <button
              id="pose-idle-btn"
              className={pose === "idle" ? "mc-btn mc-btn-dark btn-xs active" : "mc-btn mc-btn-dark btn-xs"}
              type="button"
              onClick={() => setPose("idle")}
            >
              Стоит
            </button>
            <button
              id="pose-hero-btn"
              className={pose === "hero" ? "mc-btn mc-btn-dark btn-xs active" : "mc-btn mc-btn-dark btn-xs"}
              type="button"
              onClick={() => setPose("hero")}
            >
              Танец
            </button>
            <button
              id="pose-walk-btn"
              className={pose === "walk" ? "mc-btn mc-btn-dark btn-xs active" : "mc-btn mc-btn-dark btn-xs"}
              type="button"
              onClick={() => setPose("walk")}
            >
              Ходьба
            </button>
            <button
              id="pose-wave-btn"
              className={pose === "wave" ? "mc-btn mc-btn-dark btn-xs active" : "mc-btn mc-btn-dark btn-xs"}
              type="button"
              onClick={() => setPose("wave")}
            >
              Привет
            </button>
            <button
              id="skin-back-btn"
              className="mc-btn mc-btn-dark btn-xs"
              type="button"
              onClick={toggleWardrobeBack}
            >
              ↻ Спина
            </button>
          </div>

          <div className="model-switch">
            <label className="radio-card">
              <input
                type="radio"
                name="skin-model"
                value="classic"
                checked={skinModel === "classic"}
                onChange={() => setSkinModelLocal("classic")}
              />
              <span>Classic (4px)</span>
            </label>
            <label className="radio-card">
              <input
                type="radio"
                name="skin-model"
                value="slim"
                checked={skinModel === "slim"}
                onChange={() => setSkinModelLocal("slim")}
              />
              <span>Slim (3px)</span>
            </label>
          </div>

          <div className="grid-2">
            <button
              id="reset-skin-btn"
              className="mc-btn mc-btn-dark btn-sm"
              type="button"
              onClick={() => void resetSkin()}
            >
              Сбросить скин
            </button>
            <button
              id="remove-cape-btn"
              className="mc-btn mc-btn-dark btn-sm"
              type="button"
              onClick={() => void removeCape()}
            >
              Убрать плащ
            </button>
          </div>
        </div>

        {/* Right Catalog & Importer */}
        <div className="wardrobe-catalog px-box">
          <div className="subtabs-bar ch-secs">
            <button
              className={wardrobeTab === "skins" ? "wardrobe-tab ch-slot active" : "wardrobe-tab ch-slot"}
              data-wtab="skins"
              type="button"
              onClick={() => setWardrobeTab("skins")}
            >
              <span className="ch-slot-art">
                <PxIcon name="ws-skin" size={26} />
              </span>
              <span className="ch-slot-name">
                Скины ({catalogSkins.length || 16})
              </span>
            </button>

            <button
              className={wardrobeTab === "capes" ? "wardrobe-tab ch-slot active" : "wardrobe-tab ch-slot"}
              data-wtab="capes"
              type="button"
              onClick={() => setWardrobeTab("capes")}
            >
              <span className="ch-slot-art">
                <PxIcon name="ws-cape" size={26} />
              </span>
              <span className="ch-slot-name">
                Плащи ({catalogCapes.length || 10})
              </span>
            </button>

            <button
              className={wardrobeTab === "nick" ? "wardrobe-tab ch-slot active" : "wardrobe-tab ch-slot"}
              data-wtab="nick"
              type="button"
              onClick={() => setWardrobeTab("nick")}
            >
              <span className="ch-slot-art">
                <PxIcon name="ws-nick" size={26} />
              </span>
              <span className="ch-slot-name">По нику</span>
            </button>

            <button
              className={wardrobeTab === "upload" ? "wardrobe-tab ch-slot active" : "wardrobe-tab ch-slot"}
              data-wtab="upload"
              type="button"
              onClick={() => setWardrobeTab("upload")}
            >
              <span className="ch-slot-art">
                <PxIcon name="ws-upload" size={26} />
              </span>
              <span className="ch-slot-name">Свой PNG</span>
            </button>
          </div>

          {/* Tab 1: Skins */}
          <div
            id="wtab-skins"
            className={wardrobeTab === "skins" ? "wtab-panel active" : "wtab-panel"}
          >
            <div className="filter-pills">
              {(
                [
                  ["all", `Все (${catalogSkins.length || 16})`],
                  ["stellaria", "Космос"],
                  ["fantasy", "Фэнтези"],
                  ["modern", "Стритвир"],
                  ["mobs", "Классика и Мобы"],
                ] as Array<[SkinCategory, string]>
              ).map(([cat, label]) => (
                <button
                  key={cat}
                  className={skinCategory === cat ? "filter-pill active" : "filter-pill"}
                  data-cat={cat}
                  type="button"
                  onClick={() => setSkinCategory(cat)}
                >
                  {label}
                </button>
              ))}
            </div>
            <div id="catalog-skins-grid" className="catalog-grid">
              {filteredSkins.map((s) => {
                const rar = RARITY_META[s.category] ?? {
                  cls: "rarity-common",
                  label: "Скин",
                };
                return (
                  <div key={s.id} className={`catalog-card ${rar.cls}`}>
                    <span className="rarity-pill">{rar.label}</span>
                    <SkinBodyCanvas
                      id={`cat-skin-${s.id}`}
                      className="catalog-preview-canvas"
                      width={64}
                      height={128}
                      url={s.preview_url}
                    />
                    <div className="catalog-card-title">{s.name}</div>
                    <div className="meta-text">
                      {s.model === "slim" ? "Slim (3px)" : "Classic (4px)"}
                    </div>
                    <div className="catalog-card-actions">
                      <button
                        type="button"
                        className="mc-btn mc-btn-dark btn-xs"
                        onClick={() => previewCatalogSkin(s.id)}
                      >
                        Примерить
                      </button>
                      <button
                        type="button"
                        className="mc-btn mc-btn-emerald btn-xs"
                        onClick={() => void applyCatalogSkin(s.id)}
                      >
                        Надеть
                      </button>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>

          {/* Tab 2: Capes */}
          <div
            id="wtab-capes"
            className={wardrobeTab === "capes" ? "wtab-panel active" : "wtab-panel"}
          >
            <div id="catalog-capes-grid" className="catalog-grid">
              {catalogCapes.map((c) => (
                <div key={c.id} className="catalog-card">
                  <CapeFrontCanvas
                    id={`cat-cape-${c.id}`}
                    className="catalog-preview-canvas"
                    width={64}
                    height={90}
                    url={c.preview_url}
                  />
                  <div className="catalog-card-title">{c.name}</div>
                  <div className="catalog-card-actions">
                    <button
                      type="button"
                      className="mc-btn mc-btn-dark btn-xs"
                      onClick={() => previewCatalogCape(c.id)}
                    >
                      Примерить
                    </button>
                    <button
                      type="button"
                      className="mc-btn mc-btn-crimson btn-xs"
                      onClick={() => void applyCatalogCape(c.id)}
                    >
                      Надеть
                    </button>
                  </div>
                </div>
              ))}
            </div>
          </div>

          {/* Tab 3: Lookup */}
          <div
            id="wtab-nick"
            className={wardrobeTab === "nick" ? "wtab-panel active" : "wtab-panel"}
          >
            <div className="block-box stack">
              <h3>Забрать скин по лицензионному нику</h3>
              <p className="meta-text">
                Ищет скин в официальной базе Mojang / Ely.by и позволяет надеть в 1 клик.
              </p>
              <div className="inline-field">
                <input
                  type="text"
                  id="nick-search-input"
                  ref={nickInputRef}
                  className="mc-input"
                  placeholder="Например: Notch, Dream, jeb_"
                  value={nickQuery}
                  onChange={(e) => setNickQuery(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") {
                      e.preventDefault();
                      void runNickSearch(nickQuery);
                    }
                  }}
                />
                <button
                  id="nick-search-btn"
                  className="mc-btn mc-btn-gold"
                  type="button"
                  disabled={searchingNick}
                  onClick={() => void runNickSearch(nickQuery)}
                >
                  {searchingNick ? "Поиск..." : "Найти"}
                </button>
              </div>
              <div className="nick-chips">
                <span className="meta-text">Популярные:</span>
                {POPULAR_NICKS.map((n) => (
                  <button
                    key={n}
                    type="button"
                    className="nick-chip"
                    data-nick={n}
                    onClick={() => {
                      setNickQuery(n);
                      void runNickSearch(n);
                    }}
                  >
                    {n}
                  </button>
                ))}
              </div>
            </div>

            <div
              id="nick-result-box"
              className={nickLookupResult ? "block-box nick-result row-between" : "block-box nick-result row-between hidden"}
            >
              <div className="row-actions">
                <SkinBodyCanvas
                  id="nick-res-canvas"
                  className="nick-res-canvas"
                  width={64}
                  height={128}
                  url={
                    nickLookupResult
                      ? `data:image/png;base64,${nickLookupResult.skin_b64}`
                      : ""
                  }
                />
                <div>
                  <h4 id="nick-res-name">{nickLookupResult?.username || "—"}</h4>
                  <div id="nick-res-meta" className="meta-text">
                    {nickLookupResult
                      ? `${nickLookupResult.source} · ${nickLookupResult.model}${
                          nickLookupResult.cape_b64 ? " + плащ" : ""
                        }`
                      : ""}
                  </div>
                </div>
              </div>
              <div className="row-actions">
                <button
                  id="nick-try-btn"
                  className="mc-btn mc-btn-dark btn-sm"
                  type="button"
                  onClick={() => {
                    if (nickLookupResult) previewBase64Skin(nickLookupResult);
                  }}
                >
                  Примерить в 3D
                </button>
                <button
                  id="nick-apply-btn"
                  className="mc-btn mc-btn-emerald btn-sm"
                  type="button"
                  onClick={() => {
                    if (nickLookupResult) void applyBase64Skin(nickLookupResult);
                  }}
                >
                  Надеть скин
                </button>
              </div>
            </div>
          </div>

          {/* Tab 4: Upload PNG */}
          <div
            id="wtab-upload"
            className={wardrobeTab === "upload" ? "wtab-panel active" : "wtab-panel"}
          >
            <div className="upload-two-col">
              <div
                id="skin-drop-zone"
                className={skinDragOver ? "drop-area drag-over" : "drop-area"}
                onDragOver={(e) => {
                  e.preventDefault();
                  setSkinDragOver(true);
                }}
                onDragLeave={() => setSkinDragOver(false)}
                onDrop={(e) => handleDrop(e, "skin")}
              >
                <h4>Загрузить свой скин (.png)</h4>
                <p className="meta-text">64×64 или 64×32 · Перетащи файл сюда</p>
                <button
                  id="pick-skin-btn"
                  className="mc-btn mc-btn-emerald"
                  type="button"
                  onClick={() => skinFileRef.current?.click()}
                >
                  Выбрать PNG скина
                </button>
                <input
                  type="file"
                  id="skin-file-input"
                  ref={skinFileRef}
                  accept="image/png"
                  hidden
                  onChange={handleSkinInput}
                />
              </div>

              <div
                id="cape-drop-zone"
                className={capeDragOver ? "drop-area drag-over" : "drop-area"}
                onDragOver={(e) => {
                  e.preventDefault();
                  setCapeDragOver(true);
                }}
                onDragLeave={() => setCapeDragOver(false)}
                onDrop={(e) => handleDrop(e, "cape")}
              >
                <h4>Загрузить свой плащ (.png)</h4>
                <p className="meta-text">64×32 · Поддерживаются HD-плащи</p>
                <button
                  id="pick-cape-btn"
                  className="mc-btn mc-btn-crimson"
                  type="button"
                  onClick={() => capeFileRef.current?.click()}
                >
                  Выбрать PNG плаща
                </button>
                <input
                  type="file"
                  id="cape-file-input"
                  ref={capeFileRef}
                  accept="image/png"
                  hidden
                  onChange={handleCapeInput}
                />
              </div>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
