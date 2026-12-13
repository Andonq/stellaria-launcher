import { create } from "zustand";
import { api } from "../lib/api";
import type {
  ActiveView,
  AuthSession,
  CapePreset,
  CharacterPose,
  GuestRoomState,
  HostRoomState,
  LanRoom,
  LauncherSnapshot,
  LauncherSseEvent,
  ModpackDetails,
  ModpackSummary,
  ModpacksMode,
  NewsItem,
  NicknameLookupResult,
  PendingPreview,
  SkinCategory,
  SkinModel,
  SkinPreset,
  SystemInfo,
  UserProfile,
  WardrobeTab,
} from "../types/api";

const POSE_ORDER: CharacterPose[] = ["idle", "hero", "walk", "wave"];

export const POSE_LABELS: Record<CharacterPose, string> = {
  idle: "✦ Покой",
  hero: "✦ Танец",
  walk: "✦ Ходьба",
  wave: "✦ Привет",
};

interface LauncherStoreState {
  bootstrapped: boolean;
  authenticated: boolean;
  activeView: ActiveView;
  activeTileId: string;
  modpacksMode: ModpacksMode;
  wardrobeTab: WardrobeTab;
  skinCategory: SkinCategory;

  consoleOpen: boolean;
  newsModalItem: NewsItem | null;
  toastMessage: string | null;

  snapshot: LauncherSnapshot | null;
  modpacks: ModpackSummary[];
  selectedPackId: string;
  inspectedPackId: string;
  inspectedDetails: ModpackDetails | null;
  detailsLoading: boolean;
  detailsError: string | null;

  rooms: LanRoom[];
  news: NewsItem[];
  catalogSkins: SkinPreset[];
  catalogCapes: CapePreset[];
  pendingPreview: PendingPreview | null;
  previewSkinUrl: string | null;
  previewCapeUrl: string | null;
  previewSlim: boolean | null;
  wardrobeYaw: number;
  lobbyYaw: number;
  pose: CharacterPose;

  nickLookupResult: NicknameLookupResult | null;
  systemInfo: SystemInfo | null;
  serverStatusText: string;
  skinSeen: boolean;

  showToast: (msg: string) => void;
  setActiveView: (view: ActiveView, tileId?: string) => void;
  closeAllViews: () => void;
  setConsoleOpen: (open: boolean) => void;
  openNewsModal: (item: NewsItem) => void;
  closeNewsModal: () => void;

  setModpacksMode: (mode: ModpacksMode) => void;
  setWardrobeTab: (tab: WardrobeTab) => void;
  setSkinCategory: (cat: SkinCategory) => void;

  setPose: (pose: CharacterPose) => void;
  cyclePose: () => void;
  toggleWardrobeBack: () => void;

  bootstrapApp: () => Promise<void>;
  logout: () => Promise<void>;
  setAuthSuccess: () => Promise<void>;

  loadModpacks: () => Promise<void>;
  selectPack: (packId: string) => void;
  inspectModpack: (packId: string) => Promise<void>;
  playPack: (packId: string, quickJoinAddress?: string) => Promise<void>;
  syncPack: (packId: string) => Promise<void>;
  stopGame: () => Promise<void>;
  openPackFolder: (slug: string) => Promise<void>;
  clearConsoleLogs: () => void;

  ensureCatalogLoaded: () => Promise<void>;
  previewCatalogSkin: (presetId: string) => void;
  applyCatalogSkin: (presetId: string) => Promise<void>;
  previewCatalogCape: (capeId: string) => void;
  applyCatalogCape: (capeId: string) => Promise<void>;
  previewBase64Skin: (res: NicknameLookupResult) => void;
  applyBase64Skin: (res: NicknameLookupResult) => Promise<void>;
  applyPendingPreview: () => Promise<void>;
  cancelPendingPreview: () => void;
  uploadSkinFile: (file: File, model: SkinModel) => Promise<void>;
  uploadCapeFile: (file: File) => Promise<void>;
  resetSkin: () => Promise<void>;
  removeCape: () => Promise<void>;
  setSkinModelLocal: (model: SkinModel) => void;
  setNickLookupResult: (res: NicknameLookupResult | null) => void;

