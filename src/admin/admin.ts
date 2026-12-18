export {};

interface AdminUser {
  id: number;
  uuid: string;
  username: string;
  is_admin: boolean;
  is_banned: boolean;
  skin_url?: string | null;
  skin_model?: string;
  cape_url?: string | null;
}

interface AdminModpack {
  id: string;
  slug: string;
  name: string;
  description?: string;
  mc_version: string;
  loader: string;
  loader_version?: string;
  lan_mod?: string;
  recommended_ram_mb?: number;
  revision: number;
  is_published: boolean | number;
  icon_url?: string | null;
  source_type?: string;
  source_id?: string;
  source_url?: string;
  file_count: number;
  total_size: number;
  updated_at: string;
}

interface PackFileEntry {
  path: string;
  size: number;
  sha256: string;
}

interface ExternalFileEntry {
  path: string;
  size: number;
}

interface ExternalVersion {
  id: string;
  name: string;
  game_versions?: string[];
  loaders?: string[];
}

interface ExternalLookupResult {
  provider: string;
  project_id: string | number;
  slug: string;
  name: string;
  description?: string;
  icon_url?: string;
  preferred_version_id?: string;
  versions?: ExternalVersion[];
}

interface AdminInvite {
  code: string;
  used_count: number;
  max_uses: number;
  note?: string;
}

interface AdminRoom {
  room_id: string;
  name: string;
  host_username: string;
  host_connected: boolean;
  modpack_name?: string;
  mc_version?: string;
  players_count: number;
}

interface AdminNewsItem {
  id: number;
  tag: string;
  title: string;
  body: string;
  pinned: boolean | number;
  created_at?: string;
}

interface AdminSettings {
  require_invite: boolean;
  public_url: string;
  server_name: string;
  curseforge_api_key: string;
}

interface AdminState {
  token: string;
  user: AdminUser | null;
  modpacks: AdminModpack[];
  news: AdminNewsItem[];
  activeDrawerPackId: string | null;
  extLookup: ExternalLookupResult | null;
}

interface ApiOptions extends RequestInit {
  json?: unknown;
}

declare global {
  interface Window {
    openEditPack: (packId: string) => void;
    deletePack: (packId: string, name: string) => Promise<void>;
    openUpdateExternal: (packId: string) => Promise<void>;
    openFilesDrawer: (packId: string) => Promise<void>;
    deletePackFile: (encodedPath: string) => Promise<void>;
    toggleBan: (id: number, banned: boolean) => Promise<void>;
    resetPass: (id: number, name: string) => Promise<void>;
    deleteUser: (id: number, name: string) => Promise<void>;
    copyText: (txt: string) => void;
    deleteInvite: (code: string) => Promise<void>;
    closeRoom: (roomId: string) => Promise<void>;
    editNewsItem: (id: number) => void;
    deleteNewsItem: (id: number) => Promise<void>;
  }
}

const state: AdminState = {
  token: localStorage.getItem("stellaria_admin_token") || "",
  user: null,
  modpacks: [],
  news: [],
  activeDrawerPackId: null,
  extLookup: null,
};

function $el<T extends HTMLElement = HTMLElement>(sel: string): T {
  const el = document.querySelector<T>(sel);
  if (!el) throw new Error(`Element not found: ${sel}`);
  return el;
}

const $input = (sel: string): HTMLInputElement => $el<HTMLInputElement>(sel);
const $select = (sel: string): HTMLSelectElement => $el<HTMLSelectElement>(sel);
const $textarea = (sel: string): HTMLTextAreaElement =>
  $el<HTMLTextAreaElement>(sel);
const $btn = (sel: string): HTMLButtonElement => $el<HTMLButtonElement>(sel);

let toastTimer: number | undefined;

function toast(msg: string): void {
  const el = $el("#toast");
  el.textContent = msg;
  el.classList.remove("hidden");
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => el.classList.add("hidden"), 3200);
}

function fmtBytes(bytes: number): string {
  if (!bytes) return "0 Б";
  const units = ["Б", "КБ", "МБ", "ГБ"];
  let i = 0;
  let v = bytes;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
}

