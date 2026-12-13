const state = {
  token: localStorage.getItem("stellaria_admin_token") || "",
  user: null,
  modpacks: [],
  news: [],
  activeDrawerPackId: null,
  extLookup: null,
};

const $ = (sel) => document.querySelector(sel);

function toast(msg) {
  const el = $("#toast");
  el.textContent = msg;
  el.classList.remove("hidden");
  clearTimeout(el._timer);
  el._timer = setTimeout(() => el.classList.add("hidden"), 3200);
}

function fmtBytes(bytes) {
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

async function api(path, opts = {}) {
  const headers = opts.headers ? { ...opts.headers } : {};
  if (state.token) {
    headers["Authorization"] = `Bearer ${state.token}`;
  }
  if (opts.json !== undefined) {
    headers["Content-Type"] = "application/json";
    opts.body = JSON.stringify(opts.json);
    delete opts.json;
  }
  const res = await fetch(path, { ...opts, headers });
  const text = await res.text();
  let data = {};
  try {
    data = text ? JSON.parse(text) : {};
  } catch {
    data = { detail: text };
  }
  if (!res.ok) {
    if (res.status === 401 || res.status === 403) {
      if (path !== "/api/admin/login") {
        logout();
      }
    }
    throw new Error(data.detail || data.errorMessage || `HTTP ${res.status}`);
  }
  return data;
}

function showShell(user) {
  state.user = user;
  $("#admin-name-label").textContent = user.username;
  $("#login-screen").classList.add("hidden");
  $("#app-shell").classList.remove("hidden");
  loadModpacks();
  loadSettings();
}

function logout() {
  state.token = "";
  localStorage.removeItem("stellaria_admin_token");
  $("#app-shell").classList.add("hidden");
  $("#login-screen").classList.remove("hidden");
}

async function tryResume() {
  if (!state.token) return;
  try {
    const res = await api("/api/auth/me");
    if (res.user && res.user.is_admin) {
      showShell(res.user);
    } else {
      logout();
    }
  } catch {
    logout();
  }
}

$("#login-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  $("#login-error").classList.add("hidden");
  try {
    const data = await api("/api/admin/login", {
      method: "POST",
      json: {
        username: $("#login-user").value.trim(),
        password: $("#login-pass").value,
      },
    });
    state.token = data.access_token;
    localStorage.setItem("stellaria_admin_token", state.token);
    showShell(data.user);
  } catch (err) {
    $("#login-error").textContent = err.message;
    $("#login-error").classList.remove("hidden");
  }
});

$("#logout-btn").addEventListener("click", logout);

document.querySelectorAll(".nav-btn").forEach((btn) => {
  btn.addEventListener("click", () => {
    document.querySelectorAll(".nav-btn").forEach((b) => b.classList.remove("active"));
    document.querySelectorAll(".tab-panel").forEach((p) => p.classList.remove("active"));
    btn.classList.add("active");
    const tab = btn.dataset.tab;
    $(`#tab-${tab}`).classList.add("active");
    if (tab === "modpacks") loadModpacks();
    if (tab === "news") loadAdminNews();
    if (tab === "users") loadUsers();
    if (tab === "invites") loadInvites();
    if (tab === "rooms") loadRooms();
    if (tab === "settings") loadSettings();
  });
});

