const state = {
  authMode: "login",
  snapshot: null,
  modpacks: [],
  rooms: [],
  selectedPackId: localStorage.getItem("stellaria_selected_pack") || "",
  inspectedPackId: "",
  inspectedDetails: null,
  skinViewer: null,
  wardrobeViewer: null,
  catalogSkins: [],
  catalogCapes: [],
  skinCategory: "all",
  pendingPreview: null,
  nickLookupResult: null,
  news: [],
};

const $ = (sel) => document.querySelector(sel);

function toast(msg) {
  const el = $("#toast");
  el.textContent = msg;
  el.classList.remove("hidden");
  clearTimeout(el._t);
  el._t = setTimeout(() => el.classList.add("hidden"), 3200);
}

function escapeHtml(str) {
  return String(str ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

function fmtBytes(bytes) {
  if (!bytes) return "0 Б";
  const units = ["Б", "КБ", "МБ", "ГБ"];
  let i = 0, v = bytes;
  while (v >= 1024 && i < units.length - 1) { v /= 1024; i++; }
  return `${v.toFixed(i === 0 ? 0 : 1)} ${units[i]}`;
}

async function api(path, opts = {}) {
  const headers = opts.headers ? { ...opts.headers } : {};
  if (opts.json !== undefined) {
    headers["Content-Type"] = "application/json";
    opts.body = JSON.stringify(opts.json);
    delete opts.json;
  }
  let res;
  try {
    res = await fetch(path, { ...opts, headers });
  } catch {
    throw new Error("Потеряна связь с процессом лаунчера. Закройте окно и запустите start_launcher.bat заново.");
  }
  const txt = await res.text();
  let data = {};
  try { data = txt ? JSON.parse(txt) : {}; } catch { data = { detail: txt }; }
  if (!res.ok) {
    throw new Error(data.detail || `HTTP ${res.status}`);
  }
  return data;
}

// Keep local launcher heartbeat alive while window is open
setInterval(() => {
  fetch("/api/launcher-ping").catch(() => {});
}, 3000);

// ---------- Cosmic PixelField Backdrop (Millida stageArt + PixelField in Space theme) ----------
(function initCosmicPixelField() {
  const c = $("#starfield");
  const fx = $("#pixel-fx");
  if (!c) return;
  const ctx = c.getContext("2d", { alpha: false });
  const fxg = fx ? fx.getContext("2d") : null;
  const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  let scene = null;
  let sparks = [];
  let nextStar = 0;

  function mk(w, h) {
    const cv = document.createElement("canvas");
    cv.width = Math.max(1, Math.ceil(w));
    cv.height = Math.max(1, Math.ceil(h));
    return cv;
  }

  function paintCosmicBase(W, H, dpr) {
    const base = mk(W, H);
    const g = base.getContext("2d");
    const cx = W * 0.5;
    const cy = H * 0.48;
    const R = Math.hypot(W, H) * 0.55;

    // 1. Deep space nebula funnel (glowing amethyst/cyan core -> deep space void edges)
    const rg = g.createRadialGradient(cx, cy, 0, cx, cy, Math.hypot(W, H) * 0.46);
    rg.addColorStop(0.0, "#3a4594");
    rg.addColorStop(0.18, "#292c6b");
    rg.addColorStop(0.42, "#191945");
    rg.addColorStop(0.68, "#10112b");
    rg.addColorStop(0.88, "#090a1a");
    rg.addColorStop(1.0, "#050610");
    g.fillStyle = rg;
    g.fillRect(0, 0, W, H);

    // 2. 14 crisp cosmic sunburst wedges radiating behind Steve
    g.save();
    g.translate(cx, cy);
    const RAYS = 14;
    for (let i = 0; i < RAYS; i++) {
      const a0 = (i / RAYS) * Math.PI * 2 + 0.11;
      const a1 = a0 + (Math.PI / RAYS) * 0.9;
      const rr = g.createRadialGradient(0, 0, R * 0.05, 0, 0, R * 0.8);
      rr.addColorStop(0, "rgba(103, 238, 255, 0.09)");
      rr.addColorStop(0.5, "rgba(167, 139, 250, 0.035)");
      rr.addColorStop(1, "rgba(0, 0, 0, 0)");
      g.fillStyle = rr;
      g.beginPath();
      g.moveTo(0, 0);
      g.arc(0, 0, R, a0, a1);
      g.closePath();
      g.fill();
    }
    g.restore();

    // 3. Deterministic pixel space squares & cosmic star motifs
    let seed = 1337;
    const rnd = () => ((seed = (seed * 16807) % 2147483647) / 2147483647);
    const sqCount = Math.round((W * H) / (dpr * dpr * 22000));
    for (let i = 0; i < sqCount; i++) {
      const x = Math.round(rnd() * W);
      const y = Math.round(rnd() * H);
      const size = Math.round((4 + Math.floor(rnd() * 3) * 5) * dpr);
      const near = Math.max(0.35, 1 - Math.hypot(x - cx, y - cy) / (R * 1.1));
      const tint = rnd() < 0.35 ? "103,238,255" : rnd() < 0.65 ? "167,139,250" : "255,255,255";
      g.fillStyle = `rgba(${tint},${((0.05 + rnd() * 0.08) * near).toFixed(3)})`;
      g.fillRect(x, y, size, size);
    }

    // Crisp scattered pixel stars
    const starCount = Math.round((W * H) / (dpr * dpr * 14000));
    for (let i = 0; i < starCount; i++) {
      const x = Math.round(rnd() * W);
      const y = Math.round(rnd() * H);
      const u = Math.max(1, Math.round(2 * dpr));
      g.fillStyle = `rgba(255,255,255,${(0.18 + rnd() * 0.45).toFixed(2)})`;
      g.fillRect(x, y, u, u);
      if (rnd() < 0.22) {
        g.fillStyle = "rgba(103,238,255,0.32)";
        g.fillRect(x - u, y, u * 3, u);
        g.fillRect(x, y - u, u, u * 3);
      }
    }

    // 4. Lit cosmic stage ellipse & contact shadow under Steve's feet
    const feetY = H * 0.76;
    const drawEllipse = (rx, ry, color, stops) => {
      g.save();
      g.translate(cx, feetY);
      g.scale(1, ry / rx);
      const eg = g.createRadialGradient(0, 0, 0, 0, 0, rx);
      for (const [s, a] of stops) eg.addColorStop(s, `rgba(${color},${a})`);
      g.fillStyle = eg;
      g.fillRect(-rx, -rx, rx * 2, rx * 2);
      g.restore();
    };
    drawEllipse(W * 0.22, H * 0.055, "103,238,255", [[0, 0.18], [0.6, 0.07], [1, 0]]);
    drawEllipse(W * 0.09, H * 0.022, "4,6,18", [[0, 0.52], [0.55, 0.24], [1, 0]]);

    // 5. Bottom dock vignette
    const bot = g.createLinearGradient(0, H * 0.68, 0, H);
    bot.addColorStop(0, "rgba(4,5,14,0)");
    bot.addColorStop(1, "rgba(4,5,14,0.48)");
    g.fillStyle = bot;
    g.fillRect(0, H * 0.68, W, H * 0.32);

    return base;
  }

  function buildScene() {
    const dpr = Math.min(window.devicePixelRatio || 1, 1.5);
    const w = Math.max(1, window.innerWidth);
    const h = Math.max(1, window.innerHeight);
    const W = Math.round(w * dpr);
    const H = Math.round(h * dpr);
    const cell = Math.round(36 * dpr);
    const ox = ((((W / 2) % cell) + cell) % cell) - cell / 2;
    const oy = ((((H * 0.48) % cell) + cell) % cell) - cell / 2;
    const cols = Math.ceil(W / cell) + 2;
    const rows = Math.ceil(H / cell) + 2;
    const jitter = new Float32Array(cols * rows);
    for (let i = 0; i < jitter.length; i++) jitter[i] = Math.random() * 3;

    c.width = W;
    c.height = H;
    if (fx) {
      fx.width = reducedMotion ? 0 : W;
      fx.height = reducedMotion ? 0 : H;
    }

    scene = {
      W, H, dpr, cell, ox, oy, cols, rows, jitter,
      base: paintCosmicBase(W, H, dpr),
      waves: [],
      nextWave: performance.now() + 1800,
      dirty: true,
      prev: new Set(),
    };
  }

  function paintField(now, animate) {
    if (!scene || !ctx) return;
    ctx.imageSmoothingEnabled = false;
    if (!animate || scene.dirty) {
      ctx.drawImage(scene.base, 0, 0);
      scene.prev.clear();
      scene.dirty = false;
      if (!animate) return;
    }
    if (now > scene.nextWave) {
      const w = scene.W / scene.dpr;
      const h = scene.H / scene.dpr;
      const side = Math.floor(Math.random() * 4);
      const t = Math.random();
      scene.waves.push({
        x: side === 0 ? 0 : side === 1 ? w : t * w,
        y: side === 2 ? 0 : side === 3 ? h : t * h,
        t0: now,
      });
      scene.nextWave = now + 6200 + Math.random() * 3000;
    }
    const life = (Math.hypot(scene.W / scene.dpr, scene.H / scene.dpr) * 0.72 + 108) / 0.9 + 520;
    scene.waves = scene.waves.filter((v) => now - v.t0 < life);
    if (!scene.waves.length && !scene.prev.size) return;

    const cs = scene.cell;
    const next = new Set();
    const top = Math.max(1, Math.round(3 * scene.dpr));
    const bot = Math.max(1, Math.round(4 * scene.dpr));
    const restore = (i) => {
      const X = Math.round(scene.ox + ((i % scene.cols) - 1) * cs);
      const Y = Math.round(scene.oy + (Math.floor(i / scene.cols) - 1) * cs);
      ctx.drawImage(scene.base, X, Y, cs, cs, X, Y, cs, cs);
      return [X, Y];
    };

    for (let y = 0; y < scene.rows; y++) {
      for (let x = 0; x < scene.cols; x++) {
        const i = y * scene.cols + x;
        const X = scene.ox + (x - 1) * cs;
        const Y = scene.oy + (y - 1) * cs;
        const cx = (X + cs / 2) / scene.dpr;
        const cy = (Y + cs / 2) / scene.dpr;
        const j = scene.jitter[i % scene.jitter.length] * 36;
        let k = 0;
        for (const v of scene.waves) {
          const dt = now - v.t0 - (Math.hypot(cx - v.x, cy - v.y) * 0.72 + j) / 0.9;
          if (dt <= 0 || dt >= 520) continue;
          const a = dt < 90 ? dt / 90 : 1 - (dt - 90) / 430;
          k = Math.max(k, Math.ceil(a * 4) / 4);
        }
        if (k <= 0) {
          if (scene.prev.has(i)) restore(i);
          continue;
        }
        next.add(i);
        const [RX, RY] = restore(i);
        ctx.fillStyle = `rgba(59,226,245,${(0.16 * k).toFixed(3)})`;
        ctx.fillRect(RX, RY, cs, cs);
        ctx.fillStyle = `rgba(255,255,255,${(0.22 * k).toFixed(3)})`;
        ctx.fillRect(RX, RY, cs, top);
        ctx.fillStyle = "rgba(0,0,0,0.22)";
        ctx.fillRect(RX, RY + cs - bot, cs, bot);
      }
    }
    scene.prev = next;
  }

  function spawnSpark(w, h, now, star) {
    const palette = ["#67eeff", "#a78bfa", "#fde047", "#ffffff"];
    return {
      x: star ? w * (0.18 + Math.random() * 0.64) : w * (0.28 + Math.random() * 0.44),
      y: star ? h * (0.12 + Math.random() * 0.5) : h * (0.36 + Math.random() * 0.4),
      vy: star ? 0 : 12 + Math.random() * 22,
      sway: Math.random() * Math.PI * 2,
      born: now,
      life: star ? 750 + Math.random() * 500 : 2400 + Math.random() * 2600,
      size: star ? 3 : Math.random() < 0.3 ? 7 : 5,
      star,
      color: palette[(Math.random() * palette.length) | 0],
    };
  }

  function paintSparks(now) {
    if (!fxg || !scene) return;
    const w = scene.W / scene.dpr;
    const h = scene.H / scene.dpr;
    fxg.clearRect(0, 0, scene.W, scene.H);
    sparks = sparks.filter((p) => now - p.born < p.life);
    while (sparks.filter((p) => !p.star).length < 32) {
      const p = spawnSpark(w, h, now, false);
      p.born -= Math.random() * p.life * 0.9;
      sparks.push(p);
    }
    if (now > nextStar) {
      sparks.push(spawnSpark(w, h, now, true));
      nextStar = now + 380 + Math.random() * 680;
    }
    for (const p of sparks) {
      const t = (now - p.born) / p.life;
      if (t < 0 || t > 1) continue;
      const env = t < 0.15 ? t / 0.15 : t > 0.7 ? (1 - t) / 0.3 : 1;
      const tw = 0.6 + 0.4 * Math.sin((now - p.born) / 140 + p.sway);
      const a = Math.ceil(env * tw * 4) / 4;
      if (a <= 0) continue;
      fxg.globalAlpha = a;
      fxg.fillStyle = p.color;
      const px = Math.round((p.x + Math.sin((now - p.born) / 700 + p.sway) * 6) * scene.dpr);
      const py = Math.round((p.y - (p.vy * (now - p.born)) / 1000) * scene.dpr);
      const u = Math.round(p.size * scene.dpr);
      if (p.star) {
        fxg.fillRect(px - u, py, u * 3, u);
        fxg.fillRect(px, py - u, u, u * 3);
        fxg.globalAlpha = Math.min(1, a + 0.25);
        fxg.fillStyle = "#ffffff";
        fxg.fillRect(px, py, u, u);
      } else {
        fxg.fillRect(px, py, u, u);
      }
    }
    fxg.globalAlpha = 1;
  }

  let lastFrame = 0;
  function tick(now) {
    requestAnimationFrame(tick);
    if (!scene || document.hidden || state.snapshot?.game_running || reducedMotion) return;
    const gap = scene.waves.length || scene.prev.size ? 16 : 33;
    if (now - lastFrame < gap) return;
    lastFrame = now;
    paintField(now, true);
    paintSparks(now);
  }

  let resizeTimer = 0;
  window.addEventListener("resize", () => {
    clearTimeout(resizeTimer);
    resizeTimer = setTimeout(() => {
      buildScene();
      paintField(performance.now(), false);
    }, 150);
  });

  buildScene();
  paintField(performance.now(), false);
  if (!reducedMotion) requestAnimationFrame(tick);
})();

// ---------- Views, Account Dropdown & Inline Popover Controls ----------
const VIEW_IDS = ["#view-skin", "#view-modpacks", "#view-lan", "#view-settings", "#console-modal", "#news-modal"];

function closePopover() {
  $("#dock-pack-popover").classList.add("hidden");
}

function closeAccountMenu() {
  $("#account-menu").classList.add("hidden");
}

function closeAllViews() {
  VIEW_IDS.forEach((id) => $(id).classList.add("hidden"));
  closePopover();
  closeAccountMenu();
  document.querySelectorAll(".nav-stack .feature-tile").forEach((t) => t.classList.remove("active"));
  $("#tile-modpacks").classList.add("active");
}
window.closeAllViews = closeAllViews;

function openView(viewSelector, tileSelector = null) {
  closeAllViews();
  $(viewSelector).classList.remove("hidden");
  if (tileSelector) {
    document.querySelectorAll(".nav-stack .feature-tile").forEach((t) => t.classList.remove("active"));
    $(tileSelector).classList.add("active");
  }
}

function activateWardrobeTab(tabName) {
  document.querySelectorAll(".wardrobe-tab").forEach((b) => {
    b.classList.toggle("active", b.dataset.wtab === tabName);
  });
  document.querySelectorAll(".wtab-panel").forEach((p) => {
    p.classList.toggle("active", p.id === `wtab-${tabName}`);
  });
}

document.querySelectorAll(".back-to-lobby-btn").forEach((btn) => {
  btn.addEventListener("click", closeAllViews);
});

$("#console-modal").addEventListener("click", (e) => {
  if (e.target === $("#console-modal")) closeAllViews();
});

$("#news-modal").addEventListener("click", (e) => {
  if (e.target === $("#news-modal")) closeAllViews();
});
$("#close-news-modal").addEventListener("click", closeAllViews);

document.addEventListener("click", (e) => {
  const pop = $("#dock-pack-popover");
  if (
    !pop.classList.contains("hidden") &&
    !pop.contains(e.target) &&
    !$("#dock-change-pack-btn").contains(e.target) &&
    !$("#dock-pack-icon").contains(e.target)
  ) {
    closePopover();
  }

  const accMenu = $("#account-menu");
  if (
    !accMenu.classList.contains("hidden") &&
    !accMenu.contains(e.target) &&
    !$("#hud-user-card").contains(e.target)
  ) {
    closeAccountMenu();
  }
});

window.addEventListener("keydown", (e) => {
  if (e.key === "Escape") closeAllViews();
});

// ---------- Account Dropdown Menu ----------
$("#hud-user-card").addEventListener("click", () => {
  $("#account-menu").classList.toggle("hidden");
});

$("#menu-open-skin-btn").addEventListener("click", async () => {
  openView("#view-skin", "#tile-skin");
  activateWardrobeTab("skins");
  await ensureCatalogLoaded();
});

$("#menu-open-settings-btn").addEventListener("click", async () => {
  openView("#view-settings");
  await refreshSystemInfo();
});

// ---------- Auth ----------
document.querySelectorAll(".auth-tab").forEach((btn) => {
  btn.addEventListener("click", () => {
    document.querySelectorAll(".auth-tab").forEach((b) => b.classList.remove("active"));
    btn.classList.add("active");
    state.authMode = btn.dataset.mode;
    const isReg = state.authMode === "register";
    $("#auth-invite-wrap").classList.toggle("hidden", !isReg);
    $("#auth-submit-btn").textContent = isReg ? "▶ Создать аккаунт" : "▶ Войти в лаунчер";
    $("#auth-error").classList.add("hidden");
  });
});

$("#auth-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  $("#auth-error").classList.add("hidden");
  const endpoint = state.authMode === "register" ? "/api/auth/register" : "/api/auth/login";
  const payload = {
    username: $("#auth-username").value.trim(),
    password: $("#auth-password").value,
    server_url: $("#auth-server-url").value.trim(),
  };
  if (state.authMode === "register") {
    payload.invite_code = $("#auth-invite").value.trim();
  }
  try {
    await api(endpoint, { method: "POST", json: payload });
    await bootstrapApp();
  } catch (err) {
    $("#auth-error").textContent = err.message;
    $("#auth-error").classList.remove("hidden");
  }
});

$("#logout-btn").addEventListener("click", async () => {
  await api("/api/auth/logout", { method: "POST" });
  closeAllViews();
  $("#launcher-shell").classList.add("hidden");
  $("#auth-overlay").classList.remove("hidden");
});

// ---------- Navigation & Quick Triggers ----------
function setModpacksMode(mode) {
  const isMods = mode === "mods";
  $("#hub-tab-library")?.classList.toggle("active", !isMods);
  $("#hub-tab-library")?.setAttribute("aria-selected", String(!isMods));
  $("#hub-tab-mods")?.classList.toggle("active", isMods);
  $("#hub-tab-mods")?.setAttribute("aria-selected", String(isMods));
  $("#view-modpacks")?.classList.toggle("mods-mode", isMods);
  if (isMods) {
    setTimeout(() => $("#pack-mods-search")?.focus(), 40);
  }
}

const openModpacksView = async (mode = "library") => {
  openView("#view-modpacks", mode === "mods" ? "#tile-catalog-mods" : "#tile-modpacks");
  setModpacksMode(mode);
  await loadModpacks();
  if (getSelectedPack()) inspectModpack(getSelectedPack().id);
};

$("#tile-modpacks").addEventListener("click", () => openModpacksView("library"));
$("#dock-open-library-btn").addEventListener("click", () => openModpacksView("library"));
$("#tile-catalog-mods").addEventListener("click", () => openModpacksView("mods"));

$("#tile-skin").addEventListener("click", async () => {
  localStorage.setItem("stellaria_skin_seen", "1");
  $("#tile-skin-badge")?.classList.add("hidden");
  $("#tile-skin")?.classList.remove("is-hot");
  openView("#view-skin", "#tile-skin");
  activateWardrobeTab("skins");
  await ensureCatalogLoaded();
});

$("#top-nick-lookup-btn")?.addEventListener("click", () => {
  activateWardrobeTab("nick");
  $("#nick-search-input")?.focus();
});

$("#top-upload-skin-btn")?.addEventListener("click", () => {
  activateWardrobeTab("upload");
  $("#skin-file-input")?.click();
});

$("#hub-tab-library")?.addEventListener("click", () => setModpacksMode("library"));
$("#hub-tab-mods")?.addEventListener("click", () => setModpacksMode("mods"));

const openLanView = async () => {
  openView("#view-lan", "#tile-lan");
  await loadRooms();
};
$("#tile-lan").addEventListener("click", openLanView);
$("#hud-online-btn").addEventListener("click", openLanView);
$("#hero-find-rooms-btn").addEventListener("click", openLanView);
$("#hero-host-world-btn").addEventListener("click", openLanView);

const openSettingsView = async () => {
  openView("#view-settings");
  await refreshSystemInfo();
};
$("#open-settings-btn").addEventListener("click", openSettingsView);
$("#dock-ram-btn").addEventListener("click", openSettingsView);

$("#toggle-console-btn").addEventListener("click", () => openView("#console-modal"));
$("#close-console-modal").addEventListener("click", closeAllViews);

$("#tile-folder").addEventListener("click", () => {
  const pack = getSelectedPack();
  if (!pack) { toast("Сначала выберите сборку"); return; }
  window.openPackFolder(pack.slug);
});

// Hero 3D Pose Button right in Lobby
const POSE_LABELS = {
  idle: "✦ Дэб",
  hero: "✦ Ходьба",
  walk: "✦ Привет",
  wave: "✦ Стоит",
};
const POSE_BTN_IDS = {
  idle: "#pose-idle-btn",
  hero: "#pose-hero-btn",
  walk: "#pose-walk-btn",
  wave: "#pose-wave-btn",
};

$("#hero-pose-btn").addEventListener("click", () => {
  if (!state.skinViewer) return;
  const newPose = state.skinViewer.nextPose();
  state.wardrobeViewer?.setPose(newPose);
  $("#hero-pose-label").textContent = POSE_LABELS[newPose] || "🕺 Поза";
  setActivePoseBtn(POSE_BTN_IDS[newPose] || "#pose-idle-btn");
});

// ---------- Right News & Changelog Feed (editable from /admin) ----------
function newsTagClass(tag) {
  const t = String(tag || "").toUpperCase();
  if (t.includes("СБОР") || t.includes("МОД")) return "tag-pack";
  if (t.includes("ВАЖН") || t.includes("СЕРВ")) return "tag-warn";
  if (t.includes("ИНФ")) return "tag-info";
  return "";
}

function fmtShortDate(iso) {
  if (!iso) return "";
  try {
    return new Date(iso).toLocaleDateString("ru-RU", { day: "numeric", month: "short" });
  } catch {
    return "";
  }
}

async function loadNews() {
  try {
    const res = await api("/api/news");
    state.news = res.news || [];
  } catch {
    state.news = [];
  }
  renderLobbyNews();
}

function renderLobbyNews() {
  const box = $("#lobby-news-list");
  const dots = $("#lobby-news-dots");
  if (!state.news.length) {
    box.innerHTML = `
      <div class="news-item-card tag-info">
        <div class="news-item-meta">
          <span class="news-tag-pill">STELLARIA ORBIT</span>
          <span class="news-date">2026</span>
        </div>
        <div class="news-item-title">Орбитальный хаб готов</div>
        <div class="news-item-body">Выбери сборку внизу или настрой 3D-скин с объёмными слоями.</div>
      </div>`;
    if (dots) dots.innerHTML = `<span class="on"></span>`;
    return;
  }
  box.innerHTML = state.news
    .map((n, idx) => {
      const cls = newsTagClass(n.tag);
      const pin = n.pinned ? "★ " : "";
      const dateStr = fmtShortDate(n.created_at);
      return `
      <button type="button" class="news-item-card ${cls}" onclick="openNewsModal(${idx})">
        <div class="news-item-meta">
          <span class="news-tag-pill">${pin}${escapeHtml(n.tag || "ОБНОВЛЕНИЕ")}</span>
          <span class="news-date">${escapeHtml(dateStr)}</span>
        </div>
        <div class="news-item-title">${escapeHtml(n.title)}</div>
        ${n.body ? `<div class="news-item-body">${escapeHtml(n.body)}</div>` : ""}
      </button>`;
    })
    .join("");
  if (dots) {
    const nDots = Math.min(5, Math.max(1, state.news.length));
    dots.innerHTML = Array.from({ length: nDots }, (_, i) => `<span class="${i === 0 ? "on" : ""}"></span>`).join("");
  }
}

window.openNewsModal = (idx) => {
  const item = state.news[idx];
  if (!item) return;
  $("#news-modal-tag").textContent = (item.pinned ? "📌 " : "") + (item.tag || "ОБНОВЛЕНИЕ");
  $("#news-modal-date").textContent = fmtShortDate(item.created_at);
  $("#news-modal-title").textContent = item.title || "";
  $("#news-modal-body").textContent = item.body || "Без дополнительного текста.";
  openView("#news-modal");
};

$("#refresh-lobby-news-btn").addEventListener("click", async () => {
  await loadNews();
  toast("Лента новостей обновлена");
});

// Inline Modpack Switcher Popover
function toggleDockPopover() {
  const pop = $("#dock-pack-popover");
  const opening = pop.classList.contains("hidden");
  if (opening) {
    renderPopoverList();
    pop.classList.remove("hidden");
  } else {
    pop.classList.add("hidden");
  }
}
$("#dock-change-pack-btn").addEventListener("click", toggleDockPopover);
$("#dock-pack-icon").addEventListener("click", toggleDockPopover);

// ---------- Bootstrap & State ----------
async function bootstrapApp() {
  console.log("[bootstrap] start");
  const snap = await api("/api/state");
  state.snapshot = snap;
  console.log("[bootstrap] state ok, auth:", !!(snap.auth && snap.auth.access_token), "user:", snap.auth && snap.auth.user && snap.auth.user.username);
  $("#auth-server-url").value = snap.server_url || "http://127.0.0.1:8765";

  if (!snap.auth || !snap.auth.access_token || !snap.auth.user) {
    console.log("[bootstrap] no auth -> overlay");
    $("#launcher-shell").classList.add("hidden");
    $("#auth-overlay").classList.remove("hidden");
    return;
  }

  try {
    const me = await api("/api/auth/me");
    snap.auth.user = me.user;
    console.log("[bootstrap] auth/me ok:", me.user && me.user.username);
  } catch (e) {
    console.error("[bootstrap] auth/me FAILED:", e);
    $("#launcher-shell").classList.add("hidden");
    $("#auth-overlay").classList.remove("hidden");
    return;
  }

  $("#auth-overlay").classList.add("hidden");
  $("#launcher-shell").classList.remove("hidden");

  if (!state.skinViewer) {
    state.skinViewer = new SkinViewer3D($("#skin-3d-canvas"), {
      initialPose: "idle",
      initialYaw: -0.44,
    });
  }
  if (!state.wardrobeViewer) {
    state.wardrobeViewer = new SkinViewer3D($("#wardrobe-3d-canvas"), {
      initialPose: "idle",
      initialYaw: -0.38,
    });
  }
  applySnapshot(snap);
  if (localStorage.getItem("stellaria_skin_seen") === "1") {
    $("#tile-skin-badge")?.classList.add("hidden");
    $("#tile-skin")?.classList.remove("is-hot");
  }
  window.drawPixelHead?.($("#hud-head-steve"), null, "steve");
  window.drawPixelHead?.($("#hud-head-alex"), null, "alex");
  await Promise.all([loadModpacks(), loadRooms(), loadNews()]);
  connectSSE();
}

function getSelectedPack() {
  if (!state.modpacks.length) return null;
  return state.modpacks.find((p) => p.id === state.selectedPackId) || state.modpacks[0];
}

function selectPack(packId) {
  state.selectedPackId = packId;
  localStorage.setItem("stellaria_selected_pack", packId);
  renderSelectedPack();
  renderPopoverList();
  renderModpacksList();
}
window.selectPack = selectPack;

function renderPopoverList() {
  const box = $("#dock-popover-list");
  if (!state.modpacks.length) {
    box.innerHTML = `<div class="meta-text">Сборок пока нет. Загрузите сборку в веб-админке.</div>`;
    return;
  }
  const baseUrl = (state.snapshot?.server_url || "").replace(/\/$/, "");
  const activeId = getSelectedPack()?.id;
  box.innerHTML = state.modpacks
    .map((p) => {
      const imgUrl = p.icon_url
        ? `${baseUrl}${p.icon_url}?t=${encodeURIComponent(p.updated_at || p.revision)}`
        : `/static/assets/pack_default.png`;
      const isSel = p.id === activeId;
      return `
      <button type="button" class="popover-item ${isSel ? "active" : ""}" onclick="selectPack('${p.id}'); closeAllViews();">
        <div class="popover-item-icon"><img src="${imgUrl}" alt="" /></div>
        <div style="flex:1; min-width:0;">
          <div style="font-weight:900; font-size:14px;">${escapeHtml(p.name)}</div>
          <div class="meta-text">${escapeHtml(p.mc_version)} · ${escapeHtml(p.loader)} · ${p.file_count} файлов</div>
        </div>
        <span style="font-weight:900; color:${isSel ? "#facc15" : "#9ca3af"};">${isSel ? "✓ Выбрана" : "Выбрать"}</span>
      </button>`;
    })
    .join("");
}

function renderSelectedPack() {
  const pack = getSelectedPack();
  const baseUrl = (state.snapshot?.server_url || "").replace(/\/$/, "");
  const running = !!state.snapshot?.game_running;

  const packImg = $("#dock-pack-img");
  const packLetter = $("#dock-pack-letter");
  const srcTag = $("#dock-source-tag");

  $("#user-pack-count").textContent = String(Math.max(1, state.modpacks.length));

  if (!pack) {
    packImg.src = "/static/assets/pack_default.png";
    packImg.classList.remove("hidden");
    packLetter.classList.add("hidden");
    $("#dock-pack-name").textContent = "Нет сборок";
    $("#dock-pack-meta").textContent = "Добавьте сборку в веб-админке";
    srcTag.textContent = "👑 Stellaria";
    $("#tile-packs-sub").textContent = "Добавьте сборку";
    $("#tile-mods-pill").textContent = "✦ 16 образов";
    $("#tile-mods-sub").textContent = "Каталог скинов";
    $("#tile-mods-count").textContent = "16";
  } else {
    packImg.src = pack.icon_url
      ? `${baseUrl}${pack.icon_url}?t=${encodeURIComponent(pack.updated_at || pack.revision)}`
      : "/static/assets/pack_default.png";
    packImg.classList.remove("hidden");
    packLetter.classList.add("hidden");

    $("#dock-pack-name").textContent = pack.name;
    $("#dock-pack-meta").textContent = `${pack.mc_version} · ${pack.loader}`;
    if (pack.source_type === "modrinth") {
      srcTag.textContent = "👑 Modrinth";
    } else if (pack.source_type === "curseforge") {
      srcTag.textContent = "👑 CurseForge";
    } else {
      srcTag.textContent = "👑 Stellaria";
    }
    $("#tile-packs-sub").textContent = `${pack.name} · v${pack.revision}`;
    $("#tile-mods-pill").textContent = `✦ ${pack.file_count || 0} файлов`;
    $("#tile-mods-sub").textContent = pack.loader;
    $("#tile-mods-count").textContent = String(pack.file_count || 0);
  }

  const playBtn = $("#main-play-btn");
  playBtn.classList.toggle("is-running", running);
  if (running) {
    $("#main-play-label").textContent = "В игре";
    $("#play-sub-label").textContent = "Остановить";
    $("#play-mini-fill").style.width = "100%";
  } else if (pack && !pack.installed) {
    $("#main-play-label").textContent = "Играть";
    $("#play-sub-label").textContent = fmtBytes(pack.total_size);
    $("#play-mini-fill").style.width = "35%";
  } else {
    $("#main-play-label").textContent = "Играть";
    $("#play-sub-label").textContent = pack ? pack.mc_version : "Готово";
    $("#play-mini-fill").style.width = "100%";
  }

  setProgressDisplay(state.snapshot?.progress?.message, state.snapshot?.progress?.percent);
}

function setProgressDisplay(message, percent) {
  const pct = Number(percent || 0);
  $("#progress-bar").style.width = `${pct}%`;
  const pctEl = $("#progress-pct");
  const statusEl = $("#dock-status-line");
  const hudUpdateEl = $("#hud-update-text");
  const pack = getSelectedPack();

  if (state.snapshot?.game_running) {
    statusEl.textContent = "● Minecraft запущен";
    hudUpdateEl.textContent = "Игра запущена · Логи активны";
    pctEl.classList.add("hidden");
    return;
  }
  if (message && pct > 0 && pct < 100) {
    statusEl.textContent = message;
    hudUpdateEl.textContent = `${message} (${pct}%)`;
    pctEl.textContent = `${pct}%`;
    pctEl.classList.remove("hidden");
    $("#play-mini-fill").style.width = `${pct}%`;
    return;
  }
  pctEl.classList.add("hidden");
  if (!pack) {
    statusEl.textContent = "Откройте /admin для загрузки сборок";
    hudUpdateEl.textContent = "Сборок на сервере пока нет";
  } else if (pack.needs_update) {
    statusEl.textContent = "⬇ Доступно обновление сборки";
    hudUpdateEl.textContent = `Доступно обновление rev.${pack.revision}`;
  } else if (pack.installed) {
    statusEl.textContent = "✓ Сборка готова к запуску";
    hudUpdateEl.textContent = `Сборка актуальна · rev.${pack.revision}`;
  } else {
    statusEl.textContent = "⬇ Скачается автоматически при старте";
    hudUpdateEl.textContent = `Готова к установке (${fmtBytes(pack.total_size)})`;
  }
}

function syncViewersToUser() {
  const user = state.snapshot?.auth?.user;
  const baseUrl = (state.snapshot?.server_url || "").replace(/\/$/, "");
  const skinUrl = user?.skin_url ? `${baseUrl}${user.skin_url}` : null;
  const capeUrl = user?.cape_url ? `${baseUrl}${user.cape_url}` : null;
  const isSlim = user?.skin_model === "slim";

  drawSidebarFace(skinUrl);
  state.skinViewer?.setSkin(skinUrl, isSlim);
  state.skinViewer?.setCape(capeUrl);

  if (!state.pendingPreview) {
    state.wardrobeViewer?.setSkin(skinUrl, isSlim);
    state.wardrobeViewer?.setCape(capeUrl);
  }
}

function applySnapshot(snap) {
  state.snapshot = snap;
  const user = snap.auth?.user;
  if (user) {
    $("#sidebar-username").textContent = user.username;
    const radio = document.querySelector(`input[name="skin-model"][value="${user.skin_model || "classic"}"]`);
    if (radio) radio.checked = true;
  }
  syncViewersToUser();

  const ramMb = snap.ram_mb || 4096;
  $("#set-ram-range").value = ramMb;
  updateRamLabel(ramMb);
  $("#dock-ram-label").textContent = `${(ramMb / 1024).toFixed(1)} ГБ`;
  $("#set-server-url").value = snap.server_url || "";
  $("#set-auto-lan").checked = !!snap.auto_lan_share;
  $("#set-lan-broadcast").checked = snap.lan_broadcast !== false;
  $("#set-jvm-args").value = snap.jvm_args || "";
  $("#set-java-override").value = snap.java_override || "";
  $("#set-data-dir").textContent = snap.data_dir || "";

  updateGameRunning(snap.game_running);
  updateLanState(snap);

  if (snap.logs?.length) {
    $("#console-output").textContent = snap.logs.join("\n");
  }
  renderSelectedPack();
}

function updateGameRunning(running) {
  if (state.snapshot) state.snapshot.game_running = !!running;
  $("#running-dot").classList.toggle("hidden", !running);
  $("#stop-game-btn").classList.toggle("hidden", !running);
  renderSelectedPack();
}

function updateLanState(snap) {
  const detPort = snap.detected_lan_port;
  const showDet = !!detPort && !snap.host_room;
  $("#detected-lan-banner").classList.toggle("hidden", !showDet);
  $("#lan-live-detected").classList.toggle("hidden", !showDet);
  if (detPort) {
    $("#detected-port-value").textContent = detPort;
    $("#detected-port-banner-val").textContent = detPort;
    if (!$("#host-port-input").value) {
      $("#host-port-input").value = detPort;
    }
  }

  const hostRoom = snap.host_room;
  $("#host-active-box").classList.toggle("hidden", !hostRoom);
  $("#host-start-btn").classList.toggle("hidden", !!hostRoom);
  $("#host-stop-btn").classList.toggle("hidden", !hostRoom);
  if (hostRoom) {
    $("#host-active-name").textContent = hostRoom.name;
    $("#host-active-port").textContent = hostRoom.local_port;
  }

  const guestRoom = snap.guest_room;
  $("#guest-active-box").classList.toggle("hidden", !guestRoom);
  $("#lan-live-guest").classList.toggle("hidden", !guestRoom);
  if (guestRoom) {
    $("#guest-room-title").textContent = `${guestRoom.name} (${guestRoom.host_username || "друг"})`;
    $("#guest-local-addr").textContent = guestRoom.address;
    $("#live-guest-addr").textContent = guestRoom.address;
  }

  $("#lan-live-pill").classList.toggle("hidden", !showDet && !guestRoom);
  const hasAlert = showDet || (state.rooms && state.rooms.length > 0);
  $("#tile-lan-badge").classList.toggle("hidden", !hasAlert);
  $("#tile-lan-ring")?.classList.toggle("hidden", !hasAlert && !hostRoom && !guestRoom);

  const kpiTunnel = $("#lan-kpi-tunnel");
  const kpiPort = $("#lan-kpi-port");
  const kpiPack = $("#lan-kpi-pack");
  const heroTitle = $("#lan-hero-title");
  const heroAddr = $("#lan-hero-addr-text");
  if (kpiTunnel) {
    const active = !!hostRoom || !!guestRoom;
    kpiTunnel.textContent = hostRoom ? "Хост" : guestRoom ? "Подкл." : "Готов";
    setSegBar("#lan-kpi-tunnel-bar", active ? 10 : 4);
  }
  if (kpiPort) {
    const p = hostRoom?.local_port || detPort || "—";
    kpiPort.textContent = String(p);
    setSegBar("#lan-kpi-port-bar", p !== "—" ? 8 : 0);
  }
  if (kpiPack) {
    const pk = getSelectedPack();
    kpiPack.textContent = pk ? pk.mc_version : "Авто";
    setSegBar("#lan-kpi-pack-bar", pk ? 9 : 2);
  }
  if (heroTitle) {
    heroTitle.textContent = hostRoom ? hostRoom.name : guestRoom ? guestRoom.name : "Орбитальный LAN-туннель";
  }
  if (heroAddr) {
    heroAddr.textContent = guestRoom ? guestRoom.address : hostRoom ? `127.0.0.1:${hostRoom.local_port}` : detPort ? `127.0.0.1:${detPort}` : "Готов к подключению";
  }
}

function setSegBar(selector, filledCount) {
  const bar = $(selector);
  if (!bar) return;
  const items = bar.querySelectorAll("i");
  items.forEach((el, idx) => el.classList.toggle("on", idx < filledCount));
}

function drawSidebarFace(skinUrl) {
  const c = $("#sidebar-face");
  const ctx = c.getContext("2d");
  ctx.imageSmoothingEnabled = false;
  const src = skinUrl || "/static/assets/steve.png";
  const img = new Image();
  img.crossOrigin = "anonymous";
  img.onload = () => {
    const s = img.width / 64;
    ctx.clearRect(0, 0, 8, 8);
    ctx.drawImage(img, 8 * s, 8 * s, 8 * s, 8 * s, 0, 0, 8, 8);
    ctx.drawImage(img, 40 * s, 8 * s, 8 * s, 8 * s, 0, 0, 8, 8);
  };
  img.src = src;
}

// ---------- SSE Events ----------
let eventSource = null;
function connectSSE() {
  if (eventSource) eventSource.close();
  eventSource = new EventSource("/api/events");
  eventSource.onmessage = (ev) => {
    try {
      const msg = JSON.parse(ev.data);
      if (msg.type === "progress") {
        if (!state.snapshot.progress) state.snapshot.progress = {};
        state.snapshot.progress.message = msg.data.message;
        state.snapshot.progress.percent = msg.data.percent;
        setProgressDisplay(msg.data.message, msg.data.percent);
      } else if (msg.type === "log") {
        const pre = $("#console-output");
        pre.textContent += (pre.textContent ? "\n" : "") + msg.data.line;
        pre.scrollTop = pre.scrollHeight;
      } else if (msg.type === "game_state") {
        updateGameRunning(msg.data.running);
      } else if (msg.type === "lan_port_detected") {
        state.snapshot.detected_lan_port = msg.data.port;
        updateLanState(state.snapshot);
        toast(`Обнаружен локальный мир на порту ${msg.data.port}`);
      } else if (msg.type === "lan_state") {
        Object.assign(state.snapshot, msg.data);
        updateLanState(state.snapshot);
      } else if (msg.type === "auth") {
        state.snapshot.auth = msg.data;
        applySnapshot(state.snapshot);
      }
    } catch {}
  };
}

// ---------- Modpacks Library ----------
async function loadModpacks() {
  try {
    const data = await api("/api/modpacks");
    state.modpacks = data.modpacks || [];
    $("#server-status-text").textContent = "Аккаунт Stellaria";
    if (!state.modpacks.some((p) => p.id === state.selectedPackId)) {
      state.selectedPackId = state.modpacks[0]?.id || "";
    }
  } catch (err) {
    $("#server-status-text").textContent = "Сервер оффлайн";
    $("#modpacks-grid").innerHTML = `<div class="block-box meta-text">Не удалось загрузить сборки: ${escapeHtml(err.message)}</div>`;
    renderSelectedPack();
    return;
  }

  const sel = $("#host-pack-select");
  sel.innerHTML = `<option value="">Любая / Без привязки</option>` +
    state.modpacks.map((p) => `<option value="${p.id}">${escapeHtml(p.name)} (${escapeHtml(p.mc_version)})</option>`).join("");

  renderSelectedPack();
  renderPopoverList();
  renderModpacksList();
}

function renderModpacksList() {
  const list = $("#modpacks-grid");
  if (!state.modpacks.length) {
    list.innerHTML = `<div class="block-box meta-text">Админ ещё не добавил ни одной сборки.</div>`;
    return;
  }
  const baseUrl = (state.snapshot?.server_url || "").replace(/\/$/, "");
  const activeInspect = state.inspectedPackId || getSelectedPack()?.id;
  list.innerHTML = state.modpacks
    .map((p) => {
      const iconSrc = p.icon_url
        ? `${baseUrl}${p.icon_url}?t=${encodeURIComponent(p.updated_at || p.revision)}`
        : "/static/assets/pack_default.png";
      return `
      <button type="button" class="pack-list-item ${p.id === activeInspect ? "active" : ""}" onclick="inspectModpack('${p.id}')">
        <div class="pack-icon"><img src="${iconSrc}" alt="" /></div>
        <div style="flex:1; min-width:0;">
          <div style="font-weight:900; font-size:14.5px; white-space:nowrap; overflow:hidden; text-overflow:ellipsis;">${escapeHtml(p.name)}</div>
          <div class="meta-text">${escapeHtml(p.mc_version)} · ${escapeHtml(p.loader)}</div>
          <div class="meta-text">${p.needs_update ? "⬇ Есть обновление" : p.installed ? "✓ Установлена" : fmtBytes(p.total_size)}</div>
        </div>
      </button>`;
    })
    .join("");
}

window.inspectModpack = async (packId) => {
  state.inspectedPackId = packId;
  renderModpacksList();
  const pack = state.modpacks.find((p) => p.id === packId);
  if (!pack) return;

  $("#pack-detail-empty").classList.add("hidden");
  $("#pack-detail-panel").classList.remove("hidden");

  const baseUrl = (state.snapshot?.server_url || "").replace(/\/$/, "");
  const coverEl = $("#detail-cover");
  const coverUrl = pack.icon_url
    ? `${baseUrl}${pack.icon_url}?t=${encodeURIComponent(pack.updated_at || pack.revision)}`
    : "/static/assets/pack_default.png";
  coverEl.innerHTML = `<img src="${coverUrl}" alt="" />`;

  $("#detail-name").textContent = pack.name;
  $("#detail-desc").textContent = pack.description || "Готовая сборка от администратора Stellaria.";
  const srcBadge = pack.source_type === "modrinth"
    ? `<span class="badge cyan">Modrinth</span>`
    : pack.source_type === "curseforge"
    ? `<span class="badge gold">CurseForge</span>`
    : `<span class="badge">Stellaria</span>`;
  $("#detail-badges").innerHTML = `
    <span class="badge purple">MC ${escapeHtml(pack.mc_version)}</span>
    <span class="badge">${escapeHtml(pack.loader)}</span>
    <span class="badge cyan">LAN: ${escapeHtml(pack.lan_mod)}</span>
    ${srcBadge}
    <span class="badge">rev.${pack.revision}</span>
  `;

  $("#detail-play-btn").onclick = () => window.playPack(pack.id);
  $("#detail-select-btn").onclick = () => { selectPack(pack.id); toast(`Выбрана сборка «${pack.name}»`); };
  $("#detail-sync-btn").onclick = () => window.syncPack(pack.id);
  $("#detail-folder-btn").onclick = () => window.openPackFolder(pack.slug);

  $("#detail-stat-files").textContent = String(pack.file_count || 0);
  $("#detail-stat-mods").textContent = "...";
  $("#detail-stat-worlds").textContent = "...";
  $("#detail-stat-shots").textContent = "...";
  $("#pack-mods-list").innerHTML = `<div class="meta-text">Загрузка состава сборки...</div>`;

  try {
    const details = await api(`/api/modpacks/${packId}/details`);
    state.inspectedDetails = details;
    $("#detail-stat-files").textContent = String(details.files.length);
    $("#detail-stat-mods").textContent = String(details.mods.length);
    $("#detail-stat-worlds").textContent = String(details.worlds.length);
    $("#detail-stat-shots").textContent = String(details.screenshots_count);
    renderPackModsList();
  } catch (err) {
    $("#pack-mods-list").innerHTML = `<div class="meta-text">Ошибка загрузки состава: ${escapeHtml(err.message)}</div>`;
  }
};

function renderPackModsList() {
  const details = state.inspectedDetails;
  if (!details) return;
  const q = ($("#pack-mods-search").value || "").trim().toLowerCase();
  const items = details.mods.length ? details.mods : details.files;
  const filtered = q ? items.filter((f) => f.path.toLowerCase().includes(q)) : items;

  const box = $("#pack-mods-list");
  if (!filtered.length) {
    box.innerHTML = `<div class="meta-text">Файлы не найдены.</div>`;
    return;
  }
  box.innerHTML = filtered
    .slice(0, 200)
    .map(
      (f) => `
      <div class="mod-row">
        <span>${escapeHtml(f.name || f.path)}</span>
        <span class="meta-text">${fmtBytes(f.size)} · ${f.source === "cdn" ? "CDN" : "Сервер"}</span>
      </div>`
    )
    .join("");
}

$("#pack-mods-search").addEventListener("input", renderPackModsList);
$("#refresh-packs-btn").addEventListener("click", loadModpacks);

$("#main-play-btn").addEventListener("click", async () => {
  if (state.snapshot?.game_running) {
    await api("/api/game/stop", { method: "POST" });
    toast("Остановка игры...");
    return;
  }
  const pack = getSelectedPack();
  if (!pack) {
    toast("Нет доступных сборок — загрузите в веб-админке");
    return;
  }
  await window.playPack(pack.id);
});

$("#quick-sync-btn").addEventListener("click", async () => {
  await loadModpacks();
  const pack = getSelectedPack();
  if (!pack) {
    toast("Список сборок обновлён");
    return;
  }
  await window.syncPack(pack.id);
});

window.playPack = async (packId, quickJoinAddress = "") => {
  selectPack(packId);
  closeAllViews();
  try {
    await api(`/api/modpacks/${packId}/play`, {
      method: "POST",
      json: { quick_join_address: quickJoinAddress },
    });
    toast("Запуск игры начат");
    loadModpacks();
  } catch (err) {
    toast(`Ошибка: ${err.message}`);
  }
};

window.syncPack = async (packId) => {
  try {
    const res = await api(`/api/modpacks/${packId}/sync`, { method: "POST" });
    toast(`Синхронизировано! Обновлено файлов: ${res.downloaded_count}`);
    await loadModpacks();
    if (state.inspectedPackId === packId && !$("#view-modpacks").classList.contains("hidden")) {
      inspectModpack(packId);
    }
  } catch (err) {
    toast(`Ошибка синхронизации: ${err.message}`);
  }
};

window.openPackFolder = async (slug) => {
  await api(`/api/modpacks/${encodeURIComponent(slug)}/open-folder`, { method: "POST" });
};

$("#stop-game-btn").addEventListener("click", async () => {
  await api("/api/game/stop", { method: "POST" });
  toast("Остановка игры...");
});

$("#clear-console-btn").addEventListener("click", () => {
  $("#console-output").textContent = "";
});

// ---------- Wardrobe: Skin & Cape Catalog + Nickname Lookup ----------
document.querySelectorAll(".wardrobe-tab").forEach((btn) => {
  btn.addEventListener("click", () => activateWardrobeTab(btn.dataset.wtab));
});

document.querySelectorAll(".filter-pill").forEach((btn) => {
  btn.addEventListener("click", () => {
    document.querySelectorAll(".filter-pill").forEach((b) => b.classList.remove("active"));
    btn.classList.add("active");
    state.skinCategory = btn.dataset.cat;
    renderSkinsCatalog();
  });
});

async function ensureCatalogLoaded() {
  if (!state.catalogSkins.length) {
    const res = await api("/api/catalog/skins");
    state.catalogSkins = res.skins || [];
    renderSkinsCatalog();
  }
  if (!state.catalogCapes.length) {
    const res = await api("/api/catalog/capes");
    state.catalogCapes = res.capes || [];
    renderCapesCatalog();
  }
}

function drawSkinFrontBody(canvas, url) {
  const ctx = canvas.getContext("2d");
  ctx.imageSmoothingEnabled = false;
  const img = new Image();
  img.crossOrigin = "anonymous";
  img.onload = () => {
    const s = img.width / 64;
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(img, 8 * s, 8 * s, 8 * s, 8 * s, 16, 4, 32, 32);
    ctx.drawImage(img, 40 * s, 8 * s, 8 * s, 8 * s, 15, 3, 34, 34);
    ctx.drawImage(img, 20 * s, 20 * s, 8 * s, 12 * s, 16, 36, 32, 48);
    ctx.drawImage(img, 44 * s, 20 * s, 4 * s, 12 * s, 0, 36, 16, 48);
    ctx.drawImage(img, 36 * s, 52 * s, 4 * s, 12 * s, 48, 36, 16, 48);
    ctx.drawImage(img, 4 * s, 20 * s, 4 * s, 12 * s, 16, 84, 16, 44);
    ctx.drawImage(img, 20 * s, 52 * s, 4 * s, 12 * s, 32, 84, 16, 44);
  };
  img.src = url;
}

function drawCapeFront(canvas, url) {
  const ctx = canvas.getContext("2d");
  ctx.imageSmoothingEnabled = false;
  const img = new Image();
  img.crossOrigin = "anonymous";
  img.onload = () => {
    const s = img.width / 64;
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    ctx.drawImage(img, 1 * s, 1 * s, 10 * s, 16 * s, 10, 8, 44, 72);
  };
  img.src = url;
}

const RARITY_META = {
  stellaria: { cls: "rarity-cosmic", label: "Космос" },
  fantasy: { cls: "rarity-epic", label: "Эпик" },
  modern: { cls: "rarity-rare", label: "Редкий" },
  mobs: { cls: "rarity-common", label: "Классика" },
};

function renderSkinsCatalog() {
  const grid = $("#catalog-skins-grid");
  const filtered = state.skinCategory === "all"
    ? state.catalogSkins
    : state.catalogSkins.filter((s) => s.category === state.skinCategory);

  grid.innerHTML = filtered
    .map(
      (s) => {
        const rar = RARITY_META[s.category] || { cls: "rarity-common", label: "Скин" };
        return `
      <div class="catalog-card ${rar.cls}">
        <span class="rarity-pill">${rar.label}</span>
        <canvas id="cat-skin-${s.id}" class="catalog-preview-canvas" width="64" height="128"></canvas>
        <div class="catalog-card-title">${escapeHtml(s.name)}</div>
        <div class="meta-text">${s.model === "slim" ? "Slim (3px)" : "Classic (4px)"}</div>
        <div class="catalog-card-actions">
          <button type="button" class="mc-btn mc-btn-dark btn-xs" onclick="previewCatalogSkin('${s.id}')">Примерить</button>
          <button type="button" class="mc-btn mc-btn-emerald btn-xs" onclick="applyCatalogSkin('${s.id}')">Надеть</button>
        </div>
      </div>`;
      }
    )
    .join("");

  filtered.forEach((s) => {
    const c = document.getElementById(`cat-skin-${s.id}`);
    if (c) drawSkinFrontBody(c, s.preview_url);
  });
}

function renderCapesCatalog() {
  const grid = $("#catalog-capes-grid");
  grid.innerHTML = state.catalogCapes
    .map(
      (c) => `
      <div class="catalog-card">
        <canvas id="cat-cape-${c.id}" class="catalog-preview-canvas" width="64" height="90"></canvas>
        <div class="catalog-card-title">${escapeHtml(c.name)}</div>
        <div class="catalog-card-actions">
          <button type="button" class="mc-btn mc-btn-dark btn-xs" onclick="previewCatalogCape('${c.id}')">Примерить</button>
          <button type="button" class="mc-btn mc-btn-crimson btn-xs" onclick="applyCatalogCape('${c.id}')">Надеть</button>
        </div>
      </div>`
    )
    .join("");

  state.catalogCapes.forEach((c) => {
    const canvas = document.getElementById(`cat-cape-${c.id}`);
    if (canvas) drawCapeFront(canvas, c.preview_url);
  });
}

function setPendingPreview(preview) {
  state.pendingPreview = preview;
  const bar = $("#wardrobe-preview-banner");
  if (!preview) {
    bar.classList.add("hidden");
    syncViewersToUser();
    return;
  }
  $("#wardrobe-preview-label").textContent = preview.label;
  bar.classList.remove("hidden");
}

window.previewCatalogSkin = (presetId) => {
  const s = state.catalogSkins.find((x) => x.id === presetId);
  if (!s) return;
  state.wardrobeViewer?.setSkin(s.preview_url, s.model === "slim");
  if (state.wardrobeViewer) state.wardrobeViewer.yaw = -0.38;
  setPendingPreview({ type: "preset-skin", id: presetId, model: s.model, label: s.name });
};

window.applyCatalogSkin = async (presetId) => {
  try {
    const res = await api("/api/skins/apply-preset", { method: "POST", json: { preset_id: presetId } });
    state.snapshot.auth.user = res.user;
    setPendingPreview(null);
    applySnapshot(state.snapshot);
    toast("Скин установлен!");
  } catch (err) {
    toast(`Ошибка: ${err.message}`);
  }
};

window.previewCatalogCape = (capeId) => {
  const c = state.catalogCapes.find((x) => x.id === capeId);
  if (!c) return;
  state.wardrobeViewer?.setCape(c.preview_url);
  if (state.wardrobeViewer) state.wardrobeViewer.yaw = Math.PI - 0.35;
  setPendingPreview({ type: "preset-cape", id: capeId, label: c.name });
};

window.applyCatalogCape = async (capeId) => {
  try {
    const res = await api("/api/capes/apply-preset", { method: "POST", json: { cape_id: capeId } });
    state.snapshot.auth.user = res.user;
    setPendingPreview(null);
    applySnapshot(state.snapshot);
    toast("Плащ установлен!");
  } catch (err) {
    toast(`Ошибка: ${err.message}`);
  }
};

$("#cancel-preview-btn").addEventListener("click", () => setPendingPreview(null));
$("#apply-preview-btn").addEventListener("click", async () => {
  const p = state.pendingPreview;
  if (!p) return;
  if (p.type === "preset-skin") await window.applyCatalogSkin(p.id);
  else if (p.type === "preset-cape") await window.applyCatalogCape(p.id);
  else if (p.type === "base64-skin") await applyNickLookupSkin();
});

// Nickname lookup
async function searchNickname(nick) {
  const clean = (nick || "").trim();
  if (!clean) { toast("Введите ник игрока"); return; }
  $("#nick-search-btn").disabled = true;
  $("#nick-search-btn").textContent = "Поиск...";
  try {
    const data = await api(`/api/skins/lookup/${encodeURIComponent(clean)}`);
    state.nickLookupResult = data;
    const dataUrl = `data:image/png;base64,${data.skin_b64}`;
    $("#nick-res-name").textContent = data.username;
    $("#nick-res-meta").textContent = `${data.source} · ${data.model}${data.cape_b64 ? " + плащ" : ""}`;
    drawSkinFrontBody($("#nick-res-canvas"), dataUrl);
    $("#nick-result-box").classList.remove("hidden");
  } catch (err) {
    toast(err.message);
    $("#nick-result-box").classList.add("hidden");
  } finally {
    $("#nick-search-btn").disabled = false;
    $("#nick-search-btn").textContent = "Найти";
  }
}

async function applyNickLookupSkin() {
  const d = state.nickLookupResult;
  if (!d) return;
  try {
    const res = await api("/api/skins/apply-base64", {
      method: "POST",
      json: { skin_b64: d.skin_b64, model: d.model, cape_b64: d.cape_b64 || "" },
    });
    state.snapshot.auth.user = res.user;
    setPendingPreview(null);
    applySnapshot(state.snapshot);
    toast(`Скин ${d.username} установлен!`);
  } catch (err) {
    toast(`Ошибка: ${err.message}`);
  }
}

$("#nick-search-btn").addEventListener("click", () => searchNickname($("#nick-search-input").value));
$("#nick-search-input").addEventListener("keydown", (e) => {
  if (e.key === "Enter") { e.preventDefault(); searchNickname($("#nick-search-input").value); }
});
document.querySelectorAll(".nick-chip").forEach((btn) => {
  btn.addEventListener("click", () => {
    $("#nick-search-input").value = btn.dataset.nick;
    searchNickname(btn.dataset.nick);
  });
});

$("#nick-try-btn").addEventListener("click", () => {
  const d = state.nickLookupResult;
  if (!d) return;
  state.wardrobeViewer?.setSkin(`data:image/png;base64,${d.skin_b64}`, d.model === "slim");
  if (d.cape_b64) state.wardrobeViewer?.setCape(`data:image/png;base64,${d.cape_b64}`);
  setPendingPreview({ type: "base64-skin", label: d.username });
});
$("#nick-apply-btn").addEventListener("click", applyNickLookupSkin);

// 3D Poses
function setActivePoseBtn(btnId) {
  ["#pose-idle-btn", "#pose-walk-btn", "#pose-wave-btn", "#pose-hero-btn"].forEach((id) => {
    $(id).classList.toggle("active", id === btnId);
  });
}
function applyPoseToViewers(pose, btnId) {
  if (pose === "idle") {
    if (state.skinViewer) state.skinViewer.yaw = -0.44;
    if (state.wardrobeViewer) state.wardrobeViewer.yaw = -0.38;
  }
  state.skinViewer?.setPose(pose);
  state.wardrobeViewer?.setPose(pose);
  $("#hero-pose-label").textContent = POSE_LABELS[pose] || "🕺 Поза";
  setActivePoseBtn(btnId);
}
$("#pose-idle-btn").addEventListener("click", () => applyPoseToViewers("idle", "#pose-idle-btn"));
$("#pose-walk-btn").addEventListener("click", () => applyPoseToViewers("walk", "#pose-walk-btn"));
$("#pose-wave-btn").addEventListener("click", () => applyPoseToViewers("wave", "#pose-wave-btn"));
$("#pose-hero-btn").addEventListener("click", () => applyPoseToViewers("hero", "#pose-hero-btn"));
$("#skin-back-btn").addEventListener("click", () => {
  if (state.wardrobeViewer) {
    const cur = Math.abs(state.wardrobeViewer.yaw);
    state.wardrobeViewer.yaw = cur > 1.6 ? -0.38 : Math.PI - 0.35;
  }
});

// Upload PNG + Drag & Drop
async function uploadSkinFile(file) {
  if (!file) return;
  const model = document.querySelector('input[name="skin-model"]:checked')?.value || "classic";
  const fd = new FormData();
  fd.append("file", file);
  fd.append("model", model);
  try {
    const res = await api("/api/skins/upload", { method: "POST", body: fd });
    state.snapshot.auth.user = res.user;
    setPendingPreview(null);
    applySnapshot(state.snapshot);
    toast("Скин загружен и применён!");
  } catch (err) {
    toast(`Ошибка: ${err.message}`);
  }
}

async function uploadCapeFile(file) {
  if (!file) return;
  const fd = new FormData();
  fd.append("file", file);
  try {
    const res = await api("/api/capes/upload", { method: "POST", body: fd });
    state.snapshot.auth.user = res.user;
    setPendingPreview(null);
    applySnapshot(state.snapshot);
    toast("Плащ установлен!");
  } catch (err) {
    toast(`Ошибка: ${err.message}`);
  }
}

$("#pick-skin-btn").addEventListener("click", () => $("#skin-file-input").click());
$("#skin-file-input").addEventListener("change", () => {
  const f = $("#skin-file-input").files[0];
  $("#skin-file-input").value = "";
  uploadSkinFile(f);
});

$("#pick-cape-btn").addEventListener("click", () => $("#cape-file-input").click());
$("#cape-file-input").addEventListener("change", () => {
  const f = $("#cape-file-input").files[0];
  $("#cape-file-input").value = "";
  uploadCapeFile(f);
});

function wireDropZone(zoneSel, handler) {
  const zone = $(zoneSel);
  zone.addEventListener("dragover", (e) => { e.preventDefault(); zone.classList.add("drag-over"); });
  zone.addEventListener("dragleave", () => zone.classList.remove("drag-over"));
  zone.addEventListener("drop", (e) => {
    e.preventDefault();
    zone.classList.remove("drag-over");
    if (e.dataTransfer?.files?.length) handler(e.dataTransfer.files[0]);
  });
}
wireDropZone("#skin-drop-zone", uploadSkinFile);
wireDropZone("#cape-drop-zone", uploadCapeFile);

$("#reset-skin-btn").addEventListener("click", async () => {
  const res = await api("/api/skins", { method: "DELETE" });
  state.snapshot.auth.user = res.user;
  setPendingPreview(null);
  applySnapshot(state.snapshot);
  toast("Скин сброшен к стандартному Стиву");
});

$("#remove-cape-btn").addEventListener("click", async () => {
  const res = await api("/api/capes", { method: "DELETE" });
  state.snapshot.auth.user = res.user;
  setPendingPreview(null);
  applySnapshot(state.snapshot);
  toast("Плащ убран");
});

// ---------- LAN Multiplayer ----------
async function loadRooms() {
  try {
    const data = await api("/api/rooms");
    state.rooms = data.rooms || [];
  } catch {
    state.rooms = [];
  }
  $("#hud-rooms-count").textContent = String(state.rooms.length);
  $("#hud-heads-wrap")?.classList.toggle("off", state.rooms.length === 0);
  const kpiRooms = $("#lan-kpi-rooms");
  if (kpiRooms) {
    kpiRooms.textContent = String(state.rooms.length);
    setSegBar("#lan-kpi-rooms-bar", Math.min(10, state.rooms.length * 2));
  }
  $("#tile-lan-sub").textContent = state.rooms.length ? `Онлайн миров: ${state.rooms.length}` : "Локальные миры";
  if (state.snapshot) updateLanState(state.snapshot);

  const box = $("#rooms-list");
  if (!state.rooms.length) {
    box.innerHTML = `<div class="meta-text">Сейчас никто из друзей не открыл мир.</div>`;
    return;
  }
  box.innerHTML = state.rooms
    .map(
      (r) => `
      <div class="room-item">
        <div>
          <strong>${escapeHtml(r.name)}</strong>
          <div class="meta-text">Хост: ${escapeHtml(r.host_username)} · ${escapeHtml(r.modpack_name || "Сборка")} ${r.mc_version ? "(" + escapeHtml(r.mc_version) + ")" : ""}</div>
        </div>
        <button type="button" class="mc-btn mc-btn-crimson btn-sm" onclick="joinRoom('${r.room_id}')">Подключиться</button>
      </div>`
    )
    .join("");
}

$("#refresh-rooms-btn").addEventListener("click", loadRooms);

async function startHosting(port) {
  const packId = $("#host-pack-select").value;
  const pack = state.modpacks.find((p) => p.id === packId) || getSelectedPack();
  const name = $("#host-room-name").value.trim() || `Мир ${state.snapshot?.auth?.user?.username || "Игрока"}`;
  try {
    const res = await api("/api/lan/host/start", {
      method: "POST",
      json: {
        name,
        port,
        modpack_id: pack ? pack.id : "",
        modpack_name: pack ? pack.name : "Сборка",
        mc_version: pack ? pack.mc_version : "",
      },
    });
    state.snapshot.host_room = res.room;
    updateLanState(state.snapshot);
    toast("Мир открыт для друзей!");
    loadRooms();
  } catch (err) {
    toast(`Ошибка: ${err.message}`);
  }
}

$("#host-start-btn").addEventListener("click", () => {
  const port = parseInt($("#host-port-input").value, 10);
  if (!port) { toast("Укажите порт локального мира из чата Minecraft"); return; }
  startHosting(port);
});

const shareDetectedLan = () => {
  const port = state.snapshot?.detected_lan_port;
  if (port) startHosting(port);
};
$("#quick-share-lan-btn").addEventListener("click", shareDetectedLan);
$("#banner-share-lan-btn").addEventListener("click", shareDetectedLan);

$("#host-stop-btn").addEventListener("click", async () => {
  await api("/api/lan/host/stop", { method: "POST" });
  state.snapshot.host_room = null;
  updateLanState(state.snapshot);
  toast("Доступ закрыт");
  loadRooms();
});

window.joinRoom = async (roomId) => {
  const room = state.rooms.find((r) => r.room_id === roomId);
  if (!room) return;
  try {
    const res = await api("/api/lan/join", {
      method: "POST",
      json: {
        room_id: room.room_id,
        name: room.name,
        host_username: room.host_username,
        modpack_id: room.modpack_id || "",
      },
    });
    state.snapshot.guest_room = res;
    updateLanState(state.snapshot);
    toast(`Туннель готов: ${res.address}`);
  } catch (err) {
    toast(`Ошибка подключения: ${err.message}`);
  }
};

function copyGuestAddress() {
  const addr = state.snapshot?.guest_room?.address || $("#guest-local-addr").textContent;
  navigator.clipboard.writeText(addr);
  toast(`Скопировано: ${addr}`);
}
$("#copy-guest-addr-btn").addEventListener("click", copyGuestAddress);
$("#copy-live-addr-btn").addEventListener("click", copyGuestAddress);

$("#leave-room-btn").addEventListener("click", async () => {
  await api("/api/lan/leave", { method: "POST" });
  state.snapshot.guest_room = null;
  updateLanState(state.snapshot);
  toast("Отключено от мира");
});

$("#quick-launch-room-btn").addEventListener("click", async () => {
  const g = state.snapshot?.guest_room;
  if (!g) return;
  const packId = g.modpack_id || getSelectedPack()?.id;
  if (!packId) { toast("Нет доступной сборки для запуска"); return; }
  await window.playPack(packId, g.address);
});

// ---------- Settings & System Info ----------
function updateRamLabel(mb) {
  $("#ram-value-label").textContent = `${mb} МБ (${(mb / 1024).toFixed(1)} ГБ)`;
  const ratio = Math.max(0, Math.min(1, (mb - 1024) / (16384 - 1024)));
  setSegBar("#ram-segments-bar", Math.max(1, Math.round(ratio * 12)));
}
$("#set-ram-range").addEventListener("input", (e) => updateRamLabel(parseInt(e.target.value, 10)));

document.querySelectorAll(".ram-preset-btn").forEach((btn) => {
  btn.addEventListener("click", () => {
    const val = parseInt(btn.dataset.ram, 10);
    $("#set-ram-range").value = val;
    updateRamLabel(val);
  });
});

$("#apply-g1gc-btn").addEventListener("click", () => {
  $("#set-jvm-args").value = "-XX:+UseG1GC -XX:+UnlockExperimentalVMOptions -XX:G1NewSizePercent=20 -XX:MaxGCPauseMillis=50";
  toast("Подставлены оптимальные флаги G1GC");
});

async function refreshSystemInfo() {
  try {
    const info = await api("/api/system-info");
    $("#sys-total-ram").textContent = `${(info.total_ram_mb / 1024).toFixed(1)} ГБ`;
    const badge = $("#server-ping-badge");
    if (info.server_online) {
      badge.textContent = `Онлайн · ${info.ping_ms} мс`;
      badge.className = "badge cyan";
    } else {
      badge.textContent = "Сервер недоступен";
      badge.className = "badge gold";
    }
  } catch {}
}

$("#test-server-btn").addEventListener("click", async () => {
  try {
    const res = await api("/api/settings/test-server", {
      method: "POST",
      json: { server_url: $("#set-server-url").value.trim() },
    });
    toast(`Сервер «${res.server_name || "Stellaria"}» доступен`);
    refreshSystemInfo();
  } catch (err) {
    toast(err.message);
  }
});

$("#open-data-dir-btn").addEventListener("click", async () => {
  await api("/api/settings/open-data-dir", { method: "POST" });
});

$("#settings-form").addEventListener("submit", async (e) => {
  e.preventDefault();
  const snap = await api("/api/settings", {
    method: "PUT",
    json: {
      ram_mb: parseInt($("#set-ram-range").value, 10),
      server_url: $("#set-server-url").value.trim(),
      auto_lan_share: $("#set-auto-lan").checked,
      lan_broadcast: $("#set-lan-broadcast").checked,
      jvm_args: $("#set-jvm-args").value.trim(),
      java_override: $("#set-java-override").value.trim(),
    },
  });
  applySnapshot(snap);
  closeAllViews();
  toast("Настройки сохранены");
});

bootstrapApp();