function escapeHtml(str: unknown): string {
  return String(str ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

async function api<T = Record<string, unknown>>(
  path: string,
  opts: ApiOptions = {}
): Promise<T> {
  const headers: Record<string, string> = {};
  if (opts.headers) {
    Object.assign(headers, opts.headers as Record<string, string>);
  }
  if (state.token) {
    headers["Authorization"] = `Bearer ${state.token}`;
  }
  const init: RequestInit = { ...opts, headers };
  if (opts.json !== undefined) {
    headers["Content-Type"] = "application/json";
    init.body = JSON.stringify(opts.json);
    delete (init as { json?: unknown }).json;
  }
  const res = await fetch(path, init);
  const text = await res.text();
  let data: Record<string, unknown> = {};
  try {
    data = text ? (JSON.parse(text) as Record<string, unknown>) : {};
  } catch {
    data = { detail: text };
  }
  if (!res.ok) {
    if ((res.status === 401 || res.status === 403) && path !== "/api/admin/login") {
      logout();
    }
    const msg =
      (typeof data.detail === "string" && data.detail) ||
      (typeof data.errorMessage === "string" && data.errorMessage) ||
      `HTTP ${res.status}`;
    throw new Error(msg);
  }
  return data as T;
}

/** «Failed to fetch» / сетевые обрывы → внятная подсказка вместо сырой TypeError. */
function friendlyError(err: unknown): string {
  const msg = err instanceof Error ? err.message : String(err);
  if (msg === "Failed to fetch" || msg.includes("NetworkError") || msg.includes("load failed")) {
    return "Соединение с сервером оборвалось во время загрузки. Если файл большой — подождите и попробуйте ещё раз; при повторе разбейте сборку на части или загрузите моды поодиночке.";
  }
  return msg;
}

function showShell(user: AdminUser): void {
  state.user = user;
  $el("#admin-name-label").textContent = user.username;
  $el("#login-screen").classList.add("hidden");
  $el("#app-shell").classList.remove("hidden");
  void loadModpacks();
  void loadSettings();
}

function logout(): void {
  state.token = "";
  localStorage.removeItem("stellaria_admin_token");
  $el("#app-shell").classList.add("hidden");
  $el("#login-screen").classList.remove("hidden");
}

async function tryResume(): Promise<void> {
  if (!state.token) return;
  try {
    const res = await api<{ user?: AdminUser }>("/api/auth/me");
    if (res.user && res.user.is_admin) {
      showShell(res.user);
    } else {
      logout();
    }
  } catch {
    logout();
  }
}

$el("#login-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  $el("#login-error").classList.add("hidden");
  try {
    const data = await api<{ access_token: string; user: AdminUser }>(
      "/api/admin/login",
      {
        method: "POST",
        json: {
          username: $input("#login-user").value.trim(),
          password: $input("#login-pass").value,
        },
      }
    );
    state.token = data.access_token;
    localStorage.setItem("stellaria_admin_token", state.token);
    showShell(data.user);
  } catch (err) {
    $el("#login-error").textContent =
      err instanceof Error ? err.message : String(err);
    $el("#login-error").classList.remove("hidden");
  }
});

$el("#logout-btn").addEventListener("click", logout);

document.querySelectorAll<HTMLButtonElement>(".nav-btn").forEach((btn) => {
  btn.addEventListener("click", () => {
    document
      .querySelectorAll(".nav-btn")
      .forEach((b) => b.classList.remove("active"));
    document
      .querySelectorAll(".tab-panel")
      .forEach((p) => p.classList.remove("active"));
    btn.classList.add("active");
    const tab = btn.dataset.tab;
    if (tab) {
      $el(`#tab-${tab}`).classList.add("active");
      if (tab === "modpacks") void loadModpacks();
      if (tab === "news") void loadAdminNews();
      if (tab === "users") void loadUsers();
      if (tab === "invites") void loadInvites();
      if (tab === "rooms") void loadRooms();
      if (tab === "settings") void loadSettings();
    }
  });
});

// ---------- Modpacks ----------
async function loadModpacks(): Promise<void> {
  const data = await api<{ modpacks?: AdminModpack[] }>("/api/admin/modpacks");
  state.modpacks = data.modpacks || [];
  const grid = $el("#modpacks-grid");
  if (!state.modpacks.length) {
    grid.innerHTML = `<div class="glass card-box muted">Сборок пока нет. Нажмите «+ Создать сборку» и загрузите моды.</div>`;
    return;
  }
  grid.innerHTML = state.modpacks
    .map((p) => {
      const cover = p.icon_url
        ? `<img src="${escapeHtml(p.icon_url)}?t=${encodeURIComponent(p.updated_at)}" alt="" />`
        : `<span>${escapeHtml((p.name || "S")[0].toUpperCase())}</span>`;
      const pubBadge = p.is_published
        ? `<span class="badge cyan">Опубликована</span>`
        : `<span class="badge warn">Скрыта</span>`;
      const srcBadge =
        p.source_type === "modrinth"
          ? `<span class="badge cyan">Modrinth</span>`
          : p.source_type === "curseforge"
            ? `<span class="badge warn">CurseForge</span>`
            : "";
      const updateExtBtn =
        p.source_type === "modrinth" || p.source_type === "curseforge"
          ? `<button class="btn btn-ghost btn-sm" onclick="openUpdateExternal('${escapeHtml(p.id)}')">🔄 Обновить</button>`
          : "";
      return `
      <div class="glass pack-card">
        <div class="pack-top">
          <div class="pack-cover">${cover}</div>
          <div>
            <h3>${escapeHtml(p.name)}</h3>
            <div class="muted">${escapeHtml(p.slug)} · rev.${p.revision}</div>
          </div>
        </div>
        <p class="muted">${escapeHtml(p.description || "Без описания")}</p>
        <div class="badges">
          <span class="badge accent">MC ${escapeHtml(p.mc_version)}</span>
          <span class="badge">${escapeHtml(p.loader)}${p.loader_version ? " " + escapeHtml(p.loader_version) : ""}</span>
          <span class="badge">LAN: ${escapeHtml(p.lan_mod || "e4mc")}</span>
          ${srcBadge}
          ${pubBadge}
        </div>
        <div class="muted">Файлов: ${p.file_count} (${fmtBytes(p.total_size)}) · RAM: ${p.recommended_ram_mb || 4096} МБ</div>
        <div class="pack-actions">
          <button class="btn btn-primary btn-sm" onclick="openFilesDrawer('${escapeHtml(p.id)}')">📁 Файлы и моды</button>
          ${updateExtBtn}
          <button class="btn btn-ghost btn-sm" onclick="openEditPack('${escapeHtml(p.id)}')">✏️ Изменить</button>
          <button class="btn btn-danger btn-sm" onclick="deletePack('${escapeHtml(p.id)}', '${escapeHtml(p.name)}')">🗑️</button>
        </div>
      </div>`;
    })
    .join("");
}

function setModalAvatarPreview(url: string | null, fallbackLetter = "S"): void {
  const box = $el("#pack-avatar-preview");
  if (url) {
    box.innerHTML = `<img src="${escapeHtml(url)}" alt="" />`;
  } else {
    box.textContent = fallbackLetter;
  }
}

function openCreatePack(): void {
  $el("#pack-modal-title").textContent = "Новая сборка";
  $input("#pack-edit-id").value = "";
  $input("#pack-avatar-cleared").value = "0";
  $input("#pack-avatar-file").value = "";
  $input("#pack-avatar-url").value = "";
  setModalAvatarPreview(null, "S");
  $input("#pack-slug").disabled = false;
  $input("#pack-name").value = "";
  $input("#pack-slug").value = "";
  $textarea("#pack-desc").value = "";
  $input("#pack-mc").value = "1.20.1";
  $select("#pack-loader").value = "fabric";
  $input("#pack-loader-ver").value = "";
  $select("#pack-lan-mod").value = "e4mc";
  $input("#pack-ram").value = "4096";
  $input("#pack-published").checked = true;
  $el("#pack-form-error").classList.add("hidden");
  $el("#pack-modal").classList.remove("hidden");
}

window.openEditPack = (packId: string) => {
  const p = state.modpacks.find((x) => x.id === packId);
  if (!p) return;
  $el("#pack-modal-title").textContent = `Редактировать: ${p.name}`;
  $input("#pack-edit-id").value = p.id;
  $input("#pack-avatar-cleared").value = "0";
  $input("#pack-avatar-file").value = "";
  $input("#pack-avatar-url").value = "";
  setModalAvatarPreview(
    p.icon_url ? `${p.icon_url}?t=${encodeURIComponent(p.updated_at)}` : null,
    (p.name || "S")[0].toUpperCase()
  );
  $input("#pack-slug").value = p.slug;
  $input("#pack-slug").disabled = true;
  $input("#pack-name").value = p.name;
  $textarea("#pack-desc").value = p.description || "";
  $input("#pack-mc").value = p.mc_version;
  $select("#pack-loader").value = p.loader;
  $input("#pack-loader-ver").value = p.loader_version || "";
  $select("#pack-lan-mod").value = p.lan_mod || "e4mc";
  $input("#pack-ram").value = String(p.recommended_ram_mb || 4096);
  $input("#pack-published").checked = !!p.is_published;
  $el("#pack-form-error").classList.add("hidden");
  $el("#pack-modal").classList.remove("hidden");
};

$input("#pack-avatar-file").addEventListener("change", () => {
  const f = $input("#pack-avatar-file").files?.[0];
  if (f) {
    $input("#pack-avatar-cleared").value = "0";
    setModalAvatarPreview(URL.createObjectURL(f));
  }
});

$input("#pack-avatar-url").addEventListener("input", () => {
  const u = $input("#pack-avatar-url").value.trim();
  if (u && !$input("#pack-avatar-file").files?.length) {
    $input("#pack-avatar-cleared").value = "0";
    setModalAvatarPreview(u);
  }
});

$el("#pack-avatar-clear").addEventListener("click", () => {
  $input("#pack-avatar-file").value = "";
  $input("#pack-avatar-url").value = "";
  $input("#pack-avatar-cleared").value = "1";
  setModalAvatarPreview(null, ($input("#pack-name").value || "S")[0].toUpperCase());
});

window.deletePack = async (packId: string, name: string) => {
  if (!confirm(`Удалить сборку «${name}» и все её файлы с сервера?`)) return;
  await api(`/api/admin/modpacks/${packId}`, { method: "DELETE" });
  toast("Сборка удалена");
  await loadModpacks();
};

$el("#new-pack-btn").addEventListener("click", openCreatePack);
$el("#close-pack-modal").addEventListener("click", () =>
  $el("#pack-modal").classList.add("hidden")
);
$el("#cancel-pack-modal").addEventListener("click", () =>
  $el("#pack-modal").classList.add("hidden")
);

$input("#pack-name").addEventListener("input", () => {
  if ($input("#pack-edit-id").value) return;
  const slug = $input("#pack-name")
    .value.toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");
  if (slug) $input("#pack-slug").value = slug;
});

$el("#pack-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  $el("#pack-form-error").classList.add("hidden");
  const editId = $input("#pack-edit-id").value;
  const payload = {
    name: $input("#pack-name").value.trim(),
    slug: $input("#pack-slug").value.trim(),
    description: $textarea("#pack-desc").value.trim(),
    mc_version: $input("#pack-mc").value.trim(),
    loader: $select("#pack-loader").value,
    loader_version: $input("#pack-loader-ver").value.trim(),
    lan_mod: $select("#pack-lan-mod").value,
    recommended_ram_mb: parseInt($input("#pack-ram").value, 10) || 4096,
    is_published: $input("#pack-published").checked,
  };
  try {
    let savedPackId = editId;
    if (editId) {
      await api(`/api/admin/modpacks/${editId}`, {
        method: "PUT",
        json: payload,
      });
    } else {
      const created = await api<{ modpack: AdminModpack }>("/api/admin/modpacks", {
        method: "POST",
        json: payload,
      });
      savedPackId = created.modpack.id;
    }

    const avatarFile = $input("#pack-avatar-file").files?.[0];
    const avatarUrl = $input("#pack-avatar-url").value.trim();
    if (avatarFile) {
      const fd = new FormData();
      fd.append("file", avatarFile);
      await api(`/api/admin/modpacks/${savedPackId}/icon`, {
        method: "POST",
        body: fd,
      });
    } else if (avatarUrl) {
      await api(`/api/admin/modpacks/${savedPackId}/icon-url`, {
        method: "POST",
        json: { url: avatarUrl },
      });
    } else if ($input("#pack-avatar-cleared").value === "1" && editId) {
      await api(`/api/admin/modpacks/${savedPackId}/icon`, {
        method: "DELETE",
      });
    }

    toast(editId ? "Сборка обновлена" : "Сборка создана!");
    $el("#pack-modal").classList.add("hidden");
    await loadModpacks();
  } catch (err) {
    $el("#pack-form-error").textContent =
      err instanceof Error ? err.message : String(err);
    $el("#pack-form-error").classList.remove("hidden");
  }
});

