import { useEffect, useRef } from "react";
import { useLauncherStore } from "../state/useLauncherStore";

interface Wave {
  x: number;
  y: number;
  t0: number;
}

interface Spark {
  x: number;
  y: number;
  vy: number;
  sway: number;
  born: number;
  life: number;
  size: number;
  star: boolean;
  color: string;
}

interface Scene {
  W: number;
  H: number;
  dpr: number;
  cell: number;
  ox: number;
  oy: number;
  cols: number;
  rows: number;
  jitter: Float32Array;
  base: HTMLCanvasElement;
  waves: Wave[];
  nextWave: number;
  dirty: boolean;
  prev: Set<number>;
}

function makeOffscreen(w: number, h: number): HTMLCanvasElement {
  const cv = document.createElement("canvas");
  cv.width = Math.max(1, Math.ceil(w));
  cv.height = Math.max(1, Math.ceil(h));
  return cv;
}

function paintCosmicBase(W: number, H: number, dpr: number): HTMLCanvasElement {
  const base = makeOffscreen(W, H);
  const g = base.getContext("2d");
  if (!g) return base;

  const cx = W * 0.5;
  const cy = H * 0.48;
  const R = Math.hypot(W, H) * 0.55;

  // 1. Deep space nebula funnel
  const rg = g.createRadialGradient(
    cx,
    cy,
    0,
    cx,
    cy,
    Math.hypot(W, H) * 0.46
  );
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
  const rnd = (): number => {
    seed = (seed * 16807) % 2147483647;
    return seed / 2147483647;
  };
  const sqCount = Math.round((W * H) / (dpr * dpr * 22000));
  for (let i = 0; i < sqCount; i++) {
    const x = Math.round(rnd() * W);
    const y = Math.round(rnd() * H);
    const size = Math.round((4 + Math.floor(rnd() * 3) * 5) * dpr);
    const near = Math.max(0.35, 1 - Math.hypot(x - cx, y - cy) / (R * 1.1));
    const tint =
      rnd() < 0.35
        ? "103,238,255"
        : rnd() < 0.65
          ? "167,139,250"
          : "255,255,255";
    g.fillStyle = `rgba(${tint},${((0.05 + rnd() * 0.08) * near).toFixed(3)})`;
    g.fillRect(x, y, size, size);
  }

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
  const feetY = H * 0.72;
  const drawEllipse = (
    rx: number,
    ry: number,
    color: string,
    stops: Array<[number, number]>
  ) => {
    g.save();
    g.translate(cx, feetY);
    g.scale(1, ry / rx);
    const eg = g.createRadialGradient(0, 0, 0, 0, 0, rx);
    for (const [s, a] of stops) eg.addColorStop(s, `rgba(${color},${a})`);
    g.fillStyle = eg;
    g.fillRect(-rx, -rx, rx * 2, rx * 2);
    g.restore();
  };
  drawEllipse(W * 0.22, H * 0.055, "103,238,255", [
    [0, 0.18],
    [0.6, 0.07],
    [1, 0],
  ]);
  drawEllipse(W * 0.09, H * 0.022, "4,6,18", [
    [0, 0.52],
    [0.55, 0.24],
    [1, 0],
  ]);

  // 5. Bottom dock vignette
  const bot = g.createLinearGradient(0, H * 0.68, 0, H);
  bot.addColorStop(0, "rgba(4,5,14,0)");
  bot.addColorStop(1, "rgba(4,5,14,0.48)");
  g.fillStyle = bot;
  g.fillRect(0, H * 0.68, W, H * 0.32);

  return base;
}

function spawnSpark(w: number, h: number, now: number, star: boolean): Spark {
  const palette = ["#67eeff", "#a78bfa", "#fde047", "#ffffff"];
  return {
    x: star
      ? w * (0.18 + Math.random() * 0.64)
      : w * (0.28 + Math.random() * 0.44),
    y: star
      ? h * (0.12 + Math.random() * 0.5)
      : h * (0.36 + Math.random() * 0.4),
    vy: star ? 0 : 12 + Math.random() * 22,
    sway: Math.random() * Math.PI * 2,
    born: now,
    life: star ? 750 + Math.random() * 500 : 2400 + Math.random() * 2600,
    size: star ? 3 : Math.random() < 0.3 ? 7 : 5,
    star,
    color: palette[(Math.random() * palette.length) | 0] ?? "#67eeff",
  };
}

