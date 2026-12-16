// 그래프 보기: 전체 그래프·지역 그래프(깊이 1~3). canvas 2D 에 직접 그린다.
// 설정 패널(사용자 2026-10-25 "그래프뷰 설정도 추가해줘", 옵시디언 그래프 설정 기준 + 보기 묶음·숫자 칸·이웃 고정 밝히기)
import { isImeKeyEvent } from "./ime.js";
import { autoLayerGap, buildGraph, ForceSim, LIVE, liveStride, nodeRadius, stepBudget, normalizeSettings, forceOpts, applyGroups, labelAlpha, clampSetting, GRAPH_RANGES, GROUP_COLORS, layerKey, buildLayers, visibleLayerGraph, normalizeCamera, project, unprojectOnPlane } from "./graphlayout.js";
import { h, icon } from "./ui.js";

const COLOR_VAR = { note: "--g-note", canvas: "--g-canvas", tag: "--g-tag", unresolved: "--g-unresolved", attachment: "--g-attach" };
// 설정이 바뀌면 할 일: build = 그래프 새로, color = 무리 색만, force = 힘 값만(배치 유지), draw = 다시 그리기만
const KIND = { layers3d: "layerMode", layerGap: "layers", arrows: "draw", textFade: "draw", nodeSize: "draw", linkWidth: "draw", motion: "motion", centerForce: "force", repelForce: "force", linkForce: "force", linkDistance: "force" };

/**
 * 설정 묶음(거르기·무리·보이기·층·힘) — 그래프 오른쪽 위 패널과 설정 창 '그래프' 갈래(기본값)가 같이 쓴다.
 * s 를 그 자리에서 고치고 onChange(종류) 를 부른다. local: 깊이 줄 보이기, all: 외톨이·깊이 둘 다(기본값 편집).
 * layers: 층 목록. 반환한 폼의 updateLayers(목록)으로 거르기 입력의 초점을 유지하며 목록만 갱신한다.
 */
export function graphForm(s, onChange, { local = false, all = false, layers = [] } = {}) {
  const ch = (k) => onChange(KIND[k] || "build");
  const row = (label, ctl, cls = "") => h("label", { class: "gp-row " + cls }, h("span", { class: "gp-name", text: label }), ctl);
  const toggle = (key, label) => row(label, h("input", { type: "checkbox", class: "switch", role: "switch", checked: !!s[key], "aria-label": label,
    on: { change: (e) => { s[key] = e.target.checked; ch(key); } } }));
  // 막대 + 숫자 칸: 막대는 끄는 동안 바로, 숫자 칸은 다 치고 나서(change) 범위에 맞춰 반영
  const slider = (key, label) => {
    const [min, max, step] = GRAPH_RANGES[key];
    const r = h("input", { type: "range", class: "gp-range", min, max, step, value: s[key], "aria-label": label });
    const n = h("input", { type: "number", class: "input gp-num", min, max, step, value: s[key], "aria-label": label + " 값" });
    const set = (v, from) => {
      s[key] = clampSetting(key, v, s[key]);
      if (key === "layerGap") s.layerGapSet = true;
      if (from !== r) r.value = s[key];
      if (from !== n) n.value = s[key];
      ch(key);
    };
    r.addEventListener("input", () => set(r.value, r));
    n.addEventListener("change", () => set(n.value, null));
    return h("div", { class: "gp-row gp-slider" }, h("span", { class: "gp-name", text: label }), r, n);
  };
  const sec = (title, ...kids) => h("details", { class: "gp-sec", open: "" }, h("summary", { text: title }), ...kids);

  const groupsBox = h("div", { class: "gp-groups" });
  const drawGroups = () => groupsBox.replaceChildren(...s.groups.map((g, i) => {
    const mv = (d) => { const j = i + d; [s.groups[i], s.groups[j]] = [s.groups[j], s.groups[i]]; drawGroups(); onChange("color"); };
    return h("div", { class: "gp-group" },
      h("input", { type: "color", class: "gp-color", value: g.color, "aria-label": `무리 ${i + 1} 색`, on: { input: (e) => { g.color = e.target.value; onChange("color"); } } }),
      h("input", { class: "input gp-gq", value: g.query, placeholder: "path:폴더 tag:#태그", "aria-label": `무리 ${i + 1} 조건`, on: { input: (e) => { g.query = e.target.value; onChange("color"); } } }),
      h("button", { type: "button", class: "ib gp-mv", title: "위로", "aria-label": `무리 ${i + 1} 위로`, disabled: i === 0, on: { click: () => mv(-1) } }, "↑"),
      h("button", { type: "button", class: "ib gp-mv", title: "아래로", "aria-label": `무리 ${i + 1} 아래로`, disabled: i === s.groups.length - 1, on: { click: () => mv(1) } }, "↓"),
      h("button", { type: "button", class: "ib", title: "무리 지우기", "aria-label": `무리 ${i + 1} 지우기`, on: { click: () => { s.groups.splice(i, 1); drawGroups(); onChange("color"); } } }, icon("trash")));
  }));
  drawGroups();

  const layersBox = h("div", { class: "gp-layer-controls" });
  const eye = (visible) => {
    const svg = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    svg.setAttribute("viewBox", "0 0 24 24"); svg.setAttribute("class", "icon"); svg.setAttribute("aria-hidden", "true");
    const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    path.setAttribute("d", "M2 12Q12 0 22 12Q12 24 2 12 M15 12A3 3 0 1 1 9 12A3 3 0 1 1 15 12" + (visible ? "" : " M3 3L21 21"));
    svg.append(path); return svg;
  };
  const drawLayers = () => {
    layersBox.hidden = !s.layers3d;
    layersBox.replaceChildren(slider("layerGap", "층 간격"), ...layers.map((layer) => {
      const visible = !s.hiddenLayers.includes(layer.key);
      return h("div", { class: "gp-row gp-layer" },
        h("button", { type: "button", class: "ib", "aria-pressed": String(visible), title: `${layer.name} 층 ${visible ? "숨기기" : "보이기"}`, "aria-label": `${layer.name} 층 ${visible ? "숨기기" : "보이기"}`,
          on: { click: () => { s.hiddenLayers = visible ? [...s.hiddenLayers, layer.key] : s.hiddenLayers.filter((key) => key !== layer.key); drawLayers(); onChange("layers"); layersBox.querySelectorAll(".gp-layer button")[layers.indexOf(layer)]?.focus(); } } }, eye(visible)),
        h("span", { class: "gp-name", text: layer.name }), h("span", { class: "gp-count", "aria-label": `${layer.name} 층 노드 ${layer.count}개`, text: String(layer.count) }));
    }));
  };
  drawLayers();
  const layersToggle = toggle("layers3d", "층 쌓아 보기");
  layersToggle.querySelector("input").addEventListener("change", drawLayers);

  const form = h("div", { class: "gp-form" },
    sec("거르기",
      h("input", { class: "input gp-filter", value: s.filter, placeholder: "찾기 — path:폴더 tag:#태그 -뺄말", "aria-label": "그래프 거르기",
        on: { input: (e) => { s.filter = e.target.value; ch("filter"); } } }),
      toggle("showTags", "태그"), toggle("showAttachments", "첨부 파일"), toggle("showUnresolved", "없는 노트"),
      local && !all ? null : toggle("showOrphans", "외톨이"),
      toggle("showHidden", "숨긴 페이지"),
      local || all ? row("깊이" + (all ? "(지역)" : ""), h("select", { class: "input", "aria-label": "깊이", on: { change: (e) => { s.depth = Number(e.target.value); ch("depth"); } } },
        ...[1, 2, 3].map((d) => h("option", { value: String(d), selected: s.depth === d ? "" : null, text: String(d) })))) : null),
    sec("무리", groupsBox,
      h("button", { type: "button", class: "btn small gp-add", on: { click: () => {
        s.groups.push({ query: "", color: GROUP_COLORS[s.groups.length % GROUP_COLORS.length] }); drawGroups(); onChange("color");
        groupsBox.querySelector(".gp-group:last-child .gp-gq")?.focus();
      } } }, icon("plus"), "새 무리")),
    sec("보이기",
      toggle("arrows", "화살표"), slider("textFade", "글자 흐려지는 확대"), slider("nodeSize", "노드 크기"), slider("linkWidth", "연결선 굵기"),
      toggle("motion", "움직임")),
    sec("층", layersToggle, layersBox),
    sec("힘", slider("centerForce", "가운데 끌림"), slider("repelForce", "밀어냄"), slider("linkForce", "연결 힘"), slider("linkDistance", "연결 거리")));
  form.updateLayers = (next) => { layers = next; drawLayers(); };
  return form;
}

