// W8-3 나머지: 그래프 영역 '차트 꾸미기'(제목·축 이름·범례·부 격자·숫자 서식·계열 색·굵기)와 '도면 위 그래프'. GPU·창 없이 node 에서 돈다.
// 실행: node --test crates/pad-app/tests/plot_style.test.js
const path = require("node:path");
const { pathToFileURL } = require("node:url");
const test = require("node:test");
const assert = require("node:assert/strict");
const P = require("../web/regions/plot.js");

const web = (f) => import(pathToFileURL(path.join(__dirname, "..", "web", f)).href);

// 프레임 바이트(Rust plot.rs encode 와 같은 모양): 머리 JSON 에 저장 명세의 axes·legend 가 그대로 실린다.
function frameOf(spec, series = [{ name: "a", xy: [0, 0, 10, 5] }, { name: "b", xy: [0, 1, 10, 9] }], units = { x: "s", y: "m" }) {
  const head = new TextEncoder().encode(JSON.stringify({
    kind: spec.kind ?? "xy", units: { x: "", y: "", y2: "", ...units }, axes: spec.axes ?? null, legend: spec.legend ?? null, markers: spec.markers ?? null,
    series: series.map((s, i) => ({ name: s.name, axis: "y", style: spec.traces?.[i]?.style ?? null, n: s.xy.length / 2 })),
  }));
  const body = Math.ceil((8 + head.length) / 8) * 8, nums = series.flatMap((s) => s.xy), out = new Uint8Array(body + nums.length * 8), v = new DataView(out.buffer);
  out.set([80, 76, 84, 49]); v.setUint32(4, head.length, true); out.set(head, 8);
  nums.forEach((n, i) => v.setFloat64(body + i * 8, n, true));
  return P.decode(out);
}
const OLD = { kind: "xy", traces: [{ x: "t", y: "t", name: "a" }, { x: "t", y: "2*t", name: "b" }], axes: { x: { label: "시간", min: 0 } }, legend: { title: "제목" }, markers: [{ x: 3 }] };

test("옛 문서: 꾸미기 값 없이 읽고, 그대로 되돌려 저장해도 같다", () => {
  assert.deepEqual(P.decorate(OLD, P.decorOf(OLD)), P.pick(OLD));
  const spec = P.build(frameOf(OLD));
  for (const k of ["minor", "fmt", "digits"]) assert.ok(!(k in spec.x) && !(k in spec.y), k);
  assert.equal(spec.legend, undefined);
  assert.ok(spec.series.every((s) => !("width" in s)));
});

test("decorate: 한 번에 키 묶음을 바꾸고 기본값은 키를 남기지 않는다", () => {
  const d = { ...P.decorOf(OLD), title: "수명 곡선", xLabel: "시간", yLabel: "힘", legendShow: false, legendPos: "br", minor: true, fmt: "sci", digits: 3, traces: [{ color: "#112233", width: 3 }, {}] };
  const out = P.decorate(OLD, d);
  assert.deepEqual(out.legend, { title: "수명 곡선", show: false, pos: "br" });
  assert.deepEqual(out.axes.x, { label: "시간", min: 0, minor: true, fmt: "sci", digits: 3 }); // 이미 있던 min 은 보존
  assert.deepEqual(out.axes.y, { label: "힘", minor: true, fmt: "sci", digits: 3 });
  assert.deepEqual(out.traces[0].style, { color: "#112233", width: 3 });
  assert.equal(out.traces[1].style, undefined);
  assert.deepEqual(out.markers, OLD.markers);
  const back = P.decorate(out, { ...P.decorOf(out), legendShow: true, legendPos: "tl", minor: false, fmt: "auto", traces: [{}, {}] });
  assert.deepEqual(back.legend, { title: "수명 곡선" });
  assert.deepEqual(back.axes.x, { label: "시간", min: 0 });
  assert.equal(back.traces[0].style, undefined);
});

