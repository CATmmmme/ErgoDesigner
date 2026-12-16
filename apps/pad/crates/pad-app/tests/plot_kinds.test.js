// web/plot 극좌표·등고선 시험(W7-3 P5-PX1). 정답은 수식에서 계산한다. 실행: node --test crates/pad-app/tests/plot_kinds.test.js
const path = require("node:path");
const { pathToFileURL } = require("node:url");
const test = require("node:test");
const assert = require("node:assert/strict");

const load = (f) => import(pathToFileURL(path.join(__dirname, "..", "web", "plot", f)).href);
const linspace = (a, b, n) => Float64Array.from({ length: n }, (_, i) => a + ((b - a) * i) / (n - 1));
const polar = (series, extra = {}) => ({ kind: "polar", width: 400, height: 300, series, ...extra });

test("극좌표: 원 r=1 의 화면 좌표는 가운데에서 같은 거리, 0° 는 오른쪽", async () => {
  const { prepare, pixelsOf } = await load("model.js");
  const th = linspace(0, 2 * Math.PI, 73);
  const m = prepare(polar([{ theta: th, r: th.map(() => 1) }]));
  const p = pixelsOf(m, m.layers[0]);
  const cx = m.rect.x + m.rect.w / 2, cy = m.rect.y + m.rect.h / 2, rad = Math.min(m.rect.w, m.rect.h) / 2 / m.polar.R; // r=1 → rad px
  assert.equal(m.polar.R, 1);
  for (let i = 0; i < th.length; i++) {
    assert.ok(Math.abs(p[2 * i] - (cx + rad * Math.cos(th[i]))) < 1e-9);
    assert.ok(Math.abs(p[2 * i + 1] - (cy - rad * Math.sin(th[i]))) < 1e-9); // 화면 y 는 아래로
  }
});

test("극좌표: 음수 r 은 반대편, NaN 은 끊김, 반지름 눈금은 1·2·5 간격", async () => {
  const { prepare } = await load("model.js");
  const m = prepare(polar([{ theta: Float64Array.of(0, Math.PI / 2, NaN, 0, Math.PI), r: Float64Array.of(-2, 1, 1, NaN, 3) }]));
  const t = m.layers[0].t;
  assert.ok(Math.abs(t[0] - -2) < 1e-12 && Math.abs(t[1]) < 1e-12); // r=-2, θ=0 → (-2, 0)
  assert.deepEqual(m.layers[0].segments, [[0, 2]]); // 2·3번 점이 NaN, 4번 점 하나는 선이 못 됨
  assert.equal(m.polar.R, 3 + 0); // 최대 |r|=3, 간격 1 → 3
  assert.deepEqual(m.polar.rings.map((q) => q.v), [1, 2, 3]);
  assert.equal(prepare(polar([{ theta: Float64Array.of(0), r: Float64Array.of(0) }])).polar.R > 0, true); // 전부 0 이어도 R 양수
});

test("극좌표: 여러 곡선·rmax 지정·SVG 내보내기에 원 격자와 각도 글자", async () => {
  const { prepare } = await load("model.js");
  const { exportSvg } = await load("svg.js");
  const th = linspace(0, 2 * Math.PI, 20);
  const m = prepare(polar([{ theta: th, r: th.map(() => 1), name: "a" }, { theta: th, r: th.map((v) => v / 2) }], { rmax: 4 }));
  assert.equal(m.layers.length, 2);
  assert.equal(m.polar.R, 4);
  const svg = exportSvg(m);
  assert.equal((svg.match(/<circle/g) ?? []).length, m.polar.rings.length + 1);
  assert.match(svg, />90°</);
  assert.match(svg, /<path/);
});

// z = x²+y² 격자(z[j][i])
const bowl = (n, half = 2) => {
  const x = linspace(-half, half, n), y = linspace(-half, half, n);
  return { x, y, z: Array.from(y, (yy) => Array.from(x, (xx) => xx * xx + yy * yy)), h: (2 * half) / (n - 1) };
};
const contour = (grid, extra = {}) => ({ kind: "contour", width: 400, height: 300, grid, ...extra });

