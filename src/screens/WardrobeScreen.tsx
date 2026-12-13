import { PixelHeadCanvas, PxIcon } from "../components/PxIcon";
import { SkinStage } from "../components/SkinStage";
import { useLauncherStore } from "../state/useLauncherStore";

export function WardrobeScreen(): React.ReactElement {
  const activeView = useLauncherStore((s) => s.activeView);
  const elyAuthenticated = useLauncherStore((s) => s.elyAuthenticated);
  const elyLoginBusy = useLauncherStore((s) => s.elyLoginBusy);
  const elySkinUrl = useLauncherStore((s) => s.elySkinUrl);
  const elyCapeUrl = useLauncherStore((s) => s.elyCapeUrl);
  const elySlim = useLauncherStore((s) => s.elySlim);
  const snapshot = useLauncherStore((s) => s.snapshot);
  const wardrobeYaw = useLauncherStore((s) => s.wardrobeYaw);
  const pose = useLauncherStore((s) => s.pose);

  const closeAllViews = useLauncherStore((s) => s.closeAllViews);
  const setActiveView = useLauncherStore((s) => s.setActiveView);
  const setPose = useLauncherStore((s) => s.setPose);
  const toggleWardrobeBack = useLauncherStore((s) => s.toggleWardrobeBack);
  const startElyLogin = useLauncherStore((s) => s.startElyLogin);
  const refreshElySkin = useLauncherStore((s) => s.refreshElySkin);
  const logout = useLauncherStore((s) => s.logout);

  const isVisible = activeView === "skin";
  const user = snapshot?.auth?.user;

  // Before Ely.by authorization strictly pass null/null/false so SkinStage renders DEFAULT_STEVE_URL
  const activeSkinUrl = elyAuthenticated ? elySkinUrl : null;
  const activeCapeUrl = elyAuthenticated ? elyCapeUrl : null;
  const activeSlim = elyAuthenticated ? elySlim : false;
  const displayNick = elyAuthenticated && user?.username ? user.username : "Steve";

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
          <h2>Персонаж и Ely.by</h2>
          <div className="meta-text">
            {elyAuthenticated && user?.username
              ? `Профиль Ely.by · ${user.username}`
              : "Скин по умолчанию Steve · Авторизуйтесь через Ely.by"}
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
              onClick={() => void startElyLogin()}
            >
              <PxIcon name="sparkles" size={14} />
              {elyLoginBusy ? "Ожидание..." : "Войти через Ely.by"}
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

        {/* Right Ely.by Account & Skin Panel */}
        <div className="pad-panel px-box stack" style={{ alignContent: "start", gap: "16px" }}>
          <div className="row-between">
            <h3>Интеграция Ely.by Skinsystem</h3>
            <span className={elyAuthenticated ? "badge cyan" : "badge gold"}>
              {elyAuthenticated ? "Авторизован" : "Гость · Steve"}
            </span>
          </div>

          {!elyAuthenticated ? (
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
                      Войдите через Ely.by (OAuth 2.0), чтобы автоматически загрузить свой
                      3D-скин, плащ и модель рук (Slim/Classic).
                    </div>
                  </div>
                </div>
              </div>

              {!snapshot?.ely_configured ? (
                <div className="error-box">
                  <div>
                    <strong>Требуется настройка Ely.by OAuth 2.0:</strong> впишите ваши{" "}
                    <code>ELY_CLIENT_ID</code> и <code>ELY_CLIENT_SECRET</code> в{" "}
                    <code>.env</code> или в настройках лаунчера.
                  </div>
                  <div style={{ marginTop: "8px" }}>
                    <button
                      type="button"
                      className="mc-btn mc-btn-dark btn-xs"
                      onClick={() => setActiveView("settings")}
                    >
                      Открыть настройки Ely.by
                    </button>
                  </div>
                </div>
              ) : null}

              <button
                id="wardrobe-ely-login-btn"
                type="button"
                className="mc-btn mc-btn-emerald btn-full"
                disabled={elyLoginBusy}
                onClick={() => void startElyLogin()}
              >
                <PxIcon name="sparkles" size={16} />
                {elyLoginBusy ? "Ожидание авторизации Ely.by..." : "Войти через Ely.by"}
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
                  <span className="meta-text">Текстура скина:</span>
                  <strong>
                    {activeSkinUrl
                      ? "Загружена через Ely.by (data:image/png)"
                      : "Отсутствует на Ely.by · Steve по умолчанию"}
                  </strong>
                </div>
                <div className="row-between">
                  <span className="meta-text">Текстура плаща:</span>
                  <strong>
                    {activeCapeUrl
                      ? "Загружена через Ely.by (data:image/png)"
                      : "Плащ не задан"}
                  </strong>
                </div>
              </div>

              <div className="grid-2">
                <button
                  id="wardrobe-refresh-skin-btn"
                  type="button"
                  className="mc-btn mc-btn-emerald btn-sm"
                  onClick={() => void refreshElySkin()}
                >
                  <PxIcon name="download" size={14} />
                  Обновить скин с Ely.by
                </button>
                <a
                  href="https://ely.by/skins"
                  target="_blank"
                  rel="noreferrer"
                  className="mc-btn mc-btn-dark btn-sm"
                  style={{ textDecoration: "none", justifyContent: "center" }}
                >
                  Сменить скин на Ely.by
                </a>
              </div>

              <button
                id="wardrobe-logout-btn"
                type="button"
                className="mc-btn mc-btn-red btn-sm"
                onClick={() => void logout()}
              >
                <PxIcon name="x" size={14} />
                Выйти из аккаунта Ely.by
              </button>
            </>
          )}
        </div>
      </div>
    </section>
  );
}
