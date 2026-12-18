import { useEffect, useRef, useState } from "react";
import { AppShell } from "./components/AppShell";
import { CosmicPixelField } from "./components/CosmicPixelField";
import { PxSprite } from "./components/PxIcon";
import { Snowfall } from "./components/Snowfall";
import { SplashScreen } from "./components/SplashScreen";
import { Toast } from "./components/Toast";
import { resolveWinterActive } from "./lib/winter";
import { ConsoleModal } from "./modals/ConsoleModal";
import { NewsModal } from "./modals/NewsModal";
import { AuthScreen } from "./screens/AuthScreen";
import { LanScreen } from "./screens/LanScreen";
import { LobbyScreen } from "./screens/LobbyScreen";
import { ModpacksScreen } from "./screens/ModpacksScreen";
import { SettingsScreen } from "./screens/SettingsScreen";
import { WardrobeScreen } from "./screens/WardrobeScreen";
import { useLauncherStore } from "./state/useLauncherStore";
import type { LauncherSseEvent } from "./types/api";

function shouldSkipIntro(): boolean {
  try {
    return new URLSearchParams(window.location.search).get("skipIntro") === "1";
  } catch {
    return false;
  }
}

export default function App(): React.ReactElement {
  const bootstrapApp = useLauncherStore((s) => s.bootstrapApp);
  const bootstrapped = useLauncherStore((s) => s.bootstrapped);
  const backendReachable = useLauncherStore((s) => s.backendReachable);
  const authenticated = useLauncherStore((s) => s.authenticated);
  const closeAllViews = useLauncherStore((s) => s.closeAllViews);
  const handleSseEvent = useLauncherStore((s) => s.handleSseEvent);
  const winterThemeMode = useLauncherStore((s) => s.winterThemeMode);
  const snowfallEnabled = useLauncherStore((s) => s.snowfallEnabled);

  const winterActive = resolveWinterActive(winterThemeMode);

  // Зимняя тема — класс на <html>; выключен → мгновенный откат к стандарту.
  useEffect(() => {
    document.documentElement.classList.toggle("theme-winter", winterActive);
    return () => document.documentElement.classList.remove("theme-winter");
  }, [winterActive]);

  const [introDone, setIntroDone] = useState<boolean>(() => shouldSkipIntro());
  const autoOpenedAuthRef = useRef(false);

  useEffect(() => {
    if (introDone) return;
    const prewarmTimer = window.setTimeout(() => {
      const st = useLauncherStore.getState();
      if (st.bootstrapped && st.backendReachable && !st.authenticated && !autoOpenedAuthRef.current) {
        autoOpenedAuthRef.current = true;
        st.openAuthModal("ely", "register");
      }
    }, 1200);
    const openTimer = window.setTimeout(() => {
      const st = useLauncherStore.getState();
      if (st.bootstrapped && st.backendReachable && !st.authenticated && !autoOpenedAuthRef.current) {
        autoOpenedAuthRef.current = true;
        st.openAuthModal("ely", "register");
      }
    }, 2400);
    return () => {
      window.clearTimeout(prewarmTimer);
      window.clearTimeout(openTimer);
    };
  }, [introDone]);

  useEffect(() => {
    void bootstrapApp();
  }, [bootstrapApp]);

  useEffect(() => {
    if (
      introDone &&
      bootstrapped &&
      backendReachable &&
      !authenticated &&
      !autoOpenedAuthRef.current
    ) {
      autoOpenedAuthRef.current = true;
      useLauncherStore.getState().openAuthModal("ely", "register");
    }
  }, [introDone, bootstrapped, backendReachable, authenticated]);

  // Keep local launcher heartbeat alive while window is open (only when backend is reachable)
  useEffect(() => {
    if (!bootstrapped || !backendReachable) return;
    const id = window.setInterval(() => {
      fetch("/api/launcher-ping").catch(() => {});
    }, 3000);
    return () => window.clearInterval(id);
  }, [bootstrapped, backendReachable]);

  // Global Escape key closes views & modals
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") closeAllViews();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [closeAllViews]);

  // Subscribe to Rust backend SSE event stream unconditionally when backend is reachable
  useEffect(() => {
    if (!bootstrapped || !backendReachable) return;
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
  }, [bootstrapped, backendReachable, handleSseEvent]);

  return (
    <>
      <PxSprite />
      <CosmicPixelField />
      {winterActive && snowfallEnabled ? <Snowfall /> : null}
      {/* Снег на splash-экране: поверх полноэкранного оверлея */}
      {!introDone && winterActive && snowfallEnabled ? (
        <Snowfall variant="splash" />
      ) : null}
      {!introDone ? <SplashScreen onDone={() => setIntroDone(true)} /> : null}
      <AppShell introDone={introDone}>
        <LobbyScreen introDone={introDone} />
        <WardrobeScreen />
        <ModpacksScreen />
        <LanScreen />
        <SettingsScreen />
      </AppShell>
      <AuthScreen />
      <NewsModal />
      <ConsoleModal />
      <Toast />
    </>
  );
}