test("decorate: 문자열 style 은 kind 로 보존하고, 잘못된 값은 던진다", () => {
  const spec = { traces: [{ x: "t", y: "t", style: "scatter" }] };
  assert.deepEqual(P.decorate(spec, { ...P.decorOf(spec), traces: [{ width: 2 }] }).traces[0].style, { kind: "scatter", width: 2 });
  const d = P.decorOf(OLD);
  assert.throws(() => P.decorate(OLD, { ...d, fmt: "fixed", digits: 11 }), /digits/);
  assert.throws(() => P.decorate(OLD, { ...d, traces: [{ width: 9 }, {}] }), /width/);
  assert.throws(() => P.decorate(OLD, { ...d, traces: [{ color: "red" }, {}] }), /color/);
  assert.throws(() => P.check({ legend: { pos: "x" } }), /legend\.pos/);
  assert.throws(() => P.check({ legend: { show: 1 } }), /legend\.show/);
  assert.throws(() => P.check({ axes: { x: { minor: "y" } } }), /minor/);
  assert.throws(() => P.check({ axes: { overlay: { drawing: "" } } }), /overlay/);
  assert.doesNotThrow(() => P.check({ axes: { overlay: { drawing: "d1" } }, legend: { show: false, pos: "tr" } }));
});

test("build: 꾸밈이 G1 명세로 간다(범례·부 격자·서식·굵기)", () => {
  const spec = { ...OLD, legend: { title: "T", show: false, pos: "tr" }, axes: { x: { minor: true, fmt: "fixed", digits: 1 }, y: { fmt: "sci" } }, traces: [{ x: "t", y: "t", style: { width: 4, color: "#aa0000" } }, OLD.traces[1]] };
  const g = P.build(frameOf(spec));
  assert.deepEqual(g.legend, { show: false, pos: "tr" });
  assert.equal(g.title, "T");
  assert.deepEqual([g.x.minor, g.x.fmt, g.x.digits, g.y.fmt, g.y.digits], [true, "fixed", 1, "sci", 2]); // 자릿수를 안 적으면 2
  assert.deepEqual([g.series[0].width, g.series[0].color, g.series[1].width], [4, "#aa0000", undefined]);
});

test("저장 → 다시 열기 → 인쇄: 같은 값이 같은 SVG 를 만든다", async () => {
  const d = { ...P.decorOf(OLD), legendPos: "bl", minor: true, fmt: "fixed", digits: 1, traces: [{ width: 3 }, { color: "#009e73" }] };
  const saved = JSON.parse(JSON.stringify(P.decorate(OLD, d))); // 파일에 쓰고 다시 읽음
  assert.deepEqual(saved, P.decorate(OLD, d));
  const screen = await P.printSvg(frameOf(P.decorate(OLD, d)));
  const reopened = await P.printSvg(frameOf(saved));
  assert.equal(reopened, screen);
  assert.match(screen, /stroke-width="3"/);
  assert.match(screen, /stroke-width="1.5"/); // 안 정한 계열은 옛 굵기
  assert.match(screen, />0\.0</); // 고정 소수 한 자리
  assert.match(screen, /fill="#009e73"/);
  assert.notEqual(screen, await P.printSvg(frameOf(OLD)));
});

test("SVG: 범례 네 자리·숨김, 옛 자리는 그대로, y 부 격자", async () => {
  const at = async (legend) => P.printSvg(frameOf({ ...OLD, legend: { ...OLD.legend, ...legend } }));
  const tl = await at({});
  assert.match(tl, /<rect x="64" y="34" width="10" height="10" fill="#0072B2"\/><text x="80" y="43"/); // 그림 영역(56,28) 기준 옛 자리: x+8, 첫 줄 y+14
  assert.match(await at({ pos: "tl" }), /<rect x="64" y="34"/);
  const tr = await at({ pos: "tr" }), bl = await at({ pos: "bl" });
  assert.doesNotMatch(tr, /<rect x="64" y="34"/);
  assert.match(tr, /<rect x="5\d\d(\.\d+)?" y="34"/);
  assert.match(bl, /<rect x="64" y="288"/);
  assert.doesNotMatch(await at({ show: false }), /fill="#0072B2"\/><text/);
  const lines = (svg) => (svg.match(/stroke="#eee"/g) ?? []).length;
  const withMinor = await P.printSvg(frameOf({ ...OLD, axes: { ...OLD.axes, x: { ...OLD.axes.x, minor: true }, y: { minor: true } } }));
  assert.ok(lines(withMinor) > lines(tl));
});