// ---------- External Modrinth / CurseForge Modal ----------
function openExternalModal(existingPack: AdminModpack | null = null): void {
  state.extLookup = null;
  $el("#ext-lookup-error").classList.add("hidden");
  $el("#ext-preview-section").classList.add("hidden");
  $el("#ext-import-status").textContent = "";
  $input("#ext-avatar-file").value = "";

  if (existingPack) {
    $el("#ext-modal-title").textContent = `Обновить сборку: ${existingPack.name}`;
    $input("#ext-update-pack-id").value = existingPack.id;
    $select("#ext-provider").value = existingPack.source_type || "modrinth";
    $select("#ext-provider").disabled = true;
    $input("#ext-query").value =
      existingPack.source_id || existingPack.source_url || "";
    $input("#ext-slug").value = existingPack.slug;
    $input("#ext-slug").disabled = true;
    $input("#ext-name").value = existingPack.name;
    $select("#ext-lan-mod").value = existingPack.lan_mod || "e4mc";
    $input("#ext-ram").value = String(existingPack.recommended_ram_mb || 4096);
    $input("#ext-published").checked = !!existingPack.is_published;
  } else {
    $el("#ext-modal-title").textContent =
      "Привязать сборку с Modrinth / CurseForge";
    $input("#ext-update-pack-id").value = "";
    $select("#ext-provider").disabled = false;
    $input("#ext-query").value = "";
    $input("#ext-slug").value = "";
    $input("#ext-slug").disabled = false;
    $input("#ext-name").value = "";
    $select("#ext-lan-mod").value = "e4mc";
    $input("#ext-ram").value = "4096";
    $input("#ext-published").checked = true;
  }
  $el("#external-modal").classList.remove("hidden");
}

