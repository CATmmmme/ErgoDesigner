// web/plot 시험: 눈금·범위·로그·NaN 끊김·이중 Y·2D 캔버스 경로·SVG·백엔드 대체·전송 목록. GPU 없이 node 에서 돈다.
// 실행: node --test crates/pad-app/tests/plot.test.js   (GPU 경로는 plot_smoke.mjs)
const path = require("node:path");
const { pathToFileURL } = require("node:url");
const test = require("node:test");
const assert = require("node:assert/strict");

const load = (f) => import(pathToFileURL(path.join(__dirname, "..", "web", "plot", f)).href);
const xy = (...p) => Float64Array.from(p.flat());
const spec = (series, extra = {}) => ({ width: 400, height: 300, series, ...extra });

test("눈금: 1·2·5 간격, 범위 안 값만, 부동소수 오차 없음", async () => {
  const { linearTicks, niceNum } = await load("scale.js");
  assert.deepEqual(linearTicks(0, 1).major.map((t) => t.label), ["0", "0.2", "0.4", "0.6", "0.8", "1.0"]);
  assert.deepEqual(linearTicks(0.05, 0.95).major.map((t) => t.v), [0.2, 0.4, 0.6, 0.8]);
  assert.deepEqual(linearTicks(-3, 7).major.map((t) => t.v), [-2, 0, 2, 4, 6]);
  assert.equal(niceNum(6.9, true), 5);
  assert.deepEqual(linearTicks(1, 1), { major: [], minor: [] });
});

test("로그 눈금: 데카드 주눈금·2..9 보조눈금", async () => {
  const { logTicks } = await load("scale.js");
  const t = logTicks(1, 1000);
  assert.deepEqual(t.major.map((x) => x.v), [1, 10, 100, 1000]);
  assert.equal(t.minor.length, 24); // 3 데카드 × 8 (2000.. 은 범위 밖)
  assert.deepEqual(logTicks(0, 10), { major: [], minor: [] });
});

// 끝없이 도는 입력: 시험이 매달리지 않게 자식 프로세스에서 시간(4 s)·메모리(200 MB)를 제한해 돌린다. 시간 초과·메모리 초과면 실패.
const { spawnSync } = require("node:child_process");
const scaleUrl = pathToFileURL(path.join(__dirname, "..", "web", "plot", "scale.js")).href;
function bounded(expr) {
  const r = spawnSync(process.execPath, ["--max-old-space-size=200", "--input-type=module", "-e", `import * as S from ${JSON.stringify(scaleUrl)}; console.log(JSON.stringify(${expr}));`], { timeout: 4000, encoding: "utf8" });
  assert.equal(r.status, 0, `끝나지 않음(signal ${r.signal}, status ${r.status}): ${expr}`);
  return JSON.parse(r.stdout);
}

test("끝없이 돌지 않음: 눈금 간격이 축 값의 해상도보다 작으면 눈금 없음(R0625)", () => {
  // 사용자 입력 예: 나노초 시각 열에서 1e17 근처 두 점(간격 16 = 부동소수 한 칸) → autoRange 가 만든 범위로 눈금을 그림
  assert.deepEqual(bounded("(() => { const [a, b] = S.autoRange([Float64Array.of(1e17, 1e17 + 16)], false); return S.makeAxis({ min: a, max: b }).ticks(); })()"), { major: [], minor: [] });
  assert.deepEqual(bounded("(() => { const [a, b] = S.autoRange([Float64Array.of(1e17, 1e17 + 16)], false); return S.makeAxis({ min: a, max: b, minor: true }).ticks(); })()"), { major: [], minor: [] }); // 부 격자를 켜도
  assert.deepEqual(bounded("S.linearTicks(1e17, 1e17 + 32)"), { major: [], minor: [] });
});

test("끝없이 돌지 않음: subdivide 도 같은 꼴(k 가 2^53 을 넘음)이면 부 눈금 없음", () => {
  assert.deepEqual(bounded("S.subdivide([{ v: 0 }, { v: 1 }], 1e17, 1e17 + 10)"), []);
});

test("끝없이 돌지 않음: 로그 축 max 가 무한대면 눈금 없음", () => {
  assert.deepEqual(bounded("S.logTicks(1, Infinity)"), { major: [], minor: [] });
  assert.deepEqual(bounded("S.makeAxis({ min: 1, max: Infinity, log: true }).ticks()"), { major: [], minor: [] });
  assert.equal(bounded("S.logTicks(1e-3, 1.7e308).major.length"), 312); // 유한한 큰 값은 그대로 그린다
});

test("정상 입력의 눈금은 그대로: 2^53 미만 큰 값·작은 폭", () => {
  assert.equal(bounded("S.linearTicks(1e15, 1e15 + 1000).major.length"), 6);
  assert.equal(bounded("S.linearTicks(1e17, 1e17 + 1e3).major.length"), 6);
});

