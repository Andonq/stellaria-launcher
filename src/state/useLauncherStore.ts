import { create } from "zustand";
import { api } from "../lib/api";
import {
  readSnowfallEnabled,
  readWinterThemeMode,
  resolveWinterActive,
  writeSnowfallEnabled,
  writeWinterThemeMode,
  type WinterThemeMode,
} from "../lib/winter";
import type {
  ActiveView,
  AuthMode,
  AuthProviderTab,
  AuthSession,
  CharacterPose,
  ElyBrowserTarget,
  ElyDirectLoginResponse,
  ElyOAuthStartResponse,
  ElyTextures,
  GuestRoomState,
  HostRoomState,
  LanRoom,
  LauncherSnapshot,
  LauncherSseEvent,
  ModpackDetails,
  ModpackSummary,
  ModpacksMode,
  NewsItem,
  SystemInfo,
  UserProfile,
} from "../types/api";

const HOME_POSE_ORDER: CharacterPose[] = ["idle", "walk", "run", "fly"];

export const HOME_POSE_LABELS: Record<CharacterPose, string> = {
  idle: "Стойка",
  walk: "Ходьба",
  run: "Бег",
  fly: "Полёт",
  hero: "Танец",
  wave: "Привет",
};

export const POSE_LABELS: Record<CharacterPose, string> = {
  idle: "✦ Покой",
  walk: "✦ Ходьба",
  run: "✦ Бег",
  fly: "✦ Полёт",
  hero: "✦ Танец",
  wave: "✦ Привет",
};

export type ToastTone = "info" | "success" | "error";

export interface ToastItem {
  id: number;
  msg: string;
  tone: ToastTone;
}

/** Состояние живого запуска игры: стадия + процент (кнопка и полоса прогресса). */
export interface LaunchState {
  stage: string;
  percent: number;
}

interface LauncherStoreState {
  bootstrapped: boolean;
  backendReachable: boolean;
  authenticated: boolean;
  elyAuthenticated: boolean;
  elyLoginBusy: boolean;
  elySkinUrl: string | null;
  elyCapeUrl: string | null;
  elySlim: boolean;
  outerLayerVisible: boolean;
  authModalOpen: boolean;
  authProviderTab: AuthProviderTab;
  authInitialMode: AuthMode;

  activeView: ActiveView;
  activeTileId: string;
  modpacksMode: ModpacksMode;

  consoleOpen: boolean;
  newsModalItem: NewsItem | null;
  toasts: ToastItem[];
  launch: LaunchState | null;

  snapshot: LauncherSnapshot | null;
  modpacks: ModpackSummary[];
  selectedPackId: string;
  inspectedPackId: string;
  inspectedDetails: ModpackDetails | null;
  detailsLoading: boolean;
  detailsError: string | null;

  rooms: LanRoom[];
  news: NewsItem[];
  wardrobeYaw: number;
  lobbyYaw: number;
  pose: CharacterPose;

  systemInfo: SystemInfo | null;
  serverStatusText: string;
  skinSeen: boolean;

  /** Зимняя тема: auto (включается сама дек-фев) / on / off + снегопад. */
  winterThemeMode: WinterThemeMode;
  snowfallEnabled: boolean;

  showToast: (msg: string, tone?: ToastTone) => void;
  cancelLaunch: () => void;
  setActiveView: (view: ActiveView, tileId?: string) => void;
  closeAllViews: () => void;
  setConsoleOpen: (open: boolean) => void;
  openNewsModal: (item: NewsItem) => void;
  closeNewsModal: () => void;
  setAuthModalOpen: (open: boolean) => void;
  openAuthModal: (provider?: AuthProviderTab, mode?: AuthMode) => void;

  setModpacksMode: (mode: ModpacksMode) => void;

  setPose: (pose: CharacterPose) => void;
  cyclePose: () => void;
  stepPose: (dir: 1 | -1) => void;
  toggleWardrobeBack: () => void;

