import { useEffect, useRef } from "react";
import {
  PX_ART,
  drawCapeFront,
  drawPixelHead,
  drawSkinFrontBody,
  pxRects,
  pxSize,
  type PxIconName,
} from "../lib/pxArt";

const ICON_NAMES = Object.keys(PX_ART) as PxIconName[];

export function PxSprite(): React.ReactElement {
  return (
    <svg
      id="px-sprite"
      aria-hidden="true"
      style={{
        position: "absolute",
        width: 0,
        height: 0,
        overflow: "hidden",
        pointerEvents: "none",
      }}
    >
      {ICON_NAMES.map((name) => {
        const { w, h } = pxSize(name);
        return (
          <symbol
            key={name}
            id={`px-${name}`}
            viewBox={`0 0 ${w} ${h}`}
            shapeRendering="crispEdges"
          >
            <g stroke="none">
              {pxRects(name).map((r, idx) => (
                <rect
                  key={idx}
                  x={r.x}
                  y={r.y}
                  width={r.w}
                  height={1}
                  fill={r.fill}
                  fillOpacity={r.op}
                />
              ))}
            </g>
          </symbol>
        );
      })}
    </svg>
  );
}

interface PxIconProps {
  name: PxIconName;
  size?: number;
  className?: string;
}

export function PxIcon({
  name,
  size = 16,
  className = "",
}: PxIconProps): React.ReactElement {
  const { w, h } = pxSize(name);
  return (
    <svg
      className={className ? `px-icon ${className}` : "px-icon"}
      width={size}
      height={size}
      viewBox={`0 0 ${w} ${h}`}
      shapeRendering="crispEdges"
      aria-hidden="true"
    >
      <use href={`#px-${name}`} />
    </svg>
  );
}

interface PixelHeadCanvasProps {
  id?: string;
  className?: string;
  width?: number;
  height?: number;
  skinUrl?: string | null;
  fallbackType?: "steve" | "alex";
}

export function PixelHeadCanvas({
  id,
  className,
  width = 8,
  height = 8,
  skinUrl = null,
  fallbackType = "steve",
}: PixelHeadCanvasProps): React.ReactElement {
  const ref = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    if (ref.current) {
      drawPixelHead(ref.current, skinUrl, fallbackType);
    }
  }, [skinUrl, fallbackType]);

  return (
    <canvas
      id={id}
      ref={ref}
      className={className}
      width={width}
      height={height}
    />
  );
}

interface PreviewCanvasProps {
  id?: string;
  className?: string;
  width: number;
  height: number;
  url: string;
}

export function SkinBodyCanvas({
  id,
  className,
  width,
  height,
  url,
}: PreviewCanvasProps): React.ReactElement {
  const ref = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    if (ref.current && url) {
      drawSkinFrontBody(ref.current, url);
    }
  }, [url]);

  return (
    <canvas
      id={id}
      ref={ref}
      className={className}
      width={width}
      height={height}
    />
  );
}

export function CapeFrontCanvas({
  id,
  className,
  width,
  height,
  url,
}: PreviewCanvasProps): React.ReactElement {
  const ref = useRef<HTMLCanvasElement | null>(null);

  useEffect(() => {
    if (ref.current && url) {
      drawCapeFront(ref.current, url);
    }
  }, [url]);

  return (
    <canvas
      id={id}
      ref={ref}
      className={className}
      width={width}
      height={height}
    />
  );
}