test("자동 범위: 여백 5 %, 빈 값·한 점·로그", async () => {
  const { autoRange } = await load("scale.js");
  assert.deepEqual(autoRange([Float64Array.of(0, 10, NaN)], false), [-0.5, 10.5]);
  assert.deepEqual(autoRange([[]], false), [0, 1]);
  assert.deepEqual(autoRange([[3]], false), [2, 4]);
  assert.deepEqual(autoRange([[-5, 0]], true), [1, 10]); // 로그는 양수만 센다
});

test("NaN·Infinity 는 선을 끊고, 점 하나짜리 구간은 선에서 빠짐", async () => {
  const { prepare, runs } = await load("model.js");
  const m = prepare(spec([{ xy: xy([0, 0], [1, 1], [2, NaN], [3, 3], [4, 4], [5, Infinity], [6, 6]) }]));
  assert.deepEqual(m.layers[0].segments, [[0, 2], [3, 2]]);
  assert.deepEqual(runs(Float64Array.of(1, 1, NaN, NaN, 2, 2), 1), [[0, 1], [2, 1]]);
  assert.ok(Number.isNaN(m.layers[0].f32[4])); // 끊긴 점은 GPU 로 안 감
});

test("로그 축: 0 이하는 끊김, 변환 후 값은 log10", async () => {
  const { prepare } = await load("model.js");
  const m = prepare(spec([{ xy: xy([1, 10], [10, 100], [0, 5], [100, 1000]) }], { x: { log: true }, y: { log: true } }));
  assert.deepEqual([...m.layers[0].t.slice(0, 4)], [0, 1, 1, 2]);
  assert.deepEqual(m.layers[0].segments, [[0, 2]]); // x=0 점에서 끊겨 마지막 점 하나만 남음
  assert.ok(m.ax.x.min > 0 && m.ax.y.min > 0);
});

test("이중 Y: 축별로 범위가 따로이고 오른쪽 여백이 생김", async () => {
  const { prepare } = await load("model.js");
  const m = prepare(spec([{ xy: xy([0, 0], [1, 1]) }, { xy: xy([0, 100], [1, 200]), axis: "y2" }]));
  assert.ok(m.ax.y2 && m.ax.y2.max > 200 - 1 && m.ax.y.max < 2);
  assert.equal(m.rect.x + m.rect.w, 400 - 56);
  assert.equal(prepare(spec([{ xy: xy([0, 0], [1, 1]) }])).rect.x + 0, 56);
  assert.notDeepEqual([...m.layers[0].uniform], [...m.layers[1].uniform]);
});

test("GPU 좌표: 보이는 최솟값을 뺀 f32 와 [-1,1] 변환", async () => {
  const { prepare } = await load("model.js");
  const m = prepare(spec([{ xy: xy([1e9, 5], [1e9 + 10, 6]) }], { x: { min: 1e9, max: 1e9 + 10 }, y: { min: 5, max: 6 } }));
  const l = m.layers[0], clip = (i, k) => l.f32[2 * i + k] * l.uniform[k] + l.uniform[2 + k];
  [clip(0, 0), clip(1, 0), clip(0, 1), clip(1, 1)].forEach((v, i) => assert.ok(Math.abs(v - [-1, 1, -1, 1][i]) < 1e-6)); // f32 오차 안
});

test("산점 확장: 점당 삼각형 둘, 비유한 점은 제외", async () => {
  const { prepare, expandPoints } = await load("model.js");
  const m = prepare(spec([{ kind: "scatter", xy: xy([0, 0], [NaN, 1], [1, 1]) }]));
  assert.equal(expandPoints(m.layers[0], m.rect).length, 2 * 12);
});

test("점 줄이기: 상한 이하로 줄이되 끊김 표시는 남김", async () => {
  const { decimate } = await load("model.js");
  const big = new Float64Array(2 * 1000).map((_, i) => i);
  assert.ok(decimate(big, 100).length / 2 <= 120);
  assert.equal(decimate(big, 5000), big);
  const gap = new Float64Array(2 * 100).fill(1); gap[2 * 51] = NaN;
  assert.ok(decimate(gap, 10).some(Number.isNaN));
});

test("2D 캔버스 경로: 끊김마다 moveTo, 사각형 안으로 자름", async () => {
  const { prepare } = await load("model.js");
  const { draw2d } = await load("canvas2d.js");
  const calls = [];
  const ctx = new Proxy({}, { get: (_, k) => (...a) => calls.push([k, ...a]), set: (_, k, v) => (calls.push([`set:${k}`, v]), true) });
  const m = prepare(spec([{ xy: xy([0, 0], [1, 1], [2, NaN], [3, 3], [4, 4]) }], { x: { min: 0, max: 4 }, y: { min: 0, max: 4 } }));
  draw2d(ctx, m);
  const n = (k) => calls.filter((c) => c[0] === k).length;
  assert.equal(n("moveTo"), 2);
  assert.equal(n("lineTo"), 2);
  assert.equal(n("clip"), 1);
  // x=0 → 사각형 왼쪽, y=0 → 사각형 아래
  assert.deepEqual(calls.find((c) => c[0] === "moveTo").slice(1), [m.rect.x, m.rect.y + m.rect.h]);
});

