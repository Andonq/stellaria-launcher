import { useEffect, useRef } from "react";

const DEFAULT_STEVE_URL = "/static/assets/steve.png";

interface SkinFallback2DProps {
  canvasId?: string;
  className?: string;
  width: number;
  height: number;
  skinUrl: string;
  slim: boolean;
}

export function SkinFallback2D({
  canvasId,
  className,
  width,
  height,
  skinUrl,
  slim,
}: SkinFallback2DProps): React.ReactElement {
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const imgRef = useRef<HTMLImageElement | null>(null);

  useEffect(() => {
    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      imgRef.current = img;
    };
    img.onerror = () => {
      if (skinUrl !== DEFAULT_STEVE_URL) {
        const fb = new Image();
        fb.crossOrigin = "anonymous";
        fb.onload = () => {
          imgRef.current = fb;
        };
        fb.src = DEFAULT_STEVE_URL;
      }
    };
    img.src = skinUrl || DEFAULT_STEVE_URL;
  }, [skinUrl]);

  useEffect(() => {
    let rafId = 0;
    const reduced = window.matchMedia(
      "(prefers-reduced-motion: reduce)"
    ).matches;

    const draw = () => {
      const c = canvasRef.current;
      const ctx = c?.getContext("2d");
      const img = imgRef.current;
      if (c && ctx) {
        const w = Math.max(220, width);
        const h = Math.max(260, height);
        if (c.width !== w || c.height !== h) {
          c.width = w;
          c.height = h;
        }
        ctx.clearRect(0, 0, w, h);
        if (img) {
          ctx.imageSmoothingEnabled = false;
          const k = img.width / 64;
          const bob = Math.sin(performance.now() * 0.002) * 2.5;
          const u = Math.min(w, h) / 42;
          const cx = w * 0.5;
          const cy = h * 0.52 + bob;

          ctx.save();
          ctx.fillStyle = "rgba(4, 6, 18, 0.45)";
          ctx.beginPath();
          ctx.ellipse(cx, cy + 16.5 * u, 7.5 * u, 2.2 * u, 0, 0, Math.PI * 2);
          ctx.fill();
          ctx.restore();

          const drawFace = (
            sx: number,
            sy: number,
            sw: number,
            sh: number,
            dx: number,
            dy: number,
            dw: number,
            dh: number,
            shadeAlpha = 0
          ) => {
            ctx.drawImage(img, sx * k, sy * k, sw * k, sh * k, dx, dy, dw, dh);
            if (shadeAlpha > 0) {
              ctx.fillStyle = `rgba(6, 10, 26, ${shadeAlpha})`;
              ctx.fillRect(dx, dy, dw, dh);
            }
          };

          const armW = slim ? 3 : 4;
          drawFace(4, 20, 4, 12, cx - 4 * u, cy + 4 * u, 4 * u, 12 * u, 0.05);
          drawFace(20, 52, 4, 12, cx, cy + 4 * u, 4 * u, 12 * u, 0);
          drawFace(8, 20, 4, 12, cx + 4 * u, cy + 4 * u, 1.8 * u, 12 * u, 0.28);

          drawFace(20, 20, 8, 12, cx - 4 * u, cy - 8 * u, 8 * u, 12 * u, 0);
          drawFace(28, 20, 4, 12, cx + 4 * u, cy - 8 * u, 1.8 * u, 12 * u, 0.28);

          drawFace(44, 20, armW, 12, cx - (4 + armW) * u, cy - 8 * u, armW * u, 12 * u, 0.08);
          drawFace(36, 52, armW, 12, cx + 4 * u, cy - 8 * u, armW * u, 12 * u, 0);
          drawFace(40, 52, 4, 12, cx + (4 + armW) * u, cy - 8 * u, 1.6 * u, 12 * u, 0.3);

          drawFace(8, 8, 8, 8, cx - 4 * u, cy - 16 * u, 8 * u, 8 * u, 0);
          drawFace(16, 8, 8, 8, cx + 4 * u, cy - 16 * u, 2.2 * u, 8 * u, 0.26);
          drawFace(40, 8, 8, 8, cx - 4.3 * u, cy - 16.3 * u, 8.6 * u, 8.6 * u, 0);
        }
      }
      if (!reduced) {
        rafId = requestAnimationFrame(draw);
      }
    };

    rafId = requestAnimationFrame(draw);
    return () => {
      if (rafId) cancelAnimationFrame(rafId);
    };
  }, [width, height, slim]);

  return (
    <canvas
      id={canvasId}
      ref={canvasRef}
      className={className}
      width={width}
      height={height}
    />
  );
}
