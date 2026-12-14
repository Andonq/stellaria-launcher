export type DeviceTier = "low" | "mid" | "high";

export function currentDeviceTier(): DeviceTier {
  if (typeof navigator === "undefined") return "high";
  const nav = navigator as Navigator & { deviceMemory?: number };
  const mem = nav.deviceMemory;
  const cores = nav.hardwareConcurrency;
  if (
    (typeof mem === "number" && mem <= 4) ||
    (typeof cores === "number" && cores <= 4)
  ) {
    return "low";
  }
  if (
    (typeof mem === "number" && mem < 8) ||
    (typeof cores === "number" && cores < 8)
  ) {
    return "mid";
  }
  return "high";
}

export function maxCanvasPixelRatio(tier: DeviceTier): number {
  if (tier === "low") return 1;
  if (tier === "mid") return 1.5;
  return Infinity;
}

export function currentSceneFpsCap(): number {
  return currentDeviceTier() === "low" ? 30 : 60;
}

export function noteWebviewGpu(_name: string): void {
  // Telemetry hook required by mine3d scene-loop.
}
