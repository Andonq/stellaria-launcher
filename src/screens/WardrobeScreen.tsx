import { useEffect, useRef, useState, type ChangeEvent, type FormEvent } from "react";
import {
  IconChevronLeft,
  IconChevronRight,
  IconRotate,
  IconPencil,
  IconSearch,
  IconTrash,
  IconUpload,
} from "../components/Icons";
import { PixelHeadCanvas } from "../components/PxIcon";
import { FileDropOverlay } from "../components/FileDropOverlay";
import { SkinStage } from "../components/SkinStage";
import { api } from "../lib/api";
import { useSlideIndicator } from "../lib/useSlideIndicator";
import { HOME_POSE_LABELS, useLauncherStore } from "../state/useLauncherStore";
import type { SkinModel } from "../types/api";

interface SavedSkinPreset {
  id: string;
  name: string;
  model: SkinModel;
  url: string;
  fallback: "steve" | "alex";
  builtin?: boolean;
}

interface LibrarySkin {
  id: string;
  name: string;
  model: SkinModel;
  dataUrl: string;
}

// Пресеты по умолчанию: только Steve и Alex.
const BUILTIN_SKIN_PRESETS: SavedSkinPreset[] = [
  {
    id: "steve",
    name: "Steve",
    model: "classic",
    url: "/static/assets/steve.png?v=5",
    fallback: "steve",
    builtin: true,
  },
  {
    id: "alex",
    name: "Alex",
    model: "slim",
    url: "/static/assets/alex.png?v=5",
    fallback: "alex",
    builtin: true,
  },
];

const SKIN_LIBRARY_KEY = "stellaria_skin_library";
const SKIN_LIBRARY_LIMIT = 24;
const PNG_EXTS = [".png"];

function readSkinLibrary(): LibrarySkin[] {
  try {
    const raw = localStorage.getItem(SKIN_LIBRARY_KEY);
    if (!raw) return [];
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return [];
    return parsed.filter(
      (s): s is LibrarySkin =>
        !!s &&
        typeof s === "object" &&
        typeof (s as LibrarySkin).id === "string" &&
        typeof (s as LibrarySkin).dataUrl === "string"
    );
  } catch {
    return [];
  }
}

function writeSkinLibrary(list: LibrarySkin[]): void {
  try {
    localStorage.setItem(SKIN_LIBRARY_KEY, JSON.stringify(list));
  } catch {
    // localStorage может быть недоступен
  }
}

function fileToDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result || ""));
    reader.onerror = () => reject(new Error("Не удалось прочитать файл"));
    reader.readAsDataURL(file);
  });
}

