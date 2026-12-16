// 셀렉터 도식 영역 시험(P2-L2 → R-sel3d): 장면 고르기(순수 함수), 값 넣기, 처음 펼칠 때만 불러오기, 접기·갈아 끼우기, 읽기 실패·장면 없음, 늦은 읽기. 가짜 DOM + 진짜 scene/core.js + 진짜 그리는 틀(selector_iso.js).
// 진짜 브라우저 그림은 selector_iso.test.js 의 모양 검사와 캡처로 본다. 실행: node --test crates/pad-app/tests/selector3d.test.js
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");
const sel3d = require(path.join(__dirname, "../web/regions/selector3d.js"));

// ---- 장면 고르기 ----
const A = "scene/tools/t/a.json", B = "scene/tools/t/b.json", C = "scene/tools/t/c.json", D = "scene/tools/t/d.json";
const pick = (scene, inputs, extra = {}) => sel3d.pickScenePath({ id: "t", scene, ...extra }, inputs);

test("고르기: 장면 없는 도구는 null, 기본은 scene.path", () => {
  assert.equal(sel3d.pickScenePath({ id: "t" }, {}), null);
  assert.equal(sel3d.pickScenePath(null, {}), null);
  assert.equal(pick({ path: A }, {}), A);
  assert.equal(sel3d.hasScene({ scene: { path: A } }), true);
  assert.equal(sel3d.hasScene({ id: "x", scene: null }), false);
});

test("고르기: path_by — 입력값이 맞으면 그 경로, 안 맞으면 scene.path(by_input 은 보지 않는다)", () => {
  const scene = { path: A, path_by: { kind: { "1": B, "2": C } }, by_input: { key: "kind", paths: { "1": D } } };
  assert.equal(pick(scene, { kind: 1 }), B);
  assert.equal(pick(scene, { kind: "2" }), C);
  assert.equal(pick(scene, { kind: 9 }), A);
});

test("고르기: by_input 객체 {key, paths}", () => {
  const scene = { path: A, by_input: { key: "posture", paths: { floor: B, wall: C } } };
  assert.equal(pick(scene, { posture: "wall" }), C);
  assert.equal(pick(scene, { posture: "ceiling" }), A);
  assert.equal(pick(scene, {}), A);
});

test("고르기: by_input 배열 — 고르기 칸 옵션의 scene, 칸 순서대로 첫 번째, 값은 글자·참거짓·null 도", () => {
  const tool = {
    inputs: [{ key: "kind", options: [{ value: "a", scene: B }, { value: "b", scene: C }] }, { key: "flag", options: [{ value: true, scene: D }, { value: null }] }],
    scene: { path: A, by_input: ["kind", "flag"] },
  };
  assert.equal(sel3d.pickScenePath(tool, { kind: "b" }), C);
  assert.equal(sel3d.pickScenePath(tool, { kind: "zzz", flag: true }), D, "첫 칸에 없으면 다음 칸");
  assert.equal(sel3d.pickScenePath(tool, { kind: "zzz", flag: null }), A, "옵션에 scene 이 없으면 기본");
  assert.equal(sel3d.pickScenePath(tool, {}), A);
});

test("고르기: by_input 배열 안 형번별 {model: {앞부분: 경로}} — 가장 긴 앞부분", () => {
  const scene = { path: A, by_input: [{ model: { LR: B, LRA: C } }] };
  assert.equal(pick(scene, { model: "LRA1547Z" }), C);
  assert.equal(pick(scene, { model: "LR1547Z" }), B);
  assert.equal(pick(scene, { model: "XX" }), A);
});

test("고르기: model_to_scene — 형번이 정확히 맞을 때만(그 밖은 기본 path), by_input 이 먼저", () => {
  const scene = { path: A, model_to_scene: { M1: B, M2: C } };
  assert.equal(pick(scene, { model: "M2" }), C);
  assert.equal(pick(scene, { model: "M3" }), A);
  assert.equal(pick(scene, {}), A);
  assert.equal(pick({ ...scene, by_input: { key: "k", paths: { x: D } } }, { k: "x", model: "M1" }), D);
});

