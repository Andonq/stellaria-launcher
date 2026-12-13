import { useEffect, useState, type FormEvent } from "react";
import { api } from "../lib/api";
import { PxIcon } from "../components/PxIcon";
import { useLauncherStore } from "../state/useLauncherStore";
import type { AuthMode } from "../types/api";

export function AuthScreen(): React.ReactElement {
  const authenticated = useLauncherStore((s) => s.authenticated);
  const authModalOpen = useLauncherStore((s) => s.authModalOpen);
  const elyLoginBusy = useLauncherStore((s) => s.elyLoginBusy);
  const defaultServerUrl = useLauncherStore(
    (s) => s.snapshot?.server_url || "http://127.0.0.1:8765"
  );
  const setAuthSuccess = useLauncherStore((s) => s.setAuthSuccess);
  const setAuthModalOpen = useLauncherStore((s) => s.setAuthModalOpen);
  const startElyLogin = useLauncherStore((s) => s.startElyLogin);

  const [mode, setMode] = useState<AuthMode>("login");
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [inviteCode, setInviteCode] = useState("");
  const [serverUrl, setServerUrl] = useState(defaultServerUrl);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    setServerUrl(defaultServerUrl);
  }, [defaultServerUrl]);

  const showOverlay = authModalOpen && !authenticated;
  const isReg = mode === "register";

  const handleSubmit = async (e: FormEvent) => {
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
      <div className="lg2-wrap">
        <div className="auth-card lg2-card px-box" style={{ position: "relative" }}>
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
              <p className="meta-text">Ely.by OAuth 2.0 · Сборки друзей · Орбитальный LAN</p>
            </div>
          </div>

          <button
            type="button"
            id="modal-ely-login-btn"
            className="mc-btn mc-btn-emerald btn-full"
            style={{ marginBottom: "12px" }}
            disabled={elyLoginBusy}
            onClick={() => void startElyLogin()}
          >
            <PxIcon name="sparkles" size={16} />
            {elyLoginBusy ? "Ожидание ответа от Ely.by..." : "Войти через Ely.by (OAuth 2.0)"}
          </button>

          <div className="auth-tabs">
            <button
              type="button"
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

          <form id="auth-form" className="stack" onSubmit={handleSubmit}>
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
              {isReg ? "▶ Создать аккаунт" : "▶ Войти в лаунчер"}
            </button>
          </form>
        </div>

        <aside className="lg2-showcase" aria-hidden="true">
          <div className="lg2-glow" />
          <img
            src="/static/assets/promo_wings.png"
            alt=""
            className="lg2-wings-img"
          />
          <img
            src="/static/assets/steve.png"
            alt=""
            className="lg2-hero-img"
            style={{ width: 210, height: 210, opacity: 0 }}
          />
          <div className="lg2-badges">
            <span className="lg2-chip">
              <PxIcon name="rocket" size={14} /> Сборки в 1 клик
            </span>
            <span className="lg2-chip">
              <PxIcon name="sparkles" size={14} /> Объёмные 3D-слои
            </span>
            <span className="lg2-chip">
              <PxIcon name="portal" size={14} /> LAN без VPN
            </span>
          </div>
        </aside>
      </div>
    </div>
  );
}