test("등고선: z=x²+y² 의 수준 1 선은 반지름 1 원(오차 < 격자 간격), 닫힌 한 줄", async () => {
  const { contourLines } = await load("kinds.js");
  const g = bowl(41);
  const lines = contourLines(g.x, g.y, g.z, 1);
  assert.equal(lines.length, 1);
  const L = lines[0];
  assert.deepEqual(L[0], L.at(-1)); // 닫힘
  for (const [px, py] of L) assert.ok(Math.abs(Math.hypot(px, py) - 1) < g.h, `r=${Math.hypot(px, py)}`);
});

test("등고선: 수준 직접 지정·자동·색·범례 이름, 수준 1개·0개 경계", async () => {
  const { prepare } = await load("model.js");
  const g = bowl(21);
  const m = prepare(contour(g, { levels: [1, 4] }));
  assert.deepEqual(m.contour.levels, [1, 4]);
  assert.deepEqual(m.layers.map((l) => l.name), ["z = 1", "z = 4"]);
  assert.notEqual(m.layers[0].color, m.layers[1].color);
  assert.equal(prepare(contour(g, { levels: [1] })).layers.length, 1);
  assert.equal(prepare(contour(g, { levels: [] })).layers.length, 0);
  const auto = prepare(contour(g)).contour.levels; // z 범위 0..8, 안쪽 눈금만
  assert.ok(auto.length > 0 && auto.every((v) => v > 0 && v < 8));
  const flat = { x: g.x, y: g.y, z: g.z.map((r) => r.map(() => 3)) };
  assert.equal(prepare(contour(flat)).layers.length, 0); // 평평하면 수준 없음
  assert.equal(prepare(contour(g, { levels: [100] })).layers[0].segments.length, 0); // 범위 밖 수준은 빈 층
});

test("등고선: 안장점 z=xy 수준 0.25 는 쌍곡선 두 가지, 모호 칸은 가운데 평균으로 가름", async () => {
  const { contourLines } = await load("kinds.js");
  const x = linspace(-2, 2, 41), y = linspace(-2, 2, 41), h = 0.1;
  const z = Array.from(y, (yy) => Array.from(x, (xx) => xx * yy));
  const lines = contourLines(x, y, z, 0.25);
  assert.equal(lines.length, 2); // 1·3 사분면 가지
  for (const L of lines) for (const [px, py] of L) assert.ok(Math.abs(px * py - 0.25) < 4 * h * h * 2, `xy=${px * py}`); // 선형 보간 오차 ≤ ~ h·|기울기|·h
  // 한 칸: 대각 (0,0)=1·(1,1)=1 높고 (1,0)=(0,1)=0. 평균 0.5
  const sx = Float64Array.of(0, 1), sad = [[1, 0], [0, 1]];
  const has = (ls, px, py) => ls.some((L) => L.some((q) => Math.abs(q[0] - px) < 1e-12 && Math.abs(q[1] - py) < 1e-12));
  const hi = contourLines(sx, sx, sad, 0.4); // 평균 > 수준: 높은 모서리끼리 이어짐 → 낮은 모서리 (1,0) 을 베는 선, 아래 변 x=0.6
  assert.equal(hi.length, 2);
  assert.ok(has(hi, 0.6, 0) && !has(hi, 0.4, 0));
  const lo = contourLines(sx, sx, sad, 0.6); // 평균 < 수준: 높은 모서리 (0,0) 을 베는 선, 아래 변 x=0.4
  assert.ok(has(lo, 0.4, 0) && !has(lo, 0.6, 0));
});

test("등고선: NaN 칸은 건너뛰고 나머지 선은 남음", async () => {
  const { contourLines } = await load("kinds.js");
  const g = bowl(21);
  const full = contourLines(g.x, g.y, g.z, 1);
  g.z[10][10] = NaN; // 원점 둘레 네 칸, 반지름 1 원과 안 만남(h=0.2)
  const cut = contourLines(g.x, g.y, g.z, 1);
  assert.equal(cut.length, full.length);
  g.z[10][15] = NaN; // x=1 근처 → 원이 지나는 칸이 빠져 열린 선이 됨
  const open = contourLines(g.x, g.y, g.z, 1);
  assert.notDeepEqual(open[0][0], open[0].at(-1));
});

test("등고선: SVG 내보내기에 수준 범례와 선", async () => {
  const { prepare } = await load("model.js");
  const { exportSvg } = await load("svg.js");
  const svg = exportSvg(prepare(contour(bowl(21), { levels: [1, 4] })));
  assert.match(svg, /z = 1/);
  assert.match(svg, /z = 4/);
  assert.equal((svg.match(/<path/g) ?? []).length, 2);
});