test("눈금: 부 격자 켬·끔, 숫자 서식", async () => {
  const { makeAxis, subdivide } = await web("plot/scale.js");
  assert.equal(makeAxis({ min: 0, max: 10 }).ticks().minor.length, 0); // 옛 모양: 선형 부 눈금 없음
  assert.equal(makeAxis({ min: 0, max: 10, minor: true }).ticks().minor.length, 15);
  assert.equal(makeAxis({ min: 1, max: 1000, log: true }).ticks().minor.length, 24); // 로그 옛 모양
  assert.equal(makeAxis({ min: 1, max: 1000, log: true, minor: false }).ticks().minor.length, 0);
  assert.deepEqual(subdivide([{ v: 0 }, { v: 5 }], 0, 10).slice(0, 4), [1, 2, 3, 4]); // 간격 5 → 5 등분
  assert.deepEqual(makeAxis({ min: 0, max: 1, fmt: "fixed", digits: 2 }).ticks().major.map((t) => t.label), ["0.00", "0.20", "0.40", "0.60", "0.80", "1.00"]);
  assert.equal(makeAxis({ min: 0, max: 1000, fmt: "sci", digits: 1 }).ticks().major[1].label, "2.0e+2");
});

test("도면 위 그래프: 도형 범위·같은 배율·도면 SVG 가 인쇄에 깔린다", async () => {
  const drawing = { shapes: [{ p1: [0, 0], p2: [200, 0] }, { c: [100, 50], r: 50 }] };
  assert.deepEqual(P.shapeBounds(drawing), [-20, -20, 220, 120]); // w 200·h 100(원 위 100)·여백 20
  assert.equal(P.shapeBounds({ shapes: [] }), null);
  const frame = frameOf({ ...OLD, axes: {}, legend: null }, [{ name: "a", xy: [10, 10, 150, 60] }], { x: "mm", y: "mm" });
  const f = P.withOverlay(frame, drawing, { width: 640, height: 360 });
  assert.equal(P.withOverlay(frame, null, { width: 640, height: 360 }), frame); // 도면이 없으면 그대로
  const [x0, x1] = P.baseRange(f, "x"), [y0, y1] = P.baseRange(f, "y");
  assert.ok(Math.abs((x1 - x0) / f.overlay.box.w - (y1 - y0) / f.overlay.box.h) < 1e-9, "mm 당 픽셀이 가로·세로 같다");
  assert.ok(x0 <= -20 && x1 >= 220 && y0 <= -20 && y1 >= 120, "도면 범위가 다 보인다");
  const g = P.build(f);
  assert.deepEqual([g.x.min, g.x.max], [x0, x1]);
  // 저장 min·max 가 있으면 늘리지 않는다
  assert.deepEqual(P.baseRange(P.withOverlay(frameOf({ axes: { x: { min: 0, max: 100 } } }), drawing, { width: 640, height: 360 }), "x"), [0, 100]);

  const calls = [];
  globalThis.padDrawing = { svg: (doc, spec, values, vb) => { calls.push(vb); return { attrs: {}, style: {}, setAttribute(k, v) { this.attrs[k] = v; } }; } };
  globalThis.XMLSerializer = class { serializeToString(el) { return `<svg data-backdrop="${el.attrs.width}x${el.attrs.height}"/>`; } };
  try {
    const svg = await P.printSvg(frame, { drawing });
    assert.match(svg, /<svg data-backdrop="\d+(\.\d+)?x\d+(\.\d+)?"\/>/);
    assert.ok(svg.indexOf("data-backdrop") < svg.indexOf("<path"), "도면은 데이터 선 뒤(아래)에 깔린다");
    assert.deepEqual(calls[0].slice(0, 2), [x0, -y1]); // 도면 SVG 의 y 는 아래쪽 +
    assert.doesNotMatch(await P.printSvg(frame), /data-backdrop/); // 도면 없이 인쇄하면 옛 모양
  } finally { delete globalThis.padDrawing; delete globalThis.XMLSerializer; }
});

test("굵은 선: 2D 캔버스로 그린다(GPU 선은 1 픽셀뿐)", async () => {
  const { PlotRenderer } = await web("plot/renderer.js");
  globalThis.OffscreenCanvas = class { getContext() { return {}; } };
  try {
    const gpu = { name: "webgl2" }, r = new PlotRenderer(() => {});
    r.backend = gpu;
    const layer = (width) => ({ layers: [{ kind: "line", width }] });
    assert.equal(await r.backendFor(layer(undefined)), gpu);
    assert.equal((await r.backendFor(layer(3))).name, "canvas2d");
    assert.equal(await r.backendFor(layer(3)), r.flat); // 한 번 만든 것을 다시 쓴다
    const { draw2d } = await web("plot/canvas2d.js");
    const widths = [];
    const ctx = { clearRect() {}, save() {}, restore() {}, beginPath() {}, rect() {}, clip() {}, moveTo() {}, lineTo() {}, stroke() { widths.push(this.lineWidth); } };
    const model = { rect: { x: 0, y: 0, w: 10, h: 10 }, width: 10, height: 10, layers: [{ kind: "line", color: "#000", width: 4, segments: [[0, 2]], t: new Float64Array([0, 0, 1, 1]), yAxis: { tmin: 0, tmax: 1 } }, { kind: "line", color: "#000", segments: [[0, 2]], t: new Float64Array([0, 0, 1, 1]), yAxis: { tmin: 0, tmax: 1 } }], ax: { x: { tmin: 0, tmax: 1 } } };
    draw2d(ctx, model);
    assert.deepEqual(widths, [4, 1.5]);
  } finally { delete globalThis.OffscreenCanvas; }
});