  bootstrapApp: () => Promise<void>;
  logout: () => Promise<void>;
  setAuthSuccess: () => Promise<void>;
  loginOffline: (username: string) => Promise<void>;
  completeStellariaRegistration: (username: string, password: string) => Promise<void>;
  startElyLogin: () => Promise<void>;
  loginElyDirect: (login: string, password: string, totpCode?: string) => Promise<void>;
  openElyBrowser: (target: ElyBrowserTarget) => Promise<void>;
  loadElyTextures: (username: string) => Promise<void>;
  refreshElySkin: () => Promise<void>;
  setSlimModel: (slim: boolean) => void;
  setOuterLayerVisible: (visible: boolean) => void;
  setLocalSkinPreset: (skinUrl: string | null, slim: boolean) => void;
  applyStellariaSkin: (user: UserProfile | null | undefined) => void;
  uploadSkinFile: (file: File, model: string) => Promise<void>;
  deleteSkin: () => Promise<void>;
  importElySkinToStellaria: (username: string) => Promise<void>;

  loadModpacks: () => Promise<void>;
  selectPack: (packId: string) => void;
  inspectModpack: (packId: string) => Promise<void>;
  playPack: (packId: string, quickJoinAddress?: string) => Promise<void>;
  syncPack: (packId: string) => Promise<void>;
  stopGame: () => Promise<void>;
  openPackFolder: (slug: string) => Promise<void>;
  uninstallPack: (slug: string, name: string) => Promise<void>;
  clearConsoleLogs: () => void;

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
    ely_client_id?: string;
    ely_client_secret?: string;
    ely_redirect_uri?: string;
  }) => Promise<void>;
  testServer: (serverUrl: string) => Promise<void>;
  openDataDir: () => Promise<void>;
  openInstancesDir: () => Promise<void>;

  markSkinSeen: () => void;
  setWinterThemeMode: (mode: WinterThemeMode) => void;
  toggleWinterTheme: () => void;
  setSnowfallEnabled: (on: boolean) => void;
  handleSseEvent: (ev: LauncherSseEvent) => void;
}

let toastSeq = 0;

function readSelectedPackId(): string {
  try {
    return localStorage.getItem("stellaria_selected_pack") || "";
  } catch {
    return "";
  }
}

function readPackDeselected(): boolean {
  try {
    return localStorage.getItem("stellaria_pack_deselected") === "1";
  } catch {
    return false;
  }
}

function readSkinSeen(): boolean {
  try {
    return localStorage.getItem("stellaria_skin_seen") === "1";
  } catch {
    return false;
  }
}

// Звук успешной установки сборки (тихий «orb»).
let installSound: HTMLAudioElement | null = null;
function playInstallSound() {
  try {
    if (installSound) {
      installSound.pause();
      installSound.currentTime = 0;
    }
    installSound = new Audio("/static/assets/orb.mp3");
    installSound.volume = 0.35;
    void installSound.play();
  } catch {
    /* звук не критичен для установки */
  }
}

export function getSelectedPackFromState(state: {
  modpacks: ModpackSummary[];
  selectedPackId: string;
}): ModpackSummary | null {
  if (!state.modpacks.length) return null;
  // Только явно выбранная пользователем сборка: без авто-фолбэка на packs[0],
  // иначе на главной показывается пак, который никогда не выбирали.
  return state.modpacks.find((p) => p.id === state.selectedPackId) || null;
}

