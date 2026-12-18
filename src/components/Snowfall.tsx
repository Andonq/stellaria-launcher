import { useEffect, useRef } from "react";

interface Flake {
  x: number;
  y: number;
  r: number;
  vy: number;
  phase: number;
  alpha: number;
}

const FLAKE_COUNT = 50;

/** Мягкий снегопад поверх интерфейса: canvas, pointer-events none,
 *  редкие мелкие частицы (1–2.5px, opacity 0.12–0.3) с лёгким сносом.
 *  Пауза при скрытом окне; при prefers-reduced-motion — один статичный кадр.
 *  variant "splash" — слой поверх splash-экрана (z-index выше оверлея). */
export function Snowfall({
  variant = "overlay",
}: {
  variant?: "overlay" | "splash";
}): React.ReactElement {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;

    const reduced = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    let running = !reduced;
    let raf = 0;
    let w = 0;
    let h = 0;
    let t = 0;
    const flakes: Flake[] = [];

    const resize = () => {
      w = canvas.width = window.innerWidth;
      h = canvas.height = window.innerHeight;
    };
    const spawn = (initial: boolean): Flake => ({
      x: Math.random() * Math.max(w, 1),
      y: initial ? Math.random() * Math.max(h, 1) : -6,
      // Диаметр 1–2.5px — редкий мелкий снег
      r: 0.5 + Math.random() * 0.75,
      vy: 0.25 + Math.random() * 0.55,
      phase: Math.random() * Math.PI * 2,
      alpha: 0.12 + Math.random() * 0.18,
    });

    resize();
    for (let i = 0; i < FLAKE_COUNT; i++) flakes.push(spawn(true));

    const draw = () => {
      ctx.clearRect(0, 0, w, h);
      t += 0.008;
      const wind = Math.sin(t) * 0.4;
      for (let i = 0; i < flakes.length; i++) {
        const f = flakes[i];
        f.y += f.vy;
        f.x += Math.sin(t * 2 + f.phase) * 0.3 + wind * 0.2;
        if (f.y > h + 6) {
          flakes[i] = spawn(false);
          continue;
        }
        if (f.x > w + 6) f.x = -6;
        else if (f.x < -6) f.x = w + 6;
        ctx.beginPath();
        ctx.arc(f.x, f.y, f.r, 0, Math.PI * 2);
        ctx.fillStyle = `rgba(240, 244, 250, ${f.alpha})`;
        ctx.fill();
      }
      if (running) raf = requestAnimationFrame(draw);
    };

    const start = () => {
      if (!running) {
        running = true;
        raf = requestAnimationFrame(draw);
      }
    };
    const stop = () => {
      running = false;
      cancelAnimationFrame(raf);
    };
    const onVisibility = () => {
      if (document.hidden) stop();
      else start();
    };

    window.addEventListener("resize", resize);
    document.addEventListener("visibilitychange", onVisibility);

    if (reduced) {
      draw(); // один статичный кадр без анимации
    } else {
      raf = requestAnimationFrame(draw);
    }

    return () => {
      stop();
      window.removeEventListener("resize", resize);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, []);

  return (
    <canvas
      ref={canvasRef}
      className={
        variant === "splash"
          ? "snowfall-canvas snowfall-splash"
          : "snowfall-canvas"
      }
      aria-hidden="true"
    />
  );
}