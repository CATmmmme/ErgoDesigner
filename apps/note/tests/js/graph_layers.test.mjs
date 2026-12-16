import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const G = await import(web("graphlayout.js"));

const nodes = [
  { id: "나/깊이/a.md", kind: "note", label: "a" },
  { id: "루트.md", kind: "note", label: "루트" },
  { id: "#가/태그", kind: "tag", label: "#가/태그" },
  { id: "가/b.canvas", kind: "canvas", label: "b" },
  { id: "?없는/노트", kind: "unresolved", label: "없는/노트" },
  { id: "가/그림.png", kind: "attachment", label: "그림.png" },
  { id: "?root", kind: "unresolved", label: "Root" },
];

test("층 키: 맨 위 폴더·루트·태그·첨부·없는 노트 대상 경로", () => {
  assert.deepEqual(nodes.map(G.layerKey), ["나", "", "#태그", "가", "없는", "가", ""]);
  assert.equal(G.layerKey({ id: "?upper/note", kind: "unresolved", label: "UPPER/Note" }), "UPPER");
  assert.equal(G.layerKey({ id: "?폴더/없음", kind: "unresolved" }), "폴더");
});

test("층 순서·이름·수: 루트 먼저, 한국어 이름순, 태그 마지막, 입력 보존", () => {
  const before = structuredClone(nodes);
  assert.deepEqual(G.buildLayers(nodes), [
    { key: "", name: "루트", count: 2 }, { key: "가", name: "가", count: 2 },
    { key: "나", name: "나", count: 1 }, { key: "없는", name: "없는", count: 1 },
    { key: "#태그", name: "태그", count: 1 },
  ]);
  assert.deepEqual(G.buildLayers([]), []);
  assert.deepEqual(nodes, before);
});

test("색인 그래프→층: 없는 링크의 원래 폴더 대소문자와 태그 하위 경로 보존", () => {
  const notes = new Map([["UPPER/a.md", { links: [{ target: "UPPER/Missing" }], tags: ["주제/작은"] }]]);
  const graph = G.buildGraph(notes, ["UPPER/a.md"], { showUnresolved: true, showTags: true });
  assert.deepEqual(G.buildLayers(graph.nodes), [
    { key: "UPPER", name: "UPPER", count: 2 }, { key: "#태그", name: "태그", count: 1 },
  ]);
});

test("층 키: #태그 라는 실제 폴더는 태그 층과 따로 두고 이름은 폴더 그대로", () => {
  const notes = new Map([["#태그/a.md", { links: [], tags: ["주제"] }]]);
  const graph = G.buildGraph(notes, ["#태그/a.md"], { showTags: true });
  assert.equal(new Set(graph.nodes.map(G.layerKey)).size, 2, "폴더와 태그가 한 층으로 합쳐지지 않는다");
  assert.deepEqual(G.buildLayers(graph.nodes), [{ key: "/#태그", name: "#태그", count: 1 }, { key: "#태그", name: "태그", count: 1 }]);
  assert.equal(G.visibleLayerGraph(graph.nodes, graph.links, ["#태그"]).nodes.length, 1, "태그 층만 숨겨진다");
});

test("층 키: 없는 노트 링크의 폴더 대소문자가 달라도 같은 폴더는 한 층(실제 폴더 철자 우선, 없으면 가장 앞선 철자)", () => {
  const link = (target) => ({ target });
  const notes = new Map([["Real/n.md", { links: [link("real/X"), link("REAL/y")] }], ["m.md", { links: [link("New/p"), link("new/q"), link("NEW/r")] }]]);
  const graph = G.buildGraph(notes, ["Real/n.md", "m.md"], { showUnresolved: true });
  assert.deepEqual(G.buildLayers(graph.nodes), [{ key: "", name: "루트", count: 1 }, { key: "NEW", name: "NEW", count: 3 }, { key: "Real", name: "Real", count: 3 }]);
});