// ---- 값 넣기 ----
const keys = () => ({ keys: { L: { value: 1, min: 0, max: 100 }, W: { value: 2, min: 1, max: 5 }, Z: { value: 3 } }, derived: [] });

test("값 넣기: bind scene 숫자만, 칸 범위 밖·유한하지 않은 값은 안 넣는다", () => {
  const tool = { inputs: [{ key: "L", kind: "number", bind: "scene", min: 10, max: 50 }, { key: "W", kind: "number", bind: "scene" }, { key: "P", kind: "number" }, { key: "Z", kind: "number", bind: "scene", min: 0, max: 9 }] };
  const sc = keys();
  const done = sel3d.applyInputs(tool, { L: 20, W: NaN, P: 7, Z: 99 }, sc);
  assert.deepEqual(done, { L: 20 });
  assert.equal(sc.keys.L.value, 20);
  assert.equal(sc.keys.L.min, 10, "칸에 범위가 있으면 장면 범위를 칸에 맞춘다");
  assert.equal(sc.keys.W.value, 2);
  assert.equal(sc.keys.Z.value, 3, "칸 범위 밖 값은 도식에 넣지 않는다");
});

test("값 넣기: preserve_scene_limits 칸은 장면 범위 안의 값만, 장면 min/max 는 그대로", () => {
  const tool = { inputs: [{ key: "W", kind: "number", bind: "scene", preserve_scene_limits: true, min: 0, max: 1000 }] };
  const sc = keys();
  assert.deepEqual(sel3d.applyInputs(tool, { W: 4 }, sc), { W: 4 });
  assert.deepEqual(sel3d.applyInputs(tool, { W: 50 }, sc), {});
  assert.deepEqual([sc.keys.W.value, sc.keys.W.min, sc.keys.W.max], [4, 1, 5]);
});
// ---- 가짜 DOM ----
class FakeEl {
  constructor(tag) {
    Object.assign(this, { tag, className: "", children: [], attrs: {}, hidden: false, textContent: "", innerHTML: "", parent: null, listeners: {} });
  }
  append(...kids) { for (const k of kids) { k.parent = this; this.children.push(k); } }
  remove() {
    if (this.parent) this.parent.children = this.parent.children.filter((c) => c !== this);
    this.parent = null;
  }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  getAttribute(k) { return this.attrs[k]; }
  removeAttribute(k) { delete this.attrs[k]; }
  addEventListener(t, f) { this.listeners[t] = f; }
  click() { return this.listeners.click(); }
}
require("./common/readonly_guard.cjs").guardReadonly(FakeEl);
const fakeDoc = () => ({ head: new FakeEl("head"), createElement: (t) => new FakeEl(t) });
const flat = (e, out = []) => (out.push(e), e.children.forEach((c) => flat(c, out)), out);
const find = (e, tag) => flat(e).filter((x) => x.tag === tag);
const settle = () => new Promise((r) => setImmediate(r));
const corner = (h, name) => flat(h.panel).find((x) => x.attrs && x.attrs["data-corner"] === name);
const figures = (h) => find(h.panel, "figure");

let corePromise;
const loadCore = () => (corePromise ||= import(require("node:url").pathToFileURL(path.join(__dirname, "../web/scene/core.js")).href));

const TOOL = {
  id: "t",
  inputs: [{ key: "L", kind: "number", bind: "scene" }, { key: "kind", kind: "segmented", options: [{ value: "a", scene: B }] }],
  scene: { path: A, by_input: ["kind"] },
};
const sceneText = (name) => JSON.stringify({ schema: "mdscene/1", title: name, keys: { L: { value: 1, min: 0, max: 100 } } });

function setup(over = {}) {
  const doc = fakeDoc(), host = new FakeEl("div"), reads = [], loads = [];
  const h = sel3d.create({
    document: doc, host, tool: over.tool || TOOL, inputs: over.inputs || { L: 10, kind: "x" },
    readScene: over.readScene || (async (tool, p) => (reads.push([tool, p]), sceneText(p))),
    load: over.load || (async () => (loads.push(1), loadCore())),
    rasterize: over.rasterize,
  });
  return { doc, host, h, reads, loads };
}

