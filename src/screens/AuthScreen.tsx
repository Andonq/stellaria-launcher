import { useEffect, useMemo, useState, type FormEvent } from "react";
import { ApiError, api } from "../lib/api";
import { PxIcon } from "../components/PxIcon";
import { useLauncherStore } from "../state/useLauncherStore";
import type { AuthMode, AuthProviderTab } from "../types/api";

export function AuthScreen(): React.ReactElement {
  const authModalOpen = useLauncherStore((s) => s.authModalOpen);
  const authProviderTab = useLauncherStore((s) => s.authProviderTab);
  const authInitialMode = useLauncherStore((s) => s.authInitialMode);
  const elyConfigured = useLauncherStore((s) => !!s.snapshot?.ely_configured);
  const elyLoginBusy = useLauncherStore((s) => s.elyLoginBusy);
  const defaultServerUrl = useLauncherStore(
    (s) => s.snapshot?.server_url || "http://34.118.26.53:8765"
  );
  const setAuthSuccess = useLauncherStore((s) => s.setAuthSuccess);
  const setAuthModalOpen = useLauncherStore((s) => s.setAuthModalOpen);
  const startElyLogin = useLauncherStore((s) => s.startElyLogin);
  const loginElyDirect = useLauncherStore((s) => s.loginElyDirect);
  const openElyBrowser = useLauncherStore((s) => s.openElyBrowser);
  const authenticated = useLauncherStore((s) => s.authenticated);

  const [provider, setProvider] = useState<AuthProviderTab>("ely");
  const [mode, setMode] = useState<AuthMode>("login");

  // Ely.by credentials form
  const [elyLogin, setElyLogin] = useState("");
  const [elyPassword, setElyPassword] = useState("");
  const [elyTotp, setElyTotp] = useState("");
  const [totpNeeded, setTotpNeeded] = useState(false);
  const [registerOpened, setRegisterOpened] = useState(false);

  // Stellaria credentials form
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [inviteCode, setInviteCode] = useState("");
  const [serverUrl, setServerUrl] = useState(defaultServerUrl);

  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    setServerUrl(defaultServerUrl);
  }, [defaultServerUrl]);

  useEffect(() => {
    if (authModalOpen) {
      setProvider(authProviderTab);
      setMode(authInitialMode);
      setError(null);
      setRegisterOpened(false);
    }
  }, [authModalOpen, authProviderTab, authInitialMode]);

  const showOverlay = authModalOpen;
  const isReg = mode === "register";

  // Космический фон: мерцающие звёзды (туманности — чистый CSS).
  const cosmosStars = useMemo(
    () =>
      Array.from({ length: 90 }, () => ({
        left: Math.random() * 100,
        top: Math.random() * 100,
        size: 1 + Math.random() * 2.2,
        delay: Math.random() * 4,
        dur: 2 + Math.random() * 3.5,
      })),
    []
  );

  const handleElySubmit = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    setBusy(true);
    try {
      await loginElyDirect(elyLogin, elyPassword, totpNeeded ? elyTotp : "");
      setElyPassword("");
      setElyTotp("");
      setTotpNeeded(false);
    } catch (err) {
      if (
        err instanceof ApiError &&
        typeof err.data === "object" &&
        err.data !== null &&
        "totp_required" in err.data &&
        (err.data as { totp_required?: unknown }).totp_required
      ) {
        setTotpNeeded(true);
      }
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const handleStellariaSubmit = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    setBusy(true);
    try {
      const endpoint = isReg ? "/api/auth/register" : "/api/auth/login";
      const payload: Record<string, string> = {
        username: username.trim(),
        password,
        server_url: serverUrl.trim(),
      };
      if (isReg) {
        payload.invite_code = inviteCode.trim();
      }
      await api(endpoint, { method: "POST", json: payload });
      await setAuthSuccess();
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div id="auth-overlay" className={showOverlay ? "auth-overlay" : "auth-overlay hidden"}>
      <div className="auth-cosmos" aria-hidden="true">
        <div className="auth-nebula auth-nebula-a" />
        <div className="auth-nebula auth-nebula-b" />
        <div className="auth-nebula auth-nebula-c" />
        <div className="auth-comet auth-comet-a" />
        <div className="auth-comet auth-comet-b" />
        <div className="auth-stars">
          {cosmosStars.map((s, i) => (
            <span
              key={i}
              style={{
                left: `${s.left}%`,
                top: `${s.top}%`,
                width: `${s.size}px`,
                height: `${s.size}px`,
                animationDelay: `${s.delay}s`,
                animationDuration: `${s.dur}s`,
              }}
            />
          ))}
        </div>
      </div>
      <div className="lg2-wrap">
        <div className="auth-card lg2-card px-box" style={{ position: "relative", margin: "auto" }}>
          {authenticated ? (
            <button
              type="button"
              id="auth-close-btn"
              className="mc-btn mc-btn-dark btn-xs"
              style={{ position: "absolute", top: 14, right: 14 }}
              onClick={() => setAuthModalOpen(false)}
              aria-label="Закрыть окно входа"
            >
              ✕
            </button>
          ) : null}

          <div className="auth-brand-row">
            <span className="brand-badge-lg" aria-hidden="true">
              <img
                src="/static/assets/favicon.png"
                alt=""
                width={38}
                height={38}
                style={{ imageRendering: "pixelated" }}
              />
            </span>
            <div>
              <h1 className="brand-wordmark">STELLARIA</h1>
              <p className="meta-text">
                {provider === "ely"
                  ? "Вход и регистрация через Ely.by · 3D-скины"
                  : "Локальный аккаунт Stellaria · Орбитальный LAN"}
              </p>
            </div>
          </div>

          {/* Provider Switcher: Ely.by vs Stellaria */}
          <div className="auth-tabs" style={{ marginBottom: "8px" }}>
            <button
              type="button"
              id="provider-tab-ely"
              className={provider === "ely" ? "auth-tab active" : "auth-tab"}
              onClick={() => {
                setProvider("ely");
                setError(null);
              }}
            >
              ✦ Аккаунт Ely.by
            </button>
            <button
              type="button"
              id="provider-tab-stellaria"
              className={provider === "stellaria" ? "auth-tab active" : "auth-tab"}
              onClick={() => {
                setProvider("stellaria");
                setError(null);
              }}
            >
              🚀 Stellaria
            </button>
          </div>

          {/* Action Switcher: Login vs Register */}
          <div className="auth-tabs">
            <button
              type="button"
              id="auth-tab-login"
              className={mode === "login" ? "auth-tab active" : "auth-tab"}
              data-mode="login"
              onClick={() => {
                setMode("login");
                setError(null);
              }}
            >
              Вход
            </button>
            <button
              type="button"
              id="auth-tab-register"
              className={mode === "register" ? "auth-tab active" : "auth-tab"}
              data-mode="register"
              onClick={() => {
                setMode("register");
                setError(null);
              }}
            >
              Регистрация
            </button>
          </div>

          <div key={provider + ":" + mode} className="auth-pane">
          {provider === "ely" ? (
            mode === "login" ? (
              <div className="stack" style={{ gap: "10px" }}>
                {elyConfigured ? (
                  <button
                    type="button"
                    id="modal-ely-oauth-btn"
                    className="mc-btn mc-btn-dark btn-full"
                    disabled={elyLoginBusy}
                    onClick={() => void startElyLogin()}
                  >
                    <PxIcon name="sparkles" size={15} />
                    {elyLoginBusy
                      ? "Ожидание ответа от браузера..."
                      : "Быстрый вход через браузер (Ely.by OAuth) ↗"}
                  </button>
                ) : null}

                <form id="ely-auth-form" className="stack" onSubmit={handleElySubmit}>
                  <label className="field">
                    <span>E-mail или ник Ely.by</span>
                    <input
                      type="text"
                      id="ely-login-input"
                      className="mc-input"
                      placeholder="player@mail.ru или Steve"
                      value={elyLogin}
                      onChange={(e) => setElyLogin(e.target.value)}
                      required
                    />
                  </label>

                  <label className="field">
                    <div className="row-between">
                      <span>Пароль Ely.by</span>
                      <button
                        type="button"
                        className="mc-btn mc-btn-dark btn-xs"
                        style={{ padding: "2px 8px", fontSize: "11px" }}
                        onClick={() => void openElyBrowser("forgot")}
                      >
                        Забыли пароль? ↗
                      </button>
                    </div>
                    <input
                      type="password"
                      id="ely-password-input"
                      className="mc-input"
                      placeholder="••••••••"
                      value={elyPassword}
                      onChange={(e) => setElyPassword(e.target.value)}
                      required
                    />
                  </label>

                  {totpNeeded ? (
                    <label className="field">
                      <span>Код двухфакторной защиты (2FA)</span>
                      <input
                        type="text"
                        id="ely-totp-input"
                        className="mc-input"
                        placeholder="123456"
                        value={elyTotp}
                        onChange={(e) => setElyTotp(e.target.value)}
                        autoFocus
                        required
                      />
                    </label>
                  ) : (
                    <button
                      type="button"
                      id="ely-toggle-2fa-btn"
                      className="mc-btn mc-btn-dark btn-xs"
                      style={{ alignSelf: "flex-start" }}
                      onClick={() => setTotpNeeded(true)}
                    >
                      У меня включена 2FA
                    </button>
                  )}

                  <div
                    id="ely-auth-error"
                    className={error ? "error-box" : "error-box hidden"}
                  >
                    {error ?? ""}
                  </div>

                  <button
                    type="submit"
                    id="ely-submit-btn"
                    className="mc-btn mc-btn-emerald btn-full"
                    disabled={busy || elyLoginBusy}
                  >
                    {busy ? "Подключение к Ely.by..." : "▶ Войти через Ely.by"}
                  </button>
                </form>

                <div
                  className="row-between"
                  style={{ marginTop: "4px", fontSize: "12px" }}
                >
                  <span className="meta-text">Нет аккаунта Ely.by?</span>
                  <button
                    type="button"
                    id="ely-quick-register-btn"
                    className="mc-btn mc-btn-dark btn-xs"
                    onClick={() => {
                      setMode("register");
                      setError(null);
                    }}
                  >
                    Создать аккаунт ↗
                  </button>
                </div>
              </div>
            ) : (
              <div id="ely-register-panel" className="stack" style={{ gap: "12px" }}>
                <div className="block-box stack" style={{ gap: "8px", fontSize: "13px" }}>
                  <strong>Регистрация на официальном сайте Ely.by</strong>
                  <div className="meta-text" style={{ lineHeight: 1.5 }}>
                    Регистрация аккаунта и проверка защиты от ботов проходят на странице{" "}
                    <code>account.ely.by/register</code> (как в Legacy Launcher и TLauncher).
                    Сразу после создания профиля ваш 3D-скин и плащ загрузятся в лаунчер.
                  </div>
                  <ol
                    className="meta-text"
                    style={{ margin: "4px 0 0 18px", padding: 0, lineHeight: 1.55 }}
                  >
                    <li>Откройте страницу регистрации Ely.by в браузере.</li>
                    <li>Создайте аккаунт, подтвердите E-mail и выберите скин.</li>
                    <li>Вернитесь сюда и войдите по своему E-mail/нику и паролю.</li>
                  </ol>
                </div>

                {registerOpened ? (
                  <div className="block-box" style={{ fontSize: "12px", color: "#3be2f5" }}>
                    ✓ Страница регистрации открыта в браузере. После завершения нажмите
                    кнопку входа ниже!
                  </div>
                ) : null}

                <button
                  type="button"
                  id="ely-open-register-btn"
                  className="mc-btn mc-btn-emerald btn-full"
                  onClick={() => {
                    setRegisterOpened(true);
                    void openElyBrowser("register");
                  }}
                >
                  🌐 Зарегистрироваться на Ely.by (в браузере) ↗
                </button>

                <button
                  type="button"
                  id="ely-open-skins-btn"
                  className="mc-btn mc-btn-dark btn-full"
                  onClick={() => void openElyBrowser("skins")}
                >
                  🎨 Открыть каталог скинов Ely.by ↗
                </button>

                <button
                  type="button"
                  id="ely-after-register-login-btn"
                  className="mc-btn mc-btn-dark btn-full"
                  onClick={() => {
                    setMode("login");
                    setError(null);
                  }}
                >
                  ✓ Уже создал аккаунт — Перейти ко входу
                </button>
              </div>
            )
          ) : (
            <form id="auth-form" className="stack" onSubmit={handleStellariaSubmit}>
              <label className="field">
                <span>Игровой ник (3–16 символов)</span>
                <input
                  type="text"
                  id="auth-username"
                  className="mc-input"
                  placeholder="Steve"
                  value={username}
                  onChange={(e) => setUsername(e.target.value)}
                  required
                />
              </label>

              <label className="field">
                <span>Пароль</span>
                <input
                  type="password"
                  id="auth-password"
                  className="mc-input"
                  placeholder="••••••••"
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  required
                />
              </label>

              <label
                id="auth-invite-wrap"
                className={isReg ? "field" : "field hidden"}
              >
                <span>Код приглашения</span>
                <input
                  type="text"
                  id="auth-invite"
                  className="mc-input"
                  placeholder="STELLARIA-START"
                  value={inviteCode}
                  onChange={(e) => setInviteCode(e.target.value)}
                />
              </label>

              <details className="server-details">
                <summary>Адрес сервера</summary>
                <input
                  type="url"
                  id="auth-server-url"
                  className="mc-input"
                  value={serverUrl}
                  onChange={(e) => setServerUrl(e.target.value)}
                />
              </details>

              <div
                id="auth-error"
                className={error ? "error-box" : "error-box hidden"}
              >
                {error ?? ""}
              </div>

              <button
                type="submit"
                id="auth-submit-btn"
                className="mc-btn mc-btn-emerald btn-full"
                disabled={busy}
              >
                {isReg ? "▶ Создать аккаунт Stellaria" : "▶ Войти в Stellaria"}
              </button>
            </form>
          )}
          </div>
        </div>
      </div>
    </div>
  );
}