export class GraphView {
  /**
   * opts: {local, input(settings) → {notes, files}, center() → 경로|null, onOpen(id, node), settings, saveSettings(s),
   *        defaults() → 사용자 기본값, presets() → {이름: 설정}, savePresets(묶음)}
   * settings.showHidden: 페이지 목록에서 숨긴 노트도 보이기(사용자 2026-10-25, 기본 끔 — 거르기는 input 이 한다)
   */
  constructor(container, opts) {
    this.opts = opts;
    this.local = !!opts.local;
    this.s = normalizeSettings(opts.settings, this.defaults());
    this.view = { x: 0, y: 0, k: 1 };
    this.cam = normalizeCamera();
    this.layers = [];
    this.hover = null;
    this.focus = null; // Shift+클릭으로 고정한 노드(이웃만 밝힘)
    this.drag = null;
    this.raf = 0;
    this.drawRaf = 0;
    this.prev = new Map();
    this.groupCounts = [];
    this.canvas = h("canvas", { "aria-label": this.local ? "지역 그래프" : "전체 그래프", role: "img" });
    this.gear = h("button", { type: "button", class: "ib graph-gear", title: "그래프 설정", "aria-label": "그래프 설정", on: { click: () => this.togglePanel() } }, icon("settings"));
    this.panel = h("div", { class: "graph-panel", role: "region", "aria-label": "그래프 설정" });
    this.legend = h("div", { class: "graph-legend" });
    this.wrap = h("div", { class: "graph-wrap" }, this.canvas, this.gear, this.panel);
    container.append(this.wrap, this.legend);
    this.ctx = this.canvas.getContext("2d");
    this.renderPanel();
    this.ro = new ResizeObserver(() => this.resize());
    this.ro.observe(this.wrap);
    this.watch();
    this.bind();
    this.refresh();
  }

  defaults() { return this.opts.defaults ? this.opts.defaults() : undefined; }