window.openUpdateExternal = async (packId: string) => {
  const p = state.modpacks.find((x) => x.id === packId);
  if (!p) return;
  openExternalModal(p);
  if ($input("#ext-query").value) {
    await runExternalLookup();
  }
};

async function runExternalLookup(): Promise<void> {
  $el("#ext-lookup-error").classList.add("hidden");
  $el("#ext-import-status").textContent = "";
  const provider = $select("#ext-provider").value;
  const query = $input("#ext-query").value.trim();
  if (!query) {
    toast("Введите ссылку, slug или ID сборки");
    return;
  }
  const lookupBtn = $btn("#ext-lookup-btn");
  lookupBtn.disabled = true;
  lookupBtn.textContent = "Поиск...";
  try {
    const data = await api<ExternalLookupResult>(
      "/api/admin/modpacks/external/lookup",
      {
        method: "POST",
        json: { provider, query },
      }
    );
    state.extLookup = data;
    $el("#ext-preview-title").textContent = data.name;
    $el("#ext-preview-desc").textContent = data.description || "Без описания";
    const previewImg = $el<HTMLImageElement>("#ext-preview-icon");
    previewImg.src = data.icon_url || "";
    previewImg.style.display = data.icon_url ? "block" : "none";

    if (!$input("#ext-update-pack-id").value) {
      $input("#ext-name").value = data.name;
      $input("#ext-slug").value = data.slug;
    }

    const sel = $select("#ext-version-select");
    sel.innerHTML = (data.versions || [])
      .map((v) => {
        const mc = (v.game_versions || []).slice(0, 2).join(", ");
        const ldr = (v.loaders || []).join("/");
        const label = `${v.name} (${mc}${ldr ? " · " + ldr : ""})`;
        return `<option value="${escapeHtml(v.id)}">${escapeHtml(label)}</option>`;
      })
      .join("");
    if (data.preferred_version_id) {
      sel.value = data.preferred_version_id;
    }
    $el("#ext-preview-section").classList.remove("hidden");
  } catch (err) {
    $el("#ext-lookup-error").textContent =
      err instanceof Error ? err.message : String(err);
    $el("#ext-lookup-error").classList.remove("hidden");
  } finally {
    lookupBtn.disabled = false;
    lookupBtn.textContent = "Найти";
  }
}

$el("#import-ext-btn").addEventListener("click", () => openExternalModal(null));
$el("#close-ext-modal").addEventListener("click", () =>
  $el("#external-modal").classList.add("hidden")
);
$el("#cancel-ext-modal").addEventListener("click", () =>
  $el("#external-modal").classList.add("hidden")
);
$el("#ext-lookup-btn").addEventListener("click", () => void runExternalLookup());

$el("#ext-import-submit").addEventListener("click", async () => {
  if (!state.extLookup) return;
  const updatePackId = $input("#ext-update-pack-id").value || null;
  const submitBtn = $btn("#ext-import-submit");
  submitBtn.disabled = true;
  $el("#ext-import-status").textContent =
    "Скачивание и разбор манифеста сборки...";
  try {
    const res = await api<{ modpack: AdminModpack }>(
      "/api/admin/modpacks/external/import",
      {
        method: "POST",
        json: {
          provider: state.extLookup.provider,
          project_id: state.extLookup.project_id,
          version_id: $select("#ext-version-select").value,
          pack_id: updatePackId,
          slug: $input("#ext-slug").value.trim(),
          name: $input("#ext-name").value.trim(),
          description: state.extLookup.description,
          lan_mod: $select("#ext-lan-mod").value,
          recommended_ram_mb: parseInt($input("#ext-ram").value, 10) || 4096,
          is_published: $input("#ext-published").checked,
        },
      }
    );
    const packId = res.modpack.id;
    const customIcon = $input("#ext-avatar-file").files?.[0];
    if (customIcon) {
      const fd = new FormData();
      fd.append("file", customIcon);
      await api(`/api/admin/modpacks/${packId}/icon`, {
        method: "POST",
        body: fd,
      });
    }
    toast(updatePackId ? "Версия сборки обновлена!" : "Сборка успешно привязана!");
    $el("#external-modal").classList.add("hidden");
    await loadModpacks();
  } catch (err) {
    $el("#ext-import-status").textContent = `Ошибка: ${
      err instanceof Error ? err.message : String(err)
    }`;
  } finally {
    submitBtn.disabled = false;
  }
});

// ---------- Files Drawer ----------
window.openFilesDrawer = async (packId: string) => {
  state.activeDrawerPackId = packId;
  setDrawerProgress(null, "");
  $el("#files-drawer").classList.remove("hidden");
  await refreshDrawer();
};

function setDrawerProgress(percent: number | null, text?: string): void {
  if (text !== undefined) {
    $el("#drawer-status").textContent = text;
  }
  const wrap = $el("#drawer-progress-wrap");
  const bar = $el("#drawer-progress-bar");
  if (percent === null) {
    wrap.classList.add("hidden");
    bar.style.width = "0%";
  } else {
    const clamped = Math.max(0, Math.min(100, percent));
    wrap.classList.remove("hidden");
    bar.style.width = `${clamped.toFixed(1)}%`;
  }
}

