import {
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type RefObject,
} from "react";

interface SlidePos {
  x: number;
  w: number;
  animated: boolean;
}

/**
 * Плавно скользящий индикатор для ряда табов/фильтров.
 * Активный элемент внутри контейнера должен нести атрибут
 * data-active="true". Возвращает ref контейнера и inline-style для
 * индикатора (абсолютно позиционированный span внутри контейнера).
 * При первом позиционировании анимация отключается, чтобы индикатор
 * не «прилетал» с края при монтировании.
 */
export function useSlideIndicator(
  activeKey: string,
): { containerRef: RefObject<HTMLDivElement | null>; indicatorStyle: CSSProperties } {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const firstRef = useRef(true);
  const [pos, setPos] = useState<SlidePos | null>(null);

  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;

    const measure = () => {
      const active = el.querySelector<HTMLElement>('[data-active="true"]');
      if (!active) {
        setPos(null);
        return;
      }
      const cRect = el.getBoundingClientRect();
      const aRect = active.getBoundingClientRect();
      setPos({
        // clientLeft вычитаем, т.к. у абсолютно позиционированного
        // индикатора left:0 совпадает с padding-боксом контейнера.
        x: aRect.left - cRect.left - el.clientLeft,
        w: aRect.width,
        animated: !firstRef.current,
      });
      firstRef.current = false;
    };

    measure();

    // Следим за контейнером и за всеми табами: сдвиг/изменение ширины
    // соседних пунктов (например, счётчики) тоже пересчитывает позицию.
    const ro =
      typeof ResizeObserver !== "undefined" ? new ResizeObserver(measure) : null;
    ro?.observe(el);
    for (const child of Array.from(el.children)) ro?.observe(child);
    window.addEventListener("resize", measure);

    return () => {
      ro?.disconnect();
      window.removeEventListener("resize", measure);
    };
  }, [activeKey]);

  const indicatorStyle: CSSProperties = pos
    ? {
        transform: `translateX(${pos.x}px)`,
        width: pos.w,
        opacity: 1,
        ...(pos.animated ? {} : { transition: "none" }),
      }
    : { opacity: 0 };

  return { containerRef, indicatorStyle };
}