test("SVG 덧그림은 데이터 없이 축·눈금·제목만, 글자는 이스케이프", async () => {
  const { prepare } = await load("model.js");
  const { overlaySvg } = await load("svg.js");
  const svg = overlaySvg(prepare(spec([{ xy: xy([0, 0], [10, 10]), name: "<a&b>" }], { title: "T\"1", x: { label: "x [m]" } })));
  assert.match(svg, /^<svg /);
  assert.doesNotMatch(svg, /<path/);
  assert.match(svg, /&lt;a&amp;b&gt;/);
  assert.match(svg, /T&quot;1/);
  assert.match(svg, /x \[m\]/);
});

test("SVG 내보내기: 데이터까지 벡터, NaN 끊김은 새 M, 산점은 rect, 이중 Y 눈금", async () => {
  const { prepare } = await load("model.js");
  const { exportSvg } = await load("svg.js");
  const svg = exportSvg(prepare(spec([
    { xy: xy([0, 0], [1, 1], [2, NaN], [3, 3], [4, 4]), color: "#ff0000" },
    { kind: "scatter", xy: xy([0, 0], [1, 1]), axis: "y2", color: "#00ff00", size: 6 },
  ])));
  const d = /<path d="([^"]+)"/.exec(svg)[1];
  assert.equal((d.match(/M/g) || []).length, 2);
  assert.match(svg, /stroke="#ff0000"/);
  assert.equal((svg.match(/<rect x="[^"]+" y="[^"]+" width="6" height="6"\/>/g) || []).length, 2);
  assert.match(svg, /clip-path="url\(#plot-clip\)"/);
  assert.doesNotMatch(svg, /NaN/);
  assert.match(svg, /xmlns="http:\/\/www.w3.org\/2000\/svg"/);
});

test("백엔드 선택: 실패·시험 렌더 실패는 다음 단계로, 전부 실패면 오류", async () => {
  const { pickBackend } = await load("backend.js");
  const mk = (name) => ({ name, destroy() { this.dead = true; } });
  const made = [];
  const create = async (n) => { if (n === "webgpu") throw new Error("어댑터 없음"); const b = mk(n); made.push(b); return b; };
  const log = [];
  const r = await pickBackend({ create, probe: async (b) => b.name === "canvas2d", log });
  assert.equal(r.backend.name, "canvas2d");
  assert.equal(r.index, 2);
  assert.equal(made[0].dead, true); // webgl2 는 시험 렌더 실패라 정리됨
  assert.equal(log.length, 3);
  await assert.rejects(pickBackend({ create, probe: async () => false }), /백엔드 없음/);
  assert.equal((await pickBackend({ create, probe: async () => true, from: 1 })).backend.name, "webgl2");
});

test("렌더러: 컨텍스트를 잃으면 다음 백엔드로 모든 그래프를 다시 그림, 낡은 요청은 건너뜀", async () => {
  const { PlotRenderer } = await load("renderer.js");
  const drawn = [];
  const fake = (name) => ({
    name, canvas: { transferToImageBitmap: () => ({ from: name }) }, resize() {}, destroy() {},
    async draw(model) { drawn.push([name, model.layers.length]); },
  });
  const picks = [];
  const pick = async ({ from }) => { picks.push(from); return { backend: fake(["webgpu", "webgl2", "canvas2d"][from]), index: from }; };
  const out = [];
  const r = new PlotRenderer((m) => out.push(m), { pick });
  const s = () => spec([{ xy: xy([0, 0], [1, 1]) }]);
  r.render("a", 1, s());
  r.render("a", 2, s()); // 1 은 큐에서 건너뜀
  r.render("b", 3, s());
  await r.queue;
  assert.deepEqual(out.map((m) => [m.id, m.seq, m.backend]), [["a", 2, "webgpu"], ["b", 3, "webgpu"]]);
  r.backend.onlost("test");
  await r.queue;
  assert.deepEqual(picks, [0, 1]);
  assert.deepEqual(out.slice(2).map((m) => [m.id, m.backend]), [["a", "webgl2"], ["b", "webgl2"]]);
  assert.match(r.exportSvg("a"), /<path/);
  r.drop("a");
  assert.equal(r.exportSvg("a"), null);
});

test("이진 전송: 서로 다른 ArrayBuffer 만 한 번씩 넘김", async () => {
  const { transferList, PlotClient } = await load("client.js");
  const shared = new Float64Array(8);
  const a = { xy: shared.subarray(0, 4) }, b = { xy: shared.subarray(4) }, c = { xy: new Float64Array(2) };
  const list = transferList({ series: [a, b, c] });
  assert.equal(list.length, 2);
  const sent = [];
  const worker = { postMessage: (m, t) => sent.push([m, t]) };
  const cl = new PlotClient({ worker });
  cl.render("g", { canvas: {}, overlay: {} }, { series: [c] });
  assert.equal(sent[0][1][0], c.xy.buffer);
  // 낡은 결과 버림
  cl.render("g", { canvas: {}, overlay: {} }, { series: [{ xy: new Float64Array(2) }] });
  let closed = false;
  worker.onmessage({ data: { id: "g", seq: 1, bitmap: { close: () => (closed = true) } } });
  assert.ok(closed);
});
