// 그래프 영역의 새 종류 넷(W8-3 PX3a): 프레임 해독·명세·종류 고르기·3D 치우기·인쇄. 실행: node --test crates/pad-app/tests/web_plot_px3.test.js
// 프레임 바이트 배치는 Rust crates/pad-core/tests/plot_px3.rs 가 고정한 것과 같다(격자 2x3: x=[0,1,2], y=[0,1], z=[[1,2,3],[4,5,6]]).
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");
const P = require("../web/regions/plot.js");
const { PlotEl: El } = require("./common/fake_dom.cjs");

function frameBytes(kind, series, units = {}) {
  const head = new TextEncoder().encode(JSON.stringify({ kind, units: { x: "", y: "", y2: "", ...units }, axes: null, legend: null, markers: null, series: series.map((s) => ({ name: s.name ?? null, axis: "y", style: s.style ?? null, ...s.head })) }));
  const body = Math.ceil((8 + head.length) / 8) * 8, nums = series.flatMap((s) => s.body), out = new Uint8Array(body + nums.length * 8), v = new DataView(out.buffer);
  out.set([80, 76, 84, 49]); v.setUint32(4, head.length, true); out.set(head, 8);
  nums.forEach((n, i) => v.setFloat64(body + i * 8, n, true));
  return out;
}
const GRID = { head: { nx: 3, ny: 2 }, body: [0, 1, 2, 0, 1, 1, 2, 3, 4, 5, 6] };
const PTS = { head: { n3: 3 }, body: [0, 0, 0, 1, 2, 3, 2, 4, 6], style: { color: "#d55e00" } };
const POLAR = { head: { n: 3 }, body: [0, 1, Math.PI / 2, 1, Math.PI, 1] };

test("golden: 격자 프레임 해독 — z 는 y 행 x 열", () => {
  for (const kind of ["contour", "surface"]) {
    const f = P.decode(frameBytes(kind, [GRID], { z: "Pa" }));
    const { x, y, z } = f.series[0].grid;
    assert.deepEqual([[...x], [...y], z.map((r) => [...r])], [[0, 1, 2], [0, 1], [[1, 2, 3], [4, 5, 6]]]);
    assert.equal(f.units.z, "Pa");
    assert.equal(f.series[0].n, 6);
  }
});

test("golden: 3D 점 프레임 해독과 명세", () => {
  const f = P.decode(frameBytes("scatter3d", [PTS]));
  assert.deepEqual([[...f.series[0].x], [...f.series[0].y], [...f.series[0].z]], [[0, 1, 2], [0, 2, 4], [0, 3, 6]]);
  const spec = P.build(f);
  assert.equal(spec.kind, "scatter3d");
  assert.equal(spec.series[0].color, "#d55e00");
  assert.deepEqual([...spec.series[0].z], [0, 3, 6]);
});

test("golden: 곡면·등고선·극좌표 명세는 그리기 라이브러리가 받는 모양", async () => {
  const { pathToFileURL } = require("node:url");
  const web = (f) => import(pathToFileURL(path.join(__dirname, "..", "web", f)).href);
  const surf = P.build(P.decode(frameBytes("surface", [GRID])));
  assert.deepEqual([surf.kind, surf.grid.z.length], ["surface", 2]);
  const { prepare } = await web("plot3d/model.js");
  assert.equal(prepare(surf).surface.n, 2);
  const m = await web("plot/model.js");
  const con = P.build(P.decode(frameBytes("contour", [GRID], { x: "m", y: "m" })));
  assert.equal(con.kind, "contour");
  assert.equal(con.x.label, "[m]");
  assert.ok(m.prepare(con).layers.length > 0, "z 1~6 사이 수준선");
  const pol = P.build(P.decode(frameBytes("polar", [POLAR], { x: "rad" })));
  assert.deepEqual([...pol.series[0].r], [1, 1, 1]);
  assert.ok(Math.abs(pol.series[0].theta[1] - Math.PI / 2) < 1e-15);
  assert.equal(m.prepare(pol).polar.R > 0, true);
});

