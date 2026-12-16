// web/regions/plot.js 안에 있던 시험을 옮긴 것(슬롭 정리 1). 실행: node --test crates/pad-app/tests/region_plot_self.test.js
const _path = require("node:path");
const mod = require("../web/regions/plot.js");
const test = require("node:test"), assert = require("node:assert/strict");
const P = mod;

// Rust encode 와 같은 모양으로 프레임을 만든다(시험용).
function frameBytes({ units = {}, axes = null, markers = null, series = [] } = {}) {
  const head = new TextEncoder().encode(JSON.stringify({ kind: "xy", units: { x: "", y: "", y2: "", ...units }, axes, legend: null, markers, series: series.map((s) => ({ name: s.name ?? null, axis: s.axis ?? "y", style: s.style ?? null, n: s.xy.length / 2 })) }));
  const body = Math.ceil((8 + head.length) / 8) * 8, out = new Uint8Array(body + series.reduce((n, s) => n + s.xy.length * 8, 0)), v = new DataView(out.buffer);
  out.set([80, 76, 84, 49]); v.setUint32(4, head.length, true); out.set(head, 8);
  let at = body;
  for (const s of series) for (const n of s.xy) { v.setFloat64(at, n, true); at += 8; }
  return out;
}
const mk = (series, extra) => P.decode(frameBytes({ series, ...extra }));
const line = (name, ...p) => ({ name, xy: p.flat() });

test("decode: 머리·계열·단위, 정렬 안 된 버퍼도 읽는다, 깨진 프레임은 오류", () => {
  const f = mk([line("a", [0, 0], [1, 2])], { units: { x: "s", y: "m" } });
  assert.deepEqual([f.units.x, f.units.y, f.series[0].n, [...f.series[0].xy]], ["s", "m", 2, [0, 0, 1, 2]]);
  const raw = frameBytes({ series: [line("a", [1, 2])] }), shifted = new Uint8Array(raw.length + 3);
  shifted.set(raw, 3);
  assert.deepEqual([...P.decode(shifted.subarray(3)).series[0].xy], [1, 2]);
  assert.throws(() => P.decode(new Uint8Array(4)), /프레임/);
  assert.throws(() => P.decode(raw.subarray(0, raw.length - 8)), /잘렸/);
  assert.equal(P.decode(frameBytes()).series.length, 0); // 빈 traces
});

test("축 단위 표시: 라벨 [단위], 단위만, 라벨만, 명세에 실림", () => {
  assert.equal(P.axisLabel("시간", "s"), "시간 [s]");
  assert.equal(P.axisLabel("", "N"), "[N]");
  assert.equal(P.axisLabel("무게", ""), "무게");
  assert.equal(P.axisLabel("", ""), "");
  const spec = P.build(mk([line("a", [0, 0], [1, 1])], { units: { x: "s", y: "m" }, axes: { x: { label: "시간" } } }));
  assert.deepEqual([spec.x.label, spec.y.label], ["시간 [s]", "[m]"]);
});

test("build: 이중 Y·산점·색·사각 범위, 저장 범위가 자동 범위보다 먼저", () => {
  const f = mk([line("a", [0, 0], [10, 5]), { name: "b", axis: "y2", style: { kind: "scatter", color: "#112233" }, xy: [0, 100, 10, 200] }], { units: { y2: "Pa" }, axes: { y: { min: -1, max: 9 } } });
  const s = P.build(f);
  assert.deepEqual([s.y.min, s.y.max], [-1, 9]);
  assert.deepEqual([s.x.min, s.x.max], [-0.5, 10.5]); // 5 % 여백
  assert.equal(s.y2.label, "[Pa]");
  assert.deepEqual([s.series[1].kind, s.series[1].axis, s.series[1].color], ["scatter", "y2", "#112233"]);
});

test("빈 traces: 틀만 있는 명세·인쇄 SVG, 범위는 0..1", async () => {
  const f = P.decode(frameBytes());
  const s = P.build(f);
  assert.deepEqual([s.series.length, s.x.min, s.x.max], [0, 0, 1]);
  const svg = await P.printSvg(f);
  assert.match(svg, /^<svg /);
  assert.doesNotMatch(svg, /<path/);
});