// ---------- Modpacks ----------
async function loadModpacks() {
  const data = await api("/api/admin/modpacks");
  state.modpacks = data.modpacks || [];
  const grid = $("#modpacks-grid");
  if (!state.modpacks.length) {
    grid.innerHTML = `<div class="glass card-box muted">Сборок пока нет. Нажмите «+ Создать сборку» и загрузите моды.</div>`;
    return;
  }
  grid.innerHTML = state.modpacks
    .map((p) => {
      const cover = p.icon_url
        ? `<img src="${p.icon_url}?t=${encodeURIComponent(p.updated_at)}" alt="" />`
        : `<span>${escapeHtml((p.name || "S")[0].toUpperCase())}</span>`;
      const pubBadge = p.is_published
        ? `<span class="badge cyan">Опубликована</span>`
        : `<span class="badge warn">Скрыта</span>`;
      const srcBadge = p.source_type === "modrinth"
        ? `<span class="badge cyan">Modrinth</span>`
        : p.source_type === "curseforge"
        ? `<span class="badge warn">CurseForge</span>`
        : "";
      const updateExtBtn = p.source_type === "modrinth" || p.source_type === "curseforge"
        ? `<button class="btn btn-ghost btn-sm" onclick="openUpdateExternal('${p.id}')">🔄 Обновить</button>`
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
          <span class="badge">LAN: ${escapeHtml(p.lan_mod)}</span>
          ${srcBadge}
          ${pubBadge}
        </div>
        <div class="muted">Файлов: ${p.file_count} (${fmtBytes(p.total_size)}) · RAM: ${p.recommended_ram_mb} МБ</div>
        <div class="pack-actions">
          <button class="btn btn-primary btn-sm" onclick="openFilesDrawer('${p.id}')">📁 Файлы и моды</button>
          ${updateExtBtn}
          <button class="btn btn-ghost btn-sm" onclick="openEditPack('${p.id}')">✏️ Изменить</button>
          <button class="btn btn-danger btn-sm" onclick="deletePack('${p.id}', '${escapeHtml(p.name)}')">🗑️</button>
        </div>
      </div>`;
    })
    .join("");
}

function setModalAvatarPreview(url, fallbackLetter = "S") {
  const box = $("#pack-avatar-preview");
  if (url) {
    box.innerHTML = `<img src="${url}" alt="" />`;
  } else {
    box.textContent = fallbackLetter;
  }
}

function openCreatePack() {
  $("#pack-modal-title").textContent = "Новая сборка";
  $("#pack-edit-id").value = "";
  $("#pack-avatar-cleared").value = "0";
  $("#pack-avatar-file").value = "";
  $("#pack-avatar-url").value = "";
  setModalAvatarPreview(null, "S");
  $("#pack-slug").disabled = false;
  $("#pack-name").value = "";
  $("#pack-slug").value = "";
  $("#pack-desc").value = "";
  $("#pack-mc").value = "1.20.1";
  $("#pack-loader").value = "fabric";
  $("#pack-loader-ver").value = "";
  $("#pack-lan-mod").value = "e4mc";
  $("#pack-ram").value = "4096";
  $("#pack-published").checked = true;
  $("#pack-form-error").classList.add("hidden");
  $("#pack-modal").classList.remove("hidden");
}

window.openEditPack = (packId) => {
  const p = state.modpacks.find((x) => x.id === packId);
  if (!p) return;
  $("#pack-modal-title").textContent = `Редактировать: ${p.name}`;
  $("#pack-edit-id").value = p.id;
  $("#pack-avatar-cleared").value = "0";
  $("#pack-avatar-file").value = "";
  $("#pack-avatar-url").value = "";
  setModalAvatarPreview(
    p.icon_url ? `${p.icon_url}?t=${encodeURIComponent(p.updated_at)}` : null,
    (p.name || "S")[0].toUpperCase()
  );
  $("#pack-slug").value = p.slug;
  $("#pack-slug").disabled = true;
  $("#pack-name").value = p.name;
  $("#pack-desc").value = p.description || "";
  $("#pack-mc").value = p.mc_version;
  $("#pack-loader").value = p.loader;
  $("#pack-loader-ver").value = p.loader_version || "";
  $("#pack-lan-mod").value = p.lan_mod || "e4mc";
  $("#pack-ram").value = p.recommended_ram_mb || 4096;
  $("#pack-published").checked = !!p.is_published;
  $("#pack-form-error").classList.add("hidden");
  $("#pack-modal").classList.remove("hidden");
};

$("#pack-avatar-file").addEventListener("change", () => {
  const f = $("#pack-avatar-file").files[0];
  if (f) {
    $("#pack-avatar-cleared").value = "0";
    setModalAvatarPreview(URL.createObjectURL(f));
  }
});

$("#pack-avatar-url").addEventListener("input", () => {
  const u = $("#pack-avatar-url").value.trim();
  if (u && !$("#pack-avatar-file").files.length) {
    $("#pack-avatar-cleared").value = "0";
    setModalAvatarPreview(u);
  }
});

$("#pack-avatar-clear").addEventListener("click", () => {
  $("#pack-avatar-file").value = "";
  $("#pack-avatar-url").value = "";
  $("#pack-avatar-cleared").value = "1";
  setModalAvatarPreview(null, ($("#pack-name").value || "S")[0].toUpperCase());
});

window.deletePack = async (packId, name) => {
  if (!confirm(`Удалить сборку «${name}» и все её файлы с сервера?`)) return;
  await api(`/api/admin/modpacks/${packId}`, { method: "DELETE" });
  toast("Сборка удалена");
  loadModpacks();
};

$("#new-pack-btn").addEventListener("click", openCreatePack);
$("#close-pack-modal").addEventListener("click", () => $("#pack-modal").classList.add("hidden"));
$("#cancel-pack-modal").addEventListener("click", () => $("#pack-modal").classList.add("hidden"));

$("#pack-name").addEventListener("input", () => {
  if ($("#pack-edit-id").value) return;
  const slug = $("#pack-name").value
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");
  if (slug) $("#pack-slug").value = slug;
});

$("#pack-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  $("#pack-form-error").classList.add("hidden");
  const editId = $("#pack-edit-id").value;
  const payload = {
    name: $("#pack-name").value.trim(),
    slug: $("#pack-slug").value.trim(),
    description: $("#pack-desc").value.trim(),
    mc_version: $("#pack-mc").value.trim(),
    loader: $("#pack-loader").value,
    loader_version: $("#pack-loader-ver").value.trim(),
    lan_mod: $("#pack-lan-mod").value,
    recommended_ram_mb: parseInt($("#pack-ram").value, 10) || 4096,
    is_published: $("#pack-published").checked,
  };
  try {
    let savedPackId = editId;
    if (editId) {
      await api(`/api/admin/modpacks/${editId}`, { method: "PUT", json: payload });
    } else {
      const created = await api("/api/admin/modpacks", { method: "POST", json: payload });
      savedPackId = created.modpack.id;
    }

    const avatarFile = $("#pack-avatar-file").files[0];
    const avatarUrl = $("#pack-avatar-url").value.trim();
    if (avatarFile) {
      const fd = new FormData();
      fd.append("file", avatarFile);
      await api(`/api/admin/modpacks/${savedPackId}/icon`, { method: "POST", body: fd });
    } else if (avatarUrl) {
      await api(`/api/admin/modpacks/${savedPackId}/icon-url`, {
        method: "POST",
        json: { url: avatarUrl },
      });
    } else if ($("#pack-avatar-cleared").value === "1" && editId) {
      await api(`/api/admin/modpacks/${savedPackId}/icon`, { method: "DELETE" });
    }

    toast(editId ? "Сборка обновлена" : "Сборка создана!");
    $("#pack-modal").classList.add("hidden");
    loadModpacks();
  } catch (err) {
    $("#pack-form-error").textContent = err.message;
    $("#pack-form-error").classList.remove("hidden");
  }
});

// ---------- External Modrinth / CurseForge Modal ----------
function openExternalModal(existingPack = null) {
  state.extLookup = null;
  $("#ext-lookup-error").classList.add("hidden");
  $("#ext-preview-section").classList.add("hidden");
  $("#ext-import-status").textContent = "";
  $("#ext-avatar-file").value = "";

  if (existingPack) {
    $("#ext-modal-title").textContent = `Обновить сборку: ${existingPack.name}`;
    $("#ext-update-pack-id").value = existingPack.id;
    $("#ext-provider").value = existingPack.source_type;
    $("#ext-provider").disabled = true;
    $("#ext-query").value = existingPack.source_id || existingPack.source_url || "";
    $("#ext-slug").value = existingPack.slug;
    $("#ext-slug").disabled = true;
    $("#ext-name").value = existingPack.name;
    $("#ext-lan-mod").value = existingPack.lan_mod || "e4mc";
    $("#ext-ram").value = existingPack.recommended_ram_mb || 4096;
    $("#ext-published").checked = !!existingPack.is_published;
  } else {
    $("#ext-modal-title").textContent = "Привязать сборку с Modrinth / CurseForge";
    $("#ext-update-pack-id").value = "";
    $("#ext-provider").disabled = false;
    $("#ext-query").value = "";
    $("#ext-slug").value = "";
    $("#ext-slug").disabled = false;
    $("#ext-name").value = "";
    $("#ext-lan-mod").value = "e4mc";
    $("#ext-ram").value = "4096";
    $("#ext-published").checked = true;
  }
  $("#external-modal").classList.remove("hidden");
}

window.openUpdateExternal = async (packId) => {
  const p = state.modpacks.find((x) => x.id === packId);
  if (!p) return;
  openExternalModal(p);
  if ($("#ext-query").value) {
    await runExternalLookup();
  }
};

async function runExternalLookup() {
  $("#ext-lookup-error").classList.add("hidden");
  $("#ext-import-status").textContent = "";
  const provider = $("#ext-provider").value;
  const query = $("#ext-query").value.trim();
  if (!query) {
    toast("Введите ссылку, slug или ID сборки");
    return;
  }
  $("#ext-lookup-btn").disabled = true;
  $("#ext-lookup-btn").textContent = "Поиск...";
  try {
    const data = await api("/api/admin/modpacks/external/lookup", {
      method: "POST",
      json: { provider, query },
    });
    state.extLookup = data;
    $("#ext-preview-title").textContent = data.name;
    $("#ext-preview-desc").textContent = data.description || "Без описания";
    $("#ext-preview-icon").src = data.icon_url || "";
    $("#ext-preview-icon").style.display = data.icon_url ? "block" : "none";

    if (!$("#ext-update-pack-id").value) {
      $("#ext-name").value = data.name;
      $("#ext-slug").value = data.slug;
    }

    const sel = $("#ext-version-select");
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
    $("#ext-preview-section").classList.remove("hidden");
  } catch (err) {
    $("#ext-lookup-error").textContent = err.message;
    $("#ext-lookup-error").classList.remove("hidden");
  } finally {
    $("#ext-lookup-btn").disabled = false;
    $("#ext-lookup-btn").textContent = "Найти";
  }
}

$("#import-ext-btn").addEventListener("click", () => openExternalModal(null));
$("#close-ext-modal").addEventListener("click", () => $("#external-modal").classList.add("hidden"));
$("#cancel-ext-modal").addEventListener("click", () => $("#external-modal").classList.add("hidden"));
$("#ext-lookup-btn").addEventListener("click", runExternalLookup);

$("#ext-import-submit").addEventListener("click", async () => {
  if (!state.extLookup) return;
  const updatePackId = $("#ext-update-pack-id").value || null;
  $("#ext-import-submit").disabled = true;
  $("#ext-import-status").textContent = "Скачивание и разбор манифеста сборки...";
  try {
    const res = await api("/api/admin/modpacks/external/import", {
      method: "POST",
      json: {
        provider: state.extLookup.provider,
        project_id: state.extLookup.project_id,
        version_id: $("#ext-version-select").value,
        pack_id: updatePackId,
        slug: $("#ext-slug").value.trim(),
        name: $("#ext-name").value.trim(),
        description: state.extLookup.description,
        lan_mod: $("#ext-lan-mod").value,
        recommended_ram_mb: parseInt($("#ext-ram").value, 10) || 4096,
        is_published: $("#ext-published").checked,
      },
    });
    const packId = res.modpack.id;
    const customIcon = $("#ext-avatar-file").files[0];
    if (customIcon) {
      const fd = new FormData();
      fd.append("file", customIcon);
      await api(`/api/admin/modpacks/${packId}/icon`, { method: "POST", body: fd });
    }
    toast(updatePackId ? "Версия сборки обновлена!" : "Сборка успешно привязана!");
    $("#external-modal").classList.add("hidden");
    loadModpacks();
  } catch (err) {
    $("#ext-import-status").textContent = `Ошибка: ${err.message}`;
  } finally {
    $("#ext-import-submit").disabled = false;
  }
});

// ---------- Files Drawer ----------
window.openFilesDrawer = async (packId) => {
  state.activeDrawerPackId = packId;
  $("#drawer-status").textContent = "";
  $("#files-drawer").classList.remove("hidden");
  await refreshDrawer();
};

async function refreshDrawer() {
  const packId = state.activeDrawerPackId;
  if (!packId) return;
  const data = await api(`/api/admin/modpacks/${packId}/manifest`);
  const p = data.modpack;
  const files = data.files || [];
  const extFiles = data.external_files || [];
  $("#drawer-pack-name").textContent = p.name;
  $("#drawer-pack-meta").textContent =
    `MC ${p.mc_version} (${p.loader}) · rev.${p.revision} · ${files.length} локальных + ${extFiles.length} CDN · ${fmtBytes(p.total_size)}`;
  const tbody = $("#drawer-files-tbody");
  if (!files.length && !extFiles.length) {
    tbody.innerHTML = `<tr><td colspan="4" class="muted">Файлы ещё не загружены. Загрузите ZIP/.mrpack или добавьте .jar моды.</td></tr>`;
    return;
  }
  const localRows = files.map(
    (f) => `
      <tr>
        <td><code>${escapeHtml(f.path)}</code></td>
        <td>${fmtBytes(f.size)}</td>
        <td class="muted">${f.sha256.slice(0, 12)}…</td>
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

$("#close-drawer").addEventListener("click", () => {
  $("#files-drawer").classList.add("hidden");
  state.activeDrawerPackId = null;
  loadModpacks();
});

$("#upload-zip-btn").addEventListener("click", async () => {
  const input = $("#zip-file-input");
  if (!input.files.length) {
    toast("Выберите ZIP-архив");
    return;
  }
  const fd = new FormData();
  fd.append("file", input.files[0]);
  fd.append("replace", $("#zip-replace-check").checked ? "true" : "false");
  $("#drawer-status").textContent = "Загрузка и распаковка ZIP...";
  try {
    await api(`/api/admin/modpacks/${state.activeDrawerPackId}/upload-zip`, {
      method: "POST",
      body: fd,
    });
    input.value = "";
    $("#drawer-status").textContent = "ZIP успешно загружен!";
    await refreshDrawer();
    loadModpacks();
  } catch (err) {
    $("#drawer-status").textContent = `Ошибка: ${err.message}`;
  }
});

$("#upload-files-btn").addEventListener("click", async () => {
  const input = $("#single-files-input");
  if (!input.files.length) {
    toast("Выберите файлы для загрузки");
    return;
  }
  const fd = new FormData();
  fd.append("subdir", $("#files-subdir").value);
  for (const file of input.files) {
    fd.append("files", file);
  }
  $("#drawer-status").textContent = "Загрузка файлов...";
  try {
    await api(`/api/admin/modpacks/${state.activeDrawerPackId}/files`, {
      method: "POST",
      body: fd,
    });
    input.value = "";
    $("#drawer-status").textContent = "Файлы добавлены!";
    await refreshDrawer();
    loadModpacks();
  } catch (err) {
    $("#drawer-status").textContent = `Ошибка: ${err.message}`;
  }
});

$("#upload-icon-btn").addEventListener("click", async () => {
  const input = $("#pack-icon-input");
  if (!input.files.length) {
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
    loadModpacks();
  } catch (err) {
    toast(`Ошибка: ${err.message}`);
  }
});

$("#remove-icon-btn").addEventListener("click", async () => {
  await api(`/api/admin/modpacks/${state.activeDrawerPackId}/icon`, { method: "DELETE" });
  toast("Аватарка удалена");
  loadModpacks();
});

window.deletePackFile = async (encodedPath) => {
  const path = decodeURIComponent(encodedPath);
  await api(`/api/admin/modpacks/${state.activeDrawerPackId}/files?path=${encodeURIComponent(path)}`, {
    method: "DELETE",
  });
  await refreshDrawer();
  loadModpacks();
};

// ---------- Users ----------
async function loadUsers() {
  const data = await api("/api/admin/users");
  const tbody = $("#users-tbody");
  tbody.innerHTML = (data.users || [])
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
        <td class="muted"><code>${u.uuid}</code></td>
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

  // Draw 8x8 skin heads on canvases
  (data.users || []).forEach((u) => {
    const canvas = document.getElementById(`face-${u.id}`);
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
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

$("#refresh-users-btn").addEventListener("click", loadUsers);

window.toggleBan = async (id, banned) => {
  await api(`/api/admin/users/${id}/ban`, { method: "POST", json: { banned } });
  toast(banned ? "Игрок заблокирован" : "Игрок разблокирован");
  loadUsers();
};

window.resetPass = async (id, name) => {
  const np = prompt(`Новый пароль для ${name}:`);
  if (!np) return;
  await api(`/api/admin/users/${id}/reset-password`, { method: "POST", json: { new_password: np } });
  toast("Пароль сброшен");
};

window.deleteUser = async (id, name) => {
  if (!confirm(`Удалить аккаунт ${name}?`)) return;
  await api(`/api/admin/users/${id}`, { method: "DELETE" });
  toast("Аккаунт удалён");
  loadUsers();
};

// ---------- Invites ----------
async function loadInvites() {
  const [invData, setData] = await Promise.all([
    api("/api/admin/invites"),
    api("/api/admin/settings"),
  ]);
  $("#require-invite-toggle").checked = !!setData.require_invite;
  const tbody = $("#invites-tbody");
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

$("#require-invite-toggle").addEventListener("change", async (e) => {
  await api("/api/admin/settings", {
    method: "PUT",
    json: { require_invite: e.target.checked },
  });
  toast(e.target.checked ? "Регистрация только по инвайтам" : "Открытая регистрация включена");
});

$("#create-invite-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  await api("/api/admin/invites", {
    method: "POST",
    json: {
      code: $("#invite-code-input").value.trim() || null,
      max_uses: parseInt($("#invite-uses-input").value, 10) || 10,
      note: $("#invite-note-input").value.trim(),
    },
  });
  $("#invite-code-input").value = "";
  $("#invite-note-input").value = "";
  toast("Инвайт-код создан");
  loadInvites();
});

window.copyText = (txt) => {
  navigator.clipboard.writeText(txt);
  toast(`Скопировано: ${txt}`);
};

window.deleteInvite = async (code) => {
  await api(`/api/admin/invites/${encodeURIComponent(code)}`, { method: "DELETE" });
  toast("Инвайт удалён");
  loadInvites();
};

// ---------- Rooms ----------
async function loadRooms() {
  const data = await api("/api/rooms?include_pending=true");
  const list = $("#rooms-list");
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
        <button class="btn btn-danger btn-sm" onclick="closeRoom('${r.room_id}')">Закрыть комнату</button>
      </div>`
    )
    .join("");
}

$("#refresh-rooms-btn").addEventListener("click", loadRooms);

window.closeRoom = async (roomId) => {
  await api(`/api/rooms/${roomId}`, { method: "DELETE" });
  toast("Комната закрыта");
  loadRooms();
};

// ---------- Settings ----------
async function loadSettings() {
  const data = await api("/api/admin/settings");
  $("#set-server-name").value = data.server_name || "Stellaria";
  $("#set-public-url").value = data.public_url || "http://127.0.0.1:8765";
  $("#set-cf-key").value = data.curseforge_api_key || "";
}

$("#settings-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  await api("/api/admin/settings", {
    method: "PUT",
    json: {
      server_name: $("#set-server-name").value.trim(),
      public_url: $("#set-public-url").value.trim(),
      curseforge_api_key: $("#set-cf-key").value.trim(),
    },
  });
  $("#settings-status").textContent = "Сохранено!";
  toast("Настройки обновлены");
});

// ---------- News & Changelog ----------
async function loadAdminNews() {
  const data = await api("/api/news");
  state.news = data.news || [];
  const box = $("#admin-news-list");
  if (!state.news.length) {
    box.innerHTML = `<div class="glass card-box muted">Новостей пока нет — создайте первую запись слева.</div>`;
    return;
  }
  box.innerHTML = state.news
    .map((n) => {
      const dateStr = n.created_at ? new Date(n.created_at).toLocaleDateString("ru-RU") : "";
      const pinBadge = n.pinned ? `<span class="badge warn">📌 Закреплено</span>` : "";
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

function resetNewsForm() {
  $("#news-edit-id").value = "";
  $("#news-form-heading").textContent = "Новая запись";
  $("#news-tag").value = "ОБНОВЛЕНИЕ";
  $("#news-title").value = "";
  $("#news-body").value = "";
  $("#news-pinned").checked = false;
  $("#news-submit-btn").textContent = "Опубликовать в лаунчер";
  $("#news-cancel-edit-btn").classList.add("hidden");
}

window.editNewsItem = (id) => {
  const item = state.news.find((x) => x.id === id);
  if (!item) return;
  $("#news-edit-id").value = String(item.id);
  $("#news-form-heading").textContent = `Редактирование #${item.id}`;
  $("#news-tag").value = item.tag || "ОБНОВЛЕНИЕ";
  $("#news-title").value = item.title || "";
  $("#news-body").value = item.body || "";
  $("#news-pinned").checked = !!item.pinned;
  $("#news-submit-btn").textContent = "Сохранить изменения";
  $("#news-cancel-edit-btn").classList.remove("hidden");
};

window.deleteNewsItem = async (id) => {
  if (!confirm("Удалить эту новость из лаунчера?")) return;
  await api(`/api/admin/news/${id}`, { method: "DELETE" });
  toast("Новость удалена");
  if ($("#news-edit-id").value === String(id)) resetNewsForm();
  loadAdminNews();
};

$("#refresh-news-btn").addEventListener("click", loadAdminNews);
$("#news-cancel-edit-btn").addEventListener("click", resetNewsForm);

$("#news-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  const editId = $("#news-edit-id").value;
  const payload = {
    tag: $("#news-tag").value,
    title: $("#news-title").value.trim(),
    body: $("#news-body").value.trim(),
    pinned: $("#news-pinned").checked,
  };
  if (editId) {
    await api(`/api/admin/news/${editId}`, { method: "PUT", json: payload });
    toast("Новость обновлена!");
  } else {
    await api("/api/admin/news", { method: "POST", json: payload });
    toast("Новость опубликована в лаунчер!");
  }
  resetNewsForm();
  loadAdminNews();
});

function escapeHtml(str) {
  return String(str ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

tryResume();