  /** 늘 출렁임이 쉬고 다시 깨는 조건을 지켜본다: 창이 숨겨지거나(document.hidden) 이 칸이 가려지면 프레임을 걸지 않고, 다시 보이면 이어 돈다(R0682). */
  watch() {
    this.onEnv = () => { if (this.dead) return; this.paused = false; this.animate(); };
    document.addEventListener("visibilitychange", this.onEnv);
    if (typeof IntersectionObserver === "function") {
      this.io = new IntersectionObserver((es) => { this.visible = es[es.length - 1].isIntersecting; this.onEnv(); });
      this.io.observe(this.wrap);
    }
    this.mql = window.matchMedia ? window.matchMedia("(prefers-reduced-motion: reduce)") : null;
    if (this.mql && this.mql.addEventListener) this.mql.addEventListener("change", this.onEnv);
  }

  /** 지금 이 그래프가 눈에 보이는가 — 아니면 프레임을 걸지 않는다. */
  shown() { return !document.hidden && this.visible !== false && this.w !== 0 && this.hgt !== 0; }

  /** 늘 출렁임을 하는가: 움직임 켬 + 운영체제 '움직임 줄이기' 아님 + 노드 수가 한도 안(liveStride) */
  liveOn() {
    return !!this.s.motion && !(this.mql && this.mql.matches) && !!this.sim && liveStride(this.sim.nodes.length) > 0;
  }

  togglePanel(on = !this.s.panelOpen) {
    this.s.panelOpen = on;
    this.panel.hidden = !on;
    this.gear.setAttribute("aria-expanded", String(on));
    this.save();
  }

  renderPanel() {
    const ib = (ic, label, fn) => h("button", { type: "button", class: "ib", title: label, "aria-label": label, on: { click: fn } }, icon(ic));
    const head = h("div", { class: "gp-head" }, h("span", { class: "gp-title", text: "그래프 설정" }),
      ib("locate", "가운데로", () => this.fit()),
      ib("undo", "기본값으로 되돌리기", () => { this.s = normalizeSettings({ panelOpen: true }, this.defaults()); this.renderPanel(); this.changed("build"); }),
      ib("x", "닫기", () => this.togglePanel(false)));
    this.form = graphForm(this.s, (k) => this.changed(k), { local: this.local, layers: this.layers });
    this.panel.replaceChildren(head, this.form, this.presetBox());
    this.panel.hidden = !this.s.panelOpen;
    this.gear.setAttribute("aria-expanded", String(this.s.panelOpen));
  }

  /** 보기 묶음: 지금 설정을 이름 붙여 저장·불러오기·지우기(전체·지역 그래프가 같이 씀) */
  presetBox() {
    if (!this.opts.presets) return null;
    const all = this.opts.presets() || {};
    const pick = h("select", { class: "input gp-preset", "aria-label": "보기 묶음" },
      h("option", { value: "", text: Object.keys(all).length ? "불러올 묶음 고르기" : "저장한 묶음 없음" }),
      ...Object.keys(all).sort().map((n) => h("option", { value: n, text: n })));
    const name = h("input", { class: "input gp-preset-name", placeholder: "묶음 이름", "aria-label": "묶음 이름" });
    pick.addEventListener("change", () => {
      const p = all[pick.value];
      if (!p) return;
      name.value = pick.value;
      this.s = normalizeSettings({ ...p, panelOpen: true }, this.defaults());
      this.renderPanel();
      this.changed("build");
    });
    const save = () => {
      const n = name.value.trim();
      if (!n) { name.focus(); return; }
      const { panelOpen, ...keep } = this.s; // eslint-disable-line no-unused-vars
      // 다른 그래프 화면이 그사이 저장했을 수 있어 그 순간의 묶음을 다시 읽는다
      this.opts.savePresets({ ...(this.opts.presets() || {}), [n]: JSON.parse(JSON.stringify(keep)) });
      this.renderPanel();
    };
    const del = () => { const next = { ...(this.opts.presets() || {}) }; if (!next[pick.value]) return; delete next[pick.value]; this.opts.savePresets(next); this.renderPanel(); };
    name.addEventListener("keydown", (e) => { if (e.key === "Enter" && !isImeKeyEvent(e)) { e.preventDefault(); save(); } });
    return h("details", { class: "gp-sec" }, h("summary", { text: "보기 묶음" }),
      h("div", { class: "gp-row" }, pick, h("button", { type: "button", class: "ib", title: "고른 묶음 지우기", "aria-label": "고른 묶음 지우기", on: { click: del } }, icon("trash"))),
      h("div", { class: "gp-row" }, name, h("button", { type: "button", class: "btn small", on: { click: save } }, "저장")));
  }

  save() { this.opts.saveSettings && this.opts.saveSettings({ ...this.s }); }

  changed(kind = "build") {
    this.save();
    if (kind === "build" || !this.sim) { this.refresh(); return; }
    if (kind === "layers" || kind === "layerMode") {
      this.hover = null;
      if (this.focus && this.s.layers3d && this.s.hiddenLayers.includes(layerKey(this.sim.nodes[this.sim.index.get(this.focus)]))) this.focus = null;
      this.renderLegend();
      // 화면 맞추기는 층 보기를 켜고 끌 때만 — 간격·숨김은 보던 자리를 유지한다
      if (kind === "layerMode") this.fit(); else this.requestDraw();
      return;
    }
    if (kind === "color") { this.groupCounts = applyGroups(this.sim.nodes, this.s.groups); this.renderLegend(); }
    if (kind === "force" || (kind === "motion" && this.s.motion)) {
      this.sim.setForces(forceOpts(this.s));
      this.sim.reheat(kind === "force" ? 0.3 : 0.1);
      this.limit = (this.sim.steps || 0) + stepBudget(this.sim.nodes.length);
      this.animate();
      return;
    }
    this.requestDraw();
  }