test("NaN·Infinity: 범위·추적에서 건너뛰고 인쇄 SVG 에서 선이 끊긴다", async () => {
  const f = mk([line("a", [0, 0], [1, NaN], [2, 2], [3, 3], [4, Infinity], [5, 5])]);
  assert.deepEqual(P.extent(f, "y"), [0, 5]);
  assert.deepEqual(P.nearest(f, {}, 1.1), { series: 0, index: 2, x: 2, y: 2, axis: "y", name: "a" }); // NaN 점(x=1)은 건너뜀
  const svg = await P.printSvg(f);
  assert.equal((svg.match(/M/g) ?? []).length, 1); // 유한한 구간 [2,3] 만 선(점 하나짜리 둘은 선에서 빠짐)
  const all = P.decode(frameBytes({ series: [line("n", [NaN, NaN])] }));
  assert.equal(P.extent(all, "x"), null);
  assert.equal(P.nearest(all, {}, 0), null);
});

test("로그 축: 0 이하 값은 범위에서 빠지고, 확대는 로그 공간에서", () => {
  const f = mk([line("a", [-1, 0], [1, 5], [100, 50])], { axes: { x: { log: true } } });
  assert.deepEqual(P.extent(f, "x"), [1, 100]);
  const v = P.zoom(f, {}, { fx: 0.5, factor: 0.5 });
  const [lo, hi] = v.x, [b0, b1] = P.baseRange(f, "x");
  assert.ok(Math.abs(Math.sqrt(lo * hi) - Math.sqrt(b0 * b1)) < 1e-9); // 중심(기하평균) 유지
  assert.ok(Math.abs(Math.log10(hi / lo) - 0.5 * Math.log10(b1 / b0)) < 1e-9);
});

test("확대: 커서 고정, 되돌리기, 한계", () => {
  const f = mk([line("a", [0, 0], [10, 10])]);
  const [b0, b1] = P.baseRange(f, "x");
  const v = P.zoom(f, {}, { fx: 0, fy: 0, factor: 0.5 }); // 왼쪽 아래 고정
  assert.equal(v.x[0], b0);
  assert.ok(Math.abs(v.x[1] - (b0 + (b1 - b0) / 2)) < 1e-12);
  assert.deepEqual(P.resetView(), {});
  let z = {};
  for (let i = 0; i < 100; i++) z = P.zoom(f, z, { factor: 0.1 });
  assert.ok(Math.abs((z.x[1] - z.x[0]) - (b1 - b0) * P.MIN_SPAN) < 1e-12); // 확대 한계
  for (let i = 0; i < 100; i++) z = P.zoom(f, z, { factor: 10 });
  assert.ok(Math.abs((z.x[1] - z.x[0]) - (b1 - b0) * P.MAX_SPAN) < 1e-6); // 축소 한계
  assert.throws(() => P.zoom(f, {}, { factor: 0 }), /배율/);
  assert.throws(() => P.zoom(f, {}, { factor: NaN }), /배율/);
});

test("이동: 오른쪽으로 끌면 범위는 왼쪽으로, 아래로 끌면 위로", () => {
  const f = mk([line("a", [0, 0], [10, 10])]);
  const [a, b] = P.baseRange(f, "x"), p = P.pan(f, {}, { dx: 0.1, dy: 0.1 });
  assert.ok(Math.abs(p.x[0] - (a - 0.1 * (b - a))) < 1e-12);
  assert.ok(p.y[0] > P.baseRange(f, "y")[0]);
  assert.ok(Math.abs((p.x[1] - p.x[0]) - (b - a)) < 1e-12);
});

test("추적: x 만으로 가까운 점, 계열 사이, 단위가 붙은 읽기 글", () => {
  const f = mk([line("a", [0, 0], [1, 1], [2, 4]), { name: "b", axis: "y2", xy: [0.9, 50, 3, 60] }], { units: { x: "s", y: "m", y2: "Pa" } });
  const hit = P.nearest(f, {}, 1.4);
  assert.deepEqual([hit.series, hit.index], [0, 1]);
  assert.equal(P.readout(f, hit), "a: x = 1 s, y = 1 m");
  const near2 = P.nearest(f, {}, 0.9, 55); // y 까지 주면 2D 거리
  assert.equal(near2.series, 1);
  assert.equal(P.readout(f, near2), "b: x = 0.9 s, y = 50 Pa");
  assert.equal(P.readout(f, null), "");
});

