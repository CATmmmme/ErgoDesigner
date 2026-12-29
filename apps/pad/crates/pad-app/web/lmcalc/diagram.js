// LM 계산기 배치 그림(R0762): 위에서 본 그림(x-y)과 옆에서 본 그림(x-z). 질량·외력·구동 위치의 점을 끌어 옮긴다.
// 그림은 px 크기에 맞춰 다시 그리고(1 단위 = 1px), 배율은 logic.keepFrame 이 되도록 유지한다 — 놓은 점이 옮겨 보이지 않게, 전이 없음.
// 블록 위 숫자는 엔진의 하중 표(report.load_table)를 그대로 적는다. 고전 스크립트: window.padLmDiagram.
(function (root) {
  const G = root.padLmLogic || (typeof require === "function" ? require("./logic.js") : null);
  const NS = "http://www.w3.org/2000/svg";
  // 4블록 이름의 자리(x, y 부호) — 엔진의 P1~P4(A1-57 배치, scenario.py).
  const BLOCKS = [["P1", 1, -1], ["P2", -1, -1], ["P3", -1, 1], ["P4", 1, 1]];
  const val = (v) => { const x = G.num(v); return typeof x === "number" ? x : 0; };
  const blank = (v) => String(v ?? "").trim() === "";
  const fmt = (n) => n.toLocaleString("ko-KR", { maximumFractionDigits: Math.abs(n) < 100 ? 1 : 0 });

  /**
   * opts: { document, get(): {state, sel, dir, phase, table}, onSelect(sel), onDrag(preview) }
   * sel = {kind:"mass"|"force"|"drive", index}. 돌려주는 값: { el, draw(), destroy() }.
   */
  function create({ document, get, onSelect, onDrag }) {
    const el = document.createElement("div");
    el.className = "lm-dia";
    const make = (name, label) => {
      const wrap = document.createElement("figure");
      wrap.className = `lm-view lm-view-${name}`;
      const cap = document.createElement("figcaption");
      cap.textContent = label;
      const box = document.createElement("div");
      box.className = "lm-canvas";
      const svg = document.createElementNS(NS, "svg");
      svg.setAttribute("role", "img");
      svg.setAttribute("aria-label", label);
      svg.dataset.view = name;
      box.append(svg);
      wrap.append(cap, box);
      el.append(wrap);
      return { box, svg };
    };
    const top = make("top", "위에서 본 모습 · 블록 숫자는 받는 하중(N)");
    const side = make("side", "옆에서 본 모습 · 높이는 레일 바닥에서");
    let frame = null, view = null, drag = null, seen = "";

    const node = (parent, tag, attrs = {}, text) => {
      const n = document.createElementNS(NS, tag);
      for (const [k, v] of Object.entries(attrs)) n.setAttribute(k, v);
      if (text !== undefined) n.textContent = text;
      parent.append(n);
      return n;
    };
    const arrow = (parent, x1, y1, x2, y2, cls) => {
      const a = Math.atan2(y2 - y1, x2 - x1);
      const head = (d) => `${x2 - 8 * Math.cos(a + d)} ${y2 - 8 * Math.sin(a + d)}`;
      node(parent, "path", { class: cls, d: `M${x1} ${y1}L${x2} ${y2}M${head(0.45)}L${x2} ${y2}L${head(-0.45)}` });
    };
    const size = (v) => ({ w: Math.max(200, v.box.clientWidth), h: Math.max(120, v.box.clientHeight) });

    function points(state, dir) {
      const carried = (c) => c === "both" || c === (dir ? "back" : "go");
      const out = state.masses.map((m, i) => ({ kind: "mass", index: i, item: m, off: !carried(m.carried), label: `${m.name.trim() || `질량 ${i + 1}`}${m.mode === "mass" && !blank(m.mass_kg) ? ` ${m.mass_kg} kg` : ""}` }));
      state.forces.forEach((f, i) => out.push({ kind: "force", index: i, item: f, off: !carried(f.carried), label: f.name.trim() || `힘 ${i + 1}` }));
      const d = state.drive;
      out.push({ kind: "drive", index: 0, item: d, off: false, label: blank(d.y_mm) && blank(d.z_mm) ? "구동(미지정)" : "구동" });
      return out;
    }
    const unplaced = (p, viewName) => (p.kind === "drive" ? blank(p.item[viewName === "top" ? "y_mm" : "z_mm"]) : blank(p.item.x_mm) || blank(p.item[viewName === "top" ? "y_mm" : "z_mm"]));

    /** 선분을 작은 네모 여러 개로 — 이름표가 선(테이블 테두리·화살표)을 피하게. */
    const along = (x1, y1, x2, y2) => {
      const n = Math.max(1, Math.ceil(Math.hypot(x2 - x1, y2 - y1) / 10));
      return Array.from({ length: n + 1 }, (_, i) => ({ x: x1 + ((x2 - x1) * i) / n - 3, y: y1 + ((y2 - y1) * i) / n - 3, w: 6, h: 6, k: 0.05 })); // 선은 글 바탕 칠로 읽히므로 가볍게
    };
    const covered = (a, b) => Math.max(0, Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x)) * Math.max(0, Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y));
    /** 점 이름표: 점 둘레 자리 가운데 겹침이 가장 적은 곳. 그래도 겹치면 글 바탕(CSS 의 테두리 칠)이 읽히게 한다. */
    function place(g, x, y, text, used, box) {
      const t = node(g, "text", { class: "lm-t" }, text);
      const w = t.getComputedTextLength(), h = 17; // 12px 글의 실제 높이
      const spots = [0, 15, -15, 30, -30, 45, -45, 60, -60].flatMap((dy) => [[x + 13, y - 9 + dy], [x - 13 - w, y - 9 + dy], ...(dy ? [[x - w / 2, y - 9 + dy]] : [])]);
      let best = null, cost = Infinity;
      for (const [left, top] of spots) {
        const r = { x: Math.min(Math.max(left, 2), box.w - w - 2), y: Math.min(Math.max(top, 1), box.h - h - 1), w, h };
        // 점에서 글 네모까지의 거리도 값 — 블록·선 위(글 바탕 칠로 읽힘)가 멀리 떨어진 빈 곳보다 낫다.
        const away = Math.max(0, Math.hypot(Math.max(r.x - x, 0, x - r.x - w), Math.max(r.y - y, 0, y - r.y - h)) - 8);
        const c = used.reduce((sum, u) => sum + covered(r, u) * (u.k ?? 1), 0) + away * 8;
        if (c < cost) { best = r; cost = c; }
      }
      used.push(best);
      t.setAttribute("x", best.x);
      t.setAttribute("y", best.y + 13);
    }

    function marker(svg, p, x, y, viewName, selected) {
      const g = node(svg, "g", { class: `lm-pt lm-pt-${p.kind}${selected ? " sel" : ""}${p.off ? " off" : ""}${unplaced(p, viewName) ? " unplaced" : ""}`, "data-kind": p.kind, "data-index": p.index, "data-px": x, "data-py": y });
      node(g, "circle", { class: "lm-hit", cx: x, cy: y, r: 16 });
      node(g, "circle", { class: "lm-ring", cx: x, cy: y, r: 10 });
      if (p.kind === "drive") node(g, "path", { class: "lm-cross", d: `M${x - 7} ${y}h14M${x} ${y - 7}v14` });
      else if (p.kind === "force") node(g, "rect", { class: "lm-dot", x: x - 5, y: y - 5, width: 10, height: 10 });
      else node(g, "circle", { class: "lm-dot", cx: x, cy: y, r: 6 });
      return g;
    }

    function gravity(svg, box, state, viewName) {
      const g = G.gravityDir(state.posture.kind, state.posture.angle_deg);
      const x = 30, y = 30;
      if (!g) return void node(svg, "text", { class: "lm-tm", x: 4, y: 14 }, state.posture.kind ? "기울임 각도를 넣으면 중력 방향이 보입니다" : "자세를 고르면 중력 방향이 보입니다");
      const [u, v] = viewName === "top" ? [g[0], -g[1]] : [g[0], -g[2]];
      const mag = Math.hypot(u, v);
      const depth = viewName === "top" ? -g[2] : g[1]; // 지면 안쪽(+)·바깥(-)
      if (mag > 0.05) {
        arrow(svg, x - (u / mag) * 14, y - (v / mag) * 14, x + (u / mag) * 14, y + (v / mag) * 14, "lm-grav");
        node(svg, "text", { class: "lm-tg", x: x + 20, y: y - 8 }, "중력");
      } else {
        node(svg, "circle", { class: "lm-grav", cx: x, cy: y, r: 9 });
        node(svg, "path", { class: "lm-grav", d: depth > 0 ? `M${x - 6} ${y - 6}l12 12M${x + 6} ${y - 6}l-12 12` : `M${x - 1} ${y}h2` });
        node(svg, "text", { class: "lm-tg", x: x + 15, y: y + 4 }, depth > 0 ? "중력(화면 안쪽)" : "중력(화면 바깥)");
      }
    }

    function draw() {
      const { state, sel, dir, phase, table } = get();
      const tb = size(top), sb = size(side);
      // 배율은 숫자가 바뀐 때만 다시 잡는다 — 끄는 중·놓은 직후에는 그대로(놓은 자리에서 옮겨 보이지 않게).
      const need = G.needed(state), sig = JSON.stringify(need);
      if (!frame || (!drag && sig !== seen)) frame = G.keepFrame(frame, need);
      seen = sig;
      view = G.viewOf(frame, tb, sb);
      for (const [v, b] of [[top, tb], [side, sb]]) {
        v.svg.setAttribute("viewBox", `0 0 ${b.w} ${b.h}`);
        v.svg.setAttribute("width", b.w);
        v.svg.setAttribute("height", b.h);
        v.svg.replaceChildren();
      }
      const railSpan = val(state.layout.rail_span_mm), blockSpan = val(state.layout.block_span_mm);
      const ry = (railSpan || 300) / 2, bx = (blockSpan || 200) / 2;
      const s = view.scale, ss = view.sideScale;
      const taken = { top: [], side: [] }; // 블록·테이블 테두리(점 이름표가 피한다)
      const bw = Math.max(34, Math.min(72, 64 * s)), bh = Math.max(20, Math.min(36, 34 * s));

      // ---- 위 ----
      for (const sy of [-1, 1]) {
        const [, y] = view.topPx(0, sy * ry);
        node(top.svg, "rect", { class: `lm-rail${railSpan ? "" : " guess"}`, x: 4, y: y - 6, width: tb.w - 8, height: 12 });
      }
      const [tx0, ty0] = view.topPx(-bx, ry);
      node(top.svg, "rect", { class: `lm-table${blockSpan && railSpan ? "" : " guess"}`, x: tx0 - bw / 2 - 4, y: ty0 - bh / 2 - 4, width: 2 * bx * s + bw + 8, height: 2 * ry * s + bh + 8, rx: 4 });
      const l = tx0 - bw / 2 - 4, t0 = ty0 - bh / 2 - 4, r0 = l + 2 * bx * s + bw + 8, b0 = t0 + 2 * ry * s + bh + 8;
      taken.top.push(...along(l, t0, r0, t0), ...along(r0, t0, r0, b0), ...along(l, b0, r0, b0), ...along(l, t0, l, b0));
      const loads = new Map((table || []).filter((r) => r.phase === (dir ? `return_${phase}` : phase)).map((r) => [r.block, r]));
      const peak = Math.max(1e-9, ...[...loads.values()].map((r) => Math.max(r.radial_N, r.reverse_radial_N, r.transverse_N)));
      for (const [name, sx, sy] of BLOCKS) {
        const [x, y] = view.topPx(sx * bx, sy * ry);
        const r = loads.get(name);
        const worst = r ? Math.max(r.radial_N, r.reverse_radial_N, r.transverse_N) : 0;
        node(top.svg, "rect", { class: "lm-blk", x: x - bw / 2, y: y - bh / 2, width: bw, height: bh, rx: 3, "fill-opacity": r ? (0.25 + 0.75 * (worst / peak)).toFixed(2) : 0.5 });
        const above = sy > 0;
        const main = r ? (r.reverse_radial_N > r.radial_N ? `−${fmt(r.reverse_radial_N)}` : fmt(r.radial_N)) : "";
        const lateral = r && r.transverse_N > 0.05 ? ` · 횡 ${fmt(r.transverse_N)}` : "";
        // 두 블록이 가까워도 숫자가 겹치지 않게 바깥쪽으로 뻗어 적는다.
        const t = node(top.svg, "text", { class: "lm-load", x: x - sx * 14, y: above ? y - bh / 2 - 7 : y + bh / 2 + 15, "text-anchor": sx > 0 ? "start" : "end", "data-block": name });
        taken.top.push({ x: x - bw / 2 - 1, y: y - bh / 2 - 1, w: bw + 2, h: bh + 2, k: 0.3 });
        node(t, "tspan", { class: "lm-tm" }, `${name}${r ? " " : ""}`);
        node(t, "tspan", {}, `${main}${lateral}`);
      }
      arrow(top.svg, tb.w - 76 + (dir ? 56 : 0), 16, tb.w - 76 + (dir ? 0 : 56), 16, "lm-dirarrow");
      node(top.svg, "text", { class: "lm-tm", x: tb.w - 82, y: 20, "text-anchor": "end" }, dir ? "올 때" : "갈 때");

      // ---- 옆 ----
      const [, floor] = view.sidePx(0, 0);
      const railH = 10;
      node(side.svg, "rect", { class: "lm-rail", x: 4, y: floor - railH, width: sb.w - 8, height: railH });
      for (const sx of [-1, 1]) {
        const [x] = view.sidePx(sx * bx, 0);
        node(side.svg, "rect", { class: "lm-blk", x: x - bw / 2, y: floor - railH - 14, width: bw, height: 14, rx: 2, "fill-opacity": 0.6 });
        taken.side.push({ x: x - bw / 2, y: floor - railH - 14, w: bw, h: 14, k: 0.3 });
      }
      const [sx0] = view.sidePx(-bx, 0);
      node(side.svg, "path", { class: `lm-table${blockSpan ? "" : " guess"}`, d: `M${sx0 - bw / 2 - 4} ${floor - railH - 18}h${2 * bx * ss + bw + 8}` });
      taken.side.push(...along(sx0 - bw / 2 - 4, floor - railH - 18, sx0 - bw / 2 + 2 * bx * ss + bw + 4, floor - railH - 18));

      // ---- 점: 먼저 모두 찍고, 중력 표시를 그린 뒤 이름표를 빈 자리에 ----
      const list = points(state, dir);
      for (const [v, viewName, b] of [[top, "top", tb], [side, "side", sb]]) {
        const k = viewName === "top" ? s : ss;
        const at = (p) => {
          const second = val(p.item[viewName === "top" ? "y_mm" : "z_mm"]), px = p.kind === "drive" ? 0 : val(p.item.x_mm);
          return viewName === "top" ? view.topPx(px, second) : view.sidePx(px, second);
        };
        const chosen = (p) => !!sel && sel.kind === p.kind && sel.index === p.index;
        // 구동은 맨 아래, 고른 점은 맨 위 — 같은 자리에 겹쳐도 질량을 잡을 수 있고 고른 점이 잡힌다.
        const order = [...list].sort((a, z) => (chosen(a) - chosen(z)) || (z.kind === "drive") - (a.kind === "drive"));
        const used = [...taken[viewName]];
        const marks = [];
        for (const p of order) {
          const [x, y] = at(p);
          if (p.kind === "mass" && p.item.mode === "size") {
            const w = val(p.item.size[0]) * k, h = val(p.item.size[viewName === "top" ? 1 : 2]) * k;
            if (w && h) node(v.svg, "rect", { class: `lm-body${p.off ? " off" : ""}`, x: x - w / 2, y: y - h / 2, width: w, height: h, rx: 3 });
          }
          if (p.kind === "force") {
            const fu = val(p.item.fx_N), fv = viewName === "top" ? val(p.item.fy_N) : val(p.item.fz_N);
            const m = Math.hypot(fu, fv);
            if (m) {
              const x2 = x + (fu / m) * 34, y2 = y - (fv / m) * 34;
              arrow(v.svg, x, y, x2, y2, `lm-force${p.off ? " off" : ""}`);
              used.push(...along(x, y, x2, y2));
            }
          }
          marks.push([marker(v.svg, p, x, y, viewName, chosen(p)), p, x, y]);
          used.push({ x: x - 10, y: y - 10, w: 20, h: 20 });
        }
        gravity(v.svg, b, state, viewName);
        for (const e of v.svg.querySelectorAll(".lm-grav, .lm-tg, .lm-load, .lm-tm, .lm-dirarrow")) {
          if (e.closest(".lm-load") && e.tagName === "tspan") continue;
          const r = e.getBBox();
          used.push({ x: r.x - 2, y: r.y, w: r.width + 4, h: r.height, k: 4 }); // 다른 글 위에는 적지 않는다
        }
        for (const [g, p, x, y] of marks) place(g, x, y, p.label, used, b);
      }
    }

    // ---- 끌기: 잡은 자리와 점의 차이를 유지해 잡는 순간 튀지 않게, 2px 넘게 움직여야 값을 바꾼다 ----
    const local = (svg, e) => { const r = svg.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top]; };
    function down(e) {
      const g = e.target.closest?.(".lm-pt");
      if (!g || e.button > 0) return;
      e.preventDefault();
      const svg = e.currentTarget;
      const [x, y] = local(svg, e);
      drag = { svg, kind: g.dataset.kind, index: Number(g.dataset.index), dx: Number(g.dataset.px) - x, dy: Number(g.dataset.py) - y, x0: x, y0: y, moved: false, id: e.pointerId };
      svg.setPointerCapture?.(e.pointerId);
      onSelect({ kind: drag.kind, index: drag.index });
    }
    function move(e) {
      if (!drag || e.pointerId !== drag.id) return;
      const [x, y] = local(drag.svg, e);
      if (!drag.moved && Math.hypot(x - drag.x0, y - drag.y0) < 2) return;
      drag.moved = true;
      G.dragTo(get().state, view, drag.svg.dataset.view, drag.kind, drag.index, x + drag.dx, y + drag.dy);
      draw();
      onDrag(true);
    }
    function up(e) {
      if (!drag || e.pointerId !== drag.id) return;
      const moved = drag.moved;
      drag = null;
      seen = JSON.stringify(G.needed(get().state));
      if (moved) onDrag(false);
    }
    for (const v of [top, side]) {
      v.svg.addEventListener("pointerdown", down);
      v.svg.addEventListener("pointermove", move);
      v.svg.addEventListener("pointerup", up);
      v.svg.addEventListener("pointercancel", up);
    }
    const win = document.defaultView || root;
    const observer = typeof win.ResizeObserver === "function" ? new win.ResizeObserver(() => draw()) : null;
    observer?.observe(top.box);
    observer?.observe(side.box);
    return { el, draw, destroy: () => observer?.disconnect() };
  }

  const api = { create };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padLmDiagram = api;
})(typeof window !== "undefined" ? window : globalThis);