test("영역: 만들 때는 엔진도 장면도 부르지 않고 단추만(접힘), 장면 없는 도구는 단추가 숨는다", () => {
  const { h, reads, loads } = setup();
  assert.equal(h.state, "closed");
  assert.equal(h.button.hidden, false);
  assert.equal(h.button.textContent, "도식");
  assert.equal(h.button.attrs["aria-expanded"], "false");
  assert.deepEqual([reads.length, loads.length], [0, 0]);
  assert.equal(setup({ tool: { id: "n", inputs: [] } }).h.button.hidden, true);
});

test("영역: 단추로 펼치면 (도구, 경로)로 읽고 값을 넣어 등각 카드(figure)를 붙인다, 다시 누르면 접힌다", async () => {
  const { h, reads, loads } = setup();
  const p = h.button.click();
  assert.equal(h.state, "loading");
  await p; await settle();
  assert.equal(h.state, "live");
  assert.deepEqual(reads, [["t", A]]);
  assert.equal(loads.length, 1);
  assert.equal(figures(h).length, 1);
  assert.equal(corner(h, "readout").textContent, "10", "bind scene 입력값이 실시간 값 칸에 나온다");
  assert.equal(h.button.attrs["aria-expanded"], "true");
  assert.equal(h.panel.hidden, false);
  h.button.click();
  assert.equal(h.state, "closed");
  assert.equal(h.panel.hidden, true);
  assert.equal(figures(h).length, 0);
});

test("영역: update — 같은 장면이면 값만 바뀌고(읽지 않음), 고르기가 바뀌면 새 장면을 읽어 카드를 갈아 끼움", async () => {
  const { h, reads } = setup();
  await h.expand(); await settle();
  const fig = figures(h)[0];
  await h.update({ L: 33, kind: "x" });
  assert.equal(corner(h, "readout").textContent, "33");
  assert.equal(reads.length, 1);
  assert.equal(figures(h)[0], fig, "같은 카드");
  await h.update({ L: 33, kind: "a" });
  assert.deepEqual(reads.at(-1), ["t", B]);
  assert.equal(figures(h).length, 1);
  assert.notEqual(figures(h)[0], fig, "다른 장면은 새 카드");
  assert.equal(corner(h, "title").textContent, B);
});

test("영역: 접힌 동안의 update 는 읽지 않고, 다시 펼칠 때 그 값으로", async () => {
  const { h, reads } = setup();
  await h.update({ L: 77, kind: "a" });
  assert.equal(reads.length, 0);
  await h.expand(); await settle();
  assert.deepEqual(reads, [["t", B]]);
  assert.equal(corner(h, "readout").textContent, "77");
});

test("snapshot: 접힌 것은 null, 펼친 도식은 만들어 둔 PNG(브라우저 밖에서는 못 만들어 null)", async () => {
  const { h } = setup();
  assert.equal(h.snapshot(), null);
  assert.equal(h.expanded, false);
  await h.expand(); await settle();
  assert.equal(h.expanded, true, "expanded 는 상태를 따라간다(만들 때 값으로 굳지 않는다)");
  assert.equal(h.snapshot(), null);
  h.destroy();
});

test("인쇄 길: 미리 만든 그림이 없어도 snapshotNow 가 그 자리에서 PNG 를 만들어 준다(접힌 것은 null)", async () => {
  const png = "data:image/png;base64,BBB";
  const { h } = setup({ rasterize: async () => png });
  assert.equal(await h.snapshotNow(), null, "접힘");
  await h.expand();
  assert.equal(await h.snapshotNow(), png, "펼치자마자(120 ms 미리 만들기 전)에도");
  assert.equal(h.snapshot(), png, "만든 그림은 snapshot 에도 남는다");
  h.destroy();
});

test("카드: 그림을 다 그린 뒤 만든 PNG 를 snapshot 이 돌려준다(rasterize 를 끼워 넣어 확인)", async () => {
  const core = await loadCore(), iso = require(path.join(__dirname, "../web/regions/selector_iso.js"));
  const doc = fakeDoc();
  const m = iso.mount(doc, core, JSON.parse(sceneText("x")), { rasterize: async () => "data:image/png;base64,AAA" });
  assert.equal(m.png(), null, "처음엔 아직");
  await new Promise((r) => setTimeout(r, 200));
  assert.equal(m.png(), "data:image/png;base64,AAA");
  m.destroy();
});

