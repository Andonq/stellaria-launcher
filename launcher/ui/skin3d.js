// True WebGL / Three.js 3D Minecraft Viewer with 3D Voxel Extruded Skin Layers (3dskinlayers style)
(function () {
  const DEFAULT_STEVE_URL = "/static/assets/steve.png";

  class SkinViewer3D {
    constructor(canvas, opts = {}) {
      this.canvas = canvas;
      this.pose = opts.initialPose || "idle";
      this.slim = false;
      this.skinUrl = DEFAULT_STEVE_URL;
      this.capeUrl = null;
      this._mouseYaw = 0;
      this._mousePitch = 0;
      this._smoothYaw = 0;
      this._smoothPitch = 0;
      this._targetRotY = opts.initialYaw ?? -0.42;
      this._currentRotY = this._targetRotY;
      this._voxelMeshes = [];
      this._voxelMaterial = null;
      this._nudgeElapsed = -1;
      this._nudgeLastTime = 0;
      this._fallback2d = false;
      this._fallbackImg = null;
      this._fallbackRaf = 0;
      this._pointerDownAt = null;
      this.viewer = null;

      this._initWebGL();
      this._bindInteractions();
      this._observeVisibilityAndSize();
    }

    get yaw() {
      return this._targetRotY;
    }

    set yaw(val) {
      this._targetRotY = Number(val) || 0;
    }

    _initWebGL() {
      if (!window.skinview3d || !window.skinview3d.SkinViewer) {
        console.error("skinview3d bundle is not loaded");
        return;
      }

      const rect = this.canvas.getBoundingClientRect();
      const w = Math.max(240, Math.round(rect.width || this.canvas.width || 440));
      const h = Math.max(280, Math.round(rect.height || this.canvas.height || 500));

      try {
        this.viewer = new window.skinview3d.SkinViewer({
          canvas: this.canvas,
          width: w,
          height: h,
          fov: 36,
          zoom: 0.88,
          preserveDrawingBuffer: true,
        });
      } catch (err) {
        console.warn("WebGL initialization failed, switching to 2D isometric fallback:", err);
        this.viewer = null;
        this._init2DFallback(w, h);
        return;
      }

      // Cosmic Studio Lighting: cool nebula fill + warm starlight sun + cyan/violet rim lights
      if (this.viewer.globalLight) {
        this.viewer.globalLight.color.setHex(0xd0dcff);
        this.viewer.globalLight.intensity = 1.2;
      }
      if (this.viewer.cameraLight) {
        this.viewer.cameraLight.decay = 0;
        this.viewer.cameraLight.distance = 0;
        this.viewer.cameraLight.color.setHex(0xfff2d6);
        this.viewer.cameraLight.intensity = 2.6;
        this.viewer.cameraLight.position.set(-42, 54, -8);

        try {
          const cyanRim = this.viewer.cameraLight.clone();
          cyanRim.decay = 0;
          cyanRim.distance = 0;
          cyanRim.color.setHex(0x67e8f9);
          cyanRim.intensity = 0.85;
          cyanRim.position.set(48, 12, -75);
          this.viewer.camera.add(cyanRim);

          const violetRim = this.viewer.cameraLight.clone();
          violetRim.decay = 0;
          violetRim.distance = 0;
          violetRim.color.setHex(0xa78bfa);
          violetRim.intensity = 0.55;
          violetRim.position.set(-50, -24, -65);
          this.viewer.camera.add(violetRim);
        } catch {}
      }

      // Millida reference framing: the player spans y=-16..+16 world units,
      // so the camera must sit ~50+ units back to fit the whole body.
      // Anything closer crops the character to a single voxel part.
      this.viewer.camera.position.set(0, 1.2, 52);
      if (this.viewer.controls) {
        this.viewer.controls.enableZoom = false;
        this.viewer.controls.enablePan = false;
        this.viewer.controls.enableRotate = true;
        this.viewer.controls.rotateSpeed = 0.85;
        this.viewer.controls.target.set(0, -0.6, 0);
        this.viewer.controls.update();
      }
      this.viewer.fov = 36;
      this.viewer.zoom = 1;
      this.viewer.playerWrapper.rotation.y = this._currentRotY;

      this.setSkin(DEFAULT_STEVE_URL, false);
      this.setPose(this.pose);
    }

    // ---------- 3D Voxel Skin Layer Extruder (like Minecraft 3D Skin Layers mod) ----------

    _clearVoxelLayers() {
      for (const m of this._voxelMeshes) {
        if (m.parent) m.parent.remove(m);
        if (m.geometry) m.geometry.dispose();
      }
      this._voxelMeshes = [];
    }

    _rebuildVoxelLayers() {
      if (!this.viewer || !this.viewer.skinCanvas || !this.viewer.playerObject) {
        console.log("[skin3d] rebuild skipped:", !!this.viewer, !!this.viewer?.skinCanvas, !!this.viewer?.playerObject);
        return;
      }
      try {
        this._rebuildVoxelLayersInner();
      } catch (err) {
        console.error("[skin3d] voxel rebuild FAILED:", err);
        try { this.viewer.playerObject.skin.setOuterLayerVisible(true); } catch {}
      }
    }

    _rebuildVoxelLayersInner() {
      this._clearVoxelLayers();

      const skin = this.viewer.playerObject.skin;
      const sc = this.viewer.skinCanvas;
      const texW = sc.width;
      const texH = sc.height;
      if (!texW || !texH || texW < 64 || texH < 64) {
        skin.setOuterLayerVisible(true);
        return;
      }

      const k = texW / 64;
      const ctx = sc.getContext("2d", { willReadFrequently: true });
      let imgData;
      try {
        imgData = ctx.getImageData(0, 0, texW, texH).data;
      } catch {
        skin.setOuterLayerVisible(true);
        return;
      }

      // Hide flat 2D outer shell and replace with real 3D extruded voxel meshes!
      skin.setOuterLayerVisible(false);

      // Extract Three.js constructors directly from existing innerLayer mesh (zero extra bundle!)
      const sampleMesh = skin.head.innerLayer;
      const MeshClass = sampleMesh.constructor;
      const BoxGeoClass = sampleMesh.geometry.constructor;
      const BufferGeoClass = Object.getPrototypeOf(BoxGeoClass.prototype).constructor;
      const BufferAttrClass = sampleMesh.geometry.attributes.position.constructor;

      if (!this._voxelMaterial) {
        this._voxelMaterial = skin.layer1Material.clone();
        this._voxelMaterial.transparent = false;
        this._voxelMaterial.alphaTest = 0.1;
        this._voxelMaterial.roughness = 0.92;
        this._voxelMaterial.metalness = 0.0;
      }
      this._voxelMaterial.map = this.viewer.skinTexture;
      this._voxelMaterial.needsUpdate = true;

      const armW = this.slim ? 3 : 4;
      const partsSpec = [
        { part: skin.head, w: 8, h: 8, d: 8, u: 32, v: 0, thick: 0.54 },
        { part: skin.body, w: 8, h: 12, d: 4, u: 16, v: 32, thick: 0.40 },
        { part: skin.rightArm, w: armW, h: 12, d: 4, u: 40, v: 32, thick: 0.40 },
        { part: skin.leftArm, w: armW, h: 12, d: 4, u: 48, v: 48, thick: 0.40 },
        { part: skin.rightLeg, w: 4, h: 12, d: 4, u: 0, v: 32, thick: 0.40 },
        { part: skin.leftLeg, w: 4, h: 12, d: 4, u: 0, v: 48, thick: 0.40 },
      ];

      const alphaAt = (px, py) => {
        if (px < 0 || py < 0 || px >= texW || py >= texH) return 0;
        return imgData[(py * texW + px) * 4 + 3];
      };

      for (const spec of partsSpec) {
        const geo = this._buildPartVoxelGeometry(
          spec,
          k,
          texW,
          texH,
          alphaAt,
          BufferGeoClass,
          BufferAttrClass
        );
        if (!geo) continue;

        const targetParent = spec.part.innerLayer.parent || spec.part;
        const mesh = new MeshClass(geo, this._voxelMaterial);
        mesh.name = `${spec.part.name}_voxels3d`;
        mesh.position.copy(spec.part.innerLayer.position);
        targetParent.add(mesh);
        this._voxelMeshes.push(mesh);
      }
      console.log("[skin3d] voxel meshes built:", this._voxelMeshes.length,
        "camPos:", this.viewer.camera.position.toArray().map(n => n.toFixed(1)).join(","),
        "renderer size:", this.viewer.width + "x" + this.viewer.height);
    }

    _buildPartVoxelGeometry(spec, k, texW, texH, alphaAt, BufferGeoClass, BufferAttrClass) {
      const { w, h, d, u, v, thick } = spec;
      const fw = Math.round(w * k);
      const fh = Math.round(h * k);
      const fd = Math.round(d * k);
      const gap = 0.015;

      // Span outer grid slightly beyond inner box so 90-degree corner voxels meet cleanly without corner notches
      const spanW = w + thick * 1.45;
      const spanH = h + thick * 1.45;
      const spanD = d + thick * 1.45;

      const positions = [];
      const normals = [];
      const uvs = [];

      // Emit a single quad with CCW vertices (v0, v1, v2, v3) and constant normal + pixel-center UV
      const pushQuad = (p0, p1, p2, p3, nx, ny, nz, uCoord, vCoord) => {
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

      // Emit an axis-aligned 3D box [x0..x1, y0..y1, z0..z1] with optional culled neighbor faces
      const pushBox = (x0, x1, y0, y1, z0, z1, cull, uCoord, vCoord) => {
        // +Z (front)
        if (!cull.pz) {
          pushQuad([x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1], 0, 0, 1, uCoord, vCoord);
        }
        // -Z (back)
        if (!cull.nz) {
          pushQuad([x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0], 0, 0, -1, uCoord, vCoord);
        }
        // +X (right)
        if (!cull.px) {
          pushQuad([x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1], 1, 0, 0, uCoord, vCoord);
        }
        // -X (left)
        if (!cull.nx) {
          pushQuad([x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0], -1, 0, 0, uCoord, vCoord);
        }
        // +Y (top)
        if (!cull.py) {
          pushQuad([x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0], 0, 1, 0, uCoord, vCoord);
        }
        // -Y (bottom)
        if (!cull.ny) {
          pushQuad([x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1], 0, -1, 0, uCoord, vCoord);
        }
      };

      const isSolid = (tx0, ty0, cols, rows, ix, iy) => {
        if (ix < 0 || iy < 0 || ix >= cols || iy >= rows) return false;
        return alphaAt(tx0 + ix, ty0 + iy) >= 24;
      };

      // 1. FRONT (+Z): tx=(u+d)*k, ty=(v+d)*k, cols=fw (X: - -> +), rows=fh (Y: + -> -)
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

      // 2. BACK (-Z): tx=(u+2d+w)*k, ty=(v+d)*k, cols=fw (X: + -> -), rows=fh (Y: + -> -)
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

      // 3. CHARACTER RIGHT SIDE (-X): tx=u*k, ty=(v+d)*k, cols=fd (Z: - -> +), rows=fh (Y: + -> -)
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

      // 4. CHARACTER LEFT SIDE (+X): tx=(u+d+w)*k, ty=(v+d)*k, cols=fd (Z: + -> -), rows=fh (Y: + -> -)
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

      // 5. TOP (+Y): tx=(u+d)*k, ty=v*k, cols=fw (X: - -> +), rows=fd (Z: - -> +)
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

      // 6. BOTTOM (-Y): tx=(u+d+w)*k, ty=v*k, cols=fw (X: - -> +), rows=fd (Z: - -> +)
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

    // ---------- Smooth Animations & Poses ----------

    _resetLimbs(skin, player) {
      if (player) {
        player.position.set(0, 0, 0);
        player.rotation.x = 0;
        player.rotation.z = 0;
      }
      const parts = [skin.head, skin.body, skin.rightArm, skin.leftArm, skin.rightLeg, skin.leftLeg];
      for (const p of parts) {
        if (p) p.rotation.set(0, 0, 0);
      }
    }

    nudge() {
      if (this._nudgeElapsed >= 0) return;
      this._nudgeElapsed = 0;
      this._nudgeLastTime = performance.now();
    }

    _applyNudgeOverlay(player, s) {
      if (this._nudgeElapsed < 0) return;
      const now = performance.now();
      const dt = Math.min(0.05, Math.max(0, (now - this._nudgeLastTime) / 1000));
      this._nudgeLastTime = now;
      this._nudgeElapsed += dt;
      const dur = 1.25;
      const u = this._nudgeElapsed / dur;
      if (u >= 1) {
        this._nudgeElapsed = -1;
        return;
      }
      let push;
      if (u < 0.2) {
        const x = u / 0.2;
        push = x * x * (3 - 2 * x);
      } else if (u < 0.34) {
        push = 1;
      } else {
        const x = (u - 0.34) / 0.66;
        push = 1 - x * x * (3 - 2 * x);
      }
      const shakeEnv = push * (u < 0.55 ? 1 : Math.max(0, 1 - (u - 0.55) / 0.35));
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
    }

    _stepWrapperYaw() {
      if (!this.viewer || !this.viewer.playerWrapper) return;
      const diff = this._targetRotY - this._currentRotY;
      if (Math.abs(diff) > 0.001) {
        this._currentRotY += diff * 0.14;
        this.viewer.playerWrapper.rotation.y = this._currentRotY;
      }
    }

    setPose(pose) {
      const allowed = ["idle", "walk", "wave", "hero", "dab"];
      const normalized = pose === "dab" ? "hero" : allowed.includes(pose) ? pose : "idle";
      this.pose = normalized;
      if (!this.viewer) return;

      const sv = window.skinview3d;

      if (normalized === "walk") {
        this.yaw = -0.38;
        this.viewer.animation = new sv.FunctionAnimation((player, progress) => {
          this._stepWrapperYaw();
          const s = player.skin;
          this._resetLimbs(s, player);
          const t = progress * 5.2;
          const swing = Math.sin(t) * 0.52;

          this._smoothYaw += (this._mouseYaw - this._smoothYaw) * 0.1;
          s.head.rotation.y = this._smoothYaw * 0.45 + Math.sin(t * 0.5) * 0.05;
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

      if (normalized === "hero") {
        this.yaw = 0.46;
        this.viewer.animation = new sv.FunctionAnimation((player, progress) => {
          this._stepWrapperYaw();
          const s = player.skin;
          this._resetLimbs(s, player);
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

      if (normalized === "wave") {
        this.yaw = -0.32;
        this.viewer.animation = new sv.FunctionAnimation((player, progress) => {
          this._stepWrapperYaw();
          const s = player.skin;
          this._resetLimbs(s, player);
          this._smoothYaw += (this._mouseYaw - this._smoothYaw) * 0.12;
          this._smoothPitch += (this._mousePitch - this._smoothPitch) * 0.12;

          s.head.rotation.y = this._smoothYaw * 0.55;
          s.head.rotation.x = this._smoothPitch * 0.4 - 0.05;

          s.rightArm.rotation.x = -2.62;
          s.rightArm.rotation.z = -0.34 + Math.sin(progress * 8.0) * 0.28;
          s.leftArm.rotation.z = 0.08 + Math.cos(progress * 2.0) * 0.03;

          if (player.cape) {
            player.cape.rotation.x = 0.22 + Math.sin(progress * 2.5) * 0.04;
          }
        });
        return;
      }

      // Millida HeroIdleAnimation: grounded stance, calm breathing, head-only cursor look, click nudge
      this.viewer.animation = new sv.FunctionAnimation((player, progress) => {
        this._stepWrapperYaw();
        const s = player.skin;
        this._resetLimbs(s, player);
        this._smoothYaw += (this._mouseYaw - this._smoothYaw) * 0.1;
        this._smoothPitch += (this._mousePitch - this._smoothPitch) * 0.1;

        const t = progress;
        const breathe = Math.sin(t * 1.35);
        const wind = Math.sin(t * 2.1) * 0.5 + Math.sin(t * 3.4) * 0.5;
        const weight = 0.55 + Math.sin(t * 0.35) * 0.45;
        const slim = this.slim ? 1 : 0;

        s.body.rotation.x = 0.02 + breathe * 0.025 - slim * 0.01;
        s.body.rotation.z = (weight - 0.5) * (0.04 + slim * 0.02);
        s.body.rotation.y = -0.04 + slim * 0.02;

        s.head.rotation.y = this._smoothYaw;
        s.head.rotation.x = this._smoothPitch - 0.03 + breathe * 0.015;

        s.leftArm.rotation.x = -0.04 + breathe * 0.035;
        s.leftArm.rotation.z = 0.06 + wind * 0.015 - slim * 0.015;
        s.rightArm.rotation.x = -0.02 + Math.sin(t * 0.9 + 1.2) * 0.035;
        s.rightArm.rotation.z = -0.06 - weight * 0.02 + slim * 0.015;

        s.leftLeg.rotation.x = -0.03 * weight;
        s.rightLeg.rotation.x = 0.04 * weight + slim * 0.02;
        s.leftLeg.rotation.z = 0.015;
        s.rightLeg.rotation.z = -0.015;

        if (player.cape) {
          player.cape.rotation.x = 0.22 + wind * 0.05 + breathe * 0.02;
        }
        this._applyNudgeOverlay(player, s);
      });
    }

    nextPose() {
      const order = ["idle", "hero", "walk", "wave"];
      const idx = (order.indexOf(this.pose) + 1) % order.length;
      if (order[idx] === "idle") {
        this.yaw = -0.42;
      }
      this.setPose(order[idx]);
      return this.pose;
    }

    setSkin(url, slim = false) {
      this.slim = !!slim;
      const finalUrl = url
        ? url.startsWith("data:")
          ? url
          : url + (url.includes("?") ? "&" : "?") + "t=" + Date.now()
        : DEFAULT_STEVE_URL;
      this.skinUrl = finalUrl;
      if (this._fallback2d) {
        this._loadFallbackSkin(finalUrl);
        return;
      }
      if (!this.viewer) return;
      this.viewer
        .loadSkin(finalUrl, { model: this.slim ? "slim" : "default" })
        .then(() => {
          this._rebuildVoxelLayers();
          try { this.viewer.render(); } catch {}
        })
        .catch((e1) => {
          console.error("[skin3d] loadSkin failed:", finalUrl, e1);
          this.viewer
            .loadSkin(DEFAULT_STEVE_URL, { model: "default" })
            .then(() => {
              this._rebuildVoxelLayers();
              try { this.viewer.render(); } catch {}
            })
            .catch((e2) => console.error("[skin3d] fallback loadSkin failed:", e2));
        });
    }

    setCape(url) {
      this.capeUrl = url || null;
      if (!this.viewer) return;
      if (!url) {
        this.viewer.loadCape(null);
        return;
      }
      const finalUrl = url.startsWith("data:")
        ? url
        : url + (url.includes("?") ? "&" : "?") + "t=" + Date.now();
      this.viewer.loadCape(finalUrl).catch(() => {
        this.viewer.loadCape(null);
      });
    }

    _bindInteractions() {
      window.addEventListener("mousemove", (e) => {
        if (!this.viewer || this.viewer.renderPaused) return;
        const rect = this.canvas.getBoundingClientRect();
        if (!rect.width || !rect.height) return;
        const headCx = rect.left + rect.width * 0.5;
        const headCy = rect.top + rect.height * 0.28;
        const nx = Math.max(-1, Math.min(1, (e.clientX - headCx) / 420));
        const ny = Math.max(-1, Math.min(1, (e.clientY - headCy) / 340));
        this._mouseYaw = nx * 0.5;
        this._mousePitch = ny * 0.32;
      });

      this.canvas.addEventListener("pointerdown", (e) => {
        if (e.button === 0) this._pointerDownAt = { x: e.clientX, y: e.clientY };
      });
      this.canvas.addEventListener("pointerup", (e) => {
        if (!this._pointerDownAt || e.button !== 0) return;
        const dist = Math.hypot(e.clientX - this._pointerDownAt.x, e.clientY - this._pointerDownAt.y);
        this._pointerDownAt = null;
        if (dist < 5 && this.pose === "idle") {
          this.nudge();
        }
      });

      this.canvas.addEventListener("dblclick", () => {
        const next = this.pose === "hero" ? "idle" : "hero";
        if (next === "idle") this.yaw = -0.42;
        this.setPose(next);
      });
    }

    // ---------- 2D Isometric Shaded Pixel-Steve Fallback (no WebGL) ----------

    _init2DFallback(w, h) {
      this._fallback2d = true;
      this.canvas.width = w;
      this.canvas.height = h;
      this._loadFallbackSkin(this.skinUrl || DEFAULT_STEVE_URL);
      const reduced = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      const loop = () => {
        this._draw2DIsoCharacter();
        if (!reduced && this._fallback2d) {
          this._fallbackRaf = requestAnimationFrame(loop);
        }
      };
      this._fallbackRaf = requestAnimationFrame(loop);
    }

    _loadFallbackSkin(url) {
      const img = new Image();
      img.crossOrigin = "anonymous";
      img.onload = () => {
        this._fallbackImg = img;
        this._draw2DIsoCharacter();
      };
      img.onerror = () => {
        if (url !== DEFAULT_STEVE_URL) this._loadFallbackSkin(DEFAULT_STEVE_URL);
      };
      img.src = url;
    }

    _draw2DIsoCharacter() {
      const c = this.canvas;
      const ctx = c.getContext("2d");
      if (!ctx) return;
      const rect = c.getBoundingClientRect();
      const w = Math.max(240, Math.round(rect.width || c.width || 440));
      const h = Math.max(280, Math.round(rect.height || c.height || 500));
      if (c.width !== w || c.height !== h) {
        c.width = w;
        c.height = h;
      }
      ctx.clearRect(0, 0, w, h);
      const img = this._fallbackImg;
      if (!img) return;

      ctx.imageSmoothingEnabled = false;
      const k = img.width / 64;
      const t = performance.now() * 0.002;
      const bob = Math.sin(t) * 2.5;
      const u = Math.min(w, h) / 42;
      const cx = w * 0.5;
      const cy = h * 0.52 + bob;

      // Ground contact shadow
      ctx.save();
      ctx.fillStyle = "rgba(4, 6, 18, 0.45)";
      ctx.beginPath();
      ctx.ellipse(cx, cy + 16.5 * u, 7.5 * u, 2.2 * u, 0, 0, Math.PI * 2);
      ctx.fill();
      ctx.restore();

      const drawFace = (sx, sy, sw, sh, dx, dy, dw, dh, shadeAlpha = 0) => {
        ctx.drawImage(img, sx * k, sy * k, sw * k, sh * k, dx, dy, dw, dh);
        if (shadeAlpha > 0) {
          ctx.fillStyle = `rgba(6, 10, 26, ${shadeAlpha})`;
          ctx.fillRect(dx, dy, dw, dh);
        }
      };

      const armW = this.slim ? 3 : 4;
      // Legs
      drawFace(4, 20, 4, 12, cx - 4 * u, cy + 4 * u, 4 * u, 12 * u, 0.05);
      drawFace(20, 52, 4, 12, cx, cy + 4 * u, 4 * u, 12 * u, 0.0);
      // Right side depth of right leg
      drawFace(8, 20, 4, 12, cx + 4 * u, cy + 4 * u, 1.8 * u, 12 * u, 0.28);

      // Torso
      drawFace(20, 20, 8, 12, cx - 4 * u, cy - 8 * u, 8 * u, 12 * u, 0.0);
      drawFace(28, 20, 4, 12, cx + 4 * u, cy - 8 * u, 1.8 * u, 12 * u, 0.28);

      // Arms
      drawFace(44, 20, armW, 12, cx - (4 + armW) * u, cy - 8 * u, armW * u, 12 * u, 0.08);
      drawFace(36, 52, armW, 12, cx + 4 * u, cy - 8 * u, armW * u, 12 * u, 0.0);
      drawFace(40, 52, 4, 12, cx + (4 + armW) * u, cy - 8 * u, 1.6 * u, 12 * u, 0.3);

      // Head + outer hat layer
      drawFace(8, 8, 8, 8, cx - 4 * u, cy - 16 * u, 8 * u, 8 * u, 0.0);
      drawFace(16, 8, 8, 8, cx + 4 * u, cy - 16 * u, 2.2 * u, 8 * u, 0.26);
      drawFace(40, 8, 8, 8, cx - 4.3 * u, cy - 16.3 * u, 8.6 * u, 8.6 * u, 0.0);
    }

    _syncSizeAndVisibility() {
      if (this._fallback2d) {
        this._draw2DIsoCharacter();
        return;
      }
      if (!this.viewer) return;
      const visible = this.canvas.offsetParent !== null;
      this.viewer.renderPaused = !visible;
      if (!visible) return;
      const rect = this.canvas.getBoundingClientRect();
      const w = Math.round(rect.width);
      const h = Math.round(rect.height);
      if (w > 20 && h > 20 && (this.viewer.width !== w || this.viewer.height !== h)) {
        this.viewer.setSize(w, h);
        try { this.viewer.render(); } catch {}
      }
    }

    _observeVisibilityAndSize() {
      if (window.ResizeObserver) {
        const ro = new ResizeObserver(() => this._syncSizeAndVisibility());
        ro.observe(this.canvas);
      }
      if (window.MutationObserver) {
        const mo = new MutationObserver(() => this._syncSizeAndVisibility());
        mo.observe(document.body, { attributes: true, subtree: true, attributeFilter: ["class"] });
      }
      window.addEventListener("resize", () => this._syncSizeAndVisibility());
      setTimeout(() => this._syncSizeAndVisibility(), 60);
    }
  }

  window.SkinViewer3D = SkinViewer3D;
})();