const sleepMs = (ms: number): Promise<void> =>
  new Promise((resolve) => window.setTimeout(resolve, ms));

function setDrawerUploadBusy(busy: boolean): void {
  $btn("#upload-zip-btn").disabled = busy;
  $btn("#upload-files-btn").disabled = busy;
}

async function uploadChunkWithRetry(
  url: string,
  chunk: Blob,
  onRetry: (attempt: number, maxAttempts: number) => void
): Promise<void> {
  const backoff = [1000, 2000, 4000, 6000];
  const maxAttempts = 5;
  for (let attempt = 1; attempt <= maxAttempts; attempt++) {
    const ctrl = new AbortController();
    const timer = window.setTimeout(() => ctrl.abort(), 90000);
    try {
      const headers: Record<string, string> = {
        "Content-Type": "application/octet-stream",
      };
      if (state.token) {
        headers["Authorization"] = `Bearer ${state.token}`;
      }
      const res = await fetch(url, {
        method: "PUT",
        headers,
        body: chunk,
        signal: ctrl.signal,
      });
      if (res.ok) {
        return;
      }
      const text = await res.text();
      let detail = `HTTP ${res.status}`;
      try {
        const parsed = text ? (JSON.parse(text) as Record<string, unknown>) : {};
        if (typeof parsed.detail === "string" && parsed.detail) {
          detail = parsed.detail;
        }
      } catch {
        if (text) detail = text;
      }
      if (res.status === 401 || res.status === 403) {
        logout();
        throw new Error(detail);
      }
      if (res.status >= 400 && res.status < 500 && res.status !== 408 && res.status !== 429) {
        throw new Error(detail);
      }
      throw new Error(detail);
    } catch (err) {
      const isAbort = err instanceof DOMException && err.name === "AbortError";
      const isRetryable =
        isAbort ||
        (err instanceof TypeError) ||
        (err instanceof Error &&
          /^HTTP (408|429|5\d\d)/.test(err.message));
      if (!isRetryable || attempt === maxAttempts) {
        if (isAbort) {
          throw new Error("Превышено время ожидания ответа сервера при передаче чанка.");
        }
        throw err;
      }
      onRetry(attempt, maxAttempts);
      await sleepMs(backoff[Math.min(attempt - 1, backoff.length - 1)]);
    } finally {
      window.clearTimeout(timer);
    }
  }
}

async function refreshDrawer(): Promise<void> {
  const packId = state.activeDrawerPackId;
  if (!packId) return;
  const data = await api<{
    modpack: AdminModpack;
    files?: PackFileEntry[];
    external_files?: ExternalFileEntry[];
  }>(`/api/admin/modpacks/${packId}/manifest`);
  const p = data.modpack;
  const files = data.files || [];
  const extFiles = data.external_files || [];
  $el("#drawer-pack-name").textContent = p.name;
  $el("#drawer-pack-meta").textContent =
    `MC ${p.mc_version} (${p.loader}) · rev.${p.revision} · ${files.length} локальных + ${extFiles.length} CDN · ${fmtBytes(p.total_size)}`;
  const tbody = $el("#drawer-files-tbody");
  if (!files.length && !extFiles.length) {
    tbody.innerHTML = `<tr><td colspan="4" class="muted">Файлы ещё не загружены. Загрузите ZIP/.mrpack или добавьте .jar моды.</td></tr>`;
    return;
  }
  const localRows = files.map(
    (f) => `
      <tr>
        <td><code>${escapeHtml(f.path)}</code></td>
        <td>${fmtBytes(f.size)}</td>
        <td class="muted">${escapeHtml(f.sha256.slice(0, 12))}…</td>
        <td><button class="btn btn-danger btn-sm" onclick="deletePackFile('${encodeURIComponent(f.path)}')">✕</button></td>
      </tr>`
  );
  const extRows = extFiles.map(
    (f) => `
      <tr>
        <td><code>${escapeHtml(f.path)}</code></td>
        <td>${fmtBytes(f.size)}</td>
        <td class="muted"><span class="badge cyan">CDN</span></td>
        <td class="muted">—</td>
      </tr>`
  );
  tbody.innerHTML = [...localRows, ...extRows].join("");
}

$el("#close-drawer").addEventListener("click", () => {
  $el("#files-drawer").classList.add("hidden");
  state.activeDrawerPackId = null;
  setDrawerProgress(null, "");
  void loadModpacks();
});