test("층 키: 없는 노트 폴더 철자는 노트 순서·첨부 보기 옵션에 따라 바뀌지 않는다", () => {
  const link = (target) => ({ target });
  const a = ["a.md", { links: [link("new/q"), link("assets/x")] }], b = ["b.md", { links: [link("New/p"), { resolved: "Assets/p.png" }] }];
  const keys = (pairs, opts) => G.buildLayers(G.buildGraph(new Map(pairs), ["a.md", "b.md", "Assets/p.png"], { showUnresolved: true, ...opts }).nodes).map((l) => l.key);
  assert.deepEqual(keys([a, b]), ["", "Assets", "New"]);
  assert.deepEqual(keys([b, a]), keys([a, b]));
  assert.deepEqual(keys([a, b], { showAttachments: true }), keys([a, b]));
});

test("옛 설정은 2D 기본값, 새 배열 공유 안 함, 사용자 기본값", () => {
  const s = G.normalizeSettings({ filter: "노트" });
  assert.equal(s.layers3d, false); assert.equal(s.layerGap, 160); assert.deepEqual(s.hiddenLayers, []);
  assert.notEqual(s.hiddenLayers, G.GRAPH_DEFAULTS.hiddenLayers);
  assert.deepEqual(G.normalizeSettings({}, { layers3d: true, layerGap: 200, hiddenLayers: ["가"] }).hiddenLayers, ["가"]);
});

test("잘못된 설정: 간격 범위·눈금·기본값, 숨김은 문자열만 중복 없이 복사", () => {
  assert.deepEqual(G.GRAPH_RANGES.layerGap, [40, 600, 10]);
  for (const [value, want] of [[0, 40], [999, 600], [164, 160], [166, 170], ["", 160], [NaN, 160], [Infinity, 160], ["글", 160]]) {
    assert.equal(G.normalizeSettings({ layerGap: value }).layerGap, want);
  }
  const hidden = ["", "가", 1, null, "가", "#태그", {}];
  const s = G.normalizeSettings({ layers3d: 1, hiddenLayers: hidden });
  assert.equal(s.layers3d, true); assert.deepEqual(s.hiddenLayers, ["", "가", "#태그"]); assert.notEqual(s.hiddenLayers, hidden);
  for (const value of [null, {}, "가", false]) assert.deepEqual(G.normalizeSettings({ hiddenLayers: value }).hiddenLayers, []);
});

test("투영 기준점: 위에서 보기는 x·y, 기울이면 층 간격만큼 위아래", () => {
  assert.deepEqual(G.project(3, 4, 160, { yaw: 0, pitch: 0 }), { sx: 3, sy: 4, depth: 160 });
  const p = G.project(0, 0, 160, { yaw: 0, pitch: 60 });
  assert.ok(Math.abs(p.sy + 160 * Math.sqrt(3) / 2) < 1e-10);
  assert.ok(Math.abs(p.depth - 80) < 1e-10);
});

test("투영↔역투영: 음수·양수 좌표·층과 여러 회전·기울기에서 되돌림", () => {
  for (const yaw of [-360, -30, 0, 90, 170, 540]) for (const pitch of [0, 30, 55, 85]) {
    for (const [x, y, z] of [[0, 0, 0], [-123.5, 87.25, -320], [150, -220, 640]]) {
      const cam = { yaw, pitch }, p = G.project(x, y, z, cam), q = G.unprojectOnPlane(p.sx, p.sy, z, cam);
      assert.ok(Math.abs(q.x - x) < 1e-9 && Math.abs(q.y - y) < 1e-9, JSON.stringify({ cam, q }));
    }
  }
});

test("pitch 자르기: 0~85도, 기본 55·yaw -30, 잘못된 각도는 기본값", () => {
  assert.deepEqual(G.normalizeCamera(), { yaw: -30, pitch: 55 });
  assert.equal(G.normalizeCamera({ pitch: -30 }).pitch, 0);
  assert.equal(G.normalizeCamera({ pitch: 100 }).pitch, 85);
  assert.deepEqual(G.normalizeCamera({ yaw: Infinity, pitch: NaN }), { yaw: -30, pitch: 55 });
  assert.deepEqual(G.project(3, 4, 5, { pitch: 100 }), G.project(3, 4, 5, { pitch: 85 }));
});

