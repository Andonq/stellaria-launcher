/**
 * Minecraft-style floating nametag above Steve's head (ported from Millida `Nametag.tsx`).
 */
export function Nametag({
  nick,
  at,
}: {
  nick: string;
  at: { x: number; y: number } | null;
}) {
  if (!nick || !at) return null;
  return (
    <span className="mc-nametag" style={{ left: `${at.x}px`, top: `${at.y}px` }}>
      {nick}
    </span>
  );
}

/** Compute nametag position in stage pixels above the figure's top NDC edge. */
export function nametagSpot(
  ndc: { minX: number; maxX: number; maxY: number },
  width: number,
  height: number
): { x: number; y: number } {
  return {
    x: (((ndc.minX + ndc.maxX) / 2 + 1) / 2) * width,
    y: (1 - (ndc.maxY + 1) / 2) * height - 8,
  };
}
