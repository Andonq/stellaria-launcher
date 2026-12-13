import type { BodyPart, SkinViewer } from "skinview3d";

type UnknownMesh = {
  parent?: { remove: (obj: UnknownMesh) => void; add: (obj: UnknownMesh) => void } | null;
  geometry: {
    dispose: () => void;
    constructor: { prototype: object };
    attributes: { position: { constructor: new (arr: Float32Array, itemSize: number) => unknown } };
  };
  name: string;
  position: { copy: (v: unknown) => void };
  constructor: new (geo: unknown, mat: unknown) => UnknownMesh;
};

type VoxelMaterial = {
  transparent: boolean;
  alphaTest: number;
  roughness: number;
  metalness: number;
  map: unknown;
  needsUpdate: boolean;
  clone: () => VoxelMaterial;
};

export interface VoxelCache {
  meshes: UnknownMesh[];
  material: VoxelMaterial | null;
}

export function createVoxelCache(): VoxelCache {
  return { meshes: [], material: null };
}

export function clearVoxelLayers(cache: VoxelCache): void {
  for (const m of cache.meshes) {
    if (m.parent) m.parent.remove(m);
    if (m.geometry) m.geometry.dispose();
  }
  cache.meshes = [];
}

interface PartSpec {
  part: BodyPart;
  w: number;
  h: number;
  d: number;
  u: number;
  v: number;
  thick: number;
}

interface FaceCull {
  pz?: boolean;
  nz?: boolean;
  px?: boolean;
  nx?: boolean;
  py?: boolean;
  ny?: boolean;
}

type BufferGeometryConstructor = new () => {
  setAttribute: (name: string, attr: unknown) => void;
};

type BufferAttributeConstructor = new (array: Float32Array, itemSize: number) => unknown;

