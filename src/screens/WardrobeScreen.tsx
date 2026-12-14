import { useRef, useState, type ChangeEvent, type FormEvent } from "react";
import {
  IconChevronLeft,
  IconChevronRight,
  IconRotate,
  IconSearch,
  IconTrash,
  IconUpload,
} from "../components/Icons";
import { PixelHeadCanvas } from "../components/PxIcon";
import { SkinStage } from "../components/SkinStage";
import { api } from "../lib/api";
import { HOME_POSE_LABELS, useLauncherStore } from "../state/useLauncherStore";
import type { SkinModel } from "../types/api";

interface SavedSkinPreset {
  id: string;
  name: string;
  model: SkinModel;
  fallback: "steve" | "alex";
}

const SAVED_SKIN_PRESETS: SavedSkinPreset[] = [
  { id: "current", name: "Zloy_Divan", model: "classic", fallback: "steve" },
  { id: "steve", name: "Classic Steve", model: "classic", fallback: "steve" },
  { id: "alex", name: "Alex Slim", model: "slim", fallback: "alex" },
  { id: "pilot", name: "Pilot Engineer", model: "classic", fallback: "steve" },
  { id: "void", name: "Void Walker", model: "slim", fallback: "alex" },
  { id: "winter", name: "Winter Scout", model: "classic", fallback: "steve" },
];

