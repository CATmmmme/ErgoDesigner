// web/plot3d 순수 모델 시험(three·GPU 없이 node). 그리기는 plot3d_smoke.mjs.
// 실행: node --test crates/pad-app/tests/plot3d.test.js
const path = require("node:path");
const { pathToFileURL } = require("node:url");
const test = require("node:test");
const assert = require("node:assert/strict");

const load = () => import(pathToFileURL(path.join(__dirname, "..", "web", "plot3d", "model.js")).href);
const lin = (n, a, b) => Array.from({ length: n }, (_, i) => a + ((b - a) * i) / (n - 1));
const gridOf = (x, y, f) => ({ x, y, z: y.map((yy) => x.map((xx) => f(xx, yy))) });
const near = (a, b, eps = 1e-6) => assert.ok(Math.abs(a - b) < eps, `${a} != ${b}`);

test("평면 z=x+y: 모든 정점 법선 = (-1,-1,1)/√3", async () => {
  const { buildSurface } = await load();
  const s = buildSurface(gridOf(lin(4, 0, 3), lin(5, -1, 1), (x, y) => x + y));
  const r = Math.sqrt(3);
  for (let v = 0; v < s.n * s.m; v++) {
    near(s.normals[3 * v], -1 / r); near(s.normals[3 * v + 1], -1 / r); near(s.normals[3 * v + 2], 1 / r);
  }
  near(s.zmin, -1); near(s.zmax, 4); // x+y 의 최소 0+(-1), 최대 3+1
});

test("삼각형 수: 2×2 격자 2, n×m 격자 2(n-1)(m-1); 선 격자 선분 수 n(m-1)+m(n-1)", async () => {
  const { buildSurface } = await load();
  const f = (x, y) => x * y;
  assert.equal(buildSurface(gridOf([0, 1], [0, 1], f)).indices.length / 3, 2);
  const s = buildSurface(gridOf(lin(7, 0, 1), lin(4, 0, 1), f));
  assert.equal(s.indices.length / 3, 2 * 6 * 3);
  assert.equal(s.gridLines.length / 6, 4 * 6 + 7 * 3);
});

test("NaN 칸: 그 정점을 쓰는 삼각형은 빠지고 나머지는 남는다", async () => {
  const { buildSurface } = await load();
  const g = gridOf(lin(3, 0, 2), lin(3, 0, 2), (x, y) => x + y);
  g.z[1][1] = NaN; // 가운데 정점
  const s = buildSurface(g);
  const used = new Set(s.indices);
  assert.ok(!used.has(4));
  assert.equal(s.indices.length / 3, 2); // 8개 중 가운데(정점 4)를 쓰는 6개가 빠지고, 칸 (1,0)·(0,1)의 한 개씩만 남음
});

test("축 범위·눈금: 곡면 x·y 는 격자 끝, z 는 5 % 여백, 눈금은 범위 안", async () => {
  const { prepare } = await load();
  const { axes } = prepare({ kind: "surface", grid: gridOf(lin(5, 0, 10), lin(5, 0, 4), (x, y) => x + y) });
  assert.deepEqual([axes.x.min, axes.x.max], [0, 10]);
  assert.deepEqual([axes.y.min, axes.y.max], [0, 4]);
  near(axes.z.min, -0.7); near(axes.z.max, 14.7); // 0..14 에 5 %(0.7)
  assert.deepEqual(axes.x.ticks.map((t) => t.v), [0, 2, 4, 6, 8, 10]);
  for (const a of "xyz") for (const t of axes[a].ticks) assert.ok(t.v >= axes[a].min && t.v <= axes[a].max);
});

test("경계: 빈 자료·모양 어긋남·1×1 격자는 삼각형 0, 범위 [0,1]", async () => {
  const { prepare, buildSurface } = await load();
  for (const grid of [undefined, { x: [], y: [], z: [] }, { x: [0, 1], y: [0, 1], z: [[0, 1]] }]) {
    const p = prepare({ kind: "surface", grid });
    assert.equal(p.surface.indices.length, 0);
    assert.equal(p.surface.positions.length, 0);
    assert.deepEqual([p.axes.z.min, p.axes.z.max], [0, 1]);
  }
  const one = buildSurface({ x: [2], y: [3], z: [[5]] });
  assert.equal(one.indices.length, 0);
  assert.equal(one.positions.length, 3);
  const e = prepare({ kind: "scatter3d", series: [] });
  assert.equal(e.scatter.count, 0);
  assert.deepEqual([e.axes.x.min, e.axes.x.max], [0, 1]);
});

test("산점: 유한한 점만 세고, 색은 계열 color → PALETTE 순환, 축은 자료 + 5 %", async () => {
  const { prepare } = await load();
  const p = prepare({ kind: "scatter3d", series: [
    { x: [0, 1, NaN, 2], y: [0, 1, 2, 3], z: [0, 1, 2, 3], name: "가", color: "#ff0000" },
    { x: [5, 6], y: [5, 6], z: [5, Infinity] },
  ] });
  assert.equal(p.scatter.count, 3 + 1);
  assert.deepEqual(p.scatter.series.map((s) => s.count), [3, 1]);
  assert.deepEqual(Array.from(p.scatter.colors.slice(0, 3)), [1, 0, 0]);
  assert.deepEqual(Array.from(p.scatter.positions.slice(0, 6)), [0, 0, 0, 1, 1, 1]);
  near(p.scatter.colors[9] * 255, 0xD5, 1e-3); // 둘째 계열 = PALETTE[1] #D55E00 (Float32 로 저장)
  near(p.axes.x.min, -0.3, 1e-9); near(p.axes.x.max, 6.3, 1e-9); // 0..6 에 5 %
});

test("색띠: 양 끝과 범위 밖 값", async () => {
  const { rampColor } = await load();
  assert.deepEqual(rampColor(0).map((c) => Math.round(c * 255)), [68, 1, 84]);
  assert.deepEqual(rampColor(1).map((c) => Math.round(c * 255)), [253, 231, 37]);
  assert.deepEqual(rampColor(9), rampColor(1));
  assert.deepEqual(rampColor(NaN), rampColor(0));
});