  loadRooms: () => Promise<void>;
  startHosting: (opts: { name: string; port: number; packId: string }) => Promise<void>;
  stopHosting: () => Promise<void>;
  joinRoom: (room: LanRoom) => Promise<void>;
  leaveRoom: () => Promise<void>;

  loadNews: () => Promise<void>;
  refreshSystemInfo: () => Promise<void>;
  saveSettings: (payload: {
    ram_mb: number;
    server_url: string;
    auto_lan_share: boolean;
    lan_broadcast: boolean;
    jvm_args: string;
    java_override: string;
  }) => Promise<void>;
  testServer: (serverUrl: string) => Promise<void>;
  openDataDir: () => Promise<void>;

  markSkinSeen: () => void;
  handleSseEvent: (ev: LauncherSseEvent) => void;
}

let toastTimer = 0;

function readSelectedPackId(): string {
  try {
    return localStorage.getItem("stellaria_selected_pack") || "";
  } catch {
    return "";
  }
}

function readSkinSeen(): boolean {
  try {
    return localStorage.getItem("stellaria_skin_seen") === "1";
  } catch {
    return false;
  }
}

export function getSelectedPackFromState(state: {
  modpacks: ModpackSummary[];
  selectedPackId: string;
}): ModpackSummary | null {
  if (!state.modpacks.length) return null;
  return (
    state.modpacks.find((p) => p.id === state.selectedPackId) ||
    state.modpacks[0] ||
    null
  );
}

