// 그래프 영역의 통계 종류 셋(W8-3 PX3b): 프레임 해독→윤곽선 점열·명세·그리기 구간·종류 고르기. 실행: node --test crates/pad-app/tests/web_plot_px3b.test.js
// 프레임 배치는 Rust crates/pad-core/tests/plot_px3b.rs 와 같다(히스토그램 h8: 경계 0·1.75·3.5·5.25·7, 개수 2·2·2·2 / 상자 o9: 수염 1·8, Q1 3, 중앙값 5, Q3 7, 이상점 100).
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");
const { pathToFileURL } = require("node:url");
const P = require("../web/regions/plot.js");
const { PlotEl: El } = require("./common/fake_dom.cjs");

function frameBytes(kind, series, units = {}) {
  const head = new TextEncoder().encode(JSON.stringify({ kind, units: { x: "", y: "", y2: "", ...units }, axes: null, legend: null, markers: null, series: series.map((s) => ({ name: s.name ?? null, axis: "y", style: s.style ?? null, ...s.head })) }));
  const body = Math.ceil((8 + head.length) / 8) * 8, nums = series.flatMap((s) => s.body), out = new Uint8Array(body + nums.length * 8), v = new DataView(out.buffer);
  out.set([80, 76, 84, 49]); v.setUint32(4, head.length, true); out.set(head, 8);
  nums.forEach((n, i) => v.setFloat64(body + i * 8, n, true));
  return out;
}
const HIST = { head: { bins: 4 }, body: [0, 1.75, 3.5, 5.25, 7, 2, 2, 2, 2] };
const BOX = (out, name = "a") => ({ head: { out: out.length }, body: [1, 3, 5, 7, 8, ...out], name });
const web = (f) => import(pathToFileURL(path.join(__dirname, "..", "web", f)).href);
const pairs = (xy) => Array.from({ length: xy.length / 2 }, (_, i) => [xy[2 * i], xy[2 * i + 1]]);

test("golden: 히스토그램 해독 — 계단 윤곽 (e0,0)(e0,c0)(e1,c0)…(eN,0), x 단위·개수 라벨", () => {
  const f = P.decode(frameBytes("histogram", [HIST], { x: "m" }));
  assert.deepEqual(pairs(f.series[0].xy), [[0, 0], [0, 2], [1.75, 2], [1.75, 2], [3.5, 2], [3.5, 2], [5.25, 2], [5.25, 2], [7, 2], [7, 0]]);
  const spec = P.build(f);
  assert.deepEqual([spec.x.label, spec.y.label, spec.series[0].kind], ["[m]", "개수", "line"]);
});

test("golden: 상자 해독 — 상자·중앙값·수염·끝줄·이상점이 NaN 으로 끊긴 선분", async () => {
  const f = P.decode(frameBytes("box", [BOX([100]), BOX([], "b")], { y: "Pa" }));
  assert.deepEqual(pairs(f.series[0].xy).slice(0, 5), [[0.7, 3], [1.3, 3], [1.3, 7], [0.7, 7], [0.7, 3]], "첫 상자는 가운데 1, 반폭 0.3");
  assert.ok(pairs(f.series[1].xy).every(([x]) => Number.isNaN(x) || (x >= 1.7 && x <= 2.3)), "둘째 상자는 가운데 2");
  assert.deepEqual(pairs(f.series[0].xy).filter(([x]) => !Number.isNaN(x)).slice(-2), [[0.85, 100], [1.15, 100]], "이상점은 짧은 가로선");
  const m = await web("plot/model.js");
  const model = m.prepare(P.build(f));
  assert.deepEqual(model.layers.map((l) => l.segments.length), [7, 6], "선분: 상자·중앙값·아래수염·끝줄·위수염·끝줄(+이상점)");
  assert.equal(P.build(f).y.label, "[Pa]");
});

test("golden: 막대 해독 — 이웃 간격의 0.8 폭 사각형, 바닥 0, 음수·NaN", () => {
  const f = P.decode(frameBytes("bar", [{ head: { n: 3 }, body: [1, 5, 2, -3, 3, NaN] }]));
  const p = pairs(f.series[0].xy);
  assert.deepEqual(p.slice(0, 5), [[0.6, 0], [0.6, 5], [1.4, 5], [1.4, 0], [0.6, 0]]);
  assert.deepEqual(p[6], [1.6, 0]);
  assert.equal(p.filter(([x]) => !Number.isNaN(x)).length, 10, "NaN 쌍은 막대를 건너뛴다");
  const one = P.decode(frameBytes("bar", [{ head: { n: 1 }, body: [4, 2] }]));
  assert.deepEqual(pairs(one.series[0].xy)[0], [3.6, 0], "막대 하나면 폭 0.8");
  assert.deepEqual(P.extent(f, "y"), [-3, 5]);
});