test("숨김 필터: 그 층 노드·닿는 선 제외, 원래 번호와 배열·층 수 보존", () => {
  const links = [{ s: 0, t: 1 }, { s: 1, t: 3 }, { s: 3, t: 5 }, { s: 2, t: 4 }];
  const v = G.visibleLayerGraph(nodes, links, ["가", "#태그"]);
  assert.deepEqual(v.nodes.map((n) => n.id), [nodes[0].id, nodes[1].id, nodes[4].id, nodes[6].id]);
  assert.deepEqual(v.links, [links[0]]); assert.equal(links.length, 4); assert.equal(nodes.length, 7);
  assert.equal(G.buildLayers(nodes).length, 5);
  assert.deepEqual(G.visibleLayerGraph(nodes, links, G.buildLayers(nodes).map((l) => l.key)), { nodes: [], links: [] });
});

// 창 없이 실제 GraphView·graphForm을 호출하는 작은 DOM/Canvas 시험 대역.
class El {
  constructor(tag) { this.tag = tag; this.children = []; this.attrs = {}; this.dataset = {}; this.listeners = {}; this.style = {}; }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  getAttribute(k) { return this.attrs[k]; }
  append(...kids) { this.children.push(...kids); }
  replaceChildren(...kids) { this.children = kids.filter(Boolean); }
  addEventListener(k, fn) { (this.listeners[k] ||= []).push(fn); }
  fire(k, data = {}) { const e = { target: this, type: k, pointerId: 1, button: 0, clientX: 0, clientY: 0, preventDefault() {}, stopPropagation() {}, ...data }; for (const fn of this.listeners[k] || []) fn(e); }
  all() { return [this, ...this.children.flatMap((c) => c instanceof El ? c.all() : [])]; }
  querySelector(selector) { return this.all().find((c) => c.tag === selector) || null; }
  querySelectorAll(selector) { return this.all().filter((c) => c.tag === "button"); }
  focus() {}
  getBoundingClientRect() { return { left: 0, top: 0 }; }
  setPointerCapture() { this.captured = true; }
  hasPointerCapture() { return this.captured; }
  releasePointerCapture() { this.captured = false; }
}
globalThis.Node = El;
globalThis.document = { addEventListener() {}, createElement: (t) => new El(t), createElementNS: (_, t) => new El(t), createTextNode: (s) => String(s), documentElement: {} };
globalThis.window = { addEventListener() {} };
globalThis.getComputedStyle = () => ({ getPropertyValue: (v) => v === "--fs-small" ? "15px" : v === "--font" ? "sans-serif" : "gray" });
globalThis.Path2D = class { moveTo() {} lineTo() {} closePath() {} arc() {} };
const { GraphView, graphForm } = await import(web("graphview.js"));
function view() {
  const v = Object.create(GraphView.prototype), labels = [];
  v.s = G.normalizeSettings({ layers3d: true, motion: false, textFade: 0 });
  v.sim = new G.ForceSim({ nodes: structuredClone(nodes), links: [{ source: nodes[0].id, target: nodes[1].id }] });
  v.layers = G.buildLayers(v.sim.nodes); v.cam = G.normalizeCamera(); v.view = { x: 0, y: 0, k: 1 };
  v.adj = new Map(); v.w = 1000; v.hgt = 800; v.canvas = new El("canvas"); v.drag = null;
  v.opts = { onOpen: () => { v.opened = true; } };
  v.ctx = new Proxy({ fillText: (text) => labels.push(text), labels }, { get: (t, k) => k in t ? t[k] : () => {} });
  v.requestDraw = () => {}; v.animate = () => {}; v.save = () => {}; v.renderLegend = () => {};
  return v;
}

test("설정 판: 전체·지역, 켜기·간격·목록 수·눈 단추 상태와 저장 콜백", () => {
  for (const local of [false, true]) {
    const s = G.normalizeSettings(), changes = [], form = graphForm(s, (k) => changes.push(k), { local, layers: G.buildLayers(nodes) });
    const controls = form.all().find((c) => c.className === "gp-layer-controls");
    const filter = form.all().find((c) => c.attrs["aria-label"] === "그래프 거르기");
    assert.equal(controls.hidden, true);
    const toggle = form.all().find((c) => c.attrs["aria-label"] === "층 쌓아 보기");
    toggle.checked = true; toggle.fire("change"); assert.equal(s.layers3d, true); assert.equal(controls.hidden, false);
    assert.equal(controls.all().filter((c) => c.className === "gp-row gp-layer").length, 5);
    let eye = controls.all().find((c) => c.attrs["aria-label"] === "루트 층 숨기기");
    assert.equal(eye.attrs["aria-pressed"], "true"); eye.fire("click");
    eye = controls.all().find((c) => c.attrs["aria-label"] === "루트 층 보이기");
    assert.equal(eye.attrs["aria-pressed"], "false"); assert.deepEqual(s.hiddenLayers, [""]);
    eye.fire("click"); assert.deepEqual(s.hiddenLayers, []); assert.deepEqual(changes, ["layerMode", "layers", "layers"]);
    form.updateLayers([]); assert.equal(controls.all().filter((c) => c.className === "gp-row gp-layer").length, 0);
    assert.equal(form.all().find((c) => c.attrs["aria-label"] === "그래프 거르기"), filter);
  }
});

