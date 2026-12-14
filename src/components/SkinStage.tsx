import {
  Component,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ErrorInfo,
  type ReactNode,
} from "react";
import { Vector3 } from "three";
import {
  SkinModelType,
  SkinViewEngine,
  WalkAnimation,
  createSkinAnimation,
} from "../vendor/mine3d";
import {
  FULL_FILL_Y,
  FULL_OFFSET_Y,
  IDLE_SHOW,
  IDLE_SHOW_FIRST_MAX,
  IDLE_SHOW_FIRST_MIN,
  IDLE_SHOW_GAP_MAX,
  IDLE_SHOW_GAP_MIN,
  MILLIDA_LIGHT,
  TURN_PER_PIXEL,
  between,
  lobbyFrame,
  lobbyHitBox,
  paintStill,
  releaseEngine,
  tagBox,
  type Ndc,
} from "../lib/characterStage";
import { headLook } from "../lib/headLook";
import type { CharacterPose } from "../types/api";
import { Nametag, nametagSpot } from "./Nametag";
import { SkinFallback2D } from "./SkinFallback2D";

const DEFAULT_STEVE_URL = "/static/assets/steve.png?v=4";

function appendCacheBust(url: string | null | undefined): string {
  if (!url) return DEFAULT_STEVE_URL;
  if (url.startsWith("data:") || url === DEFAULT_STEVE_URL) return url;
  return `${url}${url.includes("?") ? "&" : "?"}t=${Date.now()}`;
}

function appendCapeCacheBust(
  url: string | null | undefined
): string | undefined {
  if (!url) return undefined;
  if (url.startsWith("data:")) return url;
  return `${url}${url.includes("?") ? "&" : "?"}t=${Date.now()}`;
}

function isWebGLAvailable(): boolean {
  try {
    const test = document.createElement("canvas");
    return !!(
      test.getContext("webgl2") ||
      test.getContext("webgl") ||
      test.getContext("experimental-webgl")
    );
  } catch {
    return false;
  }
}

interface BoundaryProps {
  fallback: ReactNode;
  children: ReactNode;
}

interface BoundaryState {
  hasError: boolean;
}

class WebGLErrorBoundary extends Component<BoundaryProps, BoundaryState> {
  state: BoundaryState = { hasError: false };

  static getDerivedStateFromError(): BoundaryState {
    return { hasError: true };
  }

  componentDidCatch(err: Error, _info: ErrorInfo): void {
    console.warn("Mine3D fallback triggered:", err);
  }

  render(): ReactNode {
    if (this.state.hasError) return this.props.fallback;
    return this.props.children;
  }
}

export interface SkinStageProps {
  canvasId: string;
  canvasClassName: string;
  hostClassName: string;
  skinUrl: string | null;
  capeUrl: string | null;
  slim: boolean;
  outerLayerVisible?: boolean;
  pose: CharacterPose;
  targetYaw?: number;
  paused?: boolean;
  nick?: string;
  variant?: "lobby" | "wardrobe";
  customFrame?: { fillY: number; offsetY: number };
  showNametag?: boolean;
  onBodyClick?: () => void;
  onPoseChange?: (pose: CharacterPose) => void;
}