function buildPartVoxelGeometry(
  spec: PartSpec,
  k: number,
  texW: number,
  texH: number,
  alphaAt: (px: number, py: number) => number,
  BufferGeoClass: BufferGeometryConstructor,
  BufferAttrClass: BufferAttributeConstructor
): unknown {
  const { w, h, d, u, v, thick } = spec;
  const fw = Math.round(w * k);
  const fh = Math.round(h * k);
  const fd = Math.round(d * k);
  const gap = 0.015;

  const spanW = w + thick * 1.45;
  const spanH = h + thick * 1.45;
  const spanD = d + thick * 1.45;

  const positions: number[] = [];
  const normals: number[] = [];
  const uvs: number[] = [];

  const pushQuad = (
    p0: [number, number, number],
    p1: [number, number, number],
    p2: [number, number, number],
    p3: [number, number, number],
    nx: number,
    ny: number,
    nz: number,
    uCoord: number,
    vCoord: number
  ) => {
    positions.push(
      p0[0], p0[1], p0[2],
      p1[0], p1[1], p1[2],
      p2[0], p2[1], p2[2],
      p0[0], p0[1], p0[2],
      p2[0], p2[1], p2[2],
      p3[0], p3[1], p3[2]
    );
    for (let i = 0; i < 6; i++) {
      normals.push(nx, ny, nz);
      uvs.push(uCoord, vCoord);
    }
  };

  const pushBox = (
    x0: number,
    x1: number,
    y0: number,
    y1: number,
    z0: number,
    z1: number,
    cull: FaceCull,
    uCoord: number,
    vCoord: number
  ) => {
    if (!cull.pz) {
      pushQuad([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1], 0, 0, 1, uCoord, vCoord);
    }
    if (!cull.nz) {
      pushQuad([x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0], 0, 0, -1, uCoord, vCoord);
    }
    if (!cull.px) {
      pushQuad([x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1], 1, 0, 0, uCoord, vCoord);
    }
    if (!cull.nx) {
      pushQuad([x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0], -1, 0, 0, uCoord, vCoord);
    }
    if (!cull.py) {
      pushQuad([x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0], 0, 1, 0, uCoord, vCoord);
    }
    if (!cull.ny) {
      pushQuad([x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1], 0, -1, 0, uCoord, vCoord);
    }
  };

  const isSolid = (
    tx0: number,
    ty0: number,
    cols: number,
    rows: number,
    ix: number,
    iy: number
  ): boolean => {
    if (ix < 0 || iy < 0 || ix >= cols || iy >= rows) return false;
    return alphaAt(tx0 + ix, ty0 + iy) >= 24;
  };

  // 1. FRONT (+Z)
  {
    const tx0 = Math.round((u + d) * k);
    const ty0 = Math.round((v + d) * k);
    const stepX = spanW / fw;
    const stepY = spanH / fh;
    const z0 = d / 2 + gap;
    const z1 = z0 + thick;
    for (let iy = 0; iy < fh; iy++) {
      for (let ix = 0; ix < fw; ix++) {
        if (!isSolid(tx0, ty0, fw, fh, ix, iy)) continue;
        const x0 = -spanW / 2 + ix * stepX;
        const x1 = x0 + stepX;
        const y1 = spanH / 2 - iy * stepY;
        const y0 = y1 - stepY;
        const uc = (tx0 + ix + 0.5) / texW;
        const vc = 1 - (ty0 + iy + 0.5) / texH;
        pushBox(x0, x1, y0, y1, z0, z1, {
          nx: isSolid(tx0, ty0, fw, fh, ix - 1, iy),
          px: isSolid(tx0, ty0, fw, fh, ix + 1, iy),
          py: isSolid(tx0, ty0, fw, fh, ix, iy - 1),
          ny: isSolid(tx0, ty0, fw, fh, ix, iy + 1),
        }, uc, vc);
      }
    }
  }

  // 2. BACK (-Z)
  {
    const tx0 = Math.round((u + 2 * d + w) * k);
    const ty0 = Math.round((v + d) * k);
    const stepX = spanW / fw;
    const stepY = spanH / fh;
    const z1 = -(d / 2 + gap);
    const z0 = z1 - thick;
    for (let iy = 0; iy < fh; iy++) {
      for (let ix = 0; ix < fw; ix++) {
        if (!isSolid(tx0, ty0, fw, fh, ix, iy)) continue;
        const x1 = spanW / 2 - ix * stepX;
        const x0 = x1 - stepX;
        const y1 = spanH / 2 - iy * stepY;
        const y0 = y1 - stepY;
        const uc = (tx0 + ix + 0.5) / texW;
        const vc = 1 - (ty0 + iy + 0.5) / texH;
        pushBox(x0, x1, y0, y1, z0, z1, {
          px: isSolid(tx0, ty0, fw, fh, ix - 1, iy),
          nx: isSolid(tx0, ty0, fw, fh, ix + 1, iy),
          py: isSolid(tx0, ty0, fw, fh, ix, iy - 1),
          ny: isSolid(tx0, ty0, fw, fh, ix, iy + 1),
        }, uc, vc);
      }
    }
  }

  // 3. CHARACTER RIGHT SIDE (-X)
  {
    const tx0 = Math.round(u * k);
    const ty0 = Math.round((v + d) * k);
    const stepZ = spanD / fd;
    const stepY = spanH / fh;
    const x1 = -(w / 2 + gap);
    const x0 = x1 - thick;
    for (let iy = 0; iy < fh; iy++) {
      for (let ix = 0; ix < fd; ix++) {
        if (!isSolid(tx0, ty0, fd, fh, ix, iy)) continue;
        const z0 = -spanD / 2 + ix * stepZ;
        const z1 = z0 + stepZ;
        const y1 = spanH / 2 - iy * stepY;
        const y0 = y1 - stepY;
        const uc = (tx0 + ix + 0.5) / texW;
        const vc = 1 - (ty0 + iy + 0.5) / texH;
        pushBox(x0, x1, y0, y1, z0, z1, {
          nz: isSolid(tx0, ty0, fd, fh, ix - 1, iy),
          pz: isSolid(tx0, ty0, fd, fh, ix + 1, iy),
          py: isSolid(tx0, ty0, fd, fh, ix, iy - 1),
          ny: isSolid(tx0, ty0, fd, fh, ix, iy + 1),
        }, uc, vc);
      }
    }
  }

  // 4. CHARACTER LEFT SIDE (+X)
  {
    const tx0 = Math.round((u + d + w) * k);
    const ty0 = Math.round((v + d) * k);
    const stepZ = spanD / fd;
    const stepY = spanH / fh;
    const x0 = w / 2 + gap;
    const x1 = x0 + thick;
    for (let iy = 0; iy < fh; iy++) {
      for (let ix = 0; ix < fd; ix++) {
        if (!isSolid(tx0, ty0, fd, fh, ix, iy)) continue;
        const z1 = spanD / 2 - ix * stepZ;
        const z0 = z1 - stepZ;
        const y1 = spanH / 2 - iy * stepY;
        const y0 = y1 - stepY;
        const uc = (tx0 + ix + 0.5) / texW;
        const vc = 1 - (ty0 + iy + 0.5) / texH;
        pushBox(x0, x1, y0, y1, z0, z1, {
          pz: isSolid(tx0, ty0, fd, fh, ix - 1, iy),
          nz: isSolid(tx0, ty0, fd, fh, ix + 1, iy),
          py: isSolid(tx0, ty0, fd, fh, ix, iy - 1),
          ny: isSolid(tx0, ty0, fd, fh, ix, iy + 1),
        }, uc, vc);
      }
    }
  }

  // 5. TOP (+Y)
  {
    const tx0 = Math.round((u + d) * k);
    const ty0 = Math.round(v * k);
    const stepX = spanW / fw;
    const stepZ = spanD / fd;
    const y0 = h / 2 + gap;
    const y1 = y0 + thick;
    for (let iy = 0; iy < fd; iy++) {
      for (let ix = 0; ix < fw; ix++) {
        if (!isSolid(tx0, ty0, fw, fd, ix, iy)) continue;
        const x0 = -spanW / 2 + ix * stepX;
        const x1 = x0 + stepX;
        const z0 = -spanD / 2 + iy * stepZ;
        const z1 = z0 + stepZ;
        const uc = (tx0 + ix + 0.5) / texW;
        const vc = 1 - (ty0 + iy + 0.5) / texH;
        pushBox(x0, x1, y0, y1, z0, z1, {
          nx: isSolid(tx0, ty0, fw, fd, ix - 1, iy),
          px: isSolid(tx0, ty0, fw, fd, ix + 1, iy),
          nz: isSolid(tx0, ty0, fw, fd, ix, iy - 1),
          pz: isSolid(tx0, ty0, fw, fd, ix, iy + 1),
        }, uc, vc);
      }
    }
  }

  // 6. BOTTOM (-Y)
  {
    const tx0 = Math.round((u + d + w) * k);
    const ty0 = Math.round(v * k);
    const stepX = spanW / fw;
    const stepZ = spanD / fd;
    const y1 = -(h / 2 + gap);
    const y0 = y1 - thick;
    for (let iy = 0; iy < fd; iy++) {
      for (let ix = 0; ix < fw; ix++) {
        if (!isSolid(tx0, ty0, fw, fd, ix, iy)) continue;
        const x0 = -spanW / 2 + ix * stepX;
        const x1 = x0 + stepX;
        const z0 = -spanD / 2 + iy * stepZ;
        const z1 = z0 + stepZ;
        const uc = (tx0 + ix + 0.5) / texW;
        const vc = 1 - (ty0 + iy + 0.5) / texH;
        pushBox(x0, x1, y0, y1, z0, z1, {
          nx: isSolid(tx0, ty0, fw, fd, ix - 1, iy),
          px: isSolid(tx0, ty0, fw, fd, ix + 1, iy),
          nz: isSolid(tx0, ty0, fw, fd, ix, iy - 1),
          pz: isSolid(tx0, ty0, fw, fd, ix, iy + 1),
        }, uc, vc);
      }
    }
  }

  if (!positions.length) return null;

  const geo = new BufferGeoClass();
  geo.setAttribute("position", new BufferAttrClass(new Float32Array(positions), 3));
  geo.setAttribute("normal", new BufferAttrClass(new Float32Array(normals), 3));
  geo.setAttribute("uv", new BufferAttrClass(new Float32Array(uvs), 2));
  return geo;
}