test("regression: xy 프레임은 z 칸 없이 그대로 읽힌다", () => {
  const f = P.decode(frameBytes("xy", [{ head: { n: 2 }, body: [0, 0, 1, 2] }]));
  assert.deepEqual([[...f.series[0].xy], f.units.z, f.kind], [[0, 0, 1, 2], "", "xy"]);
  assert.equal(P.build(f).series[0].kind, "line");
});

test("edge: 잘린 격자·점 프레임은 오류, 빈 3D 프레임은 빈 명세", () => {
  const raw = frameBytes("surface", [GRID]);
  assert.throws(() => P.decode(raw.subarray(0, raw.length - 8)), /잘렸/);
  assert.throws(() => P.decode(frameBytes("scatter3d", [PTS]).subarray(0, 60)), /잘렸|머리/);
  const empty = P.build(P.decode(frameBytes("surface", [])));
  assert.equal(empty.grid, undefined);
  assert.deepEqual(P.build(P.decode(frameBytes("contour", []))).series, []);
});

test("edge: check — 새 종류는 받고 z 는 있으면 식이어야 한다", () => {
  for (const kind of ["polar", "contour", "surface", "scatter3d"]) assert.doesNotThrow(() => P.check({ kind, traces: [{ x: "v", y: "w", z: "g" }] }));
  assert.doesNotThrow(() => P.check({ kind: "surface", traces: [{ x: "v", y: "w" }] })); // z 가 빠진 것은 Rust 평가 오류로 알려 준다
  assert.throws(() => P.check({ traces: [{ x: "v", y: "w", z: " " }] }), /traces\[0\]\.z/);
  assert.throws(() => P.check({ kind: "helix" }), /종류/);
});