$el("#upload-zip-btn").addEventListener("click", async () => {
  const input = $input("#zip-file-input");
  const packId = state.activeDrawerPackId;
  if (!packId) return;
  if (!input.files?.length) {
    toast("Выберите ZIP-архив");
    return;
  }
  const file = input.files[0];
  const replace = $input("#zip-replace-check").checked;
  setDrawerUploadBusy(true);
  let uploadId = "";
  let completed = false;
  try {
    setDrawerProgress(0, `Подготовка загрузки ${file.name} (${fmtBytes(file.size)})...`);
    const init = await api<{ upload_id: string; chunk_size: number }>(
      `/api/admin/modpacks/${packId}/upload-zip/init`,
      {
        method: "POST",
        json: {
          filename: file.name,
          total_size: file.size,
          replace,
        },
      }
    );
    uploadId = init.upload_id;
    const chunkSize = Math.max(1024 * 1024, init.chunk_size || 8 * 1024 * 1024);

    let offset = 0;
    const startedAt = performance.now();
    while (offset < file.size) {
      const end = Math.min(file.size, offset + chunkSize);
      const slice = file.slice(offset, end);
      await uploadChunkWithRetry(
        `/api/admin/modpacks/${packId}/upload-zip/${uploadId}/chunk?offset=${offset}`,
        slice,
        (attempt, maxAttempts) => {
          const pct = Math.round((offset / file.size) * 90);
          setDrawerProgress(pct, `Повтор чанка (${attempt}/${maxAttempts})...`);
        }
      );
      offset = end;
      const elapsedSec = Math.max(0.1, (performance.now() - startedAt) / 1000);
      const speedMb = (offset / (1024 * 1024) / elapsedSec).toFixed(1);
      const pct = Math.round((offset / file.size) * 100);
      const barPct = (offset / file.size) * 90;
      setDrawerProgress(
        barPct,
        `Загрузка ${file.name}: ${pct}% (${fmtBytes(offset)} / ${fmtBytes(file.size)}) · ${speedMb} МБ/с`
      );
    }

    setDrawerProgress(92, "Запуск распаковки на сервере...");
    const { job_id } = await api<{ job_id: string }>(
      `/api/admin/modpacks/${packId}/upload-zip/${uploadId}/complete`,
      { method: "POST" }
    );
    completed = true;
    setDrawerProgress(95, "Распаковка архива на сервере...");

    let pollErrors = 0;
    while (true) {
      await sleepMs(800);
      try {
        const job = await api<{
          status: string;
          stage: string;
          detail?: string | null;
        }>(`/api/admin/modpacks/${packId}/upload-zip/jobs/${job_id}`);
        pollErrors = 0;
        if (job.status === "done") {
          setDrawerProgress(100, "ZIP успешно загружен и распакован!");
          break;
        }
        if (job.status === "error") {
          throw new Error(job.detail || "Ошибка распаковки архива");
        }
        setDrawerProgress(95, job.stage || "Распаковка архива на сервере...");
      } catch (pollErr) {
        if (
          pollErr instanceof Error &&
          pollErr.message !== "Failed to fetch" &&
          !pollErr.message.includes("NetworkError") &&
          !pollErr.message.includes("load failed") &&
          !pollErr.message.startsWith("HTTP 5")
        ) {
          throw pollErr;
        }
        pollErrors++;
        if (pollErrors > 5) {
          throw pollErr;
        }
      }
    }

    input.value = "";
    await refreshDrawer();
    await loadModpacks();
  } catch (err) {
    if (uploadId && !completed) {
      void api(`/api/admin/modpacks/${packId}/upload-zip/${uploadId}`, {
        method: "DELETE",
      }).catch(() => {});
    }
    setDrawerProgress(null, `Ошибка: ${friendlyError(err)}`);
  } finally {
    setDrawerUploadBusy(false);
  }
});

$el("#upload-files-btn").addEventListener("click", async () => {
  const input = $input("#single-files-input");
  const packId = state.activeDrawerPackId;
  if (!packId) return;
  if (!input.files?.length) {
    toast("Выберите файлы для загрузки");
    return;
  }
  const files = Array.from(input.files);
  const subdir = $select("#files-subdir").value;

  const batches: File[][] = [];
  let current: File[] = [];
  let currentBytes = 0;
  const maxBatchFiles = 10;
  const maxBatchBytes = 16 * 1024 * 1024;
  for (const f of files) {
    if (
      current.length > 0 &&
      (current.length >= maxBatchFiles || currentBytes + f.size > maxBatchBytes)
    ) {
      batches.push(current);
      current = [];
      currentBytes = 0;
    }
    current.push(f);
    currentBytes += f.size;
  }
  if (current.length > 0) {
    batches.push(current);
  }

  setDrawerUploadBusy(true);
  try {
    let uploadedCount = 0;
    for (const batch of batches) {
      const fd = new FormData();
      fd.append("subdir", subdir);
      for (const file of batch) {
        fd.append("files", file);
      }
      setDrawerProgress(
        (uploadedCount / files.length) * 100,
        `Загрузка файлов: ${uploadedCount}/${files.length}...`
      );
      let lastErr: unknown;
      const backoff = [1000, 2000, 4000];
      let ok = false;
      for (let attempt = 1; attempt <= 4; attempt++) {
        try {
          await api(`/api/admin/modpacks/${packId}/files`, {
            method: "POST",
            body: fd,
          });
          ok = true;
          break;
        } catch (err) {
          lastErr = err;
          const msg = err instanceof Error ? err.message : String(err);
          const retryable =
            msg === "Failed to fetch" ||
            msg.includes("NetworkError") ||
            msg.includes("load failed") ||
            /^HTTP (408|429|5\d\d)/.test(msg);
          if (!retryable || attempt === 4) {
            throw err;
          }
          await sleepMs(backoff[attempt - 1]);
        }
      }
      if (!ok) throw lastErr;
      uploadedCount += batch.length;
      setDrawerProgress(
        (uploadedCount / files.length) * 100,
        `Загрузка файлов: ${uploadedCount}/${files.length}...`
      );
    }
    input.value = "";
    setDrawerProgress(100, "Файлы добавлены!");
    await refreshDrawer();
    await loadModpacks();
  } catch (err) {
    setDrawerProgress(null, `Ошибка: ${friendlyError(err)}`);
  } finally {
    setDrawerUploadBusy(false);
  }
});

$el("#upload-icon-btn").addEventListener("click", async () => {
  const input = $input("#pack-icon-input");
  if (!input.files?.length) {
    toast("Выберите изображение");
    return;
  }
  const fd = new FormData();
  fd.append("file", input.files[0]);
  try {
    await api(`/api/admin/modpacks/${state.activeDrawerPackId}/icon`, {
      method: "POST",
      body: fd,
    });
    input.value = "";
    toast("Аватарка обновлена");
    await loadModpacks();
  } catch (err) {
    toast(`Ошибка: ${err instanceof Error ? err.message : String(err)}`);
  }
});

$el("#remove-icon-btn").addEventListener("click", async () => {
  await api(`/api/admin/modpacks/${state.activeDrawerPackId}/icon`, {
    method: "DELETE",
  });
  toast("Аватарка удалена");
  await loadModpacks();
});

window.deletePackFile = async (encodedPath: string) => {
  const path = decodeURIComponent(encodedPath);
  await api(
    `/api/admin/modpacks/${state.activeDrawerPackId}/files?path=${encodeURIComponent(path)}`,
    { method: "DELETE" }
  );
  await refreshDrawer();
  await loadModpacks();
};

