import type { MouseEvent as ReactMouseEvent } from "react";

/**
 * Общий motion-слой лаунчера.
 * Единые пружины/кривые, чтобы вся моторика интерфейса звучала в одном тоне:
 * сочные, но сдержанные упругие движения без мультяшных отскоков.
 */

/** Мягкая упругая пружина для layout-переходов (сайдбар, индикаторы). */
export const SPRING_SOFT = {
  type: "spring",
  stiffness: 320,
  damping: 28,
} as const;

/** Фирменная ease-out кривая (уровень Apple / Framer / Vercel). */
export const EASE_OUT_EXPO: [number, number, number, number] = [0.22, 1, 0.36, 1];

/**
 * Микро-параллакс для арта баннера: сдвигает artwork на ±5px в сторону курсора
 * через параллакс-переменные --hero-px/--hero-py.
 */
export function heroParallaxMouseMove(e: ReactMouseEvent<HTMLElement>): void {
  const el = e.currentTarget;
  const rect = el.getBoundingClientRect();
  const x = e.clientX - rect.left;
  const y = e.clientY - rect.top;
  const nx = rect.width > 0 ? x / rect.width - 0.5 : 0;
  const ny = rect.height > 0 ? y / rect.height - 0.5 : 0;
  el.style.setProperty("--hero-px", `${(nx * 10).toFixed(2)}px`);
  el.style.setProperty("--hero-py", `${(ny * 10).toFixed(2)}px`);
}