test("실패: 읽기 실패·파일 없음·엔진 불러오기 실패는 한 줄 안내(오류로 막지 않음), 다시 누르면 재시도", async () => {
  let n = 0;
  const { h } = setup({ readScene: async () => { if (++n === 1) throw new Error("boom"); return null; } });
  await h.expand(); await settle();
  assert.equal(h.state, "error");
  assert.equal(h.panel.children[0].textContent, "도식을 불러오지 못했어요.");
  await h.button.click(); await settle();
  assert.equal(h.state, "error");
  assert.equal(h.panel.children[0].textContent, "이 계산 항목의 도식 파일이 없어요.");
  const bad = setup({ load: async () => { throw new Error("import"); } }).h;
  await bad.expand(); await settle();
  assert.equal(bad.state, "error");
});

test("늦게 온 앞 요청은 버린다: 접었다가 읽기가 끝나도 펼쳐지지 않는다", async () => {
  let release;
  const { h } = setup({ readScene: () => new Promise((r) => { release = () => r(sceneText("late")); }) });
  const p = h.expand();
  h.collapse();
  release();
  await p; await settle();
  assert.equal(h.state, "closed");
  assert.equal(figures(h).length, 0);
});

test("정리: 접기·destroy 는 카드를 떼고 움직임·듣개를 놓는다(destroy 뒤 남는 카드 없음)", async () => {
  for (const how of ["collapse", "destroy"]) {
    const { h, host } = setup();
    await h.expand(); await settle();
    assert.equal(figures(h).length, 1);
    h[how]();
    assert.equal(figures(h).length, 0, how);
    if (how === "destroy") assert.equal(host.children.length, 0);
  }
});

// ---- 늦은 읽기 ----
function gated() {
  const waiting = {}, reads = [];
  const readScene = (tool, p) => new Promise((res) => { reads.push(p); (waiting[p] ||= []).push(() => res(sceneText(p))); });
  const release = (p) => { for (const f of waiting[p] || []) f(); waiting[p] = []; };
  return { readScene, release, reads };
}
const TOOL2 = { id: "t", inputs: [{ key: "kind", kind: "segmented", options: [{ value: "a", scene: A }, { value: "b", scene: B }] }], scene: { path: A, by_input: ["kind"] } };
const nameOf = (h) => corner(h, "title").textContent;

test("늦은 읽기 A: 처음 펼쳐 읽는 동안 입력이 바뀌면 지금 입력의 장면이 붙는다", async () => {
  const g = gated();
  const { h } = setup({ tool: TOOL2, inputs: { kind: "a" }, readScene: g.readScene });
  const p = h.expand();
  await settle();
  const q = h.update({ kind: "b" });
  await settle();
  g.release(A); g.release(B);
  await Promise.all([p, q]); await settle();
  assert.equal(h.state, "live");
  assert.equal(h.path, B);
  assert.equal(nameOf(h), B);
});

test("늦은 읽기 B: live A 에서 B 읽기를 걸었다가 A 로 돌아오면 늦게 끝난 B 는 버린다", async () => {
  const g = gated();
  const { h } = setup({ tool: TOOL2, inputs: { kind: "a" }, readScene: g.readScene });
  const p = h.expand();
  await settle(); g.release(A); await p; await settle();
  assert.equal(nameOf(h), A);
  const q = h.update({ kind: "b" });
  await settle();
  await h.update({ kind: "a" });
  g.release(B); await q; await settle();
  assert.equal(h.path, A);
  assert.equal(nameOf(h), A);
});

test("늦은 읽기 D: destroy 도 진행 중 읽기를 무효로", async () => {
  const g = gated();
  const { h } = setup({ readScene: g.readScene });
  const p = h.expand();
  await settle();
  h.destroy();
  g.release(A); g.release(B); await p; await settle();
  assert.equal(h.state, "closed");
});