test("마커: 더하기·빼기·한도·잘못된 값, 알려진 키만 보냄", () => {
  const spec = { kind: "xy", traces: [{ x: "t", y: "t" }], markers: [{ x: 1 }], extra: 1 };
  const a = P.addMarker(spec, 2.123456789, "꼭짓점");
  assert.deepEqual(a.markers, [{ x: 1 }, { x: 2.1234568, label: "꼭짓점" }]);
  assert.ok(!("extra" in a));
  assert.deepEqual(P.removeMarker(a, 0).markers, [{ x: 2.1234568, label: "꼭짓점" }]);
  assert.throws(() => P.addMarker(spec, NaN), /유한/);
  assert.throws(() => P.removeMarker(spec, 3), /없는/);
  assert.throws(() => P.addMarker({ markers: Array.from({ length: P.MAX_MARKERS }, () => ({ x: 1 })) }, 1), /까지/);
});

test("마커 SVG: 범위 안만 그리고 인쇄 SVG 에 들어간다, 라벨은 이스케이프", async () => {
  const f = mk([line("a", [0, 0], [10, 10])], { markers: [{ x: 5, label: "<a>" }, { x: 99 }] });
  const svg = await P.printSvg(f);
  assert.equal((svg.match(/class="marker"/g) ?? []).length, 1);
  assert.match(svg, /&lt;a&gt;/);
  assert.match(svg, /<\/svg>$/);
});

test("인쇄 SVG: 축 단위 라벨과 자료 경로, 확대 범위 반영", async () => {
  const f = mk([line("a", [0, 0], [1, 1], [2, 4])], { units: { x: "s", y: "m" } });
  const svg = await P.printSvg(f, { width: 400, height: 300 });
  assert.match(svg, /width="400" height="300"/);
  assert.match(svg, /\[s\]/);
  assert.match(svg, /\[m\]/);
  assert.match(svg, /<path d="M/);
  const zoomed = await P.printSvg(f, { view: { x: [0, 1], y: [0, 1] } });
  assert.notEqual(zoomed, await P.printSvg(f));
});

test("단위가 다른 계열: Rust 가 막은 오류 글을 화면이 그대로 보인다", async () => {
  class El { constructor() { this.style = {}; this.children = []; this.dataset = {}; this.textContent = ""; this.innerHTML = ""; } append(...c) { this.children.push(...c); } replaceChildren(...c) { this.children = [...c]; } setAttribute() {} addEventListener() {} get ownerDocument() { return { createElement: () => new El() }; } }
  require("./common/readonly_guard.cjs").guardReadonly(El);
  const row = { body: new El(), view: { id: "r1", spec: {} }, bin: async () => { throw Error("traces[1]: y 축 단위 's' 가 앞선 계열의 'm' 와 다릅니다"); } };
  P.def.draw(row);
  await new Promise((r) => setTimeout(r, 10));
  assert.match(row.body.children[2].textContent, /단위/); // [stage, readout, status, …]
});

test("check: 저장 명세 경계", () => {
  assert.doesNotThrow(() => P.check({ kind: "scatter", traces: [{ x: "t", y: "sin(t)", axis: "y2" }], markers: [{ x: 1, label: "a" }] }));
  assert.doesNotThrow(() => P.check({}));
  assert.throws(() => P.check({ kind: "helix" }), /종류/);
  assert.throws(() => P.check({ traces: [{ x: "t", y: " " }] }), /traces\[0\]\.y/);
  assert.throws(() => P.check({ traces: [{ x: "t", y: "t", axis: "z" }] }), /axis/);
  assert.throws(() => P.check({ markers: [{ x: Infinity }] }), /markers\[0\]/);
  assert.throws(() => P.check({ axes: [] }), /axes/);
});
