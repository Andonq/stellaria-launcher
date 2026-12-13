/* ============================================================
   STELLARIA COSMIC PIXEL-ART ICON SYSTEM
   Inspired by Millida Launcher's pxArt.ts / PxSymbols,
   reimagined with cosmic & space-themed pixel icons.
   ============================================================ */
(function () {
  const PX_COLORS = {
    k: "#070811",
    w: "#ffffff",
    s: "#cbd5f5",
    d: "#7e89b8",
    n: "#3b436e",
    c: "currentColor",
    C: "currentColor",
    g: "#2ee59d",
    l: "#6ee7b7",
    r: "#ef4464",
    R: "#9f1239",
    y: "#fde047",
    Y: "#d97706",
    b: "#3be2f5",
    B: "#1d4ed8",
    v: "#a78bfa",
    V: "#6d28d9",
    o: "#fb923c",
    O: "#9a3412",
  };

  const ART = {
    planet: [
      "............",
      ".........w..",
      "...bbbb.....",
      "..bbbbbb..y.",
      ".bbvvvbb.yy.",
      ".bvvvvbbby..",
      ".byyvvbbby..",
      "yybvvvvbb...",
      "y..bbbbbb...",
      "....bbbb....",
      "..w.........",
      "............",
    ],
    rocket: [
      "............",
      ".....ww.....",
      "....wwww....",
      "....wbbw....",
      "...wwbbww...",
      "...wwwwww...",
      "..rwwwwwwr..",
      "..rwwvvwwr..",
      "..r..oo..r..",
      ".....yy.....",
      "....y..y....",
      "............",
    ],
    star: [
      "............",
      ".....y......",
      ".....y......",
      "....yyy.....",
      "..yyywyyy...",
      "...yyyyy....",
      "....yyy..w..",
      "...yy.yy....",
      "..y.....y...",
      "............",
      "............",
      "............",
    ],
    sparkles: [
      "............",
      ".....b......",
      ".....b......",
      "....bbb.....",
      "..bbbwbby...",
      "....bbb.yy..",
      ".....b..w...",
      "..v.........",
      ".vwv........",
      "..v.........",
      "............",
      "............",
    ],
    satellite: [
      "............",
      ".bb......bb.",
      ".bBb....bBb.",
      "..bBb..bBb..",
      "...ssssss...",
      "...sbbbbs...",
      "...ssssss...",
      "....s..s....",
      "...w....w...",
      "..w......w..",
      "............",
      "............",
    ],
    portal: [
      "............",
      "...vvvvvv...",
      "..vbbbbbbv..",
      ".vbwwwwwwbv.",
      ".vbwbbbbwbv.",
      ".vbwbvvbbwv.",
      ".vbwbbbbwbv.",
      ".vbwwwwwwbv.",
      "..vbbbbbbv..",
      "...vvvvvv...",
      "............",
      "............",
    ],
    probe: [
      "..b......b..",
      "...b....b...",
      "....ssss....",
      "...sdddds...",
      ".b.sdwwds.b.",
      "..ssssssss..",
      "..sbbssbbs..",
      "sssbbssbbsss",
      "..ssssssss..",
      "...sdddds...",
      ".b..ssss..b.",
      "............",
    ],
    gear: [
      "............",
      "....cccc....",
      "..cccccccc..",
      ".cccc__cccc.",
      ".ccc____ccc.",
      ".ccc____ccc.",
      ".cccc__cccc.",
      "..cccccccc..",
      "....cccc....",
      "............",
      "............",
      "............",
    ],
    play: [
      "............",
      "...cc.......",
      "...ccc......",
      "...cccc.....",
      "...ccccc....",
      "...cccccc...",
      "...cccccc...",
      "...ccccc....",
      "...cccc.....",
      "...ccc......",
      "...cc.......",
      "............",
    ],
    stop: [
      "............",
      "............",
      "..cccccccc..",
      "..cccccccc..",
      "..cccccccc..",
      "..cccccccc..",
      "..cccccccc..",
      "..cccccccc..",
      "..cccccccc..",
      "..cccccccc..",
      "............",
      "............",
    ],
    "chev-l": [
      "............",
      "............",
      "......cc....",
      ".....ccc....",
      "....ccc.....",
      "...ccc......",
      "...ccc......",
      "....ccc.....",
      ".....ccc....",
      "......cc....",
      "............",
      "............",
    ],
    "chev-r": [
      "............",
      "............",
      "....cc......",
      "....ccc.....",
      ".....ccc....",
      "......ccc...",
      "......ccc...",
      ".....ccc....",
      "....ccc.....",
      "....cc......",
      "............",
      "............",
    ],
    "chev-d": [
      "............",
      "............",
      "............",
      "..cc....cc..",
      "..ccc..ccc..",
      "...cccccc...",
      "....cccc....",
      ".....cc.....",
      "............",
      "............",
      "............",
      "............",
    ],
    refresh: [
      "............",
      "....ccccc...",
      "...cc...cc..",
      "..cc.....cc.",
      "..cc....ccc.",
      "..cc........",
      "..cc.....cc.",
      "..cc.....cc.",
      "...cc...cc..",
      "....ccccc...",
      "............",
      "............",
    ],
    folder: [
      "............",
      ".yyyy.......",
      ".yyyyyyyyyy.",
      ".yyyyyyyyyy.",
      ".yYYYYYYYYy.",
      ".ybbbbbbbby.",
      ".ybbbbbbbby.",
      ".yyyyyyyyyy.",
      ".YYYYYYYYYY.",
      "............",
      "............",
      "............",
    ],
    ram: [
      "............",
      "....bbbb....",
      "...bbwwbb...",
      "..bbwwwwbb..",
      "..bvvvvvvb..",
      "..bvvwwvvb..",
      "..bvvvvvvb..",
      "...bVVVVb...",
      "....bVVb....",
      ".....bb.....",
      "............",
      "............",
    ],
    search: [
      "............",
      "...bbbb.....",
      "..bbwwbb....",
      ".bbw__wbb...",
      ".bb____bb...",
      "..bbbbbb....",
      "...bbbbss...",
      "......ssss..",
      ".......ssss.",
      "........ss..",
      "............",
      "............",
    ],
    upload: [
      "............",
      ".....cc.....",
      "....cccc....",
      "...cccccc...",
      "..cc.cc.cc..",
      ".....cc.....",
      ".....cc.....",
      "..cc....cc..",
      "..cccccccc..",
      "..cccccccc..",
      "............",
      "............",
    ],
    download: [
      "............",
      ".....cc.....",
      ".....cc.....",
      ".....cc.....",
      "..cc.cc.cc..",
      "...cccccc...",
      "....cccc....",
      ".....cc.....",
      "..cc....cc..",
      "..cccccccc..",
      "..cccccccc..",
      "............",
    ],
    check: [
      "............",
      "............",
      ".........cc.",
      "........ccc.",
      ".......ccc..",
      ".cc...ccc...",
      ".ccc.ccc....",
      "..ccccc.....",
      "...ccc......",
      "....c.......",
      "............",
      "............",
    ],
    x: [
      "............",
      "............",
      "..cc....cc..",
      "..ccc..ccc..",
      "...cccccc...",
      "....cccc....",
      "....cccc....",
      "...cccccc...",
      "..ccc..ccc..",
      "..cc....cc..",
      "............",
      "............",
    ],
    flame: [
      "............",
      ".....yy.....",
      "....yyyy....",
      "...yoooy....",
      "..yoooyyy...",
      "..yoowwoy...",
      "..rooooor...",
      "..roooooor..",
      "...rooor....",
      "....rrr.....",
      "............",
      "............",
    ],
    users: [
      "............",
      "..bbb..vvv..",
      ".bwwbbvwwvv.",
      ".bbbb..vvvv.",
      "..bb....vv..",
      ".BBBB..VVVV.",
      "BBBBBBVVVVVV",
      "BBBBBBVVVVVV",
      "BBBBBBVVVVVV",
      "............",
      "............",
      "............",
    ],
    crown: [
      "............",
      "............",
      ".y...yy...y.",
      ".yy..yy..yy.",
      ".yyybyybyyy.",
      ".yyyyyyyyyy.",
      ".yyyyyyyyyy.",
      ".yYYYYYYYYy.",
      "............",
      "............",
      "............",
      "............",
    ],
    bolt: [
      "............",
      "......yyy...",
      ".....yyy....",
      "....yyy.....",
      "...yyyyyy...",
      "......yyy...",
      ".....yyy....",
      "....yyy.....",
      "...yy.......",
      "..y.........",
      "............",
      "............",
    ],
    copy: [
      "............",
      "..cccccc....",
      "..c____cc...",
      "..c_ccccccc.",
      "..c_c____cc.",
      "..ccc____cc.",
      "....c____cc.",
      "....c____cc.",
      "....ccccccc.",
      "............",
      "............",
      "............",
    ],
    globe: [
      "............",
      "...bbbbbb...",
      "..bBbbbbBb..",
      ".bBBggggBBb.",
      ".bbggggggbb.",
      ".bbgggBBbbb.",
      ".bBBggBBBBb.",
      "..bBBBBBBb..",
      "...bbbbbb...",
      "............",
      "............",
      "............",
    ],
    /* 16x16 monochrome 2-tone wardrobe & hub tab icons */
    "ws-skin": [
      ".....cccccc.....",
      ".....cccccc.....",
      ".....c_cc_c.....",
      ".....cccccc.....",
      ".....cccccc.....",
      "................",
      ".ccc.cccccc.ccc.",
      ".ccc.cccccc.ccc.",
      ".ccc.cccccc.ccc.",
      ".ccc.cccccc.ccc.",
      ".CCC.cccccc.CCC.",
      ".....cccCCC.....",
      ".....cccCCC.....",
      ".....cccCCC.....",
      ".....cccCCC.....",
      "................",
    ],
    "ws-cape": [
      "................",
      "....CCCCCCCC....",
      "....cccccccc....",
      "....cCcccCcc....",
      "....cCcccCcc....",
      "...ccCcccCccc...",
      "...ccCcccCccc...",
      "...ccCcccCccc...",
      "...ccCcccCccc...",
      "..cccCcccCcccc..",
      "..cccCcccCcccc..",
      "..cccCcccCcccc..",
      "..cccCcccCcccc..",
      "..cccccccccccc..",
      "..cc..cc..cc.c..",
      "................",
    ],
    "ws-nick": [
      "................",
      "....cccccc......",
      "...cc____cc.....",
      "..cc______cc....",
      "..cc______cc....",
      "..cc______cc....",
      "...cc____cc.....",
      "....ccccccc.....",
      "........cccc....",
      ".........cccc...",
      "..........cccc..",
      "...........ccc..",
      "............cc..",
      "................",
      "................",
      "................",
    ],
    "ws-upload": [
      "................",
      ".......cc.......",
      "......cccc......",
      ".....cccccc.....",
      "....cccCCccc....",
      "...ccc.cc.ccc...",
      ".......cc.......",
      ".......cc.......",
      ".......cc.......",
      "..cc...cc...cc..",
      "..cc........cc..",
      "..cccccccccccc..",
      "..cccccccccccc..",
      "..CCCCCCCCCCCC..",
      "................",
      "................",
    ],
    "ws-library": [
      "................",
      "..cccccccccccc..",
      "..cccccccccccc..",
      "..cCCcCCcCCcCc..",
      "..cccccccccccc..",
      "..c__c__c__c_c..",
      "..cccccccccccc..",
      "..CCCCCCCCCCCC..",
      "..c__c__c__c_c..",
      "..cccccccccccc..",
      "..cCCcCCcCCcCc..",
      "..cccccccccccc..",
      "..CCCCCCCCCCCC..",
      "................",
      "................",
      "................",
    ],
    "ws-catalog": [
      "................",
      ".......cc.......",
      "......cccc......",
      ".....cccccc.....",
      "..cccccccccccc..",
      "...cccccccccc...",
      "....cccccccc....",
      "...ccccCCcccc...",
      "..ccc..cc..ccc..",
      "..cc........cc..",
      "................",
      "....cccccccc....",
      "...cc......cc...",
      "................",
      "................",
      "................",
    ],
  };

  const OPEN = new Set([".", "_", " "]);
  const rectCache = new Map();

  function isBare(name, art) {
    return (
      name.startsWith("ws-") ||
      art.every((r) => /^[.c_C ]*$/.test(r))
    );
  }

  function pxRects(name) {
    if (rectCache.has(name)) return rectCache.get(name);
    const art = ART[name] || ART.star;
    const H = art.length;
    const W = art[0].length;
    const outline = !isBare(name, art);
    const cell = (x, y) =>
      y < 0 || y >= H || x < 0 || x >= W ? "." : art[y][x] || ".";

    const grid = [];
    for (let y = 0; y < H; y++) {
      const row = [];
      for (let x = 0; x < W; x++) {
        const ch = cell(x, y);
        if (ch === ".") {
          const near =
            !OPEN.has(cell(x - 1, y)) ||
            !OPEN.has(cell(x + 1, y)) ||
            !OPEN.has(cell(x, y - 1)) ||
            !OPEN.has(cell(x, y + 1));
          row.push(near && outline ? "k" : ".");
        } else {
          row.push(OPEN.has(ch) ? "." : ch);
        }
      }
      grid.push(row);
    }

    const out = [];
    for (let y = 0; y < H; y++) {
      let x = 0;
      while (x < W) {
        const ch = grid[y][x];
        if (ch === ".") {
          x++;
          continue;
        }
        let e = x + 1;
        while (e < W && grid[y][e] === ch) e++;
        out.push({
          x,
          y,
          w: e - x,
          fill: PX_COLORS[ch] || PX_COLORS.k,
          op: ch === "C" ? 0.55 : undefined,
        });
        x = e;
      }
    }
    rectCache.set(name, out);
    return out;
  }

  function pxSize(name) {
    const art = ART[name] || ART.star;
    return { w: art[0].length, h: art.length };
  }

  function injectSprite() {
    if (document.getElementById("px-sprite")) return;
    const svgNS = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(svgNS, "svg");
    svg.id = "px-sprite";
    svg.setAttribute("aria-hidden", "true");
    svg.style.cssText = "position:absolute;width:0;height:0;overflow:hidden;pointer-events:none;";

    for (const name of Object.keys(ART)) {
      const { w, h } = pxSize(name);
      const sym = document.createElementNS(svgNS, "symbol");
      sym.id = "px-" + name;
      sym.setAttribute("viewBox", `0 0 ${w} ${h}`);
      sym.setAttribute("shape-rendering", "crispEdges");
      const g = document.createElementNS(svgNS, "g");
      g.setAttribute("stroke", "none");
      for (const r of pxRects(name)) {
        const rect = document.createElementNS(svgNS, "rect");
        rect.setAttribute("x", r.x);
        rect.setAttribute("y", r.y);
        rect.setAttribute("width", r.w);
        rect.setAttribute("height", "1");
        rect.setAttribute("fill", r.fill);
        if (r.op !== undefined) rect.setAttribute("fill-opacity", String(r.op));
        g.appendChild(rect);
      }
      sym.appendChild(g);
      svg.appendChild(sym);
    }

    const mount = () => {
      if (document.body && !document.getElementById("px-sprite")) {
        document.body.prepend(svg);
      }
    };
    if (document.body) mount();
    else document.addEventListener("DOMContentLoaded", mount, { once: true });
  }

  window.pxIconHtml = function (name, size = 16, cls = "") {
    const { w, h } = pxSize(name);
    const sz = size ? `width="${size}" height="${size}"` : "";
    return `<svg class="px-icon ${cls}" ${sz} viewBox="0 0 ${w} ${h}" shape-rendering="crispEdges" aria-hidden="true"><use href="#px-${name}"/></svg>`;
  };

  // Draws crisp 8x8 Steve/Alex/Custom skin face onto an 8x8 (or scaled) canvas
  window.drawPixelHead = function (canvas, skinUrl, fallbackType = "steve") {
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const w = canvas.width || 8;
    const h = canvas.height || 8;
    ctx.imageSmoothingEnabled = false;

    const paintAlexFallback = () => {
      const rows = [
        "oooooooo",
        "oooooooo",
        "ooosssso",
        "osssssss",
        "sgwssssg",
        "ssssssss",
        "sssppsss",
        "ssssssss",
      ];
      const pal = {
        o: "#d97724",
        s: "#f0c3a0",
        g: "#3b823e",
        w: "#ffffff",
        p: "#d48b78",
      };
      const cw = w / 8;
      const ch = h / 8;
      for (let y = 0; y < 8; y++) {
        for (let x = 0; x < 8; x++) {
          ctx.fillStyle = pal[rows[y][x]] || "#f0c3a0";
          ctx.fillRect(x * cw, y * ch, Math.ceil(cw), Math.ceil(ch));
        }
      }
    };

    const src = skinUrl || (fallbackType === "alex" ? null : "/static/assets/steve.png");
    if (!src) {
      paintAlexFallback();
      return;
    }

    const img = new Image();
    img.crossOrigin = "anonymous";
    img.onload = () => {
      const s = img.width / 64;
      ctx.clearRect(0, 0, w, h);
      ctx.imageSmoothingEnabled = false;
      ctx.drawImage(img, 8 * s, 8 * s, 8 * s, 8 * s, 0, 0, w, h);
      ctx.drawImage(img, 40 * s, 8 * s, 8 * s, 8 * s, 0, 0, w, h);
    };
    img.onerror = () => {
      if (fallbackType === "alex") paintAlexFallback();
    };
    img.src = src;
  };

  injectSprite();
})();