  /** 입력이 한 프레임에 여러 번 와도 그리기는 한 번 */
  requestDraw() {
    if (this.raf || this.drawRaf) return;
    if (this.dead) return;
    this.drawRaf = requestAnimationFrame(() => { this.drawRaf = 0; this.draw(); });
  }

  refresh() {
    const { notes, files } = this.opts.input(this.s);
    const center = this.local ? this.opts.center() : null;
    if (this.local && !center) { this.sim = null; this.layers = []; this.graph = { nodes: [], links: [] }; this.form.updateLayers(this.layers); this.renderLegend(); this.draw(); return; }
    this.graph = buildGraph(notes, files, { ...this.s, center, depth: this.s.depth });
    if (this.sim) for (const n of this.sim.nodes) this.prev.set(n.id, { x: n.x - (n.ox || 0), y: n.y - (n.oy || 0) }); // 출렁임 오프셋은 기준 자리에 넣지 않는다
    this.sim = new ForceSim(this.graph, { prev: this.prev, ...forceOpts(this.s) });
    this.layers = buildLayers(this.sim.nodes);
    this.applyAutoGap();
    this.hover = null;
    this.form.updateLayers(this.layers);
    this.groupCounts = applyGroups(this.sim.nodes, this.s.groups);
    this.center = center;
    if (this.focus && (!this.sim.index.has(this.focus) || (this.s.layers3d && this.s.hiddenLayers.includes(layerKey(this.sim.nodes[this.sim.index.get(this.focus)]))))) this.focus = null;
    this.adj = new Map();
    for (const l of this.graph.links) {
      if (!this.adj.has(l.source)) this.adj.set(l.source, new Set());
      if (!this.adj.has(l.target)) this.adj.set(l.target, new Set());
      this.adj.get(l.source).add(l.target);
      this.adj.get(l.target).add(l.source);
    }
    this.renderLegend();
    // 첫 배치는 프레임마다 나눠 돈다(한 프레임 12ms 까지) — 큰 그래프에서도 화면이 멈추지 않는다
    this.warm = this.fitted ? 40 : Math.min(200, stepBudget(this.sim.nodes.length));
    this.limit = stepBudget(this.sim.nodes.length) + 200; // 큰 그래프는 총 걸음도 줄인다
    this.needFit = !this.fitted;
    this.animate();
  }

  /** 사용자가 막대로 정한 간격이 없으면 층 수에 맞춘 처음 간격을 쓴다(막대 값도 그 값으로 보인다). */
  applyAutoGap() {
    if (!this.s.layerGapSet) this.s.layerGap = autoLayerGap(this.layers.length);
  }

  renderLegend() {
    const dot = (cls, color) => { const i = h("i", { class: cls }); if (color) i.style.background = color; return i; };
    this.legend.replaceChildren(...[
      h("span", {}, dot("dot-note"), "노트"), h("span", {}, dot("dot-canvas"), "캔버스·지금 노트"),
      h("span", {}, dot("dot-tag"), "태그"), h("span", {}, dot("dot-unresolved"), "없는 노트"),
      this.s.layers3d ? h("span", { class: "graph-legend-layers", text: `층 ${this.layers.length}개` }) : null,
      ...this.s.groups.map((g, i) => g.query.trim() ? h("span", { class: "graph-legend-group", title: g.query }, dot("", g.color), `${g.query} (${this.groupCounts[i] || 0})`) : null),
      this.focus ? h("span", { class: "graph-legend-focus" }, `고정: ${this.sim?.nodes[this.sim.index.get(this.focus)]?.label || ""} · 빈 곳 클릭으로 풀기`)
        : h("span", { class: "graph-legend-tip" }, this.s.layers3d ? "오른쪽·Shift+끌기: 돌리기 · Shift+클릭: 이웃" : "Shift+클릭: 이웃만 밝히기"),
    ].filter(Boolean));
  }

  resize() {
    const r = this.wrap.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    this.w = r.width; this.hgt = r.height;
    this.canvas.width = Math.max(1, Math.round(r.width * dpr));
    this.canvas.height = Math.max(1, Math.round(r.height * dpr));
    this.ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    if (!this.fittedSize && r.width > 0) { this.fittedSize = true; this.fit(); }
    this.draw();
    if (this.paused) this.onEnv(); // 가려졌다 크기가 돌아오면 이어 돈다
  }

  fit() {
    if (!this.sim || !this.sim.nodes.length || !this.w) { this.view = { x: (this.w || 0) / 2, y: (this.hgt || 0) / 2, k: 1 }; this.draw(); return; }
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    const scene = this.s.layers3d ? this.layerScene() : null;
    const points = scene ? [...scene.nodes, ...scene.planes.flatMap((p) => p.corners)] : this.sim.nodes;
    if (!points.length) { this.view = { x: this.w / 2, y: this.hgt / 2, k: 1 }; this.draw(); return; }
    for (const n of points) { x0 = Math.min(x0, n.x); y0 = Math.min(y0, n.y); x1 = Math.max(x1, n.x); y1 = Math.max(y1, n.y); }
    const k = Math.min(2, Math.max(scene ? 0.05 : 0.1, Math.min((this.w - 80) / Math.max(1, x1 - x0), (this.hgt - 80) / Math.max(1, y1 - y0))));
    this.view = { k, x: this.w / 2 - ((x0 + x1) / 2) * k, y: this.hgt / 2 - ((y0 + y1) / 2) * k };
    this.draw();
  }

