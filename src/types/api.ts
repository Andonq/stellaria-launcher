export type SkinModel = "classic" | "slim";
export type CharacterPose = "idle" | "walk" | "run" | "fly" | "hero" | "wave";
export type ActiveView = "lobby" | "skin" | "modpacks" | "lan" | "settings";
export type ModpacksMode = "library" | "mods";
export type AuthMode = "login" | "register";

export interface UserProfile {
  id: string;
  username: string;
  uuid: string;
  role?: string;
  provider?: string;
  skin_url?: string | null;
  cape_url?: string | null;
  skin_model?: SkinModel;
}

export interface AuthSession {
  provider?: string;
  access_token?: string;
  refresh_token?: string;
  client_token?: string;
  user?: UserProfile | null;
}

export interface ProgressState {
  message: string;
  percent: number;
}

export interface HostRoomState {
  room_id: string;
  name: string;
  local_port: number;
  host_username?: string;
  modpack_id?: string;
  modpack_name?: string;
  mc_version?: string;
}

export interface GuestRoomState {
  room_id: string;
  name: string;
  host_username: string;
  address: string;
  local_port?: number;
  modpack_id?: string;
}

export interface LauncherSnapshot {
  launcher_version?: string;
  server_url: string;
  ram_mb: number;
  jvm_args: string;
  auto_lan_share: boolean;
  lan_broadcast: boolean;
  java_override: string;
  ely_configured?: boolean;
  ely_client_id?: string;
  ely_has_secret?: boolean;
  ely_redirect_uri?: string;
  data_dir: string;
  auth: AuthSession;
  busy: boolean;
  progress: ProgressState;
  game_running: boolean;
  running_pack?: string | ModpackSummary | null;
  game_started_ms?: number | null;
  playtime_by_slug?: Record<string, number>;
  detected_lan_port?: number | null;
  host_room?: HostRoomState | null;
  guest_room?: GuestRoomState | null;
  guest_local_port?: number | null;
  logs: string[];
}

export interface ModpackSummary {
  id: string;
  slug: string;
  name: string;
  description?: string;
  mc_version: string;
  loader: string;
  lan_mod: string;
  source_type?: "stellaria" | "modrinth" | "curseforge" | string;
  revision: number;
  updated_at?: string;
  icon_url?: string | null;
  file_count: number;
  total_size: number;
  installed: boolean;
  needs_update: boolean;
  playtime_seconds?: number;
}

export interface ModpackFileEntry {
  name?: string;
  path: string;
  size: number;
  source?: "server" | "cdn" | string;
}

export interface ModpackDetails {
  files: ModpackFileEntry[];
  mods: ModpackFileEntry[];
  worlds: string[];
  screenshots_count: number;
}

export interface ElyTextures {
  skinUrl: string | null;
  capeUrl: string | null;
  slim: boolean;
}

export interface ElyOAuthStartResponse {
  auth_url: string;
  redirect_uri: string;
  state: string;
}

export interface LanRoom {
  room_id: string;
  name: string;
  host_username: string;
  modpack_id?: string;
  modpack_name?: string;
  mc_version?: string;
}

export interface NewsItem {
  id: number;
  tag: string;
  title: string;
  body: string;
  pinned?: number | boolean;
  created_at?: string;
}

export type AuthProviderTab = "offline" | "ely" | "stellaria";
export type ElyBrowserTarget = "register" | "forgot" | "skins" | "profile";

export interface ElyDirectLoginResponse {
  ok: boolean;
  provider: string;
  user: UserProfile;
  textures: ElyTextures;
}

export interface SystemInfo {
  total_ram_mb: number;
  server_online: boolean;
  ping_ms: number | null;
}

export type LauncherSseEvent =
  | { type: "snapshot"; data: LauncherSnapshot }
  | { type: "progress"; data: ProgressState }
  | { type: "log"; data: { line: string } }
  | { type: "game_state"; data: { running: boolean; slug?: string; playtime_seconds?: number } }
  | { type: "lan_port_detected"; data: { port: number } }
  | { type: "lan_state"; data: Partial<LauncherSnapshot> }
  | { type: "auth"; data: AuthSession }
  | { type: "ely_textures"; data: { username: string; textures: ElyTextures } };