export const useLauncherStore = create<LauncherStoreState>((set, get) => ({
  bootstrapped: false,
  backendReachable: true,
  authenticated: false,
  elyAuthenticated: false,
  elyLoginBusy: false,
  elySkinUrl: null,
  elyCapeUrl: null,
  elySlim: false,
  outerLayerVisible: true,
  authModalOpen: false,
  authProviderTab: "offline",
  authInitialMode: "login",

  activeView: "lobby",
  activeTileId: "",
  modpacksMode: "library",

  consoleOpen: false,
  newsModalItem: null,
  toasts: [],
  launch: null,

  snapshot: null,
  modpacks: [],
  selectedPackId: readSelectedPackId(),
  inspectedPackId: "",
  inspectedDetails: null,
  detailsLoading: false,
  detailsError: null,

  rooms: [],
  news: [],
  wardrobeYaw: 0.35,
  lobbyYaw: 0.35,
  pose: "idle",

  systemInfo: null,
  serverStatusText: "Гость · Steve",
  skinSeen: readSkinSeen(),
  winterThemeMode: readWinterThemeMode(),
  snowfallEnabled: readSnowfallEnabled(),

  showToast: (msg, tone = "info") => {
    const id = ++toastSeq;
    // Стек тостов: максимум 4 штуки, самый старый вытесняется.
    set({ toasts: [...get().toasts, { id, msg, tone }].slice(-4) });
    window.setTimeout(() => {
      set({ toasts: get().toasts.filter((t) => t.id !== id) });
    }, 2800);
  },

  cancelLaunch: () => {
    if (!get().launch) return;
    set({ launch: null });
    get().showToast("Запуск отменён");
    void get().stopGame();
  },

  setActiveView: (view, tileId) => {
    set({
      activeView: view,
      activeTileId: tileId ?? (view === "lobby" ? "" : get().activeTileId),
      consoleOpen: false,
      newsModalItem: null,
    });
  },

  closeAllViews: () => {
    set({
      activeView: "lobby",
      activeTileId: "",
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

  setAuthModalOpen: (open) => {
    set({ authModalOpen: open });
  },

  openAuthModal: (provider = "offline", mode = "login") => {
    set({
      authModalOpen: true,
      authProviderTab: provider,
      authInitialMode: mode,
    });
  },

  setModpacksMode: (mode) => {
    set({ modpacksMode: mode });
  },

  setPose: (pose) => {
    const yawPatch =
      pose === "idle"
        ? { lobbyYaw: 0.35, wardrobeYaw: 0.35 }
        : pose === "walk"
          ? { lobbyYaw: -0.35, wardrobeYaw: -0.35 }
          : pose === "run"
            ? { lobbyYaw: 0.38, wardrobeYaw: 0.38 }
            : pose === "fly"
              ? { lobbyYaw: 0.42, wardrobeYaw: 0.42 }
              : pose === "hero"
                ? { lobbyYaw: 0.46, wardrobeYaw: 0.46 }
                : { lobbyYaw: 0.28, wardrobeYaw: 0.28 };
    set({ pose, ...yawPatch });
  },

  cyclePose: () => {
    get().stepPose(1);
  },

  stepPose: (dir) => {
    const cur = get().pose;
    const curIdx = HOME_POSE_ORDER.indexOf(cur);
    const len = HOME_POSE_ORDER.length;
    const baseIdx = curIdx >= 0 ? curIdx : 0;
    const nextIdx = (baseIdx + dir + len) % len;
    const next = HOME_POSE_ORDER[nextIdx] ?? "idle";
    get().setPose(next);
  },

  toggleWardrobeBack: () => {
    const cur = Math.abs(get().wardrobeYaw);
    set({ wardrobeYaw: cur > 1.6 ? 0.35 : Math.PI - 0.35 });
  },

  markSkinSeen: () => {
    try {
      localStorage.setItem("stellaria_skin_seen", "1");
    } catch {}
    set({ skinSeen: true });
  },

  setWinterThemeMode: (mode) => {
    writeWinterThemeMode(mode);
    set({ winterThemeMode: mode });
  },

  toggleWinterTheme: () => {
    const next: WinterThemeMode = resolveWinterActive(get().winterThemeMode)
      ? "off"
      : "on";
    writeWinterThemeMode(next);
    set({ winterThemeMode: next });
  },

  setSnowfallEnabled: (on) => {
    writeSnowfallEnabled(on);
    set({ snowfallEnabled: on });
  },

  loadElyTextures: async (username) => {
    const clean = username.trim();
    if (!clean) {
      set({ elySkinUrl: null, elyCapeUrl: null, elySlim: false });
      return;
    }
    try {
      const tex = await api<ElyTextures>(
        `/api/ely/textures/${encodeURIComponent(clean)}`
      );
      set({
        elySkinUrl: tex.skinUrl ?? null,
        elyCapeUrl: tex.capeUrl ?? null,
        elySlim: !!tex.slim,
      });
    } catch {
      set({
        elySkinUrl: null,
        elyCapeUrl: null,
        elySlim: false,
      });
    }
  },

  bootstrapApp: async () => {
    let snap: LauncherSnapshot;
    try {
      snap = await api<LauncherSnapshot>("/api/state");
    } catch {
      set({
        bootstrapped: true,
        backendReachable: false,
        serverStatusText: "Локальный предпросмотр",
      });
      return;
    }

    if (!snap.auth || !snap.auth.access_token || !snap.auth.user) {
      set({
        snapshot: snap,
        backendReachable: true,
        authenticated: false,
        elyAuthenticated: false,
        elySkinUrl: null,
        elyCapeUrl: null,
        elySlim: false,
        bootstrapped: true,
        serverStatusText: "Вход не выполнен",
      });
      await Promise.all([get().loadModpacks(), get().loadRooms(), get().loadNews()]);
      return;
    }

    let isEly = snap.auth.provider === "ely";
    let isOffline = snap.auth.provider === "offline";
    try {
      const me = await api<{ provider?: string; user: UserProfile }>("/api/auth/me");
      snap.auth.user = me.user;
      if (me.provider) {
        snap.auth.provider = me.provider;
      }
      const prov = me.provider || snap.auth.provider;
      isEly = prov === "ely";
      isOffline = prov === "offline";
    } catch {
      set({
        snapshot: snap,
        backendReachable: true,
        authenticated: false,
        elyAuthenticated: false,
        elySkinUrl: null,
        elyCapeUrl: null,
        elySlim: false,
        bootstrapped: true,
        serverStatusText: "Требуется вход",
      });
      await Promise.all([get().loadModpacks(), get().loadRooms(), get().loadNews()]);
      return;
    }

    set({
      snapshot: snap,
      backendReachable: true,
      authenticated: true,
      elyAuthenticated: isEly,
      bootstrapped: true,
      serverStatusText: isEly
        ? "Аккаунт Ely.by"
        : isOffline
          ? "Офлайн-профиль"
          : "Аккаунт Stellaria",
    });

    await Promise.all([
      get().loadModpacks(),
      get().loadRooms(),
      get().loadNews(),
      isEly && snap.auth.user?.username
        ? get().loadElyTextures(snap.auth.user.username)
        : isOffline
          ? Promise.resolve()
          : get().applyStellariaSkin(snap.auth.user ?? null),
    ]);
  },

  setSlimModel: (slim: boolean) => {
    set({ elySlim: slim });
  },

  setOuterLayerVisible: (visible: boolean) => {
    set({ outerLayerVisible: visible });
  },

  setLocalSkinPreset: (skinUrl: string | null, slim: boolean) => {
    set({ elySkinUrl: skinUrl, elySlim: slim });
  },

  applyStellariaSkin: (user) => {
    const base = (get().snapshot?.server_url || "").replace(/\/$/, "");
    const skinUrl = user?.skin_url ? `${base}${user.skin_url}` : null;
    const capeUrl = user?.cape_url ? `${base}${user.cape_url}` : null;
    set({
      elySkinUrl: skinUrl,
      elyCapeUrl: capeUrl,
      elySlim: user?.skin_model === "slim",
    });
  },

  uploadSkinFile: async (file: File, model: string) => {
    const form = new FormData();
    form.append("file", file, file.name || "skin.png");
    form.append("model", model);
    const res = await api<{ user: Partial<UserProfile> }>("/api/skins/upload", {
      method: "POST",
      body: form,
    });
    const snap = get().snapshot;
    const merged: UserProfile | null = snap?.auth?.user
      ? { ...snap.auth.user, ...res.user }
      : res.user
      ? ({ id: "", username: "", uuid: "", ...res.user } as UserProfile)
      : null;
    if (snap && merged) {
      set({ snapshot: { ...snap, auth: { ...snap.auth, user: merged } } });
    }
    get().applyStellariaSkin(merged);
    get().showToast("Скин загружен на сервер Stellaria");
  },

  deleteSkin: async () => {
    await api("/api/skins", { method: "DELETE" });
    const snap = get().snapshot;
    if (snap?.auth?.user) {
      set({
        snapshot: {
          ...snap,
          auth: {
            ...snap.auth,
            user: { ...snap.auth.user, skin_url: null, cape_url: null, skin_model: "classic" },
          },
        },
      });
    }
    set({ elySkinUrl: null, elyCapeUrl: null, elySlim: false });
    get().showToast("Скин сброшен к Steve");
  },

  importElySkinToStellaria: async (username: string) => {
    const clean = username.trim();
    if (!clean) return;
    const tex = await api<ElyTextures>(`/api/ely/textures/${encodeURIComponent(clean)}`);
    if (!tex.skinUrl) {
      throw new Error(`У игрока ${clean} нет скина на Ely.by`);
    }
    const dataUrlToBlob = async (dataUrl: string): Promise<Blob> => {
      const res = await fetch(dataUrl);
      return res.blob();
    };
    const model = tex.slim ? "slim" : "classic";
    const skinBlob = await dataUrlToBlob(tex.skinUrl);
    await get().uploadSkinFile(
      new File([skinBlob], `${clean}-skin.png`, { type: "image/png" }),
      model
    );
    if (tex.capeUrl) {
      try {
        const capeBlob = await dataUrlToBlob(tex.capeUrl);
        const capeForm = new FormData();
        capeForm.append("file", new File([capeBlob], `${clean}-cape.png`, { type: "image/png" }));
        await api("/api/capes/upload", { method: "POST", body: capeForm });
      } catch {
        // Плащ опционален — не считаем ошибку критичной.
      }
    }
    get().showToast(`Скин игрока ${clean} с Ely.by импортирован`);
  },

  setAuthSuccess: async () => {
    set({ authModalOpen: false, elyLoginBusy: false });
    await get().bootstrapApp();
  },

  loginOffline: async (username: string) => {
    set({ elyLoginBusy: true });
    try {
      const res = await api<{ access_token: string; user: UserProfile }>(
        "/api/auth/offline",
        {
          method: "POST",
          json: { username: username.trim() },
        }
      );
      const prevSnap = get().snapshot;
      if (prevSnap) {
        set({
          snapshot: {
            ...prevSnap,
            auth: {
              provider: "offline",
              access_token: res.access_token,
              user: res.user,
            },
          },
          authenticated: true,
          elyAuthenticated: false,
          authModalOpen: false,
          elyLoginBusy: false,
          elySkinUrl: null,
          elyCapeUrl: null,
          elySlim: false,
          serverStatusText: "Офлайн-профиль",
        });
      }
      await get().bootstrapApp();
      get().showToast(`Офлайн-профиль: ${res.user.username}`);
    } catch (err) {
      set({ elyLoginBusy: false });
      throw err;
    }
  },

  completeStellariaRegistration: async (username: string, password: string) => {
    set({ elyLoginBusy: true });
    try {
      const res = await api<{ access_token: string; user: UserProfile }>(
        "/api/auth/register",
        {
          method: "POST",
          json: {
            username: username.trim(),
            password,
            server_url: (get().snapshot?.server_url || "").trim(),
            invite_code: "STELLARIA-START",
          },
        }
      );
      const prevSnap = get().snapshot;
      if (prevSnap) {
        set({
          snapshot: {
            ...prevSnap,
            auth: {
              provider: "stellaria",
              access_token: res.access_token,
              user: res.user,
            },
          },
          authenticated: true,
          elyAuthenticated: false,
          authModalOpen: false,
          elyLoginBusy: false,
          serverStatusText: "Аккаунт Stellaria",
        });
      }
      await get().bootstrapApp();
      get().showToast(`Добро пожаловать, ${res.user.username}! Аккаунт Stellaria создан`);
    } catch (err) {
      set({ elyLoginBusy: false });
      throw err;
    }
  },

  startElyLogin: async () => {
    if (!get().snapshot?.ely_configured) {
      get().openAuthModal("ely", "login");
      return;
    }
    set({ elyLoginBusy: true });
    try {
      const res = await api<ElyOAuthStartResponse>("/api/auth/ely/start", {
        method: "POST",
        json: { open_browser: true },
      });
      if (res.auth_url) {
        get().showToast("Завершите вход в Ely.by в открывшемся окне браузера");
      }
    } catch (err) {
      set({ elyLoginBusy: false });
      get().openAuthModal("ely", "login");
      get().showToast(err instanceof Error ? err.message : String(err));
    }
  },

  loginElyDirect: async (login, password, totpCode = "") => {
    set({ elyLoginBusy: true });
    try {
      const res = await api<ElyDirectLoginResponse>("/api/auth/ely/login", {
        method: "POST",
        json: {
          login: login.trim(),
          password,
          totp_code: totpCode.trim(),
        },
      });
      const prevSnap = get().snapshot;
      set({
        snapshot: prevSnap
          ? {
              ...prevSnap,
              auth: {
                provider: "ely",
                access_token: prevSnap.auth?.access_token || "ely",
                client_token: prevSnap.auth?.client_token || "",
                user: res.user,
              },
            }
          : null,
        authenticated: true,
        elyAuthenticated: true,
        elySkinUrl: res.textures?.skinUrl ?? null,
        elyCapeUrl: res.textures?.capeUrl ?? null,
        elySlim: !!res.textures?.slim,
        authModalOpen: false,
        elyLoginBusy: false,
        serverStatusText: "Аккаунт Ely.by",
      });
      get().showToast(`Вы вошли как ${res.user.username} (Ely.by)`);
      void Promise.all([get().loadModpacks(), get().loadRooms(), get().loadNews()]);
    } catch (err) {
      set({ elyLoginBusy: false });
      throw err;
    }
  },

  openElyBrowser: async (target) => {
    try {
      await api("/api/ely/open-browser", {
        method: "POST",
        json: { target, open_browser: true },
      });
      if (target === "register") {
        get().showToast("Страница регистрации Ely.by открыта в браузере");
      } else if (target === "skins") {
        get().showToast("Каталог скинов Ely.by открыт в браузере");
      } else if (target === "forgot") {
        get().showToast("Восстановление пароля Ely.by открыто в браузере");
      }
    } catch (err) {
      get().showToast(err instanceof Error ? err.message : String(err));
    }
  },

  refreshElySkin: async () => {
    const user = get().snapshot?.auth?.user;
    if (!get().elyAuthenticated || !user?.username) return;
    await get().loadElyTextures(user.username);
    get().showToast("Скин и плащ обновлены с Ely.by");
  },

  logout: async () => {
    await api("/api/auth/logout", { method: "POST" });
    const snap = get().snapshot;
    set({
      snapshot: snap ? { ...snap, auth: {} } : null,
      authenticated: false,
      elyAuthenticated: false,
      elyLoginBusy: false,
      elySkinUrl: null,
      elyCapeUrl: null,
      elySlim: false,
      lobbyYaw: 0.35,
      wardrobeYaw: 0.35,
      pose: "idle",
      activeView: "lobby",
      consoleOpen: false,
      newsModalItem: null,
      launch: null,
      serverStatusText: "Вход не выполнен",
    });
    get().showToast("Вы вышли из аккаунта · Персонаж сброшен к Steve");
  },

  loadModpacks: async () => {
    try {
      const data = await api<{ modpacks: ModpackSummary[] }>("/api/modpacks");
      const packs = data.modpacks || [];
      let selId = get().selectedPackId;
      if (selId && !packs.some((p) => p.id === selId)) {
        selId = "";
        // Выбор устарел — чистим и хранилище, чтобы лаунчер не
        // возвращал несуществующую сборку при следующем запуске.
        try {
          localStorage.removeItem("stellaria_selected_pack");
          localStorage.removeItem("stellaria_pack_deselected");
        } catch {}
      }
      if (
        !selId &&
        packs.length === 1 &&
        !readPackDeselected()
      ) {
        // Выбор пуст и сборка ровно одна — выбираем её автоматически,
        // иначе главная показывает «Выбрать сборку», хотя сборка есть
        // (и на экране «Моды» она видна).
        // Но если пользователь сам снял выбор — авто-выбор запрещён,
        // иначе сборка «возвращалась» после переключения вкладки.
        selId = packs[0].id;
        try {
          localStorage.setItem("stellaria_selected_pack", selId);
        } catch {}
      }
      const prov = get().snapshot?.auth?.provider;
      set({
        modpacks: packs,
        selectedPackId: selId,
        serverStatusText: get().elyAuthenticated
          ? "Аккаунт Ely.by"
          : prov === "offline" && get().authenticated
            ? "Офлайн-профиль"
            : get().authenticated
              ? "Аккаунт Stellaria"
              : "Вход не выполнен",
      });
    } catch {
      set({ serverStatusText: "Сервер оффлайн" });
    }
  },

  selectPack: (packId) => {
    try {
      if (packId) {
        localStorage.setItem("stellaria_selected_pack", packId);
        // Явный выбор снимает флаг «пользователь снял выбор сам».
        localStorage.removeItem("stellaria_pack_deselected");
      } else {
        // Пустой id — снять выбор сборки (повторный клик по выбранной карточке).
        // Флаг запоминается, чтобы loadModpacks не вернул сборку обратно.
        localStorage.removeItem("stellaria_selected_pack");
        localStorage.setItem("stellaria_pack_deselected", "1");
      }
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
    if (!get().authenticated) {
      get().openAuthModal("offline", "login");
      get().showToast("Введите никнейм или войдите в аккаунт для запуска игры");
      return;
    }
    get().selectPack(packId);
    get().closeAllViews();
    // Живой запуск: сразу показываем первую стадию, дальше её ведёт бэкенд.
    set({ launch: { stage: "Проверка файлов", percent: 0 } });
    try {
      await api(`/api/modpacks/${packId}/play`, {
        method: "POST",
        json: { quick_join_address: quickJoinAddress },
      });
      get().showToast("Запуск игры начат");
      void get().loadModpacks();
    } catch (err) {
      set({ launch: null });
      get().showToast(
        `Ошибка: ${err instanceof Error ? err.message : String(err)}`,
        "error"
      );
    }
  },

  syncPack: async (packId) => {
    const packBefore = get().modpacks.find((p) => p.id === packId);
    const wasInstalled = !!packBefore?.installed && !packBefore?.needs_update;
    try {
      const res = await api<{ downloaded_count: number }>(
        `/api/modpacks/${packId}/sync`,
        { method: "POST" }
      );
      if (wasInstalled) {
        get().showToast(
          `Сборка обновлена и готова к запуску (файлов: ${res.downloaded_count})`,
        );
      } else {
        get().showToast("Сборка установлена — можно запускать!");
        playInstallSound();
      }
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
    set({ launch: null });
    await api("/api/game/stop", { method: "POST" });
    get().showToast("Остановка игры...");
  },

  openPackFolder: async (slug) => {
    await api(`/api/modpacks/${encodeURIComponent(slug)}/open-folder`, {
      method: "POST",
    });
  },

  uninstallPack: async (slug, name) => {
    get().showToast(`Удаление сборки «${name}»…`);
    // Удаляемая сборка не должна оставаться выбранной: главный экран
    // должен снова показать выбор сборки, а не удалённую карточку.
    const deletedPack = get().modpacks.find((p) => p.slug === slug);
    const wasSelected = !!deletedPack && deletedPack.id === get().selectedPackId;
    try {
      await api(`/api/modpacks/${encodeURIComponent(slug)}/uninstall`, {
        method: "POST",
      });
      get().showToast(
        wasSelected
          ? `Готово: сборка «${name}» удалена — выберите сборку заново`
          : `Готово: сборка «${name}» удалена`
      );
    } catch (err) {
      get().showToast(
        `Ошибка удаления: ${err instanceof Error ? err.message : String(err)}`
      );
      return;
    }
    await get().loadModpacks();
    if (wasSelected) {
      try {
        localStorage.removeItem("stellaria_selected_pack");
        localStorage.setItem("stellaria_pack_deselected", "1");
      } catch {}
      set({ selectedPackId: "" });
    }
  },

  clearConsoleLogs: () => {
    const snap = get().snapshot;
    if (!snap) return;
    set({ snapshot: { ...snap, logs: [] } });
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

  openInstancesDir: async () => {
    await api("/api/settings/open-instances-dir", { method: "POST" });
  },

  handleSseEvent: (msg) => {
    const snap = get().snapshot;
    if (!snap) return;

    if (msg.type === "progress") {
      // Живой запуск: переводим стадию по сообщениям бэкенда.
      const curLaunch = get().launch;
      if (curLaunch) {
        const m = msg.data.message.toLowerCase();
        let stage = curLaunch.stage;
        if (
          m.includes("скач") ||
          m.includes("download") ||
          m.includes("устан") ||
          m.includes("install") ||
          m.includes("загруз") ||
          m.includes("копиру")
        ) {
          stage = "Скачивание";
        }
        if (
          msg.data.percent >= 100 ||
          m.includes("запуск") ||
          m.includes("launch") ||
          m.includes("старт")
        ) {
          stage = "Запуск игры";
        }
        const percent = Math.max(
          0,
          Math.min(100, Math.round(msg.data.percent || 0))
        );
        set({ launch: { stage, percent } });
      }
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
      const running = !!msg.data.running;
      const nextPt = { ...(snap.playtime_by_slug || {}) };
      if (!running && msg.data.slug && typeof msg.data.playtime_seconds === "number") {
        nextPt[msg.data.slug] = msg.data.playtime_seconds;
      }
      set({
        launch: null,
        snapshot: {
          ...snap,
          game_running: running,
          game_started_ms: running ? Date.now() : null,
          playtime_by_slug: nextPt,
        },
      });
      if (!running) {
        void get().loadModpacks();
      }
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
      const authData = (msg.data || {}) as AuthSession;
      const isLoggedIn = !!(authData.access_token && authData.user);
      const isEly =
        isLoggedIn &&
        (authData.provider === "ely" || authData.user?.provider === "ely");
      const isOffline =
        isLoggedIn &&
        (authData.provider === "offline" || authData.user?.provider === "offline");
      set({
        snapshot: { ...snap, auth: authData },
        authenticated: isLoggedIn,
        elyAuthenticated: isEly,
        elyLoginBusy: false,
        authModalOpen: false,
        ...(isEly
          ? { serverStatusText: "Аккаунт Ely.by" }
          : {
              serverStatusText: isOffline
                ? "Офлайн-профиль"
                : isLoggedIn
                  ? "Аккаунт Stellaria"
                  : "Вход не выполнен",
              ...(isLoggedIn ? {} : { lobbyYaw: 0.35, wardrobeYaw: 0.35, pose: "idle" as const }),
            }),
      });
      if (isLoggedIn && !isEly && !isOffline) {
        get().applyStellariaSkin(authData.user);
      } else if (!isLoggedIn || isOffline) {
        set({ elySkinUrl: null, elyCapeUrl: null, elySlim: false });
      }
    } else if (msg.type === "ely_textures") {
      const tex = msg.data?.textures;
      set({
        elySkinUrl: tex?.skinUrl ?? null,
        elyCapeUrl: tex?.capeUrl ?? null,
        elySlim: !!tex?.slim,
        elyLoginBusy: false,
      });
      get().showToast(
        tex?.skinUrl
          ? "Вход через Ely.by выполнен · Скин загружен!"
          : "Вход через Ely.by выполнен (стандартный скин Steve)"
      );
    }
  },
}));
