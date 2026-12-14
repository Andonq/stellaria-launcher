import { useRef, useState, type ChangeEvent, type FormEvent } from "react";
import { PixelHeadCanvas, PxIcon } from "../components/PxIcon";
import { SkinStage } from "../components/SkinStage";
import { useLauncherStore } from "../state/useLauncherStore";
import type { SkinModel } from "../types/api";

export function WardrobeScreen(): React.ReactElement {
  const activeView = useLauncherStore((s) => s.activeView);
  const authenticated = useLauncherStore((s) => s.authenticated);
  const elyAuthenticated = useLauncherStore((s) => s.elyAuthenticated);
  const elyLoginBusy = useLauncherStore((s) => s.elyLoginBusy);
  const elySkinUrl = useLauncherStore((s) => s.elySkinUrl);
  const elyCapeUrl = useLauncherStore((s) => s.elyCapeUrl);
  const elySlim = useLauncherStore((s) => s.elySlim);
  const snapshot = useLauncherStore((s) => s.snapshot);
  const wardrobeYaw = useLauncherStore((s) => s.wardrobeYaw);
  const pose = useLauncherStore((s) => s.pose);

  const closeAllViews = useLauncherStore((s) => s.closeAllViews);
  const openAuthModal = useLauncherStore((s) => s.openAuthModal);
  const openElyBrowser = useLauncherStore((s) => s.openElyBrowser);
  const setPose = useLauncherStore((s) => s.setPose);
  const toggleWardrobeBack = useLauncherStore((s) => s.toggleWardrobeBack);
  const refreshElySkin = useLauncherStore((s) => s.refreshElySkin);
  const uploadSkinFile = useLauncherStore((s) => s.uploadSkinFile);
  const deleteSkin = useLauncherStore((s) => s.deleteSkin);
  const importElySkinToStellaria = useLauncherStore((s) => s.importElySkinToStellaria);
  const showToast = useLauncherStore((s) => s.showToast);
  const logout = useLauncherStore((s) => s.logout);

  const [skinModel, setSkinModel] = useState<SkinModel>("classic");
  const [skinBusy, setSkinBusy] = useState(false);
  const [elyImportNick, setElyImportNick] = useState("");
  const skinFileRef = useRef<HTMLInputElement | null>(null);

  const isVisible = activeView === "skin";
  const user = snapshot?.auth?.user;

  // Before Ely.by authorization strictly pass null/null/false so SkinStage renders DEFAULT_STEVE_URL
  const activeSkinUrl = elyAuthenticated ? elySkinUrl : authenticated ? elySkinUrl : null;
  const activeCapeUrl = elyAuthenticated ? elyCapeUrl : authenticated ? elyCapeUrl : null;
  const activeSlim = elyAuthenticated ? elySlim : authenticated ? elySlim : false;
  const displayNick = authenticated && user?.username ? user.username : "Steve";

  const handleSkinFile = async (e: ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    e.target.value = "";
    if (!file) return;
    setSkinBusy(true);
    try {
      await uploadSkinFile(file, skinModel);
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
          <h2>Персонаж и скин</h2>
          <div className="meta-text">
            {authenticated && user?.username
              ? `Профиль ${elyAuthenticated ? "Ely.by" : "Stellaria"} · ${user.username}`
              : "Скин по умолчанию Steve · Войдите, чтобы загрузить свой скин"}
          </div>
        </div>

        <div className="tb-right">
          {elyAuthenticated ? (
            <button
              id="top-refresh-ely-btn"
              className="mc-btn mc-btn-emerald btn-sm"
              type="button"
              onClick={() => void refreshElySkin()}
            >
              <PxIcon name="download" size={14} />
              Обновить с Ely.by
            </button>
          ) : (
            <button
              id="top-ely-login-btn"
              className="mc-btn mc-btn-emerald btn-sm"
              type="button"
              disabled={elyLoginBusy}
              onClick={() => openAuthModal("ely", "login")}
            >
              <PxIcon name="sparkles" size={14} />
              {elyLoginBusy ? "Ожидание..." : "Войти в Ely.by"}
            </button>
          )}
        </div>
      </header>

      <div className="wardrobe-layout">
        {/* Left 3D Pedestal */}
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
                nick={displayNick}
                variant="wardrobe"
                onPoseChange={setPose}
              />
            ) : (
              <canvas id="wardrobe-3d-canvas" />
            )}
          </div>

          <div className="pose-grid">
            <button
              id="pose-idle-btn"
              className={
                pose === "idle"
                  ? "mc-btn mc-btn-dark btn-xs active"
                  : "mc-btn mc-btn-dark btn-xs"
              }
              type="button"
              onClick={() => setPose("idle")}
            >
              Стоит
            </button>
            <button
              id="pose-hero-btn"
              className={
                pose === "hero"
                  ? "mc-btn mc-btn-dark btn-xs active"
                  : "mc-btn mc-btn-dark btn-xs"
              }
              type="button"
              onClick={() => setPose("hero")}
            >
              Танец
            </button>
            <button
              id="pose-walk-btn"
              className={
                pose === "walk"
                  ? "mc-btn mc-btn-dark btn-xs active"
                  : "mc-btn mc-btn-dark btn-xs"
              }
              type="button"
              onClick={() => setPose("walk")}
            >
              Ходьба
            </button>
            <button
              id="pose-wave-btn"
              className={
                pose === "wave"
                  ? "mc-btn mc-btn-dark btn-xs active"
                  : "mc-btn mc-btn-dark btn-xs"
              }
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
        </div>

        {/* Right Skin Management Panel */}
        <div className="pad-panel px-box stack" style={{ alignContent: "start", gap: "16px" }}>
          <div className="row-between">
            <h3>Мой скин</h3>
            <span className={authenticated ? "badge cyan" : "badge gold"}>
              {authenticated ? "Аккаунт подключён" : "Гость · Steve"}
            </span>
          </div>

          {!authenticated ? (
            <>
              <div className="block-box stack" style={{ gap: "10px" }}>
                <div className="row-actions" style={{ alignItems: "center", gap: "12px" }}>
                  <PixelHeadCanvas
                    id="wardrobe-guest-head"
                    className="wardrobe-head-avatar"
                    width={8}
                    height={8}
                    skinUrl={null}
                    fallbackType="steve"
                  />
                  <div>
                    <strong>Стандартный персонаж Steve</strong>
                    <div className="meta-text">
                      Войдите в аккаунт Stellaria или Ely.by, чтобы загрузить свой 3D-скин,
                      плащ и модель рук (Slim/Classic).
                    </div>
                  </div>
                </div>
              </div>

              <div className="grid-2">
                <button
                  id="wardrobe-stellaria-login-btn"
                  type="button"
                  className="mc-btn mc-btn-emerald btn-full"
                  onClick={() => openAuthModal("stellaria", "login")}
                >
                  <PxIcon name="users" size={16} />
                  ▶ Войти в Stellaria
                </button>
                <button
                  id="wardrobe-ely-login-btn"
                  type="button"
                  className="mc-btn mc-btn-dark btn-full"
                  disabled={elyLoginBusy}
                  onClick={() => openAuthModal("ely", "login")}
                >
                  <PxIcon name="sparkles" size={16} />
                  {elyLoginBusy ? "Ожидание Ely.by..." : "Войти в Ely.by"}
                </button>
              </div>
              <button
                id="wardrobe-ely-register-btn"
                type="button"
                className="mc-btn mc-btn-dark btn-sm"
                onClick={() => {
                  void openElyBrowser("register");
                  openAuthModal("ely", "login");
                }}
              >
                🌐 Регистрация на Ely.by ↗
              </button>
            </>
          ) : (
            <>
              <div className="block-box row-between" style={{ gap: "12px" }}>
                <div className="row-actions" style={{ alignItems: "center", gap: "12px" }}>
                  <PixelHeadCanvas
                    id="wardrobe-user-head"
                    className="wardrobe-head-avatar"
                    width={8}
                    height={8}
                    skinUrl={activeSkinUrl}
                    fallbackType="steve"
                  />
                  <div>
                    <div style={{ fontSize: "16px", fontWeight: 700 }}>
                      {user?.username || "Игрок"}
                    </div>
                    <div className="meta-text" style={{ fontFamily: "monospace", fontSize: "11px" }}>
                      UUID: {user?.uuid || "—"}
                    </div>
                  </div>
                </div>
                <span className="badge cyan">
                  {activeSlim ? "Slim (3px / Alex)" : "Classic (4px / Steve)"}
                </span>
              </div>

              <div className="block-box stack" style={{ gap: "8px" }}>
                <div className="row-between">
                  <span className="meta-text">Скин:</span>
                  <strong>{activeSkinUrl ? "Загружен" : "Steve по умолчанию"}</strong>
                </div>
                <div className="row-between">
                  <span className="meta-text">Плащ:</span>
                  <strong>{activeCapeUrl ? "Загружен" : "Не задан"}</strong>
                </div>
              </div>

              {/* Загрузка скина на сервер Stellaria */}
              <div className="block-box stack" style={{ gap: "10px" }}>
                <strong>Загрузить свой скин</strong>
                <div className="grid-2" style={{ gap: "6px" }}>
                  <button
                    id="skin-model-classic-btn"
                    type="button"
                    className={skinModel === "classic" ? "mc-btn mc-btn-dark btn-xs active" : "mc-btn mc-btn-dark btn-xs"}
                    onClick={() => setSkinModel("classic")}
                  >
                    Classic (Steve)
                  </button>
                  <button
                    id="skin-model-slim-btn"
                    type="button"
                    className={skinModel === "slim" ? "mc-btn mc-btn-dark btn-xs active" : "mc-btn mc-btn-dark btn-xs"}
                    onClick={() => setSkinModel("slim")}
                  >
                    Slim (Alex)
                  </button>
                </div>
                <button
                  id="skin-upload-btn"
                  type="button"
                  className="mc-btn mc-btn-emerald btn-sm"
                  disabled={skinBusy}
                  onClick={() => skinFileRef.current?.click()}
                >
                  <PxIcon name="upload" size={14} />
                  {skinBusy ? "Загрузка..." : "Выбрать PNG и загрузить"}
                </button>
                <input
                  ref={skinFileRef}
                  id="skin-file-input"
                  type="file"
                  accept="image/png,.png"
                  className="hidden"
                  onChange={(e) => void handleSkinFile(e)}
                />
                <div className="grid-2">
                  {elyAuthenticated ? (
                    <button
                      id="wardrobe-refresh-skin-btn"
                      type="button"
                      className="mc-btn mc-btn-dark btn-sm"
                      onClick={() => void refreshElySkin()}
                    >
                      <PxIcon name="download" size={14} />
                      Обновить с Ely.by
                    </button>
                  ) : (
                    <button
                      id="wardrobe-open-ely-skins-btn"
                      type="button"
                      className="mc-btn mc-btn-dark btn-sm"
                      onClick={() => void openElyBrowser("skins")}
                    >
                      Сменить скин на Ely.by ↗
                    </button>
                  )}
                  {activeSkinUrl ? (
                    <button
                      id="skin-reset-btn"
                      type="button"
                      className="mc-btn mc-btn-red btn-sm"
                      disabled={skinBusy}
                      onClick={() => void deleteSkin()}
                    >
                      <PxIcon name="x" size={14} />
                      Сбросить скин
                    </button>
                  ) : null}
                </div>
              </div>

              {/* Импорт скина игрока с Ely.by по нику */}
              <div className="block-box stack" style={{ gap: "8px" }}>
                <strong>Взять скин игрока Ely.by</strong>
                <div className="meta-text">
                  Укажите ник игрока с Ely.by — его скин и плащ загрузятся на сервер Stellaria.
                </div>
                <form className="row-actions" style={{ gap: "8px" }} onSubmit={(e) => void handleElyImport(e)}>
                  <input
                    id="ely-import-nick-input"
                    className="mc-input"
                    type="text"
                    placeholder="Ник игрока, например Notch"
                    value={elyImportNick}
                    onChange={(e) => setElyImportNick(e.target.value)}
                    style={{ flex: 1, minWidth: 0 }}
                  />
                  <button
                    id="ely-import-btn"
                    type="submit"
                    className="mc-btn mc-btn-emerald btn-sm"
                    disabled={skinBusy || !elyImportNick.trim()}
                  >
                    <PxIcon name="download" size={14} />
                    Импортировать
                  </button>
                </form>
              </div>

              <button
                id="wardrobe-logout-btn"
                type="button"
                className="mc-btn mc-btn-red btn-sm"
                onClick={() => void logout()}
              >
                <PxIcon name="x" size={14} />
                Выйти из аккаунта
              </button>
            </>
          )}
        </div>
      </div>
    </section>
  );
}