// ---- 결함 6·7 ----
test("값 넣기: preserve_scene_limits 칸은 장면 범위와 칸 min/max 를 함께 본다", () => {
  const tool = { inputs: [{ key: "L", kind: "number", bind: "scene", min: 10, max: 50, preserve_scene_limits: true }] };
  const sc = { keys: { L: { value: 20, min: 0, max: 100 } } };
  assert.deepEqual(sel3d.applyInputs(tool, { L: 5 }, sc), {}, "칸 하한 밖");
  assert.deepEqual(sel3d.applyInputs(tool, { L: 70 }, sc), {}, "칸 상한 밖");
  assert.deepEqual(sel3d.applyInputs(tool, { L: 30 }, sc), { L: 30 });
  assert.deepEqual([sc.keys.L.value, sc.keys.L.min, sc.keys.L.max], [30, 0, 100]);
});

test("장면 유무: 옵션 scene 에만 경로가 있는 정의도 있다고 본다(pickScenePath 와 같은 규칙)", () => {
  const tool = { scene: { by_input: ["kind"] }, inputs: [{ key: "kind", options: [{ value: "a", scene: A }] }] };
  assert.equal(sel3d.pickScenePath(tool, { kind: "a" }), A);
  assert.equal(sel3d.hasScene(tool), true);
  assert.equal(setup({ tool }).h.button.hidden, false);
  assert.equal(sel3d.hasScene({ scene: { by_input: ["kind"] }, inputs: [{ key: "kind", options: [{ value: "a" }] }] }), false);
  assert.equal(sel3d.hasScene({ scene: {}, inputs: [] }), false);
});

test("장면 유무: by_input 에 연결 안 된 옵션 scene 은 pickScenePath 가 못 고르므로 없다고 본다", () => {
  const opt = [{ key: "kind", options: [{ value: "b", scene: "scene/b.json" }] }];
  const tool = { id: "t", scene: {}, inputs: opt };
  assert.equal(sel3d.pickScenePath(tool, { kind: "b" }), null);
  assert.equal(sel3d.hasScene(tool), false);
  assert.equal(setup({ tool }).h.button.hidden, true);
  assert.equal(sel3d.hasScene({ scene: { by_input: { key: "kind", paths: {} } }, inputs: opt }), false, "객체 꼴은 옵션을 읽지 않는다");
  assert.equal(sel3d.hasScene({ scene: { by_input: ["other"] }, inputs: opt }), false, "다른 키만 연결");
});

// ---- 메커니즘북(mechbook): 장면 파일 대신 기구 도식 카드 ----
const MF = require(path.join(__dirname, "../web/regions/mechanism_figure.js"));
require(path.join(__dirname, "../web/regions/mechanism_book.js"));
const MECH = ["ball_screw", "belt", "cylindrical_cam", "four_bar", "geneva", "plate_cam", "rack_pinion", "ratchet", "scotch_yoke", "slider_crank", "toggle", "worm"];
const MECH_TOOL = { id: "mechbook", inputs: [{ key: "mech", kind: "chips" }], scene: { path: "scene/tools/mechbook/ball_screw.json", path_by: { mech: Object.fromEntries(MECH.map((k) => [k, `scene/tools/mechbook/${k}.json`])) } } };
const mechDoc = () => Object.assign(fakeDoc(), { createElementNS: (ns, t) => new FakeEl(t) });
function mechSetup(over = {}) {
  const doc = mechDoc(), host = new FakeEl("div"), reads = [], loads = [];
  const h = sel3d.create({ document: doc, host, tool: over.tool || MECH_TOOL, inputs: { mech: "ball_screw" }, readScene: async (t, p) => (reads.push(p), null), load: async () => (loads.push(1), loadCore()), rasterize: over.rasterize });
  return { h, host, reads, loads };
}
const mechCard = (h) => figures(h)[0];

test("mechbook 처음 펼침: open 이면 만들자마자 펼친 채(aria-expanded true·패널 보임), open 이 없으면 접힘", () => {
  const doc = mechDoc(), host = new FakeEl("div");
  const h = sel3d.create({ document: doc, host, tool: MECH_TOOL, inputs: { mech: "ball_screw" }, readScene: async () => null, open: true });
  assert.equal(h.button.attrs["aria-expanded"], "true");
  assert.equal(h.panel.hidden, false);
  assert.equal(figures(h).length, 1);
  assert.equal(mechSetup().h.state, "closed");
  h.destroy();
});

