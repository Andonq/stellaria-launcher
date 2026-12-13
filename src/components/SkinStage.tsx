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
import { ReactSkinview3d } from "react-skinview3d";
import { FunctionAnimation, type SkinViewer, type SkinViewerOptions } from "skinview3d";
import type { CharacterPose } from "../types/api";
import {
  clearVoxelLayers,
  createVoxelCache,
  rebuildVoxelLayers,
} from "../lib/voxelLayers";
import { SkinFallback2D } from "./SkinFallback2D";

const DEFAULT_STEVE_URL = "/static/assets/steve.png";

function appendCacheBust(url: string | null | undefined): string {
  if (!url) return DEFAULT_STEVE_URL;
  if (url.startsWith("data:") || url === DEFAULT_STEVE_URL) return url;
  return `${url}${url.includes("?") ? "&" : "?"}t=${Date.now()}`;
}

function appendCapeCacheBust(url: string | null | undefined): string | undefined {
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
    console.warn("ReactSkinview3d fallback triggered:", err);
  }

  render(): ReactNode {
    if (this.state.hasError) return this.props.fallback;
    return this.props.children;
  }
}

interface SkinStageProps {
  canvasId: string;
  canvasClassName: string;
  hostClassName: string;
  skinUrl: string | null;
  capeUrl: string | null;
  slim: boolean;
  pose: CharacterPose;
  targetYaw: number;
  paused?: boolean;
  onPoseChange?: (pose: CharacterPose) => void;
}