export function rebuildVoxelLayers(
  viewer: SkinViewer,
  slim: boolean,
  cache: VoxelCache
): void {
  const anyViewer = viewer as unknown as {
    skinCanvas?: HTMLCanvasElement;
    skinTexture?: unknown;
    playerObject?: SkinViewer["playerObject"];
  };
  if (!anyViewer.skinCanvas || !anyViewer.playerObject) return;

  try {
    clearVoxelLayers(cache);
    const skin = anyViewer.playerObject.skin;
    const sc = anyViewer.skinCanvas;
    const texW = sc.width;
    const texH = sc.height;
    if (!texW || !texH || texW < 64 || texH < 64) {
      skin.setOuterLayerVisible(true);
      return;
    }

    const k = texW / 64;
    const ctx = sc.getContext("2d", { willReadFrequently: true });
    if (!ctx) {
      skin.setOuterLayerVisible(true);
      return;
    }

    let imgData: Uint8ClampedArray;
    try {
      imgData = ctx.getImageData(0, 0, texW, texH).data;
    } catch {
      skin.setOuterLayerVisible(true);
      return;
    }

    skin.setOuterLayerVisible(false);

    const sampleMesh = skin.head.innerLayer as unknown as UnknownMesh;
    const MeshClass = sampleMesh.constructor;
    const BoxGeoClass = sampleMesh.geometry.constructor;
    const BufferGeoClass = Object.getPrototypeOf(BoxGeoClass.prototype)
      .constructor as BufferGeometryConstructor;
    const BufferAttrClass = sampleMesh.geometry.attributes.position
      .constructor as BufferAttributeConstructor;

    const layerMat = (skin as unknown as { layer1Material: VoxelMaterial }).layer1Material;
    if (!cache.material) {
      cache.material = layerMat.clone();
      cache.material.transparent = false;
      cache.material.alphaTest = 0.1;
      cache.material.roughness = 0.92;
      cache.material.metalness = 0.0;
    }
    cache.material.map = anyViewer.skinTexture;
    cache.material.needsUpdate = true;

    const armW = slim ? 3 : 4;
    const partsSpec: PartSpec[] = [
      { part: skin.head, w: 8, h: 8, d: 8, u: 32, v: 0, thick: 0.54 },
      { part: skin.body, w: 8, h: 12, d: 4, u: 16, v: 32, thick: 0.4 },
      { part: skin.rightArm, w: armW, h: 12, d: 4, u: 40, v: 32, thick: 0.4 },
      { part: skin.leftArm, w: armW, h: 12, d: 4, u: 48, v: 48, thick: 0.4 },
      { part: skin.rightLeg, w: 4, h: 12, d: 4, u: 0, v: 32, thick: 0.4 },
      { part: skin.leftLeg, w: 4, h: 12, d: 4, u: 0, v: 48, thick: 0.4 },
    ];

    const alphaAt = (px: number, py: number): number => {
      if (px < 0 || py < 0 || px >= texW || py >= texH) return 0;
      return imgData[(py * texW + px) * 4 + 3] ?? 0;
    };

    for (const spec of partsSpec) {
      const geo = buildPartVoxelGeometry(
        spec,
        k,
        texW,
        texH,
        alphaAt,
        BufferGeoClass,
        BufferAttrClass
      );
      if (!geo) continue;
      const inner = spec.part.innerLayer as unknown as UnknownMesh;
      const targetParent = inner.parent ?? (spec.part as unknown as UnknownMesh["parent"]);
      const mesh = new MeshClass(geo, cache.material);
      mesh.name = `${spec.part.name}_voxels3d`;
      mesh.position.copy(inner.position);
      targetParent?.add(mesh);
      cache.meshes.push(mesh);
    }
  } catch (err) {
    console.error("[skin3d] voxel rebuild failed:", err);
    try {
      anyViewer.playerObject.skin.setOuterLayerVisible(true);
    } catch {}
  }
}