async function urlToFile(url: string, name: string): Promise<File> {
  const res = await fetch(url);
  const blob = await res.blob();
  return new File([blob], name, { type: "image/png" });
}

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
  const setSlimModel = useLauncherStore((s) => s.setSlimModel);
  const importElySkinToStellaria = useLauncherStore((s) => s.importElySkinToStellaria);
  const showToast = useLauncherStore((s) => s.showToast);

  const [skinModel, setSkinModel] = useState<SkinModel>(elySlim ? "slim" : "classic");
  const [outerLayer, setOuterLayer] = useState(true);
  const [skinBusy, setSkinBusy] = useState(false);
  const [elyImportNick, setElyImportNick] = useState("");
  const [skinSearch, setSkinSearch] = useState("");
  const [selectedPresetId, setSelectedPresetId] = useState("");
  const [library, setLibrary] = useState<LibrarySkin[]>(readSkinLibrary);
  const [previewOverrideUrl, setPreviewOverrideUrl] = useState<string | null>(null);
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState("");

  const skinFileRef = useRef<HTMLInputElement | null>(null);
  const capeFileRef = useRef<HTMLInputElement | null>(null);

  // Плашка Classic/Slim плавно переезжает между вариантами.
  const { containerRef: modelSegRef, indicatorStyle: modelPillStyle } =
    useSlideIndicator(skinModel);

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

  if (activeView !== "skin") {
    return null;
  }

  const user = snapshot?.auth?.user;
  const activeSkinUrl = authenticated ? elySkinUrl : null;
  const activeCapeUrl = authenticated ? elyCapeUrl : null;
  // Модель рук управляется локальным переключателем, а не Ely.by
  const previewSlim = skinModel === "slim";
  // Текстура предпросмотра: выбранный пресет/загрузка главнее скина аккаунта
  const previewUrl = previewOverrideUrl ?? activeSkinUrl;
  const displayNick = authenticated && user?.username ? user.username : "Steve";
  const animLabel = HOME_POSE_LABELS[pose] ?? "Стойка";

  const applySkinFile = async (file: File) => {
    setSkinBusy(true);
    try {
      // 1) Всегда сохраняем в локальную галерею и показываем в предпросмотре
      const dataUrl = await fileToDataUrl(file);
      const name = (file.name.replace(/\.[^.]+$/, "") || "skin").slice(0, 40);
      const entry: LibrarySkin = {
        id: `saved-${Date.now()}`,
        name,
        model: skinModel,
        dataUrl,
      };
      const nextLibrary = [entry, ...library].slice(0, SKIN_LIBRARY_LIMIT);
      setLibrary(nextLibrary);
      writeSkinLibrary(nextLibrary);
      setSelectedPresetId(entry.id);
      setPreviewOverrideUrl(dataUrl);
      // Сразу спрашиваем имя для нового скина
      setRenamingId(entry.id);
      setRenameDraft(name);
      // 2) Если вход выполнен — дополнительно загружаем на сервер Stellaria
      if (backendReachable && authenticated) {
        await uploadSkinFile(file, skinModel);
        setPreviewOverrideUrl(null);
        showToast(`Скин «${name}» применён и загружен на сервер`, "success");
      } else {
        showToast("Скин сохранён в галерею (предпросмотр без сервера)");
      }
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err), "error");
    } finally {
      setSkinBusy(false);
    }
  };

  const handleSkinFile = (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    void applySkinFile(file);
  };

  // Смена Classic/Slim: переключает предпросмотр и сохраняет модель на сервере
  const handleModelChange = (model: SkinModel) => {
    setSkinModel(model);
    if (!backendReachable || !authenticated) {
      setSlimModel(model === "slim");
      return;
    }
    void (async () => {
      try {
        const src = activeSkinUrl;
        if (!src) return;
        const file = await urlToFile(src, "skin.png");
        await uploadSkinFile(file, model);
      } catch {
        // Текстура недоступна (например, CORS Ely.by) — оставляем модель локально
        setSlimModel(model === "slim");
      }
    })();
  };

  // Клик по пресету: применяет скин к предпросмотру и (если вход выполнен) к серверу
  const applyPreset = (preset: SavedSkinPreset) => {
    setSelectedPresetId(preset.id);
    setSkinModel(preset.model);
    setPreviewOverrideUrl(preset.url);
    if (backendReachable && authenticated) {
      void (async () => {
        try {
          const file = await urlToFile(preset.url, `${preset.id}.png`);
          await uploadSkinFile(file, preset.model);
          setPreviewOverrideUrl(null);
        } catch (err) {
          showToast(err instanceof Error ? err.message : String(err));
        }
      })();
    } else {
      showToast(`Выбран образ «${preset.name}»`);
    }
  };

  const removeLibrarySkin = (id: string) => {
    const wasActive = selectedPresetId === id;
    const nextLibrary = library.filter((s) => s.id !== id);
    setLibrary(nextLibrary);
    writeSkinLibrary(nextLibrary);
    if (wasActive) {
      setSelectedPresetId("");
      setPreviewOverrideUrl(null);
      // Скин должен полностью пропасть: сбрасываем и скин на сервере Stellaria
      if (backendReachable && authenticated) {
        void (async () => {
          try {
            await deleteSkin();
          } catch (err) {
            showToast(err instanceof Error ? err.message : String(err));
          }
        })();
      }
    }
    if (renamingId === id) setRenamingId(null);
    showToast("Скин удалён из галереи");
  };

  const startRename = (id: string, currentName: string) => {
    setRenamingId(id);
    setRenameDraft(currentName);
  };

  const commitRename = () => {
    if (!renamingId) return;
    const name = renameDraft.trim().slice(0, 40);
    const next = library.map((s) =>
      s.id === renamingId && name ? { ...s, name } : s
    );
    setLibrary(next);
    writeSkinLibrary(next);
    setRenamingId(null);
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

  const savedPresets: SavedSkinPreset[] = library.map((s) => ({
    id: s.id,
    name: s.name,
    model: s.model,
    url: s.dataUrl,
    fallback: s.model === "slim" ? "alex" : "steve",
  }));
  const allPresets = [...BUILTIN_SKIN_PRESETS, ...savedPresets];
  const q = skinSearch.trim().toLowerCase();
  const filteredPresets = allPresets.filter((p) =>
    !q ? true : p.name.toLowerCase().includes(q)
  );

  return (
    <section id="view-skin" className="page-wrap">
      <header className="page-header">
        <div className="page-header-left">
          <h1 className="page-title">Мой скин</h1>
          <span className="mono" style={{ fontSize: 12, color: "#71717A" }}>
            {displayNick} · {previewSlim ? "Slim (3px)" : "Classic (4px)"}
          </span>
        </div>

        <div className="page-header-right">
          {elyAuthenticated ? (
            <button
              id="top-refresh-ely-btn"
              type="button"
              className="btn-secondary btn-sm"
              onClick={() => {
                setPreviewOverrideUrl(null);
                setSelectedPresetId("");
                void refreshElySkin();
              }}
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
              onChange={handleSkinFile}
            />

            <div>
              <div className="settings-hint" style={{ marginBottom: 6 }}>
                Модель рук
              </div>
              <div className="segmented-2 seg-slide" ref={modelSegRef}>
                <span
                  className="seg-slide-pill"
                  aria-hidden="true"
                  style={modelPillStyle}
                />
                <button
                  id="skin-model-classic-btn"
                  type="button"
                  data-active={skinModel === "classic"}
                  className={`seg-btn ${skinModel === "classic" ? "active" : ""}`}
                  onClick={() => handleModelChange("classic")}
                >
                  Classic (4px)
                </button>
                <button
                  id="skin-model-slim-btn"
                  type="button"
                  data-active={skinModel === "slim"}
                  className={`seg-btn ${skinModel === "slim" ? "active" : ""}`}
                  onClick={() => handleModelChange("slim")}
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
                onClick={() => {
                  setPreviewOverrideUrl(null);
                  setSelectedPresetId("");
                  void deleteSkin();
                }}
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

          <div className={`character-stage-wrap${poseSettle ? " pose-settle" : ""}`}>
            <div className="studio-backlight" aria-hidden="true" />
            <SkinStage
              canvasId="wardrobe-3d-canvas"
              canvasClassName="wardrobe-3d-canvas"
              hostClassName="home-skin-host"
              skinUrl={previewUrl}
              capeUrl={activeCapeUrl}
              slim={previewSlim}
              outerLayerVisible={outerLayer}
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
                <span key={pose} className="pose-label-anim">
                  {animLabel}
                </span>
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
                <div key={preset.id} className="skin-preset-wrap">
                  <button
                    type="button"
                    className={`skin-preset-card ${selectedPresetId === preset.id ? "active" : ""}`}
                    onClick={() => applyPreset(preset)}
                  >
                    <PixelHeadCanvas
                      className="pixel-head-img"
                      width={8}
                      height={8}
                      skinUrl={preset.url}
                      fallbackType={preset.fallback}
                    />
                    <span className="skin-preset-name">{preset.name}</span>
                    <span className="mono" style={{ fontSize: 10.5, color: "#71717A" }}>
                      {preset.model === "slim" ? "3px" : "4px"}
                    </span>
                  </button>
                  {!preset.builtin ? (
                    <>
                      <button
                        type="button"
                        className="skin-preset-rename-btn"
                        aria-label={`Переименовать «${preset.name}»`}
                        title="Переименовать"
                        onClick={() => startRename(preset.id, preset.name)}
                      >
                        <IconPencil size={12} />
                      </button>
                      <button
                        type="button"
                        className="skin-preset-delete"
                        aria-label={`Удалить «${preset.name}»`}
                        title="Удалить из галереи"
                        onClick={() => removeLibrarySkin(preset.id)}
                      >
                        <IconTrash size={12} />
                      </button>
                    </>
                  ) : null}
                  {renamingId === preset.id && !preset.builtin ? (
                    <div className="skin-preset-rename">
                      <input
                        autoFocus
                        className="field-input"
                        value={renameDraft}
                        maxLength={40}
                        aria-label="Имя скина"
                        onChange={(e) => setRenameDraft(e.target.value)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter") {
                            e.preventDefault();
                            commitRename();
                          } else if (e.key === "Escape") {
                            setRenamingId(null);
                          }
                        }}
                        onBlur={() => commitRename()}
                      />
                      <span className="skin-preset-rename-hint">
                        Enter — сохранить · Esc — отмена
                      </span>
                    </div>
                  ) : null}
                </div>
              ))}
            </div>
          </div>
        </div>
      </div>

      <FileDropOverlay
        enabled
        extensions={PNG_EXTS}
        label="Отпустите .png — скин применится"
        hint="Файл сохранится в галерею и, при входе, загрузится на сервер"
        onFiles={(files) => {
          if (files[0]) void applySkinFile(files[0]);
        }}
      />
    </section>
  );
}