export function SkinStage({
  canvasId,
  canvasClassName,
  hostClassName,
  skinUrl,
  capeUrl,
  slim,
  pose,
  targetYaw,
  paused = false,
  onPoseChange,
}: SkinStageProps): React.ReactElement {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const [dims, setDims] = useState<{ w: number; h: number }>({
    w: 420,
    h: 480,
  });
  const [viewer, setViewer] = useState<SkinViewer | null>(null);
  const [webglOk] = useState<boolean>(() => isWebGLAvailable());

  const viewerRef = useRef<SkinViewer | null>(null);
  const canvasElRef = useRef<HTMLCanvasElement | null>(null);
  const voxelCacheRef = useRef(createVoxelCache());
  const mountedRef = useRef(true);

  const mouseYawRef = useRef(0);
  const mousePitchRef = useRef(0);
  const smoothYawRef = useRef(0);
  const smoothPitchRef = useRef(0);
  const targetRotYRef = useRef(targetYaw);
  const currentRotYRef = useRef(targetYaw);
  const nudgeElapsedRef = useRef(-1);
  const nudgeLastTimeRef = useRef(0);
  const pointerDownAtRef = useRef<{ x: number; y: number } | null>(null);
  const poseRef = useRef(pose);
  const onPoseChangeRef = useRef(onPoseChange);

  poseRef.current = pose;
  onPoseChangeRef.current = onPoseChange;
  targetRotYRef.current = targetYaw;

  const resolvedSkinUrl = useMemo(() => appendCacheBust(skinUrl), [skinUrl]);
  const resolvedCapeUrl = useMemo(() => appendCapeCacheBust(capeUrl), [capeUrl]);

  const viewerOptions = useMemo<SkinViewerOptions>(
    () =>
      ({
        fov: 36,
        zoom: 1,
        preserveDrawingBuffer: true,
      }) as SkinViewerOptions,
    []
  );

  // Track wrapper container size dynamically so ReactSkinview3d always gets numeric width/height
  useEffect(() => {
    const el = hostRef.current;
    if (!el) return;

    const measure = () => {
      const rect = el.getBoundingClientRect();
      if (rect.width < 20 || rect.height < 20) return;
      const w = Math.max(220, Math.round(rect.width));
      const h = Math.max(260, Math.round(rect.height));
      setDims((prev) => (prev.w === w && prev.h === h ? prev : { w, h }));
    };

    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    window.addEventListener("resize", measure);
    return () => {
      ro.disconnect();
      window.removeEventListener("resize", measure);
    };
  }, []);

  // Safe WebGL cleanup on genuine unmount (StrictMode-tolerant)
  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      queueMicrotask(() => {
        if (!mountedRef.current && viewerRef.current) {
          clearVoxelLayers(voxelCacheRef.current);
          viewerRef.current.dispose();
          viewerRef.current = null;
          setViewer(null);
        }
      });
    };
  }, []);

  const handleReady = useCallback(
    ({ viewer: v, canvasRef }: { viewer: SkinViewer; canvasRef: HTMLCanvasElement }) => {
      canvasRef.id = canvasId;
      canvasElRef.current = canvasRef;
      viewerRef.current = v;

      // Cosmic Studio Lighting: nebula fill + warm sun + cyan & violet rim lights
      if (v.globalLight) {
        v.globalLight.color.setHex(0xd0dcff);
        v.globalLight.intensity = 1.2;
      }
      if (v.cameraLight) {
        v.cameraLight.decay = 0;
        v.cameraLight.distance = 0;
        v.cameraLight.color.setHex(0xfff2d6);
        v.cameraLight.intensity = 2.6;
        v.cameraLight.position.set(-42, 54, -8);

        try {
          const cyanRim = v.cameraLight.clone();
          cyanRim.decay = 0;
          cyanRim.distance = 0;
          cyanRim.color.setHex(0x67e8f9);
          cyanRim.intensity = 0.85;
          cyanRim.position.set(48, 12, -75);
          v.camera.add(cyanRim);

          const violetRim = v.cameraLight.clone();
          violetRim.decay = 0;
          violetRim.distance = 0;
          violetRim.color.setHex(0xa78bfa);
          violetRim.intensity = 0.55;
          violetRim.position.set(-50, -24, -65);
          v.camera.add(violetRim);
        } catch {}
      }

      // Millida reference full-body framing
      v.camera.position.set(0, 1.2, 52);
      if (v.controls) {
        v.controls.enableZoom = false;
        v.controls.enablePan = false;
        v.controls.enableRotate = true;
        v.controls.rotateSpeed = 0.85;
        v.controls.target.set(0, -0.6, 0);
        v.controls.update();
      }
      v.fov = 36;
      v.zoom = 1;
      v.playerWrapper.rotation.y = currentRotYRef.current;

      setViewer(v);
    },
    [canvasId]
  );

  // Sync skin + slim model + 3D voxel extruded shell layers
  useEffect(() => {
    if (!viewer) return;
    let cancelled = false;

    viewer
      .loadSkin(resolvedSkinUrl, { model: slim ? "slim" : "default" })
      .then(() => {
        if (cancelled) return;
        rebuildVoxelLayers(viewer, slim, voxelCacheRef.current);
        try {
          viewer.render();
        } catch {}
      })
      .catch(() => {
        if (cancelled || resolvedSkinUrl === DEFAULT_STEVE_URL) return;
        viewer
          .loadSkin(DEFAULT_STEVE_URL, { model: "default" })
          .then(() => {
            if (cancelled) return;
            rebuildVoxelLayers(viewer, false, voxelCacheRef.current);
            try {
              viewer.render();
            } catch {}
          })
          .catch(() => {});
      });

    return () => {
      cancelled = true;
    };
  }, [viewer, resolvedSkinUrl, slim]);

  // Pause rendering cleanly when screen is inactive or game is running
  useEffect(() => {
    if (!viewer) return;
    viewer.renderPaused = paused;
    if (!paused) {
      try {
        viewer.render();
      } catch {}
    }
  }, [viewer, paused]);

  // Pose animation loop (HeroIdleAnimation, Dab/Hero, Walk, Wave + Nudge + Head Look)
  useEffect(() => {
    if (!viewer) return;

    const resetLimbs = (
      s: SkinViewer["playerObject"]["skin"],
      player: SkinViewer["playerObject"]
    ) => {
      player.position.set(0, 0, 0);
      player.rotation.x = 0;
      player.rotation.z = 0;
      const parts = [
        s.head,
        s.body,
        s.rightArm,
        s.leftArm,
        s.rightLeg,
        s.leftLeg,
      ];
      for (const p of parts) {
        p.rotation.set(0, 0, 0);
      }
    };

    const stepWrapperYaw = () => {
      const diff = targetRotYRef.current - currentRotYRef.current;
      if (Math.abs(diff) > 0.001) {
        currentRotYRef.current += diff * 0.14;
        viewer.playerWrapper.rotation.y = currentRotYRef.current;
      }
    };

    const applyNudgeOverlay = (
      player: SkinViewer["playerObject"],
      s: SkinViewer["playerObject"]["skin"]
    ) => {
      if (nudgeElapsedRef.current < 0) return;
      const now = performance.now();
      const dt = Math.min(
        0.05,
        Math.max(0, (now - nudgeLastTimeRef.current) / 1000)
      );
      nudgeLastTimeRef.current = now;
      nudgeElapsedRef.current += dt;
      const u = nudgeElapsedRef.current / 1.25;
      if (u >= 1) {
        nudgeElapsedRef.current = -1;
        return;
      }
      let push: number;
      if (u < 0.2) {
        const x = u / 0.2;
        push = x * x * (3 - 2 * x);
      } else if (u < 0.34) {
        push = 1;
      } else {
        const x = (u - 0.34) / 0.66;
        push = 1 - x * x * (3 - 2 * x);
      }
      const shakeEnv =
        push * (u < 0.55 ? 1 : Math.max(0, 1 - (u - 0.55) / 0.35));
      const shake = Math.sin(u * Math.PI * 10) * shakeEnv;

      player.position.z -= 1.45 * push;
      player.position.y += 0.22 * push;
      player.rotation.x -= 0.28 * push;
      player.rotation.z += shake * 0.05;

      s.body.rotation.x -= 0.16 * push;
      s.head.rotation.y += shake * 0.4;
      s.head.rotation.z += shake * 0.2;
      s.head.rotation.x -= 0.1 * push + Math.abs(shake) * 0.05;
      s.leftArm.rotation.x -= 0.5 * push;
      s.rightArm.rotation.x -= 0.45 * push;
      s.leftArm.rotation.z += 0.32 * push;
      s.rightArm.rotation.z -= 0.32 * push;
      if (player.cape) player.cape.rotation.x += 0.14 * push;
    };

    if (pose === "walk") {
      viewer.animation = new FunctionAnimation((player, progress) => {
        stepWrapperYaw();
        const s = player.skin;
        resetLimbs(s, player);
        const t = progress * 5.2;
        const swing = Math.sin(t) * 0.52;

        smoothYawRef.current += (mouseYawRef.current - smoothYawRef.current) * 0.1;
        s.head.rotation.y = smoothYawRef.current * 0.45 + Math.sin(t * 0.5) * 0.05;
        s.head.rotation.x = Math.cos(t * 2) * 0.03;

        s.leftLeg.rotation.x = swing;
        s.rightLeg.rotation.x = -swing;
        s.leftArm.rotation.x = -swing * 0.9;
        s.rightArm.rotation.x = swing * 0.9;
        s.leftArm.rotation.z = 0.07;
        s.rightArm.rotation.z = -0.07;

        if (player.cape) {
          player.cape.rotation.x = 0.32 + Math.abs(swing) * 0.22;
        }
      });
      return;
    }

    if (pose === "hero") {
      viewer.animation = new FunctionAnimation((player, progress) => {
        stepWrapperYaw();
        const s = player.skin;
        resetLimbs(s, player);
        const pulse = Math.sin(progress * 2.4) * 0.045;

        s.head.rotation.x = 0.44 + pulse * 0.4;
        s.head.rotation.y = -0.34;
        s.head.rotation.z = -0.08;

        s.rightArm.rotation.x = -1.38 + pulse;
        s.rightArm.rotation.z = 1.06;
        s.rightArm.rotation.y = 0.18;

        s.leftArm.rotation.x = -2.06 - pulse;
        s.leftArm.rotation.z = 0.56;
        s.leftArm.rotation.y = -0.12;

        s.rightLeg.rotation.x = -0.12;
        s.rightLeg.rotation.z = -0.04;
        s.leftLeg.rotation.x = 0.14;
        s.leftLeg.rotation.z = 0.05;

        if (player.cape) {
          player.cape.rotation.x = 0.34 + Math.sin(progress * 2.4) * 0.05;
        }
      });
      return;
    }

    if (pose === "wave") {
      viewer.animation = new FunctionAnimation((player, progress) => {
        stepWrapperYaw();
        const s = player.skin;
        resetLimbs(s, player);
        smoothYawRef.current += (mouseYawRef.current - smoothYawRef.current) * 0.12;
        smoothPitchRef.current +=
          (mousePitchRef.current - smoothPitchRef.current) * 0.12;

        s.head.rotation.y = smoothYawRef.current * 0.55;
        s.head.rotation.x = smoothPitchRef.current * 0.4 - 0.05;

        s.rightArm.rotation.x = -2.62;
        s.rightArm.rotation.z = -0.34 + Math.sin(progress * 8.0) * 0.28;
        s.leftArm.rotation.z = 0.08 + Math.cos(progress * 2.0) * 0.03;

        if (player.cape) {
          player.cape.rotation.x = 0.22 + Math.sin(progress * 2.5) * 0.04;
        }
      });
      return;
    }

    // Millida HeroIdleAnimation
    const slimFactor = slim ? 1 : 0;
    viewer.animation = new FunctionAnimation((player, progress) => {
      stepWrapperYaw();
      const s = player.skin;
      resetLimbs(s, player);
      smoothYawRef.current += (mouseYawRef.current - smoothYawRef.current) * 0.1;
      smoothPitchRef.current +=
        (mousePitchRef.current - smoothPitchRef.current) * 0.1;

      const t = progress;
      const breathe = Math.sin(t * 1.35);
      const wind = Math.sin(t * 2.1) * 0.5 + Math.sin(t * 3.4) * 0.5;
      const weight = 0.55 + Math.sin(t * 0.35) * 0.45;

      s.body.rotation.x = 0.02 + breathe * 0.025 - slimFactor * 0.01;
      s.body.rotation.z = (weight - 0.5) * (0.04 + slimFactor * 0.02);
      s.body.rotation.y = -0.04 + slimFactor * 0.02;

      s.head.rotation.y = smoothYawRef.current;
      s.head.rotation.x = smoothPitchRef.current - 0.03 + breathe * 0.015;

      s.leftArm.rotation.x = -0.04 + breathe * 0.035;
      s.leftArm.rotation.z = 0.06 + wind * 0.015 - slimFactor * 0.015;
      s.rightArm.rotation.x = -0.02 + Math.sin(t * 0.9 + 1.2) * 0.035;
      s.rightArm.rotation.z = -0.06 - weight * 0.02 + slimFactor * 0.015;

      s.leftLeg.rotation.x = -0.03 * weight;
      s.rightLeg.rotation.x = 0.04 * weight + slimFactor * 0.02;
      s.leftLeg.rotation.z = 0.015;
      s.rightLeg.rotation.z = -0.015;

      if (player.cape) {
        player.cape.rotation.x = 0.22 + wind * 0.05 + breathe * 0.02;
      }
      applyNudgeOverlay(player, s);
    });
  }, [viewer, pose, slim]);

  // Head tracking, single-click nudge, and double-click hero toggle
  useEffect(() => {
    const canvas = canvasElRef.current;
    if (!canvas) return;

    const onMouseMove = (e: MouseEvent) => {
      if (!viewerRef.current || viewerRef.current.renderPaused) return;
      const rect = canvas.getBoundingClientRect();
      if (!rect.width || !rect.height) return;
      const headCx = rect.left + rect.width * 0.5;
      const headCy = rect.top + rect.height * 0.28;
      const nx = Math.max(-1, Math.min(1, (e.clientX - headCx) / 420));
      const ny = Math.max(-1, Math.min(1, (e.clientY - headCy) / 340));
      mouseYawRef.current = nx * 0.5;
      mousePitchRef.current = ny * 0.32;
    };

    const onPointerDown = (e: PointerEvent) => {
      if (e.button === 0) pointerDownAtRef.current = { x: e.clientX, y: e.clientY };
    };

    const onPointerUp = (e: PointerEvent) => {
      if (!pointerDownAtRef.current || e.button !== 0) return;
      const dist = Math.hypot(
        e.clientX - pointerDownAtRef.current.x,
        e.clientY - pointerDownAtRef.current.y
      );
      pointerDownAtRef.current = null;
      if (dist < 5 && poseRef.current === "idle" && nudgeElapsedRef.current < 0) {
        nudgeElapsedRef.current = 0;
        nudgeLastTimeRef.current = performance.now();
      }
    };

    const onDblClick = () => {
      if (!onPoseChangeRef.current) return;
      onPoseChangeRef.current(poseRef.current === "hero" ? "idle" : "hero");
    };

    window.addEventListener("mousemove", onMouseMove);
    canvas.addEventListener("pointerdown", onPointerDown);
    canvas.addEventListener("pointerup", onPointerUp);
    canvas.addEventListener("dblclick", onDblClick);
    return () => {
      window.removeEventListener("mousemove", onMouseMove);
      canvas.removeEventListener("pointerdown", onPointerDown);
      canvas.removeEventListener("pointerup", onPointerUp);
      canvas.removeEventListener("dblclick", onDblClick);
    };
  }, [viewer]);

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
          <ReactSkinview3d
            className={canvasClassName}
            width={dims.w}
            height={dims.h}
            skinUrl={resolvedSkinUrl}
            capeUrl={resolvedCapeUrl}
            onReady={handleReady}
            options={viewerOptions}
          />
        </WebGLErrorBoundary>
      ) : (
        fallbackNode
      )}
    </div>
  );
}
