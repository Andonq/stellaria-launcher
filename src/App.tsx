import { useEffect, useRef, useState } from "react";
import { CosmicPixelField } from "./components/CosmicPixelField";
import { PxSprite } from "./components/PxIcon";
import { Titlebar } from "./components/Titlebar";
import { Toast } from "./components/Toast";
import { ConsoleModal } from "./modals/ConsoleModal";
import { NewsModal } from "./modals/NewsModal";
import { AuthScreen } from "./screens/AuthScreen";
import { IntroSplash } from "./screens/IntroSplash";
import { LanScreen } from "./screens/LanScreen";
import { LobbyScreen } from "./screens/LobbyScreen";
import { ModpacksScreen } from "./screens/ModpacksScreen";
import { SettingsScreen } from "./screens/SettingsScreen";
import { WardrobeScreen } from "./screens/WardrobeScreen";
import { useLauncherStore } from "./state/useLauncherStore";
import type { LauncherSseEvent } from "./types/api";

export default function App(): React.ReactElement {
  const bootstrapApp = useLauncherStore((s) => s.bootstrapApp);
  const authenticated = useLauncherStore((s) => s.authenticated);
  const closeAllViews = useLauncherStore((s) => s.closeAllViews);
  const handleSseEvent = useLauncherStore((s) => s.handleSseEvent);

  // Стартовая анимация: показываем заставку с падающей звездой.
  const [introDone, setIntroDone] = useState(false);
  const introTimer = useRef(0);

  useEffect(() => {
    // Пре-грев: открываем регистрацию заранее (пока заставка ещё непрозрачная),
    // чтобы космический фон был уже отрисован к началу фейда — без мини-задержки.
    const prewarmTimer = window.setTimeout(() => {
      const st = useLauncherStore.getState();
      if (st.bootstrapped && !st.authenticated) st.openAuthModal("ely", "register");
    }, 1200);
    // Если bootstrap затянулся — открываем ровно в момент начала фейда (2.4с).
    const openTimer = window.setTimeout(() => {
      const st = useLauncherStore.getState();
      if (!st.authenticated) st.openAuthModal("ely", "register");
    }, 2400);
    introTimer.current = window.setTimeout(() => setIntroDone(true), 2850);
    return () => {
      window.clearTimeout(prewarmTimer);
      window.clearTimeout(openTimer);
      window.clearTimeout(introTimer.current);
    };
  }, []);

  useEffect(() => {
    void bootstrapApp();
  }, [bootstrapApp]);

  // После заставки и после выхода из аккаунта: если не авторизован —
  // возвращаемся на экран регистрации (закрыть его до входа нельзя).
  useEffect(() => {
    if (introDone && !authenticated) {
      useLauncherStore.getState().openAuthModal("ely", "register");
    }
  }, [introDone, authenticated]);

  // Keep local launcher heartbeat alive while window is open
  useEffect(() => {
    const id = window.setInterval(() => {
      fetch("/api/launcher-ping").catch(() => {});
    }, 3000);
    return () => window.clearInterval(id);
  }, []);

  // Global Escape key closes views & modals
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") closeAllViews();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [closeAllViews]);

  // Subscribe to Rust backend SSE event stream unconditionally (needed for OAuth callbacks too)
  useEffect(() => {
    const es = new EventSource("/api/events");
    es.onmessage = (ev: MessageEvent<string>) => {
      try {
        const msg = JSON.parse(ev.data) as LauncherSseEvent;
        handleSseEvent(msg);
      } catch {}
    };
    return () => {
      es.close();
    };
  }, [handleSseEvent]);

  return (
    <>
      <PxSprite />
      <CosmicPixelField />
      {!introDone ? <IntroSplash /> : null}
      <Titlebar />
      <AuthScreen />
      <LobbyScreen />
      <WardrobeScreen />
      <ModpacksScreen />
      <LanScreen />
      <SettingsScreen />
      <NewsModal />
      <ConsoleModal />
      <Toast />
    </>
  );
}