// ---------- Users ----------
async function loadUsers(): Promise<void> {
  const data = await api<{ users?: AdminUser[] }>("/api/admin/users");
  const users = data.users || [];
  const tbody = $el("#users-tbody");
  tbody.innerHTML = users
    .map((u) => {
      const status = u.is_banned
        ? `<span class="badge danger">Забанен</span>`
        : u.is_admin
          ? `<span class="badge accent">Админ</span>`
          : `<span class="badge cyan">Активен</span>`;
      const faceId = `face-${u.id}`;
      return `
      <tr>
        <td>
          <div class="user-cell">
            <canvas id="${faceId}" class="skin-face" width="8" height="8"></canvas>
            <div>
              <strong>${escapeHtml(u.username)}</strong>
              <div class="muted">${u.skin_url ? "Свой скин" : "Стандартный"} ${u.cape_url ? "+ плащ" : ""}</div>
            </div>
          </div>
        </td>
        <td class="muted"><code>${escapeHtml(u.uuid)}</code></td>
        <td>${u.skin_model === "slim" ? "Slim (3px)" : "Classic (4px)"}</td>
        <td>${status}</td>
        <td>
          ${
            u.is_admin
              ? `<span class="muted">—</span>`
              : `
              <button class="btn btn-ghost btn-sm" onclick="toggleBan(${u.id}, ${!u.is_banned})">${u.is_banned ? "Разбанить" : "Бан"}</button>
              <button class="btn btn-ghost btn-sm" onclick="resetPass(${u.id}, '${escapeHtml(u.username)}')">Пароль</button>
              <button class="btn btn-danger btn-sm" onclick="deleteUser(${u.id}, '${escapeHtml(u.username)}')">✕</button>
              `
          }
        </td>
      </tr>`;
    })
    .join("");

  users.forEach((u) => {
    const canvas = document.getElementById(`face-${u.id}`) as HTMLCanvasElement | null;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    ctx.imageSmoothingEnabled = false;
    if (!u.skin_url) {
      ctx.fillStyle = "#4f46e5";
      ctx.fillRect(0, 0, 8, 8);
      ctx.fillStyle = "#e2e8f0";
      ctx.fillRect(1, 3, 2, 1);
      ctx.fillRect(5, 3, 2, 1);
      return;
    }
    const img = new Image();
    img.onload = () => {
      const scale = img.width / 64;
      ctx.clearRect(0, 0, 8, 8);
      ctx.drawImage(img, 8 * scale, 8 * scale, 8 * scale, 8 * scale, 0, 0, 8, 8);
      ctx.drawImage(img, 40 * scale, 8 * scale, 8 * scale, 8 * scale, 0, 0, 8, 8);
    };
    img.src = u.skin_url;
  });
}

$el("#refresh-users-btn").addEventListener("click", () => void loadUsers());

window.toggleBan = async (id: number, banned: boolean) => {
  await api(`/api/admin/users/${id}/ban`, { method: "POST", json: { banned } });
  toast(banned ? "Игрок заблокирован" : "Игрок разблокирован");
  await loadUsers();
};

window.resetPass = async (id: number, name: string) => {
  const np = prompt(`Новый пароль для ${name}:`);
  if (!np) return;
  await api(`/api/admin/users/${id}/reset-password`, {
    method: "POST",
    json: { new_password: np },
  });
  toast("Пароль сброшен");
};

window.deleteUser = async (id: number, name: string) => {
  if (!confirm(`Удалить аккаунт ${name}?`)) return;
  await api(`/api/admin/users/${id}`, { method: "DELETE" });
  toast("Аккаунт удалён");
  await loadUsers();
};

// ---------- Invites ----------
async function loadInvites(): Promise<void> {
  const [invData, setData] = await Promise.all([
    api<{ invites?: AdminInvite[] }>("/api/admin/invites"),
    api<AdminSettings>("/api/admin/settings"),
  ]);
  $input("#require-invite-toggle").checked = !!setData.require_invite;
  const tbody = $el("#invites-tbody");
  tbody.innerHTML = (invData.invites || [])
    .map(
      (i) => `
      <tr>
        <td><code>${escapeHtml(i.code)}</code></td>
        <td>${i.used_count} / ${i.max_uses}</td>
        <td class="muted">${escapeHtml(i.note || "")}</td>
        <td>
          <button class="btn btn-ghost btn-sm" onclick="copyText('${escapeHtml(i.code)}')">📋 Копировать</button>
          <button class="btn btn-danger btn-sm" onclick="deleteInvite('${escapeHtml(i.code)}')">Удалить</button>
        </td>
      </tr>`
    )
    .join("");
}

$input("#require-invite-toggle").addEventListener("change", async (e) => {
  const checked = (e.target as HTMLInputElement).checked;
  await api("/api/admin/settings", {
    method: "PUT",
    json: { require_invite: checked },
  });
  toast(
    checked ? "Регистрация только по инвайтам" : "Открытая регистрация включена"
  );
});

$el("#create-invite-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  await api("/api/admin/invites", {
    method: "POST",
    json: {
      code: $input("#invite-code-input").value.trim() || null,
      max_uses: parseInt($input("#invite-uses-input").value, 10) || 10,
      note: $input("#invite-note-input").value.trim(),
    },
  });
  $input("#invite-code-input").value = "";
  $input("#invite-note-input").value = "";
  toast("Инвайт-код создан");
  await loadInvites();
});

window.copyText = (txt: string) => {
  void navigator.clipboard.writeText(txt);
  toast(`Скопировано: ${txt}`);
};

window.deleteInvite = async (code: string) => {
  await api(`/api/admin/invites/${encodeURIComponent(code)}`, {
    method: "DELETE",
  });
  toast("Инвайт удалён");
  await loadInvites();
};

