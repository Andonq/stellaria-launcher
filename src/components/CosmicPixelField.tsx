import { useEffect, useRef } from "react";
import { useLauncherStore } from "../state/useLauncherStore";

interface StarPoint {
  x: number;
  y: number;
  r: number;
  phase: number;
  speed: number;
  baseAlpha: number;
  vx: number;
  vy: number;
}

function seededRandom(seedStart: number): () => number {
  let seed = seedStart;
  return () => {
    seed = (seed * 16807) % 2147483647;
    return seed / 2147483647;
  };
}

export function CosmicPixelField(): React.ReactElement {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d", { alpha: false });
    if (!ctx) return;

    const reducedMotion = window.matchMedia(
      "(prefers-reduced-motion: reduce)"
    ).matches;

    let width = Math.max(1, window.innerWidth);
    let height = Math.max(1, window.innerHeight);
    let dpr = Math.min(window.devicePixelRatio || 1, 1.5);
    let stars: StarPoint[] = [];

    let targetX = width * 0.56;
    let targetY = height * 0.36;
    let smoothX = targetX;
    let smoothY = targetY;

    let rafId = 0;
    let lastFrame = 0;
    let lastDraw = 0;
    let resizeTimer = 0;

    const buildScene = () => {
      dpr = Math.min(window.devicePixelRatio || 1, 1.5);
      width = Math.max(1, window.innerWidth);
      height = Math.max(1, window.innerHeight);
      canvas.width = Math.round(width * dpr);
      canvas.height = Math.round(height * dpr);

      targetX = width * 0.56;
      targetY = height * 0.36;
      smoothX = targetX;
      smoothY = targetY;

      const rnd = seededRandom(9012);
      stars = Array.from({ length: 42 }, () => ({
        x: rnd() * width,
        y: rnd() * height,
        r: 0.6 + rnd() * 0.5,
        phase: rnd() * Math.PI * 2,
        speed: 0.0006 + rnd() * 0.001,
        baseAlpha: 0.04 + rnd() * 0.08,
        // Медленный деликатный дрейф звёздной пыли (px/сек), чтобы
        // пространство ощущалось живым, но движение было едва заметным.
        vx: (rnd() - 0.5) * 3.2,
        vy: (rnd() - 0.5) * 2.0,
      }));
    };

    const draw = (now: number) => {
      ctx.save();
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

      // Deep neutral dark background
      ctx.fillStyle = "#09090B";
      ctx.fillRect(0, 0, width, height);

      // Whisper-quiet breathing neutral studio light reacting softly to cursor
      smoothX += (targetX - smoothX) * 0.04;
      smoothY += (targetY - smoothY) * 0.04;

      const breathe = 0.042 + 0.012 * Math.sin(now * 0.00055);
      const radius = Math.max(width, height) * 0.52;
      const glow = ctx.createRadialGradient(
        smoothX,
        smoothY,
        0,
        smoothX,
        smoothY,
        radius
      );
      glow.addColorStop(0, `rgba(255, 255, 255, ${breathe.toFixed(4)})`);
      glow.addColorStop(0.5, `rgba(255, 255, 255, ${(breathe * 0.35).toFixed(4)})`);
      glow.addColorStop(1, "rgba(9, 9, 11, 0)");
      ctx.fillStyle = glow;
      ctx.fillRect(0, 0, width, height);

      // Sparse subtle monochrome micro-stars — с медленным дрейфом
      ctx.fillStyle = "#F4F4F5";
      const dt = lastDraw > 0 ? Math.min(now - lastDraw, 100) : 0;
      lastDraw = now;
      for (const s of stars) {
        const twinkle = 0.5 + 0.5 * Math.sin(now * s.speed + s.phase);
        ctx.globalAlpha = s.baseAlpha * (0.45 + 0.55 * twinkle);
        // Дрейф с мягким.wrap по краям экрана
        s.x += s.vx * dt * 0.001;
        s.y += s.vy * dt * 0.001;
        if (s.x < -4) s.x = width + 4;
        else if (s.x > width + 4) s.x = -4;
        if (s.y < -4) s.y = height + 4;
        else if (s.y > height + 4) s.y = -4;
        ctx.beginPath();
        ctx.arc(s.x, s.y, s.r, 0, Math.PI * 2);
        ctx.fill();
      }
      ctx.globalAlpha = 1;
      ctx.restore();
    };

    const tick = (now: number) => {
      rafId = requestAnimationFrame(tick);
      const gameRunning = useLauncherStore.getState().snapshot?.game_running;
      if (document.hidden || gameRunning || reducedMotion) return;
      if (now - lastFrame < 33) return;
      lastFrame = now;
      draw(now);
    };

    const onMouseMove = (e: MouseEvent) => {
      targetX = e.clientX;
      targetY = e.clientY;
    };

    const onResize = () => {
      window.clearTimeout(resizeTimer);
      resizeTimer = window.setTimeout(() => {
        buildScene();
        draw(performance.now());
      }, 150);
    };

    window.addEventListener("mousemove", onMouseMove, { passive: true });
    window.addEventListener("resize", onResize);
    buildScene();
    draw(performance.now());
    if (!reducedMotion) {
      rafId = requestAnimationFrame(tick);
    }

    return () => {
      window.removeEventListener("mousemove", onMouseMove);
      window.removeEventListener("resize", onResize);
      window.clearTimeout(resizeTimer);
      if (rafId) cancelAnimationFrame(rafId);
    };
  }, []);

  return (
    <canvas
      id="starfield"
      ref={canvasRef}
      className="ambient-canvas"
      aria-hidden="true"
    />
  );
}
