import { useEffect, useState, type FormEvent } from "react";
import { IconX } from "../components/Icons";
import { ApiError, api } from "../lib/api";
import { useLauncherStore } from "../state/useLauncherStore";
import type { AuthMode, AuthProviderTab } from "../types/api";

export function AuthScreen(): React.ReactElement | null {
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
  const loginOffline = useLauncherStore((s) => s.loginOffline);

  const [provider, setProvider] = useState<AuthProviderTab>("ely");
  const [mode, setMode] = useState<AuthMode>("login");

  const [elyLogin, setElyLogin] = useState("");
  const [elyPassword, setElyPassword] = useState("");
  const [elyTotp, setElyTotp] = useState("");
  const [totpNeeded, setTotpNeeded] = useState(false);
  const [registerOpened, setRegisterOpened] = useState(false);

  const [username, setUsername] = useState("");
  const [offlineNick, setOfflineNick] = useState("");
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

  if (!authModalOpen) return null;

  const isReg = mode === "register";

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

  const handleOfflineSubmit = async (e: FormEvent) => {
    e.preventDefault();
    setError(null);
    setBusy(true);
    try {
      await loginOffline(offlineNick);
      setOfflineNick("");
    } catch (err) {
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
    <div
      id="auth-overlay"
      className="modal-backdrop"
      onClick={(e) => {
        if (e.target === e.currentTarget) setAuthModalOpen(false);
      }}
    >
      <div className="modal-card narrow">
        <div className="modal-head">
          <div>
            <h2 className="modal-title">Вход в Stellaria</h2>
            <div className="settings-hint">
              {provider === "ely"
                ? "Авторизация через Ely.by для 3D-скинов"
                : provider === "offline"
                  ? "Офлайн-профиль: только игровой ник"
                  : "Локальный профиль Stellaria и LAN-комнаты"}
            </div>
          </div>
          <button
            id="auth-close-btn"
            type="button"
            className="btn-icon btn-sm"
            aria-label="Закрыть окно входа"
            onClick={() => setAuthModalOpen(false)}
          >
            <IconX size={14} />
          </button>
        </div>

        <div className="segmented-3">
          <button
            id="provider-tab-ely"
            type="button"
            className={`seg-btn ${provider === "ely" ? "active" : ""}`}
            onClick={() => {
              setProvider("ely");
              setError(null);
            }}
          >
            Ely.by
          </button>
          <button
            id="provider-tab-offline"
            type="button"
            className={`seg-btn ${provider === "offline" ? "active" : ""}`}
            onClick={() => {
              setProvider("offline");
              setError(null);
            }}
          >
            Офлайн
          </button>
          <button
            id="provider-tab-stellaria"
            type="button"
            className={`seg-btn ${provider === "stellaria" ? "active" : ""}`}
            onClick={() => {
              setProvider("stellaria");
              setError(null);
            }}
          >
            Stellaria
          </button>
        </div>

        <div className="segmented-2">
          <button
            id="auth-tab-login"
            type="button"
            className={`seg-btn ${mode === "login" ? "active" : ""}`}
            onClick={() => {
              setMode("login");
              setError(null);
            }}
          >
            Вход
          </button>
          <button
            id="auth-tab-register"
            type="button"
            className={`seg-btn ${mode === "register" ? "active" : ""}`}
            onClick={() => {
              setMode("register");
              setError(null);
            }}
          >
            Регистрация
          </button>
        </div>

        {provider === "ely" ? (
          mode === "login" ? (
            <div style={{ display: "flex", flexDirection: "column", gap: 10 }}>
              {elyConfigured ? (
                <button
                  id="modal-ely-oauth-btn"
                  type="button"
                  className="btn-secondary"
                  disabled={elyLoginBusy}
                  onClick={() => void startElyLogin()}
                >
                  {elyLoginBusy ? "Ожидание браузера..." : "Войти через браузер (OAuth)"}
                </button>
              ) : null}

              <form
                id="ely-auth-form"
                onSubmit={handleElySubmit}
                style={{ display: "flex", flexDirection: "column", gap: 10 }}
              >
                <label style={{ display: "flex", flexDirection: "column", gap: 5 }}>
                  <span className="settings-hint">E-mail или ник Ely.by</span>
                  <input
                    id="ely-login-input"
                    type="text"
                    className="field-input"
                    placeholder="player@mail.ru"
                    value={elyLogin}
                    onChange={(e) => setElyLogin(e.target.value)}
                    required
                  />
                </label>

                <label style={{ display: "flex", flexDirection: "column", gap: 5 }}>
                  <div style={{ display: "flex", justifyContent: "space-between" }}>
                    <span className="settings-hint">Пароль Ely.by</span>
                    <button
                      type="button"
                      className="btn-ghost"
                      style={{ height: "auto", padding: 0, fontSize: 11.5 }}
                      onClick={() => void openElyBrowser("forgot")}
                    >
                      Забыли пароль?
                    </button>
                  </div>
                  <input
                    id="ely-password-input"
                    type="password"
                    className="field-input"
                    placeholder="••••••••"
                    value={elyPassword}
                    onChange={(e) => setElyPassword(e.target.value)}
                    required
                  />
                </label>

                {totpNeeded ? (
                  <label style={{ display: "flex", flexDirection: "column", gap: 5 }}>
                    <span className="settings-hint">Код 2FA</span>
                    <input
                      id="ely-totp-input"
                      type="text"
                      className="field-input"
                      placeholder="123456"
                      value={elyTotp}
                      onChange={(e) => setElyTotp(e.target.value)}
                      autoFocus
                      required
                    />
                  </label>
                ) : (
                  <button
                    id="ely-toggle-2fa-btn"
                    type="button"
                    className="btn-ghost btn-sm"
                    style={{ alignSelf: "flex-start", paddingLeft: 0 }}
                    onClick={() => setTotpNeeded(true)}
                  >
                    Включена 2FA?
                  </button>
                )}

                {error ? <div id="ely-auth-error" className="error-banner">{error}</div> : null}

                <button
                  id="ely-submit-btn"
                  type="submit"
                  className="btn-primary"
                  disabled={busy || elyLoginBusy}
                >
                  {busy ? "Подключение..." : "Войти через Ely.by"}
                </button>
              </form>
            </div>
          ) : (
            <div id="ely-register-panel" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
              <div className="settings-hint" style={{ lineHeight: 1.55 }}>
                Регистрация проходит на сайте <code className="mono">account.ely.by/register</code>.
                После создания аккаунта вернитесь и войдите по логину и паролю.
              </div>
              {registerOpened ? (
                <div className="settings-hint" style={{ color: "#4ade80" }}>
                  Страница регистрации открыта в браузере.
                </div>
              ) : null}
              <button
                id="ely-open-register-btn"
                type="button"
                className="btn-primary"
                onClick={() => {
                  setRegisterOpened(true);
                  void openElyBrowser("register");
                }}
              >
                Открыть регистрацию Ely.by
              </button>
              <button
                id="ely-after-register-login-btn"
                type="button"
                className="btn-secondary"
                onClick={() => {
                  setMode("login");
                  setError(null);
                }}
              >
                Перейти ко входу
              </button>
            </div>
          )
        ) : provider === "offline" ? (
          <form
            id="offline-auth-form"
            onSubmit={handleOfflineSubmit}
            style={{ display: "flex", flexDirection: "column", gap: 10 }}
          >
            <label style={{ display: "flex", flexDirection: "column", gap: 5 }}>
              <span className="settings-hint">Игровой ник</span>
              <input
                id="offline-nick-input"
                type="text"
                className="field-input"
                placeholder="Steve"
                value={offlineNick}
                onChange={(e) => setOfflineNick(e.target.value)}
                required
              />
            </label>

            {error ? (
              <div id="offline-auth-error" className="error-banner">
                {error}
              </div>
            ) : null}

            <button
              id="offline-submit-btn"
              type="submit"
              className="btn-primary"
              disabled={busy}
            >
              {busy ? "Создание профиля..." : "Играть офлайн"}
            </button>
          </form>
        ) : (
          <form
            id="auth-form"
            onSubmit={handleStellariaSubmit}
            style={{ display: "flex", flexDirection: "column", gap: 10 }}
          >
            <label style={{ display: "flex", flexDirection: "column", gap: 5 }}>
              <span className="settings-hint">Игровой ник</span>
              <input
                id="auth-username"
                type="text"
                className="field-input"
                placeholder="Steve"
                value={username}
                onChange={(e) => setUsername(e.target.value)}
                required
              />
            </label>

            <label style={{ display: "flex", flexDirection: "column", gap: 5 }}>
              <span className="settings-hint">Пароль</span>
              <input
                id="auth-password"
                type="password"
                className="field-input"
                placeholder="••••••••"
                value={password}
                onChange={(e) => setPassword(e.target.value)}
                required
              />
            </label>

            {isReg ? (
              <label style={{ display: "flex", flexDirection: "column", gap: 5 }}>
                <span className="settings-hint">Код приглашения</span>
                <input
                  id="auth-invite"
                  type="text"
                  className="field-input"
                  placeholder="STELLARIA-START"
                  value={inviteCode}
                  onChange={(e) => setInviteCode(e.target.value)}
                />
              </label>
            ) : null}

            <label style={{ display: "flex", flexDirection: "column", gap: 5 }}>
              <span className="settings-hint">URL сервера</span>
              <input
                id="auth-server-url"
                type="url"
                className="field-input mono"
                value={serverUrl}
                onChange={(e) => setServerUrl(e.target.value)}
              />
            </label>

            {error ? <div id="auth-error" className="error-banner">{error}</div> : null}

            <button
              id="auth-submit-btn"
              type="submit"
              className="btn-primary"
              disabled={busy}
            >
              {isReg ? "Создать аккаунт" : "Войти"}
            </button>
          </form>
        )}
      </div>
    </div>
  );
}