// ---------- Rooms ----------
async function loadRooms(): Promise<void> {
  const data = await api<{ rooms?: AdminRoom[] }>(
    "/api/rooms?include_pending=true"
  );
  const list = $el("#rooms-list");
  const rooms = data.rooms || [];
  if (!rooms.length) {
    list.innerHTML = `<div class="glass card-box muted">Сейчас никто не открыл локальный мир через Stellaria.</div>`;
    return;
  }
  list.innerHTML = rooms
    .map(
      (r) => `
      <div class="glass room-card">
        <div class="modal-header">
          <div>
            <h3>${escapeHtml(r.name)}</h3>
            <div class="muted">Хост: ${escapeHtml(r.host_username)}</div>
          </div>
          <span class="badge ${r.host_connected ? "cyan" : "warn"}">${r.host_connected ? "Онлайн" : "Ожидание"}</span>
        </div>
        <div class="badges">
          <span class="badge accent">${escapeHtml(r.modpack_name || "Сборка")}</span>
          ${r.mc_version ? `<span class="badge">MC ${escapeHtml(r.mc_version)}</span>` : ""}
          <span class="badge">Подключений: ${r.players_count}</span>
        </div>
        <button class="btn btn-danger btn-sm" onclick="closeRoom('${escapeHtml(r.room_id)}')">Закрыть комнату</button>
      </div>`
    )
    .join("");
}

$el("#refresh-rooms-btn").addEventListener("click", () => void loadRooms());

window.closeRoom = async (roomId: string) => {
  await api(`/api/rooms/${roomId}`, { method: "DELETE" });
  toast("Комната закрыта");
  await loadRooms();
};

// ---------- Settings ----------
async function loadSettings(): Promise<void> {
  const data = await api<AdminSettings>("/api/admin/settings");
  $input("#set-server-name").value = data.server_name || "Stellaria";
  $input("#set-public-url").value = data.public_url || "http://34.118.26.53:8765";
  $input("#set-cf-key").value = data.curseforge_api_key || "";
}

$el("#settings-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  await api("/api/admin/settings", {
    method: "PUT",
    json: {
      server_name: $input("#set-server-name").value.trim(),
      public_url: $input("#set-public-url").value.trim(),
      curseforge_api_key: $input("#set-cf-key").value.trim(),
    },
  });
  $el("#settings-status").textContent = "Сохранено!";
  toast("Настройки обновлены");
});

// ---------- News & Changelog ----------
async function loadAdminNews(): Promise<void> {
  const data = await api<{ news?: AdminNewsItem[] }>("/api/news");
  state.news = data.news || [];
  const box = $el("#admin-news-list");
  if (!state.news.length) {
    box.innerHTML = `<div class="glass card-box muted">Новостей пока нет — создайте первую запись слева.</div>`;
    return;
  }
  box.innerHTML = state.news
    .map((n) => {
      const dateStr = n.created_at
        ? new Date(n.created_at).toLocaleDateString("ru-RU")
        : "";
      const pinBadge = n.pinned
        ? `<span class="badge warn">📌 Закреплено</span>`
        : "";
      return `
      <div class="glass card-box stack" style="gap:8px;">
        <div class="upload-row" style="justify-content:space-between;">
          <div class="badges">
            <span class="badge accent">${escapeHtml(n.tag)}</span>
            ${pinBadge}
            <span class="muted" style="font-size:12px;">${escapeHtml(dateStr)}</span>
          </div>
          <div class="upload-row">
            <button type="button" class="btn btn-ghost btn-sm" onclick="editNewsItem(${n.id})">✏️</button>
            <button type="button" class="btn btn-danger btn-sm" onclick="deleteNewsItem(${n.id})">🗑️</button>
          </div>
        </div>
        <h3 style="margin:0;">${escapeHtml(n.title)}</h3>
        <div class="muted" style="white-space:pre-wrap; line-height:1.45;">${escapeHtml(n.body)}</div>
      </div>`;
    })
    .join("");
}

function resetNewsForm(): void {
  $input("#news-edit-id").value = "";
  $el("#news-form-heading").textContent = "Новая запись";
  $select("#news-tag").value = "ОБНОВЛЕНИЕ";
  $input("#news-title").value = "";
  $textarea("#news-body").value = "";
  $input("#news-pinned").checked = false;
  $el("#news-submit-btn").textContent = "Опубликовать в лаунчер";
  $el("#news-cancel-edit-btn").classList.add("hidden");
}

window.editNewsItem = (id: number) => {
  const item = state.news.find((x) => x.id === id);
  if (!item) return;
  $input("#news-edit-id").value = String(item.id);
  $el("#news-form-heading").textContent = `Редактирование #${item.id}`;
  $select("#news-tag").value = item.tag || "ОБНОВЛЕНИЕ";
  $input("#news-title").value = item.title || "";
  $textarea("#news-body").value = item.body || "";
  $input("#news-pinned").checked = !!item.pinned;
  $el("#news-submit-btn").textContent = "Сохранить изменения";
  $el("#news-cancel-edit-btn").classList.remove("hidden");
};

window.deleteNewsItem = async (id: number) => {
  if (!confirm("Удалить эту новость из лаунчера?")) return;
  await api(`/api/admin/news/${id}`, { method: "DELETE" });
  toast("Новость удалена");
  if ($input("#news-edit-id").value === String(id)) resetNewsForm();
  await loadAdminNews();
};

$el("#refresh-news-btn").addEventListener("click", () => void loadAdminNews());
$el("#news-cancel-edit-btn").addEventListener("click", resetNewsForm);

$el("#news-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  const editId = $input("#news-edit-id").value;
  const payload = {
    tag: $select("#news-tag").value,
    title: $input("#news-title").value.trim(),
    body: $textarea("#news-body").value.trim(),
    pinned: $input("#news-pinned").checked,
  };
  if (editId) {
    await api(`/api/admin/news/${editId}`, { method: "PUT", json: payload });
    toast("Новость обновлена!");
  } else {
    await api("/api/admin/news", { method: "POST", json: payload });
    toast("Новость опубликована в лаунчер!");
  }
  resetNewsForm();
  await loadAdminNews();
});

void tryResume();