test("실제 배치→투영→숨김→그리기·맞추기: 배치 불변, z 간격, 숨긴 평면·글 제외", () => {
  const v = view(), before = v.sim.nodes.map((n) => [n.x, n.y]), scene = v.layerScene();
  assert.equal(scene.planes.length, 5); assert.equal(scene.planes[1].z - scene.planes[0].z, 160);
  assert.deepEqual(v.sim.nodes.map((n) => [n.x, n.y]), before);
  v.s.hiddenLayers = ["나"]; v.draw();
  assert.ok(!v.ctx.labels.includes("a")); assert.ok(!v.ctx.labels.includes("나")); assert.ok(v.ctx.labels.includes("b"));
  v.fit(); assert.ok(Number.isFinite(v.view.k));
  v.s.hiddenLayers = v.layers.map((l) => l.key); v.fit(); assert.deepEqual(v.view, { x: 500, y: 400, k: 1 });
});

test("포인터 맞히기: 같은 투영 자리에서는 앞 노드, 숨기면 제외, 끄면 2D 경로", () => {
  const v = view(); v.cam = { yaw: 0, pitch: 0 };
  v.sim.nodes.forEach((n) => { n.x = 0; n.y = 0; });
  assert.equal(v.pick({ x: 0, y: 0 }).kind, "tag");
  v.s.hiddenLayers = ["#태그"]; assert.equal(G.layerKey(v.pick({ x: 0, y: 0 })), "없는");
  v.s.hiddenLayers = v.layers.map((l) => l.key); assert.equal(v.pick({ x: 0, y: 0 }), null);
  v.s.layers3d = false; assert.equal(v.pick({ x: 0, y: 0 }), v.sim.nodes[0]);
  v.layerScene = () => { throw new Error("2D에서 투영을 부르면 안 됨"); }; v.fit(); v.draw();
});

test("회전·클릭·취소: 오른쪽/Shift 끌기, pitch 상한, Shift 클릭 이웃 유지", () => {
  const v = view(); v.bind();
  v.canvas.fire("pointerdown", { button: 2 }); v.canvas.fire("pointermove", { clientX: 80, clientY: 1000 });
  assert.deepEqual(v.cam, { yaw: 10, pitch: 85 }); v.canvas.fire("pointerup"); assert.ok(!v.opened);
  const n = v.layerScene().nodes[0];
  v.canvas.fire("pointerdown", { shiftKey: true, clientX: n.x, clientY: n.y }); v.canvas.fire("pointerup");
  assert.equal(v.focus, n.id); assert.ok(!v.opened);
  v.canvas.fire("pointerdown", { shiftKey: true }); v.canvas.fire("pointermove", { clientY: -1000 });
  assert.equal(v.cam.pitch, 0); v.canvas.fire("pointercancel"); assert.equal(v.drag, null);
});

test("노드 끌기: 그 층 평면 역투영, motion 끔에서도 즉시 이동, 취소 때 열지 않음", () => {
  const v = view(); v.bind(); const p = v.layerScene().nodes[0];
  v.canvas.fire("pointerdown", { clientX: p.x, clientY: p.y });
  assert.equal(v.drag.node, p.node);
  v.canvas.fire("pointermove", { clientX: p.x + 20, clientY: p.y + 15 });
  const q = G.unprojectOnPlane(p.x + 20, p.y + 15, p.z, v.cam);
  assert.equal(p.node.x, q.x); assert.equal(p.node.y, q.y);
  v.canvas.fire("pointercancel"); assert.equal(p.node.fx, null); assert.ok(!v.opened);
});