test("mechbook 처음 펼침: 접은 뒤 update 해도 접힘 유지, 떼었다 붙인 뒤 restore 는 사용자가 접지 않았을 때만 다시 펼침", async () => {
  const doc = mechDoc(), host = new FakeEl("div");
  const h = sel3d.create({ document: doc, host, tool: MECH_TOOL, inputs: { mech: "ball_screw" }, readScene: async () => null, open: true });
  h.collapse(); // 떼기 때문에 접힘(사용자가 접은 것이 아님)
  h.restore();
  assert.equal(h.state, "live");
  h.button.click(); // 사용자가 접음
  await h.update({ mech: "geneva", theta: 30 });
  assert.equal(h.state, "closed");
  assert.equal(h.panel.hidden, true);
  h.restore();
  assert.equal(h.state, "closed", "사용자가 접은 영역은 되살리지 않는다");
  h.destroy();
});

test("장면 있는 일반 도구는 open 을 안 주면 접힘 그대로", () => {
  assert.equal(setup().h.state, "closed");
});

test("mechbook: 기구 12개 모두 기구 도식 카드(.mf, 선 묶음 .si 아님)로 붙고 장면 파일·core 는 읽지 않는다", async () => {
  for (const kind of MECH) {
    const { h, reads, loads } = mechSetup();
    await h.update({ mech: kind });
    await h.expand();
    assert.equal(h.state, "live", kind);
    assert.equal(figures(h).length, 1, kind);
    assert.equal(mechCard(h).attrs["data-kind"], kind);
    assert.equal(mechCard(h).className, "mf");
    assert.equal(mechCard(h).attrs["data-sel"], undefined, "선 묶음 틀을 안 탄다");
    assert.deepEqual([reads.length, loads.length], [0, 0], kind);
    h.destroy();
  }
});

test("mechbook: 기구를 바꾸면 카드가 바뀌고, 같은 기구에서 다른 입력만 바뀌면 같은 카드(자세 유지)", async () => {
  const { h } = mechSetup();
  await h.expand();
  const first = mechCard(h);
  await h.update({ mech: "ball_screw", theta: 120 });
  assert.equal(mechCard(h), first, "같은 기구는 같은 카드");
  await h.update({ mech: "geneva" });
  assert.equal(figures(h).length, 1);
  assert.notEqual(mechCard(h), first);
  assert.equal(mechCard(h).attrs["data-kind"], "geneva");
  assert.equal(h.path, "scene/tools/mechbook/geneva.json");
  h.destroy();
});