  toWorld(px, py) { return { x: (px - this.view.x) / this.view.k, y: (py - this.view.y) / this.view.k }; }

  /** 같은 투영 자료를 그리기·맞추기·포인터 판정에서 쓴다. ForceSim의 x·y는 그대로 둔다.
   *  시점·간격·숨김·배치가 바뀔 때만 다시 만들고, 그렇지 않으면 이전 장면을 돌려준다(노드는 복사하지 않고 node 로 가리킨다). */
  layerScene() {
    const { sim, layers, s, cam } = this;
    let c = 0; // shortcut: 위치 변화를 가중 합으로 알아본다 — 합이 우연히 같은 이동은 놓칠 수 있다, 문제 생기면 sim 에 변경 번호를 둔다
    for (let i = 0; i < sim.nodes.length; i++) c += sim.nodes[i].x * (i % 7 + 1) + sim.nodes[i].y * (i % 11 + 1);
    const sig = [cam.yaw, cam.pitch, s.layerGap, s.nodeSize, JSON.stringify(s.hiddenLayers), c].join("|");
    const old = this._scene;
    if (old && old.sim === sim && old.layers === layers && old.sig === sig) return old;
    const visible = visibleLayerGraph(sim.nodes, sim.links, s.hiddenLayers);
    const planes = new Map(layers.map((l, i) => [l.key, { ...l, z: (i - (layers.length - 1) / 2) * s.layerGap, x0: Infinity, y0: Infinity, x1: -Infinity, y1: -Infinity }]));
    const at = (x, y, z) => { const p = project(x, y, z, cam); return { x: p.sx, y: p.sy, depth: p.depth }; };
    const byNode = new Map();
    const nodes = visible.nodes.map((n) => {
      const plane = planes.get(layerKey(n));
      plane.x0 = Math.min(plane.x0, n.x); plane.y0 = Math.min(plane.y0, n.y);
      plane.x1 = Math.max(plane.x1, n.x); plane.y1 = Math.max(plane.y1, n.y);
      const p = { id: n.id, ...at(n.x, n.y, plane.z), z: plane.z, node: n };
      byNode.set(n, p); return p;
    });
    const links = visible.links.map((l) => ({ both: l.both, a: byNode.get(sim.nodes[l.s]), b: byNode.get(sim.nodes[l.t]) }));
    const pad = 40 + nodeRadius({ degree: 25 }, s.nodeSize);
    const planeList = [...planes.values()].filter((p) => Number.isFinite(p.x0)).map((p) => {
      const corners = [[p.x0 - pad, p.y0 - pad], [p.x1 + pad, p.y0 - pad], [p.x1 + pad, p.y1 + pad], [p.x0 - pad, p.y1 + pad]].map(([x, y]) => at(x, y, p.z));
      // 평면 깊이는 가운데 한 점으로 잡는다(겹침 순서는 근사 — 설계도 '알려진 문제')
      return { ...p, corners, depth: at((p.x0 + p.x1) / 2, (p.y0 + p.y1) / 2, p.z).depth };
    });
    const items = [
      ...planeList.map((p) => ({ kind: "plane", depth: p.depth, p })),
      ...links.map((l) => ({ kind: "link", depth: (l.a.depth + l.b.depth) / 2, l })),
      ...nodes.map((n) => ({ kind: "node", depth: n.depth, n })),
    ].sort((a, b) => a.depth - b.depth);
    return (this._scene = { sim, layers, sig, nodes, links, planes: planeList, items, front: [...nodes].sort((a, b) => b.depth - a.depth) });
  }

  pick(p) {
    if (!this.sim) return null;
    const w = this.toWorld(p.x, p.y);
    if (!this.s.layers3d) return this.sim.nodeAt(w.x, w.y, 6 / this.view.k, this.s.nodeSize);
    return this.layerScene().front.find((n) => Math.hypot(n.x - w.x, n.y - w.y) < nodeRadius(n.node, this.s.nodeSize) + 6 / this.view.k)?.node || null;
  }

  animate() {
    if (this.raf || this.dead) return;
    if (!this.shown()) { this.paused = true; return; } // 가려진 동안은 프레임을 걸지 않는다 — 다시 보이면 onEnv 가 이어서 돈다
    if (this.drawRaf) { cancelAnimationFrame(this.drawRaf); this.drawRaf = 0; }
    this.raf = requestAnimationFrame((ts) => this.frame(ts));
  }