export function SkinStage({
  canvasId,
  canvasClassName,
  hostClassName,
  skinUrl,
  capeUrl,
  slim,
  outerLayerVisible = true,
  pose,
  targetYaw = 0.35,
  paused = false,
  nick = "",
  variant = "lobby",
  customFrame,
  showNametag = true,
  onBodyClick,
}: SkinStageProps): React.ReactElement {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const engineRef = useRef<SkinViewEngine | null>(null);
  const tagWrapRef = useRef<HTMLSpanElement | null>(null);

  const [dims, setDims] = useState<{ w: number; h: number }>({
    w: 420,
    h: 480,
  });
  const [webglOk, setWebglOk] = useState<boolean>(() => isWebGLAvailable());
  const [readyEpoch, setReadyEpoch] = useState(0);
  const [glEpoch, setGlEpoch] = useState(0);
  const [tag, setTag] = useState<{ x: number; y: number } | null>(null);

  const bodyNdcRef = useRef<Ndc | null>(null);
  const headRestRef = useRef<{ x: number; y: number } | null>(null);
  const busyRef = useRef(false);
  const pausedRef = useRef(paused);
  pausedRef.current = paused;

  const dragRef = useRef<{ x: number; yaw: number } | null>(null);
  const pressAtRef = useRef<{ x: number; y: number } | null>(null);
  const lastExternalYawRef = useRef<number>(targetYaw);

  const onBodyClickRef = useRef(onBodyClick);
  onBodyClickRef.current = onBodyClick;
  const customFrameRef = useRef(customFrame);
  customFrameRef.current = customFrame;

  const resolvedSkinUrl = useMemo(() => appendCacheBust(skinUrl), [skinUrl]);
  const resolvedCapeUrl = useMemo(
    () => appendCapeCacheBust(capeUrl),
    [capeUrl]
  );

  const headScreen = useCallback((): { x: number; y: number } | null => {
    const engine = engineRef.current as unknown as {
      camera?: import("three").Camera;
      playerObject?: { skin?: { head?: import("three").Object3D } };
    } | null;
    const stage = hostRef.current;
    const head = engine?.playerObject?.skin?.head;
    if (!engine?.camera || !head || !stage) return null;
    const v = new Vector3();
    head.getWorldPosition(v);
    v.project(engine.camera);
    return {
      x: ((v.x + 1) / 2) * stage.clientWidth,
      y: ((1 - v.y) / 2) * stage.clientHeight,
    };
  }, []);

  const fit = useCallback(() => {
    const engine = engineRef.current;
    const stage = hostRef.current;
    if (!engine || !stage || !stage.isConnected) return;
    const rect = stage.getBoundingClientRect();
    const w = Math.max(120, Math.round(rect.width));
    const h = Math.max(180, Math.round(rect.height));
    setDims((prev) => (prev.w === w && prev.h === h ? prev : { w, h }));
    try {
      engine.setSize(w, h);
      const sceneH = window.innerHeight || h;
      const frame =
        customFrameRef.current ??
        (variant === "lobby"
          ? lobbyFrame(h, rect.top, sceneH)
          : { fillY: FULL_FILL_Y, offsetY: FULL_OFFSET_Y });
      const r = engine.fitPlayerToFrame(frame);
      if (r) {
        bodyNdcRef.current = r.ndc;
        if (variant === "lobby" && showNametag) {
          setTag(nametagSpot(tagBox(r), w, h));
          headRestRef.current = headScreen();
        }
      }
      if (pausedRef.current) paintStill(engine);
    } catch {
      // ignore transient zero-size layout
    }
  }, [headScreen, showNametag, variant]);

  // Create Millida SkinViewEngine
  useEffect(() => {
    if (!webglOk) return;
    const canvas = canvasRef.current;
    if (!canvas) return;

    const onLost = (ev: Event) => {
      ev.preventDefault();
      console.warn("[mine3d] WebGL context lost");
      setGlEpoch((n) => n + 1);
    };
    canvas.addEventListener("webglcontextlost", onLost);

    let engine: SkinViewEngine | null = null;
    let cancelled = false;
    let initRaf = 0;

    initRaf = requestAnimationFrame(() => {
      if (cancelled) return;
      try {
        engine = new SkinViewEngine(canvas, {
          autoResize: false,
          autoDetectModel: false,
          transparent: true,
          enableControls: false,
          premultipliedAlpha: true,
          preserveDrawingBuffer: true,
        });
      } catch (err) {
        console.warn("[mine3d] WebGL unavailable, falling back to 2D:", err);
        canvas.removeEventListener("webglcontextlost", onLost);
        setWebglOk(false);
        return;
      }

      engine.applyLightSettings(MILLIDA_LIGHT);
      engine.setContactShadowVisible(true);
      engine.setCursorFollow(false);
      engine.setPoseHook(headLook(() => busyRef.current));
      engine.setPresentationMode("full");
      engine.setSoloFrame(true);
      engine.setPlayerYaw(lastExternalYawRef.current);

      engineRef.current = engine;
      setReadyEpoch((n) => n + 1);
      fit();
      engine.start();
    });

    return () => {
      cancelled = true;
      if (initRaf) cancelAnimationFrame(initRaf);
      canvas.removeEventListener("webglcontextlost", onLost);
      if (engine) {
        engineRef.current = null;
        releaseEngine(engine);
      }
    };
  }, [webglOk, glEpoch, fit]);

  // Resize tracking (runs for both WebGL and 2D fallback)
  useEffect(() => {
    const el = hostRef.current;
    if (!el) return;
    let resizeRaf = 0;
    const updateSize = () => {
      const rect = el.getBoundingClientRect();
      const w = Math.max(120, Math.round(rect.width));
      const h = Math.max(180, Math.round(rect.height));
      setDims((prev) => (prev.w === w && prev.h === h ? prev : { w, h }));
      if (engineRef.current) {
        fit();
      }
    };
    const scheduleFit = () => {
      if (resizeRaf) cancelAnimationFrame(resizeRaf);
      resizeRaf = requestAnimationFrame(() => {
        resizeRaf = 0;
        updateSize();
      });
    };
    updateSize();
    const ro = new ResizeObserver(scheduleFit);
    ro.observe(el);
    window.addEventListener("resize", scheduleFit);
    return () => {
      if (resizeRaf) cancelAnimationFrame(resizeRaf);
      ro.disconnect();
      window.removeEventListener("resize", scheduleFit);
    };
  }, [readyEpoch, webglOk, fit]);

  // Sync external yaw changes (e.g. Wardrobe "↻ Спина" toggle)
  useEffect(() => {
    lastExternalYawRef.current = targetYaw;
    const engine = engineRef.current;
    if (!engine) return;
    engine.setPlayerYaw(targetYaw);
    if (pausedRef.current) paintStill(engine);
  }, [targetYaw, readyEpoch]);

  // Pause / resume loop cleanly when view inactive or window hidden
  useEffect(() => {
    const engine = engineRef.current;
    if (!engine) return;
    const sync = () => {
      const hidden = typeof document !== "undefined" && document.hidden;
      if (paused || hidden) {
        engine.stop();
      } else {
        engine.start();
      }
    };
    sync();
    document.addEventListener("visibilitychange", sync);
    return () => document.removeEventListener("visibilitychange", sync);
  }, [paused, readyEpoch]);

  // Sync skin + slim model + cape
  useEffect(() => {
    const engine = engineRef.current;
    if (!engine || !readyEpoch) return;
    let alive = true;

    engine.setModelType(slim ? SkinModelType.Slim : SkinModelType.Classic);
    engine
      .setSkin(resolvedSkinUrl)
      .then(() => {
        if (!alive) return;
        engine.setOuterLayerVisible(outerLayerVisible);
        fit();
      })
      .catch(() => {
        if (!alive || resolvedSkinUrl === DEFAULT_STEVE_URL) return;
        engine
          .setSkin(DEFAULT_STEVE_URL)
          .then(() => {
            if (!alive) return;
            engine.setOuterLayerVisible(outerLayerVisible);
            fit();
          })
          .catch(() => {});
      });

    if (resolvedCapeUrl) {
      engine
        .setCape(resolvedCapeUrl)
        .then(() => {
          if (alive) fit();
        })
        .catch(() => {});
    } else {
      engine.clearCape();
    }

    return () => {
      alive = false;
    };
  }, [resolvedSkinUrl, resolvedCapeUrl, slim, outerLayerVisible, readyEpoch, fit]);

  // Immediate outer layer visibility toggle without waiting for texture reload
  useEffect(() => {
    const engine = engineRef.current;
    if (!engine || !readyEpoch) return;
    engine.setOuterLayerVisible(outerLayerVisible);
    if (pausedRef.current) paintStill(engine);
  }, [outerLayerVisible, readyEpoch]);

  // Animations: HeroIdleAnimation + Millida IDLE_SHOW cycle in idle, or explicit pose
  useEffect(() => {
    const engine = engineRef.current;
    if (!engine || !readyEpoch) return;

    if (pose === "walk") {
      busyRef.current = true;
      engine.setAnimation(new WalkAnimation());
      if (pausedRef.current) paintStill(engine);
      return;
    }
    if (pose === "run") {
      busyRef.current = true;
      engine.setAnimation(createSkinAnimation("run"));
      if (pausedRef.current) paintStill(engine);
      return;
    }
    if (pose === "fly") {
      busyRef.current = true;
      engine.setAnimation(createSkinAnimation("glide"));
      if (pausedRef.current) paintStill(engine);
      return;
    }
    if (pose === "wave") {
      busyRef.current = false;
      engine.setAnimation(createSkinAnimation("wave"));
      if (pausedRef.current) paintStill(engine);
      return;
    }
    if (pose === "hero") {
      busyRef.current = true;
      engine.setAnimation(createSkinAnimation("dance"));
      if (pausedRef.current) paintStill(engine);
      return;
    }

    // Idle mode: HeroIdleAnimation with periodic IDLE_SHOW built-in clips
    const rest = () => {
      const e = engineRef.current;
      if (!e) return;
      busyRef.current = false;
      e.setAnimation(createSkinAnimation("idle"));
    };
    rest();
    if (pausedRef.current) {
      paintStill(engine);
      return;
    }

    if (
      typeof matchMedia === "function" &&
      matchMedia("(prefers-reduced-motion: reduce)").matches
    ) {
      return;
    }

    let alive = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let clipIdx = Math.floor(Math.random() * IDLE_SHOW.length);

    const playNext = () => {
      const e = engineRef.current;
      if (!e || !alive) return;
      const clip = IDLE_SHOW[clipIdx++ % IDLE_SHOW.length];
      busyRef.current = true;
      e.setAnimation(createSkinAnimation(clip.id));
      timer = setTimeout(() => {
        if (!alive) return;
        rest();
        timer = setTimeout(
          playNext,
          between(IDLE_SHOW_GAP_MIN, IDLE_SHOW_GAP_MAX)
        );
      }, clip.ms);
    };

    timer = setTimeout(
      playNext,
      between(IDLE_SHOW_FIRST_MIN, IDLE_SHOW_FIRST_MAX)
    );
    return () => {
      alive = false;
      busyRef.current = false;
      if (timer) clearTimeout(timer);
    };
  }, [pose, paused, readyEpoch]);

  // Move floating Nametag smoothly with Steve's head in Lobby
  useEffect(() => {
    if (variant !== "lobby" || !showNametag || paused || !readyEpoch) return;
    let raf = 0;
    const tick = () => {
      raf = requestAnimationFrame(tick);
      const el = tagWrapRef.current;
      const rest = headRestRef.current;
      const now = headScreen();
      if (!el || !rest || !now) return;
      el.style.transform = `translate(${(now.x - rest.x).toFixed(1)}px,${(
        now.y - rest.y
      ).toFixed(1)}px)`;
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, [variant, showNametag, paused, readyEpoch, headScreen]);

  const fallbackNode = (
    <SkinFallback2D
      canvasId={canvasId}
      className={canvasClassName}
      width={dims.w}
      height={dims.h}
      skinUrl={resolvedSkinUrl}
      slim={slim}
    />
  );

  return (
    <div ref={hostRef} className={`skin-stage-host ${hostClassName}`}>
      {webglOk ? (
        <WebGLErrorBoundary fallback={fallbackNode}>
          <div
            className="lobby-char"
            onPointerDown={(e) => {
              const engine = engineRef.current;
              if (!engine || e.button !== 0) return;
              dragRef.current = { x: e.clientX, yaw: engine.playerYaw };
              pressAtRef.current = { x: e.clientX, y: e.clientY };
              e.currentTarget.style.cursor = "grabbing";
              try {
                e.currentTarget.setPointerCapture(e.pointerId);
              } catch {
                // ignore
              }
            }}
            onPointerMove={(e) => {
              const engine = engineRef.current;
              const held = dragRef.current;
              if (engine && held) {
                engine.setPlayerYaw(
                  held.yaw + (e.clientX - held.x) * TURN_PER_PIXEL
                );
                if (pausedRef.current) paintStill(engine);
                return;
              }
              if (variant !== "lobby") return;
              const stage = hostRef.current;
              const ndc = bodyNdcRef.current;
              if (!stage || !ndc) return;
              const rect = stage.getBoundingClientRect();
              const box = lobbyHitBox(ndc, rect.width, rect.height);
              const x = e.clientX - rect.left;
              const y = e.clientY - rect.top;
              const over =
                x >= box.left &&
                x <= box.left + box.width &&
                y >= box.top &&
                y <= box.top + box.height;
              e.currentTarget.style.cursor = over ? "pointer" : "grab";
            }}
            onPointerUp={(e) => {
              dragRef.current = null;
              e.currentTarget.style.cursor = "grab";
              const p = pressAtRef.current;
              pressAtRef.current = null;
              if (!p || Math.hypot(e.clientX - p.x, e.clientY - p.y) >= 6) {
                return;
              }
              if (variant !== "lobby" || !onBodyClickRef.current) return;
              const stage = hostRef.current;
              const ndc = bodyNdcRef.current;
              if (!stage || !ndc) return;
              const rect = stage.getBoundingClientRect();
              const box = lobbyHitBox(ndc, rect.width, rect.height);
              const x = e.clientX - rect.left;
              const y = e.clientY - rect.top;
              if (
                x >= box.left &&
                x <= box.left + box.width &&
                y >= box.top &&
                y <= box.top + box.height
              ) {
                onBodyClickRef.current();
              }
            }}
            onPointerCancel={() => {
              dragRef.current = null;
            }}
          >
            <canvas
              key={glEpoch}
              ref={canvasRef}
              id={canvasId}
              className={canvasClassName}
              aria-label={nick ? `Персонаж ${nick}` : "Персонаж 3D"}
            />
            {variant === "lobby" && showNametag ? (
              <span ref={tagWrapRef} className="lobby-tag-follow">
                <Nametag nick={nick} at={tag} />
              </span>
            ) : null}
          </div>
        </WebGLErrorBoundary>
      ) : (
        fallbackNode
      )}
    </div>
  );
}