test("2D·3D 공통 조작: 빈 곳 왼쪽 끌기 이동, 휠 확대 기준점 유지, 캔버스 메뉴만 차단", () => {
  for (const layers3d of [false, true]) {
    const v = view(); v.s.layers3d = layers3d; v.bind();
    v.canvas.fire("pointerdown", { clientX: 10000, clientY: 10000 });
    v.canvas.fire("pointermove", { clientX: 10030, clientY: 10020 }); v.canvas.fire("pointerup");
    assert.equal(v.view.x, 30); assert.equal(v.view.y, 20);
    const before = v.toWorld(100, 100);
    v.canvas.fire("wheel", { clientX: 100, clientY: 100, deltaY: -100 });
    assert.ok(v.view.k > 1); const after = v.toWorld(100, 100);
    assert.ok(Math.abs(before.x - after.x) < 1e-10 && Math.abs(before.y - after.y) < 1e-10);
    let prevented = false, stopped = false;
    v.canvas.fire("contextmenu", { preventDefault: () => { prevented = true; }, stopPropagation: () => { stopped = true; } });
    assert.equal(prevented && stopped, layers3d); // 2D 는 기준처럼 기본 메뉴 통과
  }
});


// ---- 결함 찾기 1회차 고침 ----
const many = (F, per = 2) => Array.from({ length: F * per }, (_, i) => ({ id: `폴더${String(i % F).padStart(3, "0")}/n${i}.md`, kind: "note", label: "n" + i, degree: 0 }));
function bigView(F, per = 2) {
  const v = view();
  v.sim = new G.ForceSim({ nodes: many(F, per), links: [] }); v.sim.run(100);
  v.layers = G.buildLayers(v.sim.nodes); v.s.layerGapSet = false; v.s.textFade = 0.55;
  if (v.applyAutoGap) v.applyAutoGap();
  return v;
}

test("간격·숨김은 보던 확대·이동을 유지하고, 켜고 끌 때만 화면 맞추기", () => {
  const v = view(); v.view = { x: 123, y: 45, k: 3.5 };
  v.s.layerGap = 170; v.changed("layers"); assert.deepEqual(v.view, { x: 123, y: 45, k: 3.5 });
  v.s.hiddenLayers = ["가"]; v.changed("layers"); assert.deepEqual(v.view, { x: 123, y: 45, k: 3.5 });
  v.changed("layerMode"); assert.notDeepEqual(v.view, { x: 123, y: 45, k: 3.5 });
  const form = graphForm(v.s, () => {}, { layers: v.layers });
  const kinds = []; const f2 = graphForm(G.normalizeSettings(), (k) => kinds.push(k), { layers: v.layers });
  const t = f2.all().find((c) => c.attrs["aria-label"] === "층 쌓아 보기"); t.checked = true; t.fire("change");
  const gap = f2.all().find((c) => c.attrs["aria-label"] === "층 간격"); gap.value = 200; gap.fire("input");
  assert.deepEqual(kinds, ["layerMode", "layers"]);
});

test("장면 캐시: 같은 조건이면 같은 장면, 바뀌면 새로, 노드는 복사하지 않는다", () => {
  const v = view(), a = v.layerScene();
  assert.equal(v.layerScene(), a); v.pick({ x: 1, y: 1 }); v.pick({ x: 5, y: 5 }); assert.equal(v.layerScene(), a);
  assert.equal(a.nodes[0].node, v.sim.nodes.find((n) => n.id === a.nodes[0].id)); assert.ok(!("label" in a.nodes[0]));
  v.cam = { yaw: 10, pitch: 40 }; const b = v.layerScene(); assert.notEqual(b, a);
  v.s.layerGap = 200; const c = v.layerScene(); assert.notEqual(c, b);
  v.s.hiddenLayers = ["가"]; const d = v.layerScene(); assert.notEqual(d, c);
  v.sim.nodes[0].x += 7; assert.notEqual(v.layerScene(), d);
  v.s.hiddenLayers = []; const e = v.layerScene(); v.s.hiddenLayers = [""]; assert.notEqual(v.layerScene(), e); // 빈 이름 층 숨김이 "없음"과 같게 보이면 안 된다
});