export function CosmicPixelField(): React.ReactElement {
  const starCanvasRef = useRef<HTMLCanvasElement | null>(null);
  const fxCanvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const c = starCanvasRef.current;
    const fx = fxCanvasRef.current;
    if (!c) return;
    const ctx = c.getContext("2d", { alpha: false });
    const fxg = fx ? fx.getContext("2d") : null;
    if (!ctx) return;

    const reducedMotion = window.matchMedia(
      "(prefers-reduced-motion: reduce)"
    ).matches;

    let scene: Scene | null = null;
    let sparks: Spark[] = [];
    let nextStar = 0;
    let rafId = 0;
    let lastFrame = 0;
    let resizeTimer = 0;

    const buildScene = () => {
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
        W,
        H,
        dpr,
        cell,
        ox,
        oy,
        cols,
        rows,
        jitter,
        base: paintCosmicBase(W, H, dpr),
        waves: [],
        nextWave: performance.now() + 1800,
        dirty: true,
        prev: new Set<number>(),
      };
    };

    const paintField = (now: number, animate: boolean) => {
      if (!scene) return;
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
      const life =
        (Math.hypot(scene.W / scene.dpr, scene.H / scene.dpr) * 0.72 + 108) /
          0.9 +
        520;
      scene.waves = scene.waves.filter((v) => now - v.t0 < life);
      if (!scene.waves.length && !scene.prev.size) return;

      const cur = scene;
      const cs = cur.cell;
      const next = new Set<number>();
      const top = Math.max(1, Math.round(3 * cur.dpr));
      const bot = Math.max(1, Math.round(4 * cur.dpr));
      const restore = (i: number): [number, number] => {
        const X = Math.round(cur.ox + ((i % cur.cols) - 1) * cs);
        const Y = Math.round(cur.oy + (Math.floor(i / cur.cols) - 1) * cs);
        ctx.drawImage(cur.base, X, Y, cs, cs, X, Y, cs, cs);
        return [X, Y];
      };

      for (let y = 0; y < cur.rows; y++) {
        for (let x = 0; x < cur.cols; x++) {
          const i = y * cur.cols + x;
          const X = cur.ox + (x - 1) * cs;
          const Y = cur.oy + (y - 1) * cs;
          const cx = (X + cs / 2) / cur.dpr;
          const cy = (Y + cs / 2) / cur.dpr;
          const j = cur.jitter[i % cur.jitter.length] * 36;
          let k = 0;
          for (const v of cur.waves) {
            const dt =
              now - v.t0 - (Math.hypot(cx - v.x, cy - v.y) * 0.72 + j) / 0.9;
            if (dt <= 0 || dt >= 520) continue;
            const a = dt < 90 ? dt / 90 : 1 - (dt - 90) / 430;
            k = Math.max(k, Math.ceil(a * 4) / 4);
          }
          if (k <= 0) {
            if (cur.prev.has(i)) restore(i);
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
      cur.prev = next;
    };

    const paintSparks = (now: number) => {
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
        const px = Math.round(
          (p.x + Math.sin((now - p.born) / 700 + p.sway) * 6) * scene.dpr
        );
        const py = Math.round(
          (p.y - (p.vy * (now - p.born)) / 1000) * scene.dpr
        );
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
    };

    const tick = (now: number) => {
      rafId = requestAnimationFrame(tick);
      const gameRunning = useLauncherStore.getState().snapshot?.game_running;
      if (!scene || document.hidden || gameRunning || reducedMotion) return;
      const gap = scene.waves.length || scene.prev.size ? 16 : 33;
      if (now - lastFrame < gap) return;
      lastFrame = now;
      paintField(now, true);
      paintSparks(now);
    };

    const onResize = () => {
      window.clearTimeout(resizeTimer);
      resizeTimer = window.setTimeout(() => {
        buildScene();
        paintField(performance.now(), false);
      }, 150);
    };

    window.addEventListener("resize", onResize);
    buildScene();
    paintField(performance.now(), false);
    if (!reducedMotion) rafId = requestAnimationFrame(tick);

    return () => {
      window.removeEventListener("resize", onResize);
      window.clearTimeout(resizeTimer);
      if (rafId) cancelAnimationFrame(rafId);
    };
  }, []);

  return (
    <>
      <canvas
        id="starfield"
        ref={starCanvasRef}
        className="pixel-field"
        aria-hidden="true"
      />
      <canvas
        id="pixel-fx"
        ref={fxCanvasRef}
        className="pixel-field pixel-fx"
        aria-hidden="true"
      />
    </>
  );
}