test("golden: 인쇄 — 극좌표·등고선은 SVG, 3D 는 그림 한 장 또는 안내 한 줄", async () => {
  const pol = await P.printSvg(P.decode(frameBytes("polar", [POLAR], { x: "rad" })));
  assert.match(pol, /^<svg /);
  assert.match(pol, /<path d="M/);
  assert.doesNotMatch(pol, /class="marker"/);
  const con = await P.printSvg(P.decode(frameBytes("contour", [GRID])));
  assert.match(con, /<path/);
  await assert.rejects(() => P.printSvg(P.decode(frameBytes("surface", [GRID]))), /3D/);
  const doc = fakeDoc();
  const none = P.def.print(doc, { id: "p", spec: { kind: "surface" } });
  assert.equal(none.textContent, "3D 그래프는 인쇄에 안 나옵니다");
  const img = P.def.print(doc, { id: "p", spec: { kind: "scatter3d" }, plotImage: "data:image/png;base64,AAAA" });
  assert.equal(img.children[0].src, "data:image/png;base64,AAAA");
  assert.equal(P.def.print(doc, { id: "p", spec: { kind: "polar" }, plotSvg: "<svg/>" }).innerHTML, "<svg/>");
});

// ---- 화면 연결(가짜 DOM) ----
function fakeDoc() { const d = { body: null, createElement: (t) => new El(t, d) }; return d; }
function setup(spec, { edit, frame } = {}) {
  const doc = fakeDoc(), edits = [];
  const row = { body: new El("div", doc), view: { id: "g1", spec }, bin: async () => frame ?? frameBytes("xy", []), edit: async (op) => { edits.push(op); return edit ? edit(op) : true; } };
  P.def.draw(row);
  const kind = row.body.children.find((c) => c.tag === "select");
  return { row, kind, edits, doc };
}
const tick = () => new Promise((r) => setTimeout(r, 5));

test("golden: 종류 <select> — 라벨·아홉 종류·바꾸면 op 한 번, z 칸이 종류에 맞게 보인다", async () => {
  const { row, kind, edits } = setup({ kind: "xy", traces: [{ x: "v", y: "w", name: "a" }] });
  assert.equal(kind.attrs["aria-label"], "그래프 종류");
  assert.deepEqual(kind.children.map((o) => o.value), ["xy", "scatter", "polar", "contour", "surface", "scatter3d", "bar", "histogram", "box"]);
  const rows = row.body.children.find((c) => c.className === "traces");
  const inputs = (r) => r.querySelectorAll("input"), z = () => inputs(rows).filter((i) => i.dataset.key === "z");
  assert.equal(z()[0].hidden, true, "xy 에서는 z 칸이 숨음");
  kind.value = "surface"; kind.onchange(); await tick();
  assert.equal(edits.length, 1);
  assert.deepEqual(edits[0], { op: "kind", kind: "plot", region: "g1", spec: { kind: "surface", traces: [{ x: "v", y: "w", name: "a" }] } });
  assert.equal(z()[0].hidden, false, "surface 에서는 z 칸이 보임");
  const reset = row.body.children.find((c) => c.textContent === "보기 되돌리기");
  assert.equal(reset.hidden, true, "3D 에서는 보기 되돌리기 숨김");
});

test("regression: 저장이 안 되면 종류 선택이 원래대로 돌아가고 오류 글이 보인다", async () => {
  const { row, kind } = setup({ kind: "polar", traces: [{ x: "t", y: "t" }] }, { edit: () => false });
  assert.equal(kind.value, "polar");
  kind.value = "contour"; kind.onchange(); await tick();
  assert.equal(kind.value, "polar");
  assert.match(row.body.children[2].textContent, /저장하지 못/);
});

test("edge: z 식을 지우면 저장에서 빠지고 x·y 는 그대로", async () => {
  const { row, edits } = setup({ kind: "surface", traces: [{ x: "v", y: "w", z: "g" }] });
  const rows = row.body.children.find((c) => c.className === "traces");
  const zi = rows.querySelectorAll("input").find((i) => i.dataset.key === "z");
  assert.equal(zi.value, "g");
  zi.value = "";
  row.body.children.find((c) => c.textContent === "그래프 적용").onclick(); await tick();
  assert.deepEqual(edits[0].spec.traces, [{ x: "v", y: "w" }]);
});

test("golden: 3D 종류는 view.js 로 그리고 종류가 바뀌거나 영역이 떼어지면 치운다", async () => {
  const calls = [];
  P.use3d(async () => ({ create: (host, spec) => { calls.push(["create", spec.kind]); return { update: (s) => calls.push(["update", s.kind]), dispose: () => calls.push(["dispose"]), canvas: {} }; } }));
  try {
    const { row } = setup({ kind: "surface", traces: [{ x: "v", y: "w", z: "g" }] }, { frame: frameBytes("surface", [GRID], { z: "Pa" }) });
    await tick();
    assert.deepEqual(calls, [["create", "surface"]]);
    const readout = row.body.children[1];
    assert.equal(readout.textContent, "z [Pa]");
    row.view.spec = { kind: "surface", traces: [] };
    P.def.update(row); await tick();
    assert.deepEqual(calls.at(-1), ["update", "surface"]);
    row.bin = async () => frameBytes("polar", [POLAR], { x: "rad" });
    row.view.spec = { kind: "polar", traces: [] };
    P.def.update(row); await tick();
    assert.deepEqual(calls.at(-1), ["dispose"], "2D 종류로 바뀌면 3D 그림을 치운다");
  } finally { P.use3d(() => import("../web/plot3d/view.js")); }
});

test("edge: 3D 를 못 그리면(WebGL 없음) 상태 글에 이유가 나온다", async () => {
  P.use3d(async () => ({ create: () => { throw Error("WebGL 을 쓸 수 없습니다"); } }));
  try {
    const { row } = setup({ kind: "scatter3d", traces: [] }, { frame: frameBytes("scatter3d", [PTS]) });
    await tick();
    assert.match(row.body.children[2].textContent, /3D 그래프를 그리지 못했습니다: WebGL/);
  } finally { P.use3d(() => import("../web/plot3d/view.js")); }
});