  /**
   * 한 프레임. 첫 배치(warm) → 식는 동안 걸음 → 식은 뒤 늘 출렁임(힘 계산 없이 오프셋만, liveStride 프레임에 한 번).
   * 움직임을 끄거나 '움직임 줄이기'면 식으면 멈춘다(끌면 그 노드만 옮긴다).
   */
  frame(ts) {
    this.raf = 0;
    if (this.dead || !this.sim) return;
    if (!this.shown()) { this.paused = true; return; }
    const sim = this.sim, live = this.liveOn();
    let drew = true;
    if (this.warm > 0) {
      this.warm -= sim.runFor(12, this.warm) || this.warm;
      if (this.warm <= 0 && this.needFit) { this.needFit = false; this.fitted = true; this.fit(); }
    } else if (this.s.motion) {
      const amp = live ? Math.min(LIVE.amp / Math.max(0.05, this.view.k), LIVE.maxRatio * sim.opts.linkDistance) : 0;
      if (live && !(this.drag && this.drag.node) && sim.alpha <= LIVE.rest) {
        // 식은 뒤: 힘 계산 없음. 큰 그래프는 간격을 두고(시각 기준이라 주사율과 무관) 건너뛴 프레임은 그리지도 않는다.
        const gap = LIVE.frameMs * liveStride(sim.nodes.length);
        if (this.lastLive !== undefined && ts - this.lastLive < gap) drew = false;
        else { this.lastLive = ts; sim.drift(ts, amp); }
      } else {
        sim.step();
        if (live) sim.drift(ts, amp);
      }
    }
    if (drew && !this.needFit) this.draw();
    const settling = this.drag || (sim.alpha > 0.02 && (sim.steps || 0) < this.limit); // limit: 식는 동안 큰 그래프의 걸음 상한(늘 출렁임이 아닐 때만 뜻이 있다)
    if (this.warm > 0 || (this.s.motion && (settling || live))) this.animate();
  }

  bind() {
    const c = this.canvas;
    const pos = (e) => { const r = c.getBoundingClientRect(); return { x: e.clientX - r.left, y: e.clientY - r.top }; };
    const pick = (p) => this.pick(p);
    // 오른쪽 단추의 새 뜻(돌리기)은 층 보기일 때만 — 2D 는 기준과 같게 기본 메뉴를 통과시킨다
    c.addEventListener("contextmenu", (e) => { if (this.s.layers3d) { e.preventDefault(); e.stopPropagation(); } });
    c.addEventListener("pointerdown", (e) => {
      if (this.s.layers3d && e.button !== 0 && e.button !== 2) return;
      const p = pos(e);
      const n = pick(p);
      c.setPointerCapture(e.pointerId);
      if (this.s.layers3d && (e.button === 2 || e.shiftKey)) {
        this.drag = { rotate: true, node: null, left: e.button === 0, clickNode: e.button === 0 ? n : null, sx: p.x, sy: p.y, cam: { ...this.cam }, moved: false };
        return;
      }
      this.drag = n ? { node: n, sx: p.x, sy: p.y, moved: false, shift: e.shiftKey } : { pan: true, sx: p.x, sy: p.y, vx: this.view.x, vy: this.view.y, moved: false };
      if (n && this.s.layers3d) this.drag.z = this.layerScene().nodes.find((p) => p.node === n).z;
      if (n) { n.fx = n.x; n.fy = n.y; n.ox = n.oy = 0; this.sim.reheat(0.3); this.animate(); }
    });
    c.addEventListener("pointermove", (e) => {
      const p = pos(e);
      if (this.drag) {
        if (Math.abs(p.x - this.drag.sx) + Math.abs(p.y - this.drag.sy) > 4) this.drag.moved = true;
        if (this.drag.rotate) {
          if (this.drag.moved) this.cam = normalizeCamera({ yaw: this.drag.cam.yaw + (p.x - this.drag.sx) * 0.5, pitch: this.drag.cam.pitch + (p.y - this.drag.sy) * 0.5 });
          this.hover = null; this.requestDraw();
        } else if (this.drag.node) {
          let w = this.toWorld(p.x, p.y);
          if (this.s.layers3d) w = unprojectOnPlane(w.x, w.y, this.drag.z, this.cam);
          this.drag.node.fx = w.x; this.drag.node.fy = w.y;
          if (!this.s.motion) { this.drag.node.x = w.x; this.drag.node.y = w.y; this.requestDraw(); }
        } else { this.view.x = this.drag.vx + p.x - this.drag.sx; this.view.y = this.drag.vy + p.y - this.drag.sy; this.requestDraw(); }
        return;
      }
      const n = pick(p);
      if ((n && n.id) !== (this.hover && this.hover.id)) { this.hover = n; c.style.cursor = n ? "pointer" : "grab"; this.requestDraw(); }
    });
    const up = (e) => {
      const d = this.drag;
      this.drag = null;
      if (!d) return;
      if (c.hasPointerCapture(e.pointerId)) c.releasePointerCapture(e.pointerId);
      if (e.type === "pointercancel") { if (d.node) { d.node.fx = null; d.node.fy = null; } return; }
      if (d.rotate) {
        if (!d.moved && d.clickNode) { this.focus = this.focus === d.clickNode.id ? null : d.clickNode.id; this.renderLegend(); this.requestDraw(); }
        else if (!d.moved && d.left && this.focus) { this.focus = null; this.renderLegend(); this.requestDraw(); } // 2D 와 같게: 빈 곳 클릭으로 고정 풀기
        return;
      }
      if (d.node) {
        d.node.fx = null; d.node.fy = null;
        if (d.moved) return;
        // Shift+클릭 = 이웃만 밝히기 고정(다시 누르면 풂), 그냥 클릭 = 열기
        if (d.shift) { this.focus = this.focus === d.node.id ? null : d.node.id; this.renderLegend(); this.requestDraw(); }
        else this.opts.onOpen(d.node.id, d.node);
      } else if (!d.moved && this.focus) { this.focus = null; this.renderLegend(); this.requestDraw(); }
    };
    c.addEventListener("pointerup", up);
    c.addEventListener("pointercancel", up);
    c.addEventListener("pointerleave", () => { if (!this.drag && this.hover) { this.hover = null; this.requestDraw(); } });
    c.addEventListener("wheel", (e) => {
      e.preventDefault();
      const p = pos(e);
      const k2 = Math.min(6, Math.max(0.05, this.view.k * Math.exp(-e.deltaY * 0.0015)));
      this.view.x = p.x - ((p.x - this.view.x) * k2) / this.view.k;
      this.view.y = p.y - ((p.y - this.view.y) * k2) / this.view.k;
      this.view.k = k2;
      this.requestDraw();
    }, { passive: false });
  }