test("화면 밖 이름은 그리지 않는다", () => {
  const v = view(); v.draw(); assert.ok(v.ctx.labels.length > 0);
  v.ctx.labels.length = 0; v.view = { x: 1e6, y: 1e6, k: 1 }; v.draw(); assert.equal(v.ctx.labels.length, 0);
});

test("처음 간격: 층이 적으면 160, 많으면 줄이되 막대 최소 40, 사용자가 정한 간격은 따른다", () => {
  assert.deepEqual([1, 2, 7, 11, 20, 100, 300].map(G.autoLayerGap), [160, 160, 160, 100, 50, 40, 40]);
  const v = bigView(30); assert.equal(v.s.layerGap, G.autoLayerGap(30));
  v.s.layerGapSet = true; v.s.layerGap = 120; v.applyAutoGap(); assert.equal(v.s.layerGap, 120);
  assert.equal(G.normalizeSettings({ layerGapSet: 1 }).layerGapSet, true);
});

test("층 많아도 맞춘 화면에 들어오고 20개까지는 글자가 보인다", () => {
  for (const F of [5, 20, 60, 300]) {
    const v = bigView(F); v.fit(); const sc = v.layerScene();
    const pts = [...sc.nodes, ...sc.planes.flatMap((p) => p.corners)];
    const ys = pts.map((p) => p.y * v.view.k + v.view.y), xs = pts.map((p) => p.x * v.view.k + v.view.x);
    assert.ok(Math.min(...ys) >= -1 && Math.max(...ys) <= 801 && Math.min(...xs) >= -1 && Math.max(...xs) <= 1001, `폴더 ${F} 범위 ${Math.min(...ys)}..${Math.max(...ys)}`);
    if (F <= 20) assert.ok(G.labelAlpha(v.view.k, v.s.textFade) > 0, `폴더 ${F} k=${v.view.k}`);
  }
});

test("Shift+빈 곳 클릭은 층 보기에서도 고정을 풀고, 오른쪽 빈 곳 클릭은 안 푼다", () => {
  const v = view(); v.bind(); v.focus = v.sim.nodes[0].id;
  v.canvas.fire("pointerdown", { button: 2, clientX: 9999, clientY: 9999 }); v.canvas.fire("pointerup", { button: 2 }); assert.ok(v.focus);
  v.canvas.fire("pointerdown", { shiftKey: true, clientX: 9999, clientY: 9999 }); v.canvas.fire("pointerup"); assert.equal(v.focus, null);
});

test("2D 는 기준과 같다: 어느 단추든 노드 열기·가운데 끌기 이동, 기본 메뉴 통과; 층 보기는 가운데 단추 무시", () => {
  const v = view(); v.s.layers3d = false; v.view = { x: 0, y: 0, k: 1 }; v.bind(); const n = v.sim.nodes[0];
  for (const button of [1, 2]) { v.opened = false; v.canvas.fire("pointerdown", { button, clientX: n.x, clientY: n.y }); v.canvas.fire("pointerup", { button }); assert.ok(v.opened, "button " + button); }
  v.canvas.fire("pointerdown", { button: 1, clientX: 9999, clientY: 9999 }); v.canvas.fire("pointermove", { clientX: 10029, clientY: 9999 }); v.canvas.fire("pointerup");
  assert.equal(v.view.x, 30);
  let prevented = false; v.canvas.fire("contextmenu", { preventDefault: () => { prevented = true; } }); assert.ok(!prevented);
  v.s.layers3d = true; v.canvas.fire("pointerdown", { button: 1 }); assert.equal(v.drag, null);
});

test("눈 단추 title, 숫자 칸 aria-label", () => {
  const form = graphForm(G.normalizeSettings({ layers3d: true }), () => {}, { layers: G.buildLayers(nodes) });
  const eyes = form.all().filter((c) => c.tag === "button" && /층 (숨기기|보이기)/.test(c.attrs["aria-label"] || ""));
  assert.equal(eyes.length, 5); assert.ok(eyes.every((b) => b.attrs.title === b.attrs["aria-label"]));
  const num = form.all().filter((c) => c.tag === "span" && c.className === "gp-count" && c.attrs["aria-label"]);
  assert.equal(num.length, 5);
});

await run();