test("mechbook: snapshotNow 는 가짜 rasterize 로 null 이 아니고 밝은 바탕 변수를 단 인쇄 틀로 그린다, 끝나면 틀을 떼고 snapshot 에도 남는다", async () => {
  const png = "data:image/png;base64,MMM", seen = [];
  const { h } = mechSetup({ rasterize: async (svg, w, hh) => (seen.push([svg, w, hh]), png) });
  await h.expand();
  assert.equal(await h.snapshotNow(), png);
  assert.equal(seen.length, 1);
  const [svg, w, hh] = seen[0];
  assert.equal(w, MF.W);
  assert.ok(hh > 0 && svg.innerHTML.includes("<"), "그림 내용이 들어 있다");
  const wrap = svg.parent.parent;
  assert.match(wrap.attrs.style, /--mf-paper:#fff/, "어두운 테마와 무관하게 밝은 바탕");
  assert.equal(figures({ panel: mechCard(h) }).length, 1, "인쇄 틀(figure)은 끝나면 떼어져 카드 하나만 남는다");
  assert.equal(h.snapshot(), png);
  const range = find(mechCard(h), "input")[0]; // 막대로 자세를 바꾸면 미리 만든 그림은 옛 자세라 내지 않는다(Codex pad-mechsel 1)
  range.value = "180";
  range.listeners.input();
  assert.equal(h.snapshot(), null, "자세가 바뀐 뒤 옛 PNG 를 내지 않는다");
  assert.equal(await h.snapshotNow(), png, "그 자리에서 지금 자세로 다시 만든다");
  assert.equal(h.snapshot(), png);
  h.destroy();
});

test("mechbook: padMechFigure 가 없으면 옛 길(장면 파일 읽기 + 선 묶음)로 떨어진다", async () => {
  const saved = globalThis.padMechFigure;
  delete globalThis.padMechFigure;
  try {
    const { h, reads } = mechSetup();
    const p = h.expand();
    await p; await settle();
    assert.deepEqual(reads, ["scene/tools/mechbook/ball_screw.json"]);
    assert.equal(h.state, "error", "장면 파일이 없다고 답했으니 안내");
    h.destroy();
  } finally { globalThis.padMechFigure = saved; }
});

test("mechbook: 접기·destroy 는 카드를 떼고 돌던 움직임을 놓는다(destroy 뒤 남는 노드 없음)", async () => {
  for (const how of ["collapse", "destroy"]) {
    const { h, host } = mechSetup();
    await h.expand();
    assert.equal(figures(h).length, 1);
    h[how]();
    assert.equal(figures(h).length, 0, how);
    if (how === "destroy") assert.equal(host.children.length, 0);
    assert.equal(await h.snapshotNow(), null);
  }
});

// ---- 메커니즘북 선정: θ 반영·맞는 기구 넘겨 보기 ----
const rangeOf = (h) => find(h.panel, "input").find((i) => i.className === "mf-range");
require(path.join(__dirname, "../web/regions/mechanism_gallery.js"));
const gridOf = (h) => find(h.panel, "section").find((d) => d.className.includes("mg"));
const cardsOf = (h) => (gridOf(h) ? find(gridOf(h), "button").filter((b) => b.className === "mg-card") : []);
const cardOf = (h, kind) => cardsOf(h).find((b) => b.attrs["data-kind"] === kind);
const currentOf = (h) => cardsOf(h).filter((b) => b.attrs["aria-current"] === "true").map((b) => b.attrs["data-kind"]);

test("mechbook θ: 도구의 θ 입력이 바뀌면 도식 자세가 그 각으로 가고 360 을 넘으면 접는다", async () => {
  const { h } = mechSetup();
  await h.update({ mech: "ball_screw", theta: 200 });
  await h.expand();
  assert.equal(rangeOf(h).value, "200", "펼칠 때 입력의 θ 로");
  await h.update({ mech: "ball_screw", theta: 450 });
  assert.equal(rangeOf(h).value, "90");
  h.destroy();
});

test("mechbook θ: 막대를 잡고 있는 동안에는 θ 입력이 자세를 밀어내지 않는다", async () => {
  const { h } = mechSetup();
  await h.update({ mech: "ball_screw", theta: 10 });
  await h.expand();
  const range = rangeOf(h);
  mechCard(h).listeners.pointerdown({ target: range });
  await h.update({ mech: "ball_screw", theta: 100 });
  assert.equal(range.value, "10", "잡고 있는 동안은 그대로");
  h.destroy();
});

test("mechbook 격자: 맞는 기구가 둘 이상이면 그 수만큼 카드(기구 칸은 그대로), 누르면 큰 도식이 바뀌고, 하나 이하면 격자가 없고, 기구 칸을 바꾸면 그 기구로 돌아간다", async () => {
  const { h } = mechSetup();
  await h.expand();
  assert.equal(gridOf(h), undefined, "맞는 기구 정보가 없으면 격자 없음");
  await h.update({ mech: "ball_screw" }, { matches: ["ball_screw"] });
  assert.equal(gridOf(h), undefined, "하나면 격자 없음");
  await h.update({ mech: "ball_screw" }, { matches: ["ball_screw", "worm", "belt"] });
  assert.deepEqual(cardsOf(h).map((b) => b.attrs["data-kind"]), ["ball_screw", "worm", "belt"]);
  assert.equal(find(gridOf(h), "button").filter((b) => b.className === "mg-chip").length, 0, "움직임 분류 칩 없음");
  assert.deepEqual(currentOf(h), ["ball_screw"]);
  const grid = gridOf(h);
  cardOf(h, "worm").click();
  assert.equal(mechCard(h).attrs["data-kind"], "worm");
  assert.equal(h.path, "scene/tools/mechbook/ball_screw.json", "기구 칸(입력)은 그대로");
  assert.equal(figures(h).length, 1);
  assert.equal(gridOf(h), grid, "목록이 같으면 격자를 다시 만들지 않는다");
  assert.deepEqual(currentOf(h), ["worm"]);
  await h.update({ mech: "geneva" }, { matches: ["ball_screw", "worm", "belt"] });
  assert.equal(mechCard(h).attrs["data-kind"], "geneva");
  assert.deepEqual(currentOf(h), [], "맞는 목록 밖이면 표시 없음");
  h.collapse();
  assert.equal(gridOf(h), undefined, "닫으면 격자 없음");
  h.destroy();
});

test("mechbook 격자: 찾기 결과가 바뀌면 새 목록으로, destroy 는 격자 프레임을 놓는다", async () => {
  const { h } = mechSetup();
  await h.expand();
  await h.update({ mech: "ball_screw" }, { matches: ["ball_screw", "worm"] });
  const old = gridOf(h);
  await h.update({ mech: "ball_screw" }, { matches: ["ball_screw", "belt", "geneva"] });
  assert.notEqual(gridOf(h), old);
  assert.deepEqual(cardsOf(h).map((b) => b.attrs["data-kind"]), ["ball_screw", "belt", "geneva"]);
  h.destroy();
  assert.equal(gridOf(h), undefined);
});

test("갤러리 kinds 옵션: 준 기구만 그 순서로, 분류 칩 없이, 누르면 onPick, mark 는 aria-current, 없는 id 는 건너뛴다", () => {
  const G = globalThis.padMechGallery, picked = [];
  const g = G.mount(mechDoc(), { kinds: ["belt", "nope", "geneva"], onPick: (k) => picked.push(k) });
  assert.deepEqual(g.cards.map((c) => c.kind), ["belt", "geneva"]);
  assert.equal(g.count(), 2);
  assert.equal(flat(g.node).filter((x) => x.className === "mg-chip").length, 0);
  g.cards[1].el.click();
  assert.deepEqual(picked, ["geneva"]);
  g.mark("belt");
  assert.deepEqual(g.cards.map((c) => c.el.attrs["aria-current"]), ["true", undefined]);
  g.destroy();
  assert.ok(G.mount(mechDoc(), {}).cards.length >= 12, "kinds 없으면 전부(기존 동작)");
});

test("mechbook 목록 변화: 보던 기구가 목록에 있으면 그대로, 빠지면 첫 기구로, 목록이 비면 입력(기구 칸)의 기구로", async () => {
  const { h } = mechSetup();
  await h.expand();
  const kindOf = () => mechCard(h).attrs["data-kind"];
  await h.update({ mech: "ball_screw" }, { matches: ["ball_screw", "worm", "belt"] });
  cardOf(h, "worm").click();
  assert.equal(kindOf(), "worm");
  await h.update({ mech: "ball_screw" }, { matches: ["worm", "belt"] });
  assert.equal(kindOf(), "worm", "목록에 있으면 그대로");
  await h.update({ mech: "ball_screw" }, { matches: ["belt"] });
  assert.equal(kindOf(), "belt", "목록에서 빠지면 첫 기구");
  assert.equal(figures(h).length, 1);
  assert.equal(gridOf(h), undefined, "하나면 격자 없음");
  await h.update({ mech: "ball_screw" }, { matches: [] });
  assert.equal(kindOf(), "ball_screw", "0개면 입력의 기구");
  assert.equal(gridOf(h), undefined);
  h.destroy();
});

test("mechbook θ: 입력에서 θ 가 빠지면(칸을 비움) 도구의 기본 θ 로 돌아간다", async () => {
  const tool = { ...MECH_TOOL, defaults: { theta: 60 } };
  const { h } = mechSetup({ tool });
  await h.update({ mech: "ball_screw", theta: 120 });
  await h.expand();
  assert.equal(rangeOf(h).value, "120");
  await h.update({ mech: "ball_screw" });
  assert.equal(rangeOf(h).value, "60", "빈 칸 = 기본 θ");
  await h.update({ mech: "ball_screw", theta: 120 });
  await h.update({ mech: "ball_screw" }, { matches: ["ball_screw", "worm"] });
  cardOf(h, "worm").click();
  assert.equal(rangeOf(h).value, "60", "골라 본 기구도 기본 θ");
  h.destroy();
});