export const useLauncherStore = create<LauncherStoreState>((set, get) => ({
  bootstrapped: false,
  authenticated: false,
  activeView: "lobby",
  activeTileId: "tile-modpacks",
  modpacksMode: "library",
  wardrobeTab: "skins",
  skinCategory: "all",

  consoleOpen: false,
  newsModalItem: null,
  toastMessage: null,

  snapshot: null,
  modpacks: [],
  selectedPackId: readSelectedPackId(),
  inspectedPackId: "",
  inspectedDetails: null,
  detailsLoading: false,
  detailsError: null,

  rooms: [],
  news: [],
  catalogSkins: [],
  catalogCapes: [],
  pendingPreview: null,
  previewSkinUrl: null,
  previewCapeUrl: null,
  previewSlim: null,
  wardrobeYaw: -0.38,
  lobbyYaw: -0.44,
  pose: "idle",

  nickLookupResult: null,
  systemInfo: null,
  serverStatusText: "Аккаунт Stellaria",
  skinSeen: readSkinSeen(),

  showToast: (msg: string) => {
    set({ toastMessage: msg });
    window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => {
      set({ toastMessage: null });
    }, 3200);
  },

  setActiveView: (view, tileId) => {
    set({
      activeView: view,
      activeTileId: tileId ?? (view === "lobby" ? "tile-modpacks" : get().activeTileId),
      consoleOpen: false,
      newsModalItem: null,
    });
  },

  closeAllViews: () => {
    set({
      activeView: "lobby",
      activeTileId: "tile-modpacks",
      consoleOpen: false,
      newsModalItem: null,
    });
  },

  setConsoleOpen: (open) => {
    set({ consoleOpen: open });
  },

  openNewsModal: (item) => {
    set({ newsModalItem: item });
  },

  closeNewsModal: () => {
    set({ newsModalItem: null });
  },

  setModpacksMode: (mode) => {
    set({ modpacksMode: mode });
  },

  setWardrobeTab: (tab) => {
    set({ wardrobeTab: tab });
  },

  setSkinCategory: (cat) => {
    set({ skinCategory: cat });
  },

  setPose: (pose) => {
    const yawPatch =
      pose === "idle"
        ? { lobbyYaw: -0.44, wardrobeYaw: -0.38 }
        : pose === "hero"
          ? { lobbyYaw: 0.46, wardrobeYaw: 0.46 }
          : pose === "walk"
            ? { lobbyYaw: -0.38, wardrobeYaw: -0.38 }
            : { lobbyYaw: -0.32, wardrobeYaw: -0.32 };
    set({ pose, ...yawPatch });
  },

  cyclePose: () => {
    const cur = get().pose;
    const idx = (POSE_ORDER.indexOf(cur) + 1) % POSE_ORDER.length;
    const next = POSE_ORDER[idx] ?? "idle";
    get().setPose(next);
  },

  toggleWardrobeBack: () => {
    const cur = Math.abs(get().wardrobeYaw);
    set({ wardrobeYaw: cur > 1.6 ? -0.38 : Math.PI - 0.35 });
  },

  markSkinSeen: () => {
    try {
      localStorage.setItem("stellaria_skin_seen", "1");
    } catch {}
    set({ skinSeen: true });
  },

  bootstrapApp: async () => {
    const snap = await api<LauncherSnapshot>("/api/state");
    if (!snap.auth || !snap.auth.access_token || !snap.auth.user) {
      set({
        snapshot: snap,
        authenticated: false,
        bootstrapped: true,
      });
      return;
    }

    try {
      const me = await api<{ user: UserProfile }>("/api/auth/me");
      snap.auth.user = me.user;
    } catch {
      set({
        snapshot: snap,
        authenticated: false,
        bootstrapped: true,
      });
      return;
    }

    set({
      snapshot: snap,
      authenticated: true,
      bootstrapped: true,
    });

    await Promise.all([get().loadModpacks(), get().loadRooms(), get().loadNews()]);
  },

  setAuthSuccess: async () => {
    await get().bootstrapApp();
  },

  logout: async () => {
    await api("/api/auth/logout", { method: "POST" });
    set({
      authenticated: false,
      activeView: "lobby",
      consoleOpen: false,
      newsModalItem: null,
    });
  },

  loadModpacks: async () => {
    try {
      const data = await api<{ modpacks: ModpackSummary[] }>("/api/modpacks");
      const packs = data.modpacks || [];
      let selId = get().selectedPackId;
      if (!packs.some((p) => p.id === selId)) {
        selId = packs[0]?.id || "";
      }
      set({
        modpacks: packs,
        selectedPackId: selId,
        serverStatusText: "Аккаунт Stellaria",
      });
    } catch {
      set({ serverStatusText: "Сервер оффлайн" });
    }
  },

  selectPack: (packId) => {
    try {
      localStorage.setItem("stellaria_selected_pack", packId);
    } catch {}
    set({ selectedPackId: packId });
  },

  inspectModpack: async (packId) => {
    set({
      inspectedPackId: packId,
      detailsLoading: true,
      detailsError: null,
    });
    try {
      const details = await api<ModpackDetails>(
        `/api/modpacks/${packId}/details`
      );
      if (get().inspectedPackId === packId) {
        set({
          inspectedDetails: details,
          detailsLoading: false,
        });
      }
    } catch (err) {
      set({
        detailsLoading: false,
        detailsError: err instanceof Error ? err.message : String(err),
      });
    }
  },

  playPack: async (packId, quickJoinAddress = "") => {
    get().selectPack(packId);
    get().closeAllViews();
    try {
      await api(`/api/modpacks/${packId}/play`, {
        method: "POST",
        json: { quick_join_address: quickJoinAddress },
      });
      get().showToast("Запуск игры начат");
      void get().loadModpacks();
    } catch (err) {
      get().showToast(
        `Ошибка: ${err instanceof Error ? err.message : String(err)}`
      );
    }
  },

  syncPack: async (packId) => {
    try {
      const res = await api<{ downloaded_count: number }>(
        `/api/modpacks/${packId}/sync`,
        { method: "POST" }
      );
      get().showToast(`Синхронизировано! Обновлено файлов: ${res.downloaded_count}`);
      await get().loadModpacks();
      if (get().inspectedPackId === packId && get().activeView === "modpacks") {
        void get().inspectModpack(packId);
      }
    } catch (err) {
      get().showToast(
        `Ошибка синхронизации: ${err instanceof Error ? err.message : String(err)}`
      );
    }
  },

  stopGame: async () => {
    await api("/api/game/stop", { method: "POST" });
    get().showToast("Остановка игры...");
  },

  openPackFolder: async (slug) => {
    await api(`/api/modpacks/${encodeURIComponent(slug)}/open-folder`, {
      method: "POST",
    });
  },

  clearConsoleLogs: () => {
    const snap = get().snapshot;
    if (!snap) return;
    set({ snapshot: { ...snap, logs: [] } });
  },

  ensureCatalogLoaded: async () => {
    if (!get().catalogSkins.length) {
      const res = await api<{ skins: SkinPreset[] }>("/api/catalog/skins");
      set({ catalogSkins: res.skins || [] });
    }
    if (!get().catalogCapes.length) {
      const res = await api<{ capes: CapePreset[] }>("/api/catalog/capes");
      set({ catalogCapes: res.capes || [] });
    }
  },

  previewCatalogSkin: (presetId) => {
    const s = get().catalogSkins.find((x) => x.id === presetId);
    if (!s) return;
    set({
      previewSkinUrl: s.preview_url,
      previewSlim: s.model === "slim",
      wardrobeYaw: -0.38,
      pendingPreview: {
        type: "preset-skin",
        id: presetId,
        model: s.model,
        label: s.name,
      },
    });
  },

  applyCatalogSkin: async (presetId) => {
    try {
      const res = await api<{ user: UserProfile }>("/api/skins/apply-preset", {
        method: "POST",
        json: { preset_id: presetId },
      });
      const snap = get().snapshot;
      if (snap) {
        set({
          snapshot: { ...snap, auth: { ...snap.auth, user: res.user } },
          pendingPreview: null,
          previewSkinUrl: null,
          previewCapeUrl: null,
          previewSlim: null,
        });
      }
      get().showToast("Скин установлен!");
    } catch (err) {
      get().showToast(
        `Ошибка: ${err instanceof Error ? err.message : String(err)}`
      );
    }
  },

  previewCatalogCape: (capeId) => {
    const c = get().catalogCapes.find((x) => x.id === capeId);
    if (!c) return;
    set({
      previewCapeUrl: c.preview_url,
      wardrobeYaw: Math.PI - 0.35,
      pendingPreview: {
        type: "preset-cape",
        id: capeId,
        label: c.name,
      },
    });
  },

  applyCatalogCape: async (capeId) => {
    try {
      const res = await api<{ user: UserProfile }>("/api/capes/apply-preset", {
        method: "POST",
        json: { cape_id: capeId },
      });
      const snap = get().snapshot;
      if (snap) {
        set({
          snapshot: { ...snap, auth: { ...snap.auth, user: res.user } },
          pendingPreview: null,
          previewSkinUrl: null,
          previewCapeUrl: null,
          previewSlim: null,
        });
      }
      get().showToast("Плащ установлен!");
    } catch (err) {
      get().showToast(
        `Ошибка: ${err instanceof Error ? err.message : String(err)}`
      );
    }
  },

  previewBase64Skin: (d) => {
    set({
      previewSkinUrl: `data:image/png;base64,${d.skin_b64}`,
      previewCapeUrl: d.cape_b64
        ? `data:image/png;base64,${d.cape_b64}`
        : null,
      previewSlim: d.model === "slim",
      wardrobeYaw: -0.38,
      pendingPreview: {
        type: "base64-skin",
        label: d.username,
      },
    });
  },

  applyBase64Skin: async (d) => {
    try {
      const res = await api<{ user: UserProfile }>("/api/skins/apply-base64", {
        method: "POST",
        json: {
          skin_b64: d.skin_b64,
          model: d.model,
          cape_b64: d.cape_b64 || "",
        },
      });
      const snap = get().snapshot;
      if (snap) {
        set({
          snapshot: { ...snap, auth: { ...snap.auth, user: res.user } },
          pendingPreview: null,
          previewSkinUrl: null,
          previewCapeUrl: null,
          previewSlim: null,
        });
      }
      get().showToast(`Скин ${d.username} установлен!`);
    } catch (err) {
      get().showToast(
        `Ошибка: ${err instanceof Error ? err.message : String(err)}`
      );
    }
  },

  applyPendingPreview: async () => {
    const p = get().pendingPreview;
    if (!p) return;
    if (p.type === "preset-skin" && p.id) {
      await get().applyCatalogSkin(p.id);
    } else if (p.type === "preset-cape" && p.id) {
      await get().applyCatalogCape(p.id);
    } else if (p.type === "base64-skin" && get().nickLookupResult) {
      await get().applyBase64Skin(get().nickLookupResult!);
    }
  },

  cancelPendingPreview: () => {
    set({
      pendingPreview: null,
      previewSkinUrl: null,
      previewCapeUrl: null,
      previewSlim: null,
    });
  },

  uploadSkinFile: async (file, model) => {
    const fd = new FormData();
    fd.append("file", file);
    fd.append("model", model);
    try {
      const res = await api<{ user: UserProfile }>("/api/skins/upload", {
        method: "POST",
        body: fd,
      });
      const snap = get().snapshot;
      if (snap) {
        set({
          snapshot: { ...snap, auth: { ...snap.auth, user: res.user } },
          pendingPreview: null,
          previewSkinUrl: null,
          previewCapeUrl: null,
          previewSlim: null,
        });
      }
      get().showToast("Скин загружен и применён!");
    } catch (err) {
      get().showToast(
        `Ошибка: ${err instanceof Error ? err.message : String(err)}`
      );
    }
  },

  uploadCapeFile: async (file) => {
    const fd = new FormData();
    fd.append("file", file);
    try {
      const res = await api<{ user: UserProfile }>("/api/capes/upload", {
        method: "POST",
        body: fd,
      });
      const snap = get().snapshot;
      if (snap) {
        set({
          snapshot: { ...snap, auth: { ...snap.auth, user: res.user } },
          pendingPreview: null,
          previewSkinUrl: null,
          previewCapeUrl: null,
          previewSlim: null,
        });
      }
      get().showToast("Плащ установлен!");
    } catch (err) {
      get().showToast(
        `Ошибка: ${err instanceof Error ? err.message : String(err)}`
      );
    }
  },

  resetSkin: async () => {
    const res = await api<{ user: UserProfile }>("/api/skins", {
      method: "DELETE",
    });
    const snap = get().snapshot;
    if (snap) {
      set({
        snapshot: { ...snap, auth: { ...snap.auth, user: res.user } },
        pendingPreview: null,
        previewSkinUrl: null,
        previewCapeUrl: null,
        previewSlim: null,
      });
    }
    get().showToast("Скин сброшен к стандартному Стиву");
  },

  removeCape: async () => {
    const res = await api<{ user: UserProfile }>("/api/capes", {
      method: "DELETE",
    });
    const snap = get().snapshot;
    if (snap) {
      set({
        snapshot: { ...snap, auth: { ...snap.auth, user: res.user } },
        pendingPreview: null,
        previewSkinUrl: null,
        previewCapeUrl: null,
        previewSlim: null,
      });
    }
    get().showToast("Плащ убран");
  },

  setSkinModelLocal: (model) => {
    const snap = get().snapshot;
    if (!snap?.auth?.user) return;
    set({
      snapshot: {
        ...snap,
        auth: {
          ...snap.auth,
          user: { ...snap.auth.user, skin_model: model },
        },
      },
    });
  },

  setNickLookupResult: (res) => {
    set({ nickLookupResult: res });
  },

  loadRooms: async () => {
    try {
      const data = await api<{ rooms: LanRoom[] }>("/api/rooms");
      set({ rooms: data.rooms || [] });
    } catch {
      set({ rooms: [] });
    }
  },

  startHosting: async ({ name, port, packId }) => {
    const pack =
      get().modpacks.find((p) => p.id === packId) ||
      getSelectedPackFromState(get());
    const finalName =
      name.trim() || `Мир ${get().snapshot?.auth?.user?.username || "Игрока"}`;
    try {
      const res = await api<{ room: HostRoomState }>("/api/lan/host/start", {
        method: "POST",
        json: {
          name: finalName,
          port,
          modpack_id: pack ? pack.id : "",
          modpack_name: pack ? pack.name : "Сборка",
          mc_version: pack ? pack.mc_version : "",
        },
      });
      const snap = get().snapshot;
      if (snap) {
        set({ snapshot: { ...snap, host_room: res.room } });
      }
      get().showToast("Мир открыт для друзей!");
      void get().loadRooms();
    } catch (err) {
      get().showToast(
        `Ошибка: ${err instanceof Error ? err.message : String(err)}`
      );
    }
  },

  stopHosting: async () => {
    await api("/api/lan/host/stop", { method: "POST" });
    const snap = get().snapshot;
    if (snap) {
      set({ snapshot: { ...snap, host_room: null } });
    }
    get().showToast("Доступ закрыт");
    void get().loadRooms();
  },

  joinRoom: async (room) => {
    try {
      const res = await api<GuestRoomState>("/api/lan/join", {
        method: "POST",
        json: {
          room_id: room.room_id,
          name: room.name,
          host_username: room.host_username,
          modpack_id: room.modpack_id || "",
        },
      });
      const snap = get().snapshot;
      if (snap) {
        set({ snapshot: { ...snap, guest_room: res } });
      }
      get().showToast(`Туннель готов: ${res.address}`);
    } catch (err) {
      get().showToast(
        `Ошибка подключения: ${err instanceof Error ? err.message : String(err)}`
      );
    }
  },

  leaveRoom: async () => {
    await api("/api/lan/leave", { method: "POST" });
    const snap = get().snapshot;
    if (snap) {
      set({ snapshot: { ...snap, guest_room: null } });
    }
    get().showToast("Отключено от мира");
  },

  loadNews: async () => {
    try {
      const res = await api<{ news: NewsItem[] }>("/api/news");
      set({ news: res.news || [] });
    } catch {
      set({ news: [] });
    }
  },

  refreshSystemInfo: async () => {
    try {
      const info = await api<SystemInfo>("/api/system-info");
      set({ systemInfo: info });
    } catch {}
  },

  saveSettings: async (payload) => {
    const snap = await api<LauncherSnapshot>("/api/settings", {
      method: "PUT",
      json: payload,
    });
    set({ snapshot: snap });
    get().closeAllViews();
    get().showToast("Настройки сохранены");
  },

  testServer: async (serverUrl) => {
    try {
      const res = await api<{ server_name?: string }>("/api/settings/test-server", {
        method: "POST",
        json: { server_url: serverUrl },
      });
      get().showToast(`Сервер «${res.server_name || "Stellaria"}» доступен`);
      void get().refreshSystemInfo();
    } catch (err) {
      get().showToast(err instanceof Error ? err.message : String(err));
    }
  },

  openDataDir: async () => {
    await api("/api/settings/open-data-dir", { method: "POST" });
  },

  handleSseEvent: (msg) => {
    const snap = get().snapshot;
    if (!snap) return;

    if (msg.type === "progress") {
      set({
        snapshot: {
          ...snap,
          progress: {
            message: msg.data.message,
            percent: msg.data.percent,
          },
        },
      });
    } else if (msg.type === "log") {
      set({
        snapshot: {
          ...snap,
          logs: [...(snap.logs || []), msg.data.line],
        },
      });
    } else if (msg.type === "game_state") {
      set({
        snapshot: { ...snap, game_running: !!msg.data.running },
      });
    } else if (msg.type === "lan_port_detected") {
      set({
        snapshot: { ...snap, detected_lan_port: msg.data.port },
      });
      get().showToast(`Обнаружен локальный мир на порту ${msg.data.port}`);
    } else if (msg.type === "lan_state") {
      set({
        snapshot: { ...snap, ...msg.data },
      });
    } else if (msg.type === "auth") {
      set({
        snapshot: { ...snap, auth: msg.data as AuthSession },
      });
    }
  },
}));