  draw() {
    const ctx = this.ctx;
    if (!ctx || !this.w) return;
    const css = getComputedStyle(document.documentElement);
    const memo = new Map();
    const col = (v) => { let c = memo.get(v); if (c === undefined) { c = css.getPropertyValue(v).trim(); memo.set(v, c); } return c; };
    ctx.clearRect(0, 0, this.w, this.hgt);
    if (!this.sim || !this.sim.nodes.length) {
      ctx.fillStyle = col("--text-2");
      ctx.font = `${col("--fs-small")} ${col("--font")}`;
      ctx.textAlign = "center";
      ctx.fillText(this.local ? "노트를 열면 이어진 노트가 보여요." : "아직 이어진 노트가 없어요.", this.w / 2, this.hgt / 2);
      return;
    }
    const s = this.s;
    if (s.layers3d) { this.drawLayers(col); return; }
    const { x, y, k } = this.view;
    ctx.save();
    ctx.translate(x, y);
    ctx.scale(k, k);
    const hotId = this.focus || (this.hover && this.hover.id);
    const hot = hotId ? new Set([hotId, ...(this.adj.get(hotId) || [])]) : null;
    const nodes = this.sim.nodes;
    const lw = s.linkWidth / Math.max(0.5, k);
    // 선·화살표는 색별로 한 경로에 모아 한 번에 그린다(노트 수천 개에서 프레임 시간 줄이기)
    const ah = 3 + 3 * lw; // 화살촉 길이(세상 좌표)
    const arrow = (path, a, b) => {
      const dx = b.x - a.x, dy = b.y - a.y, d = Math.hypot(dx, dy) || 1, ux = dx / d, uy = dy / d;
      const r = nodeRadius(b, s.nodeSize), tx = b.x - ux * r, ty = b.y - uy * r;
      path.moveTo(tx, ty); path.lineTo(tx - ux * ah - uy * ah * 0.5, ty - uy * ah + ux * ah * 0.5); path.lineTo(tx - ux * ah + uy * ah * 0.5, ty - uy * ah - ux * ah * 0.5); path.closePath();
    };
    const base = new Path2D(), lit = new Path2D(), baseHead = new Path2D(), litHead = new Path2D();
    for (const l of this.sim.links) {
      const a = nodes[l.s], b = nodes[l.t];
      const on = hot && (a.id === hotId || b.id === hotId);
      const p = on ? lit : base;
      p.moveTo(a.x, a.y); p.lineTo(b.x, b.y);
      if (s.arrows) { const hp = on ? litHead : baseHead; arrow(hp, a, b); if (l.both) arrow(hp, b, a); }
    }
    ctx.globalAlpha = hot ? 0.25 : 1;
    ctx.strokeStyle = ctx.fillStyle = col("--g-line");
    ctx.lineWidth = lw;
    ctx.stroke(base);
    if (s.arrows) ctx.fill(baseHead);
    if (hot) {
      ctx.globalAlpha = 1;
      ctx.strokeStyle = ctx.fillStyle = col("--g-hl");
      ctx.lineWidth = 2 * lw;
      ctx.stroke(lit);
      if (s.arrows) ctx.fill(litHead);
    }
    // 노드: 색·흐림이 같은 것끼리 한 경로
    const buckets = new Map();
    for (const n of nodes) {
      const fill = n.id === this.center ? col("--g-hl") : n.group >= 0 ? s.groups[n.group].color : col(COLOR_VAR[n.kind] || "--g-note");
      const key = fill + (hot && !hot.has(n.id) ? "|d" : "");
      let p = buckets.get(key);
      if (!p) buckets.set(key, (p = new Path2D()));
      const r = nodeRadius(n, s.nodeSize);
      p.moveTo(n.x + r, n.y); p.arc(n.x, n.y, r, 0, Math.PI * 2);
    }
    for (const [key, p] of buckets) { ctx.globalAlpha = key.endsWith("|d") ? 0.25 : 1; ctx.fillStyle = key.replace(/\|d$/, ""); ctx.fill(p); }
    if (this.focus && this.sim.index.has(this.focus)) {
      const f = nodes[this.sim.index.get(this.focus)];
      ctx.globalAlpha = 1; ctx.strokeStyle = col("--g-hl"); ctx.lineWidth = 2 / k;
      ctx.beginPath(); ctx.arc(f.x, f.y, nodeRadius(f, s.nodeSize) + 3 / k, 0, Math.PI * 2); ctx.stroke();
    }
    // 이름: 확대 기준 아래로는 서서히 흐려진다. 화면 밖 이름은 건너뛴다.
    const fade = labelAlpha(k, s.textFade);
    if (fade > 0 || hot || this.center) {
      const fs = parseFloat(col("--fs-small")) || 15;
      const ls = fs / Math.max(0.6, k);
      ctx.font = `${ls}px ${col("--font")}`;
      ctx.textAlign = "center";
      ctx.fillStyle = col("--text");
      const w0 = this.toWorld(0, 0), w1 = this.toWorld(this.w, this.hgt), m = 200 / k;
      for (const n of nodes) {
        if (n.x < w0.x - m || n.x > w1.x + m || n.y < w0.y - m || n.y > w1.y + m) continue;
        const strong = (hot && hot.has(n.id)) || n.id === this.center;
        const a = strong ? 1 : hot ? fade * 0.25 : fade;
        if (a <= 0.01) continue;
        ctx.globalAlpha = a;
        ctx.fillText(n.label, n.x, n.y + nodeRadius(n, s.nodeSize) + ls);
      }
    }
    ctx.restore();
    ctx.globalAlpha = 1;
  }