test("edge: 빈·구간 하나·잘린 프레임", () => {
  assert.deepEqual(P.build(P.decode(frameBytes("histogram", []))).series, []);
  const one = P.decode(frameBytes("histogram", [{ head: { bins: 1 }, body: [2.5, 3.5, 3] }]));
  assert.deepEqual(pairs(one.series[0].xy), [[2.5, 0], [2.5, 3], [3.5, 3], [3.5, 0]]);
  const raw = frameBytes("box", [BOX([100])]);
  assert.throws(() => P.decode(raw.subarray(0, raw.length - 8)), /잘렸/);
});

test("edge: check — 통계 종류는 받고 x 는 histogram·box 에서만 생략", () => {
  for (const kind of ["bar", "histogram", "box"]) assert.doesNotThrow(() => P.check({ kind, traces: [{ x: "v", y: "w" }] }));
  assert.doesNotThrow(() => P.check({ kind: "histogram", traces: [{ y: "w" }] }));
  assert.doesNotThrow(() => P.check({ kind: "box", traces: [{ y: "w" }] }));
  assert.throws(() => P.check({ kind: "bar", traces: [{ y: "w" }] }), /traces\[0\]\.x/);
  assert.throws(() => P.check({ traces: [{ y: "w" }] }), /traces\[0\]\.x/);
  assert.throws(() => P.check({ kind: "histogram", traces: [{ x: " ", y: "w" }] }), /traces\[0\]\.x/);
  assert.throws(() => P.check({ kind: "box", traces: [{ x: "1" }] }), /traces\[0\]\.y/);
});

test("golden: 인쇄 SVG — 통계 종류도 xy 와 같은 길로 나온다", async () => {
  for (const [kind, s] of [["histogram", HIST], ["box", BOX([100])]]) {
    const svg = await P.printSvg(P.decode(frameBytes(kind, [s])));
    assert.match(svg, /^<svg /);
    assert.match(svg, /<path d="M/);
  }
});

// ---- 화면 연결(가짜 DOM) ----
function setup(spec) {
  const doc = { body: null, createElement: (t) => new El(t, doc) }, edits = [];
  const row = { body: new El("div", doc), view: { id: "g1", spec }, bin: async () => frameBytes("xy", []), edit: async (op) => { edits.push(op); return true; } };
  P.def.draw(row);
  return { row, kind: row.body.children.find((c) => c.tag === "select"), edits };
}
const tick = () => new Promise((r) => setTimeout(r, 5));

test("golden: 종류 <select> 에 아홉 종류, 고르면 op 한 번, x 칸이 종류에 맞게 바뀐다", async () => {
  const { row, kind, edits } = setup({ kind: "xy", traces: [{ x: "v", y: "w", name: "a" }] });
  assert.deepEqual(kind.children.map((o) => o.value), ["xy", "scatter", "polar", "contour", "surface", "scatter3d", "bar", "histogram", "box"]);
  assert.deepEqual(kind.children.slice(6).map((o) => o.textContent), ["막대", "히스토그램", "상자 그림"]);
  const rows = row.body.children.find((c) => c.className === "traces");
  const x = () => rows.querySelectorAll("input").find((i) => i.dataset.key === "x");
  kind.value = "histogram"; kind.onchange(); await tick();
  assert.deepEqual(edits[0], { op: "kind", kind: "plot", region: "g1", spec: { kind: "histogram", traces: [{ x: "v", y: "w", name: "a" }] } });
  assert.deepEqual([x().hidden, x().attrs["aria-label"]], [false, "구간 수 식 (비우면 자동)"]);
  kind.value = "box"; kind.onchange(); await tick();
  assert.equal(x().hidden, true, "상자 그림은 x 칸을 안 쓴다");
  kind.value = "bar"; kind.onchange(); await tick();
  assert.deepEqual([x().hidden, x().attrs["aria-label"]], [false, "x 식"]);
});

test("histogram(x=\"4\") 에서 다른 모든 종류로 전환이 x 를 그대로 둔 채 저장되고, histogram→box→histogram 뒤에도 x 가 남는다", async () => {
  const kinds = ["xy", "scatter", "polar", "contour", "surface", "scatter3d", "bar", "box"];
  for (const k of kinds) {
    const a = setup({ kind: "histogram", traces: [{ x: "4", y: "w" }] });
    a.kind.value = k; a.kind.onchange(); await tick();
    assert.deepEqual(a.edits.map((e) => e.spec), [{ kind: k, traces: [{ x: "4", y: "w" }] }], k);
  }
  const b = setup({ kind: "box", traces: [{ x: "4", y: "w" }] });
  b.kind.value = "histogram"; b.kind.onchange(); await tick();
  assert.equal(b.edits[0].spec.traces[0].x, "4");
});