export function WardrobeScreen(): React.ReactElement | null {
  const activeView = useLauncherStore((s) => s.activeView);
  const backendReachable = useLauncherStore((s) => s.backendReachable);
  const authenticated = useLauncherStore((s) => s.authenticated);
  const elyAuthenticated = useLauncherStore((s) => s.elyAuthenticated);
  const elyLoginBusy = useLauncherStore((s) => s.elyLoginBusy);
  const elySkinUrl = useLauncherStore((s) => s.elySkinUrl);
  const elyCapeUrl = useLauncherStore((s) => s.elyCapeUrl);
  const elySlim = useLauncherStore((s) => s.elySlim);
  const snapshot = useLauncherStore((s) => s.snapshot);
  const wardrobeYaw = useLauncherStore((s) => s.wardrobeYaw);
  const pose = useLauncherStore((s) => s.pose);

  const openAuthModal = useLauncherStore((s) => s.openAuthModal);
  const stepPose = useLauncherStore((s) => s.stepPose);
  const setPose = useLauncherStore((s) => s.setPose);
  const toggleWardrobeBack = useLauncherStore((s) => s.toggleWardrobeBack);
  const refreshElySkin = useLauncherStore((s) => s.refreshElySkin);
  const uploadSkinFile = useLauncherStore((s) => s.uploadSkinFile);
  const deleteSkin = useLauncherStore((s) => s.deleteSkin);
  const importElySkinToStellaria = useLauncherStore((s) => s.importElySkinToStellaria);
  const showToast = useLauncherStore((s) => s.showToast);

  const [skinModel, setSkinModel] = useState<SkinModel>(elySlim ? "slim" : "classic");
  const [outerLayer, setOuterLayer] = useState(true);
  const [skinBusy, setSkinBusy] = useState(false);
  const [elyImportNick, setElyImportNick] = useState("");
  const [skinSearch, setSkinSearch] = useState("");
  const [selectedPresetId, setSelectedPresetId] = useState("current");

  const skinFileRef = useRef<HTMLInputElement | null>(null);
  const capeFileRef = useRef<HTMLInputElement | null>(null);

  if (activeView !== "skin") {
    return null;
  }

  const user = snapshot?.auth?.user;
  const activeSkinUrl = authenticated ? elySkinUrl : null;
  const activeCapeUrl = authenticated ? elyCapeUrl : null;
  const activeSlim = authenticated ? elySlim : skinModel === "slim";
  const displayNick = authenticated && user?.username ? user.username : "Zloy_Divan";
  const animLabel = HOME_POSE_LABELS[pose] ?? "Стойка";

  const handleSkinFile = async (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    if (!backendReachable || !authenticated) {
      showToast("Войдите в аккаунт для загрузки скина на сервер");
      return;
    }
    setSkinBusy(true);
    try {
      await uploadSkinFile(file, skinModel);
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    } finally {
      setSkinBusy(false);
    }
  };

  const handleCapeFile = async (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    if (!backendReachable || !authenticated) {
      showToast("Войдите в аккаунт для загрузки плаща");
      return;
    }
    setSkinBusy(true);
    try {
      const form = new FormData();
      form.append("file", file, file.name || "cape.png");
      await api("/api/capes/upload", { method: "POST", body: form });
      showToast("Плащ загружен");
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    } finally {
      setSkinBusy(false);
    }
  };

  const handleElyImport = async (e: FormEvent) => {
    e.preventDefault();
    const nick = elyImportNick.trim();
    if (!nick) return;
    if (!backendReachable || !authenticated) {
      showToast("Войдите в аккаунт для импорта скина");
      return;
    }
    setSkinBusy(true);
    try {
      await importElySkinToStellaria(nick);
      setElyImportNick("");
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err));
    } finally {
      setSkinBusy(false);
    }
  };

  const q = skinSearch.trim().toLowerCase();
  const filteredPresets = SAVED_SKIN_PRESETS.filter((p) =>
    !q ? true : p.name.toLowerCase().includes(q)
  );

  return (
    <section id="view-skin" className="page-wrap">
      <header className="page-header">
        <div className="page-header-left">
          <h1 className="page-title">Мой скин</h1>
          <span className="mono" style={{ fontSize: 12, color: "#71717A" }}>
            {displayNick} · {activeSlim ? "Slim (3px)" : "Classic (4px)"}
          </span>
        </div>

        <div className="page-header-right">
          {elyAuthenticated ? (
            <button
              id="top-refresh-ely-btn"
              type="button"
              className="btn-secondary btn-sm"
              onClick={() => void refreshElySkin()}
            >
              Обновить с Ely.by
            </button>
          ) : !authenticated ? (
            <button
              id="top-ely-login-btn"
              type="button"
              className="btn-secondary btn-sm"
              disabled={elyLoginBusy}
              onClick={() => openAuthModal("ely", "login")}
            >
              {elyLoginBusy ? "Ожидание..." : "Войти в Ely.by"}
            </button>
          ) : null}
        </div>
      </header>

      <div className="wardrobe-grid">
        {/* Column 1: Settings & Upload */}
        <div className="surface-card">
          <div className="card-head">
            <h2 className="card-title">Параметры</h2>
          </div>

          <div className="panel-scroll">
            <button
              id="skin-upload-btn"
              type="button"
              className="btn-primary"
              disabled={skinBusy}
              onClick={() => skinFileRef.current?.click()}
            >
              <IconUpload size={14} />
              <span>{skinBusy ? "Загрузка..." : "Загрузить .png"}</span>
            </button>
            <input
              ref={skinFileRef}
              id="skin-file-input"
              type="file"
              accept="image/png,.png"
              className="hidden"
              onChange={(e) => void handleSkinFile(e)}
            />

            <div>
              <div className="settings-hint" style={{ marginBottom: 6 }}>
                Модель рук
              </div>
              <div className="segmented-2">
                <button
                  id="skin-model-classic-btn"
                  type="button"
                  className={`seg-btn ${skinModel === "classic" ? "active" : ""}`}
                  onClick={() => setSkinModel("classic")}
                >
                  Classic (4px)
                </button>
                <button
                  id="skin-model-slim-btn"
                  type="button"
                  className={`seg-btn ${skinModel === "slim" ? "active" : ""}`}
                  onClick={() => setSkinModel("slim")}
                >
                  Slim (3px)
                </button>
              </div>
            </div>

            <div>
              <div className="setting-line">
                <span>Верхний слой</span>
                <button
                  type="button"
                  role="switch"
                  aria-checked={outerLayer}
                  aria-label="Верхний слой кожи"
                  className={`ui-switch ${outerLayer ? "on" : ""}`}
                  onClick={() => setOuterLayer((v) => !v)}
                />
              </div>

              <div className="setting-line">
                <span>Плащ (.png)</span>
                <button
                  id="cape-upload-btn"
                  type="button"
                  className="btn-secondary btn-sm"
                  disabled={skinBusy}
                  onClick={() => capeFileRef.current?.click()}
                >
                  {activeCapeUrl ? "Заменить" : "Выбрать"}
                </button>
                <input
                  ref={capeFileRef}
                  type="file"
                  accept="image/png,.png"
                  className="hidden"
                  onChange={(e) => void handleCapeFile(e)}
                />
              </div>
            </div>

            <form
              onSubmit={(e) => void handleElyImport(e)}
              style={{
                display: "flex",
                flexDirection: "column",
                gap: 7,
                paddingTop: 8,
                borderTop: "1px solid rgba(255,255,255,0.055)",
              }}
            >
              <span className="settings-hint">Импорт по нику Ely.by</span>
              <div style={{ display: "flex", gap: 6 }}>
                <input
                  id="ely-import-nick-input"
                  type="text"
                  className="field-input"
                  placeholder="Ник игрока"
                  value={elyImportNick}
                  onChange={(e) => setElyImportNick(e.target.value)}
                />
                <button
                  id="ely-import-btn"
                  type="submit"
                  className="btn-secondary btn-sm"
                  disabled={skinBusy || !elyImportNick.trim()}
                >
                  Взять
                </button>
              </div>
            </form>

            {activeSkinUrl ? (
              <button
                id="skin-reset-btn"
                type="button"
                className="btn-ghost btn-sm btn-danger-ghost"
                disabled={skinBusy}
                style={{ alignSelf: "flex-start" }}
                onClick={() => void deleteSkin()}
              >
                <IconTrash size={13} />
                <span>Сбросить скин</span>
              </button>
            ) : null}
          </div>
        </div>

        {/* Column 2: 3D Preview (No Podium) */}
        <div className="surface-card">
          <div className="card-head">
            <h2 className="card-title">3D-просмотр</h2>
            <span className="settings-hint">Вращение мышью</span>
          </div>

          <div className="character-stage-wrap">
            <div className="studio-backlight" aria-hidden="true" />
            <SkinStage
              canvasId="wardrobe-3d-canvas"
              canvasClassName="wardrobe-3d-canvas"
              hostClassName="home-skin-host"
              skinUrl={activeSkinUrl}
              capeUrl={activeCapeUrl}
              slim={activeSlim}
              pose={pose}
              targetYaw={wardrobeYaw}
              paused={false}
              nick={displayNick}
              variant="wardrobe"
              onPoseChange={setPose}
            />
          </div>

          <div className="character-controls">
            <div className="anim-switcher" role="group" aria-label="Анимация 3D-модели">
              <button
                id="wardrobe-pose-prev"
                type="button"
                className="anim-step-btn"
                aria-label="Предыдущая анимация"
                onClick={() => stepPose(-1)}
              >
                <IconChevronLeft size={14} />
              </button>
              <button
                id="wardrobe-pose-btn"
                type="button"
                className="anim-label-btn"
                onClick={() => stepPose(1)}
              >
                <span>{animLabel}</span>
              </button>
              <button
                id="wardrobe-pose-next"
                type="button"
                className="anim-step-btn"
                aria-label="Следующая анимация"
                onClick={() => stepPose(1)}
              >
                <IconChevronRight size={14} />
              </button>
            </div>

            <button
              id="skin-back-btn"
              type="button"
              className="btn-secondary btn-sm"
              onClick={toggleWardrobeBack}
            >
              <IconRotate size={13} />
              <span>Повернуть</span>
            </button>
          </div>
        </div>

        {/* Column 3: Saved Skins Compact Grid */}
        <div className="surface-card">
          <div className="card-head">
            <h2 className="card-title">Сохранённые</h2>
            <span className="count-chip">{filteredPresets.length}</span>
          </div>

          <div className="panel-scroll">
            <div className="search-box">
              <IconSearch size={14} />
              <input
                id="skin-library-search"
                type="text"
                className="field-input"
                placeholder="Поиск..."
                value={skinSearch}
                onChange={(e) => setSkinSearch(e.target.value)}
              />
            </div>

            <div className="skin-library-grid">
              {filteredPresets.map((preset) => (
                <button
                  key={preset.id}
                  type="button"
                  className={`skin-preset-card ${selectedPresetId === preset.id ? "active" : ""}`}
                  onClick={() => {
                    setSelectedPresetId(preset.id);
                    setSkinModel(preset.model);
                    showToast(`Выбран образ «${preset.name}»`);
                  }}
                >
                  <PixelHeadCanvas
                    className="pixel-head-img"
                    width={8}
                    height={8}
                    skinUrl={preset.id === "current" ? activeSkinUrl : null}
                    fallbackType={preset.fallback}
                  />
                  <span className="skin-preset-name">{preset.name}</span>
                  <span className="mono" style={{ fontSize: 10.5, color: "#71717A" }}>
                    {preset.model === "slim" ? "3px" : "4px"}
                  </span>
                </button>
              ))}
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
