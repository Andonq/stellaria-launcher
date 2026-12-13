export type SkinModel = "classic" | "slim";
export type CharacterPose = "idle" | "hero" | "walk" | "wave";
export type ActiveView = "lobby" | "skin" | "modpacks" | "lan" | "settings";
export type WardrobeTab = "skins" | "capes" | "nick" | "upload";
export type ModpacksMode = "library" | "mods";
export type AuthMode = "login" | "register";
export type SkinCategory = "all" | "stellaria" | "fantasy" | "modern" | "mobs";

export interface UserProfile {
  id: string;
  username: string;
  uuid: string;
  role?: string;
  skin_url?: string | null;
  cape_url?: string | null;
  skin_model?: SkinModel;
}

export interface AuthSession {
  access_token?: string;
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
  server_url: string;
  ram_mb: number;
  jvm_args: string;
  auto_lan_share: boolean;
  lan_broadcast: boolean;
  java_override: string;
  data_dir: string;
  auth: AuthSession;
  busy: boolean;
  progress: ProgressState;
  game_running: boolean;
  running_pack?: string | null;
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

export interface SkinPreset {
  id: string;
  name: string;
  category: Exclude<SkinCategory, "all"> | string;
  model: SkinModel;
  preview_url: string;
}

export interface CapePreset {
  id: string;
  name: string;
  preview_url: string;
}

export interface NicknameLookupResult {
  username: string;
  source: string;
  model: SkinModel;
  skin_b64: string;
  cape_b64?: string;
}

export interface PendingPreview {
  type: "preset-skin" | "preset-cape" | "base64-skin";
  id?: string;
  model?: SkinModel;
  label: string;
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

export interface SystemInfo {
  total_ram_mb: number;
  server_online: boolean;
  ping_ms: number | null;
}

export type LauncherSseEvent =
  | { type: "snapshot"; data: LauncherSnapshot }
  | { type: "progress"; data: ProgressState }
  | { type: "log"; data: { line: string } }
  | { type: "game_state"; data: { running: boolean } }
  | { type: "lan_port_detected"; data: { port: number } }
  | { type: "lan_state"; data: Partial<LauncherSnapshot> }
  | { type: "auth"; data: AuthSession };