// ---- 결함 찾기 1회차 고침(fix1): H1·M1·M2 와 낮음 항목 ----
// 화면 연결(draw)만 도는 최소 가짜 DOM. 실제 겹침·초점은 browser_smoke 몫.
class El {
  constructor(tag) { Object.assign(this, { tagName: tag, children: [], dataset: {}, style: {}, attrs: {}, value: "", checked: false, hidden: false, textContent: "" }); }
  append(...n) { for (const c of n) { c.parent = this; this.children.push(c); } }
  setAttribute(k, v) { this.attrs[k] = v; }
  addEventListener() {}
  set innerHTML(_) { this.children = []; }
  replaceChildren(...n) { this.children = []; this.append(...n); }
  remove() { this.parent.children = this.parent.children.filter((c) => c !== this); }
  querySelectorAll(tag) { return this.children.flatMap((c) => [...(c.tagName === tag ? [c] : []), ...c.querySelectorAll(tag)]); }
}
require("./common/readonly_guard.cjs").guardReadonly(El);
// 브라우저의 색 칸 값 정리(HTML 값 정리 규칙): 소문자 #rrggbb, 잘못된 값은 #000000.
class NormEl extends El {
  constructor(tag) { super(tag); delete this.value; }
  get value() { return this._v ?? ""; }
  set value(v) { this._v = this.type === "color" ? (/^#[0-9a-f]{6}$/i.test(v) ? String(v).toLowerCase() : "#000000") : v; }
}
function mountPlot(spec, extra = {}, norm = false) {
  const doc = { createElement: (t) => (norm && t === "input" ? new NormEl(t) : new El(t)) }, ops = [];
  const row = { body: Object.assign(new El("div"), { ownerDocument: doc }), view: { id: "p1", spec }, edit: async (op) => { ops.push(op); return true; }, ...extra };
  P.def.draw(row);
  const [, , status, kind, , rows, , apply, deco] = row.body.children;
  return { row, ops, status, kind, rows, apply, deco };
}
const settle = () => new Promise((r) => setTimeout(r, 0));

test("H1: 꾸미기로 정한 계열 색·굵기가 다음 '그래프 적용'에서 지워지지 않는다(줄이 사본을 안 든다)", async () => {
  const m = mountPlot({ kind: "xy", traces: [{ x: "t", y: "t", name: "a" }] });
  // 꾸미기 판이 저장한 뒤 앱이 새 본문을 준 상황
  m.row.view.spec = { kind: "xy", traces: [{ x: "t", y: "t", name: "a", style: { color: "#ff0000", width: 3 } }] };
  P.def.update(m.row);
  m.rows.children[0].querySelectorAll("input").find((i) => i.dataset.key === "y").value = "2*t";
  m.apply.onclick(); await settle();
  assert.deepEqual(m.ops[0].spec.traces[0], { x: "t", y: "2*t", name: "a", style: { color: "#ff0000", width: 3 } });
  // 줄을 하나 빼도 남은 줄이 제 계열의 값을 쓴다
  const two = mountPlot({ traces: [{ x: "a", y: "a", style: { color: "#111111" } }, { x: "b", y: "b", style: { color: "#222222" } }] });
  two.rows.children[0].remove();
  two.apply.onclick(); await settle();
  assert.equal(two.ops[0].spec.traces.length, 1);
  assert.equal(two.ops[0].spec.traces[0].style.color, "#222222");
});

test("M1: 이미 저장된 이름 색(style.color 'red') 문서도 편집·저장된다, 새로 넣는 잘못된 색은 막는다", async () => {
  const old = { kind: "xy", traces: [{ x: "t", y: "t", style: { color: "red", width: 99 } }] };
  assert.doesNotThrow(() => P.check({ ...old, kind: "scatter" }, old));
  assert.throws(() => P.check(old), /style\.color/); // prev 없이 부르면 옛대로 엄격
  assert.throws(() => P.check({ traces: [{ x: "t", y: "t", style: { color: "blue" } }] }, old), /style\.color/);
  const m = mountPlot(old);
  m.kind.value = "scatter"; m.kind.onchange(); await settle();
  assert.equal(m.ops.length, 1, "종류 바꾸기가 저장 검사에 막히지 않는다");
  assert.equal(m.ops[0].spec.traces[0].style.color, "red"); // 저장된 값은 그대로 보존
  assert.equal(P.decorate(old, { ...P.decorOf(old), title: "T" }).traces[0].style.color, "red"); // 꾸미기 판도 손대지 않은 값은 통과
});

test("M2: 도면 위 그래프가 풀이 좌표·값을 도면 영역 화면과 같이 쓴다", async () => {
  const D = require("../web/regions/drawing.js");
  const spec = { shapes: [{ id: "a", type: "line", p1: [0, 0], p2: [10, 0] }] };
  const solved = { solve: { status: "solved", shapes: [{ id: "a", p1: [0, 0], p2: [50, 0] }] }, values: [{ id: "a", field: "label_expr", text: "7" }] };
  const sh = D.shown(spec, solved);
  assert.deepEqual(sh.spec.shapes[0].p2, [50, 0]);
  assert.equal(sh.values.length, 1);
  const frame = frameOf({ ...OLD, axes: {}, legend: null }, [{ name: "a", xy: [1, 1, 2, 2] }], { x: "mm", y: "mm" });
  const f = P.withOverlay(frame, sh.spec, { width: 640, height: 360 }, sh.values);
  assert.equal(f.overlay.bounds[2] > 50, true, "범위가 풀이 좌표 기준");
  const seen = [];
  globalThis.padDrawing = { svg: (doc, s, values) => { seen.push(values); return { attrs: {}, style: {}, setAttribute() {} }; } };
  globalThis.XMLSerializer = class { serializeToString() { return "<g/>"; } };
  try { await P.printSvg(frame, { drawing: sh.spec, values: sh.values }); } finally { delete globalThis.padDrawing; delete globalThis.XMLSerializer; }
  assert.deepEqual(seen[0], sh.values);
});

test("L1·L2: 원형 사슬 이름·범위 밖 자릿수", () => {
  assert.throws(() => P.check({ legend: { pos: "constructor" } }), /legend\.pos/);
  assert.throws(() => P.check({ axes: { x: { fmt: "toString" } } }), /fmt/);
  const f = frameOf({ axes: { x: { fmt: "fixed", digits: 150 }, y: { fmt: "sci", digits: -1 } }, legend: { pos: "__proto__" } });
  const s = P.build(f);
  assert.deepEqual([s.x.digits, s.y.digits, s.legend], [2, 2, undefined]);
});

test("L3·L4: 손대지 않은 항목은 저장값 그대로, 같으면 op 를 안 보낸다", async () => {
  const odd = { kind: "xy", traces: [{ x: "t", y: "t", style: "scatter" }], axes: { x: { minor: true, fmt: "fixed", digits: 3 }, y: { fmt: "sci", digits: 1 } } };
  assert.deepEqual(P.decorate(odd, P.decorOf(odd)), P.pick(odd));
  assert.deepEqual(P.decorate(odd, { ...P.decorOf(odd), title: "T" }).axes, odd.axes);
  const m = mountPlot(odd);
  m.apply.onclick(); await settle();
  assert.equal(m.ops.length, 0, "바뀐 것이 없으면 op 를 안 보낸다");
});

test("L7: 로그 축이면 도면 범위를 넣지 않는다", () => {
  const drawing = { shapes: [{ p1: [0, 0], p2: [200, 0] }, { c: [100, 50], r: 50 }] };
  const f = frameOf({ axes: { x: { log: true } } }, [{ name: "a", xy: [1, 1, 10, 2] }]);
  assert.equal(P.withOverlay(f, drawing, { width: 640, height: 360 }), f);
});

test("L10: 2D 캔버스로 갈 때 점 수 상한 20000", async () => {
  const { PlotRenderer } = await web("plot/renderer.js");
  globalThis.OffscreenCanvas = class { getContext() { return {}; } };
  try {
    const r = new PlotRenderer(() => {}), drawn = [];
    r.backend = { name: "webgl2", software: false };
    r.flat = { name: "canvas2d", resize() {}, draw: async (m) => { drawn.push(m.layers[0].t.length / 2); }, canvas: { transferToImageBitmap: () => ({}) } };
    const xy = Array.from({ length: 200000 }, (_, i) => i);
    await r.draw("p", 1, { width: 100, height: 100, x: { min: 0, max: 1 }, y: { min: 0, max: 1 }, series: [{ xy, kind: "line", width: 2 }] });
    assert.ok(drawn[0] <= 20001 /* decimate 가 끝점을 더함 */, `점 ${drawn[0]}`);
  } finally { delete globalThis.OffscreenCanvas; }
});

test("N1: 계열 줄 빼고 적용 → 되돌리기(update) → 다시 적용해도 줄이 제 계열의 axis·style 을 쓴다", async () => {
  const A = { x: "a", y: "a", name: "A", axis: "y2", style: { color: "#aa0000", width: 4 } }, B = { x: "b", y: "b", name: "B", style: { color: "#00bb00" } }, C = { x: "c", y: "c", name: "C" };
  const m = mountPlot({ kind: "xy", traces: [A, B, C] });
  m.rows.children[0].remove();
  m.apply.onclick(); await settle();
  assert.equal(m.ops[0].spec.traces.length, 2);
  assert.equal(m.rows.children.length, 2, "저장 뒤 줄이 저장 본문 [B, C] 로 다시 만들어짐");
  m.row.view.spec = { kind: "xy", traces: [A, B, C] }; P.def.update(m.row); // 되돌리기
  assert.equal(m.rows.children.length, 3, "되돌리기 뒤 줄 수가 본문과 같다");
  const nameB = m.rows.children[1].querySelectorAll("input").find((i) => i.dataset.key === "name"); nameB.value = "B2";
  m.apply.onclick(); await settle();
  assert.deepEqual(m.ops[1].spec.traces, [A, { ...B, name: "B2" }, C]);
  // 고치는 중에 다른 곳 편집이 오면 치던 글은 그대로 두고, 본문이 달라졌으면 적용을 막고 줄을 새로 만든다
  m.rows.children[1].querySelectorAll("input").find((i) => i.dataset.key === "name").value = "치던 글";
  m.row.view.spec = { kind: "xy", traces: [C] }; P.def.update(m.row);
  assert.equal(m.rows.children.length, 3, "고친 칸이 있으면 줄을 안 바꾼다");
  m.apply.onclick(); await settle();
  assert.equal(m.ops.length, 2, "본문이 바뀐 채로는 저장하지 않는다");
  assert.equal(m.rows.children.length, 1);
});

test("N2: 꾸미기 판을 채운 직후 브라우저가 정리한 값은 손대지 않은 것으로 본다", async () => {
  const spec = { kind: "xy", traces: [{ x: "t", y: "t", style: { color: "#FF0000", width: "3" } }, { x: "t", y: "2*t", style: { color: "red" } }], axes: { x: { fmt: "fixed", digits: "3" } } };
  const m = mountPlot(spec, {}, true);
  const btn = m.deco.querySelectorAll("button").at(-1);
  btn.onclick(); await settle();
  assert.equal(m.ops.length, 0, "아무것도 안 바꾸고 적용하면 op 가 안 나간다");
  const colors = m.deco.querySelectorAll("input").filter((i) => i.type === "color");
  colors[1].value = "#123456"; colors[1].dataset.touched = "1";
  btn.onclick(); await settle();
  assert.equal(m.ops[0].spec.traces[1].style.color, "#123456");
  assert.equal(m.ops[0].spec.traces[0].style.color, "#FF0000", "손대지 않은 대문자 색은 그대로");
});

test("N4: 저장된 legend.show·minor·overlay 이상값은 편집 저장을 막지 않는다", () => {
  const odd = { legend: { show: 1 }, axes: { x: { minor: "y" }, overlay: { drawing: "" } }, traces: [{ x: "t", y: "t" }] };
  assert.doesNotThrow(() => P.check({ ...odd, kind: "scatter" }, odd));
  assert.throws(() => P.check({ ...odd, legend: { show: 2 } }, odd), /legend\.show/);
  assert.throws(() => P.check({ ...odd, axes: { ...odd.axes, overlay: { drawing: 5 } } }, odd), /overlay/);
});
