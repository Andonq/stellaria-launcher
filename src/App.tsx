import { useEffect } from "react";
import { CosmicPixelField } from "./components/CosmicPixelField";
import { PxSprite } from "./components/PxIcon";
import { Titlebar } from "./components/Titlebar";
import { Toast } from "./components/Toast";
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

export default function App(): React.ReactElement {
  const authenticated = useLauncherStore((s) => s.authenticated);
  const bootstrapApp = useLauncherStore((s) => s.bootstrapApp);
  const closeAllViews = useLauncherStore((s) => s.closeAllViews);
  const handleSseEvent = useLauncherStore((s) => s.handleSseEvent);

  useEffect(() => {
    void bootstrapApp();
  }, [bootstrapApp]);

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

  // Subscribe to Rust/Python backend SSE event stream while authenticated
  useEffect(() => {
    if (!authenticated) return;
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
  }, [authenticated, handleSseEvent]);

  return (
    <>
      <PxSprite />
      <CosmicPixelField />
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