  /** 평면·선·노드(이름 포함)를 하나의 깊이 순서로 그리는 층 보기. */
  drawLayers(col) {
    const ctx = this.ctx, s = this.s, { x, y, k } = this.view, scene = this.layerScene();
    const hotId = this.focus || this.hover?.id;
    const hot = hotId ? new Set([hotId, ...(this.adj.get(hotId) || [])]) : null;
    const lw = s.linkWidth / Math.max(0.5, k), fade = labelAlpha(k, s.textFade);
    const fs = (parseFloat(col("--fs-small")) || 15) / Math.max(0.6, k);
    const w0 = this.toWorld(0, 0), w1 = this.toWorld(this.w, this.hgt), m = 200 / k;
    ctx.save(); ctx.translate(x, y); ctx.scale(k, k);
    ctx.font = `${fs}px ${col("--font")}`;
    const arrow = (a, b) => {
      const dx = b.x - a.x, dy = b.y - a.y, d = Math.hypot(dx, dy) || 1, ux = dx / d, uy = dy / d;
      const r = nodeRadius(b.node, s.nodeSize), tx = b.x - ux * r, ty = b.y - uy * r, ah = 3 + 3 * lw;
      ctx.beginPath(); ctx.moveTo(tx, ty); ctx.lineTo(tx - ux * ah - uy * ah * 0.5, ty - uy * ah + ux * ah * 0.5);
      ctx.lineTo(tx - ux * ah + uy * ah * 0.5, ty - uy * ah - ux * ah * 0.5); ctx.closePath(); ctx.fill();
    };
    for (const item of scene.items) {
      if (item.kind === "plane") {
        const p = item.p;
        ctx.beginPath(); p.corners.forEach((c, i) => i ? ctx.lineTo(c.x, c.y) : ctx.moveTo(c.x, c.y)); ctx.closePath();
        ctx.globalAlpha = 0.08; ctx.fillStyle = col("--g-note"); ctx.fill();
        ctx.globalAlpha = 0.35; ctx.strokeStyle = col("--g-line"); ctx.lineWidth = 1 / k; ctx.stroke();
        ctx.globalAlpha = 0.8; ctx.fillStyle = col("--text-2"); ctx.textAlign = "left";
        const c0 = p.corners[0];
        if (c0.x > w0.x - m && c0.x < w1.x + m && c0.y > w0.y - m && c0.y < w1.y + m) ctx.fillText(p.name, c0.x, c0.y - fs * 0.3);
      } else if (item.kind === "link") {
        const { a, b, both } = item.l, on = hot && (a.id === hotId || b.id === hotId);
        ctx.globalAlpha = hot && !on ? 0.25 : 1;
        ctx.strokeStyle = ctx.fillStyle = col(on ? "--g-hl" : "--g-line"); ctx.lineWidth = on ? lw * 2 : lw;
        ctx.beginPath(); ctx.moveTo(a.x, a.y); ctx.lineTo(b.x, b.y); ctx.stroke();
        if (s.arrows) { arrow(a, b); if (both) arrow(b, a); }
      } else {
        const n = item.n, nd = n.node, r = nodeRadius(nd, s.nodeSize), strong = hot?.has(n.id) || n.id === this.center;
        ctx.globalAlpha = hot && !hot.has(n.id) ? 0.25 : 1;
        ctx.fillStyle = n.id === this.center ? col("--g-hl") : nd.group >= 0 ? s.groups[nd.group].color : col(COLOR_VAR[nd.kind] || "--g-note");
        ctx.beginPath(); ctx.arc(n.x, n.y, r, 0, Math.PI * 2); ctx.fill();
        if (this.focus === n.id) {
          ctx.globalAlpha = 1; ctx.strokeStyle = col("--g-hl"); ctx.lineWidth = 2 / k;
          ctx.beginPath(); ctx.arc(n.x, n.y, r + 3 / k, 0, Math.PI * 2); ctx.stroke();
        }
        ctx.globalAlpha = strong ? 1 : hot ? fade * 0.25 : fade;
        ctx.fillStyle = col("--text"); ctx.textAlign = "center";
        if (ctx.globalAlpha > 0.01 && n.x > w0.x - m && n.x < w1.x + m && n.y > w0.y - m && n.y < w1.y + m) ctx.fillText(nd.label, n.x, n.y + r + fs);
      }
    }
    ctx.restore(); ctx.globalAlpha = 1;
  }

  destroy() {
    this.dead = true; // 이미 걸린 프레임·뒤늦은 refresh·보임 알림이 고리를 다시 잇지 못하게
    cancelAnimationFrame(this.raf); this.raf = 0;
    cancelAnimationFrame(this.drawRaf); this.drawRaf = 0;
    this.ro.disconnect();
    if (this.io) this.io.disconnect();
    document.removeEventListener("visibilitychange", this.onEnv);
    if (this.mql && this.mql.removeEventListener) this.mql.removeEventListener("change", this.onEnv);
  }
}
