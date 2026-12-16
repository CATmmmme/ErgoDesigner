// web/toc.js·print.js paginateDoc 시험(P2-X3, 계획서 Q-H): 쪽 나눔·머리글/바닥글·쪽 번호 n/N·첫 쪽 다름·자동 목차 쪽 번호가 실제 쪽과 일치하는지.
// 높이는 줄마다 정해 주는 가짜 measure 를 쓴다(실제 레이아웃은 Edge 인쇄 시험이 본다). 실행: node --test crates/pad-app/tests/print_pages.test.js
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");

class Dom {
  constructor(tag) {
    this.tag = tag;
    this.children = [];
    this.attrs = {};
    this.className = "";
    this.own = "";
    this.style = {};
  }
  append(...xs) {
    for (const x of xs) this.children.push(...(x.tag === "#frag" ? x.children : [x]));
  }
  setAttribute(k, v) {
    this.attrs[k] = v;
  }
  set textContent(v) {
    this.own = v;
    this.children = [];
  }
  get textContent() {
    return this.own + this.children.map((c) => c.textContent).join("");
  }
  all(cls, out = []) {
    for (const c of this.children) {
      if (c.className.split(" ").includes(cls)) out.push(c);
      c.all(cls, out);
    }
    return out;
  }
}
require("./common/readonly_guard.cjs").guardReadonly(Dom);
const document = { createElement: (t) => new Dom(t), createDocumentFragment: () => new Dom("#frag") };

let toc, print;
test.before(async () => {
  globalThis.padKinds = require("../web/kinds.js");
  const url = (f) => `file:///${path.join(__dirname, "..", "web", f).replaceAll("\\", "/")}`;
  toc = await import(url("toc.js"));
  print = await import(url("print.js"));
});

const h = (level, text) => ({ type: "heading", attrs: { level }, content: [{ type: "text", text }] });
const region = (id, tags = [], headings = []) => ({ id, kind: "text", tags, body: { type: "doc", content: headings.map(([l, t]) => h(l, t)) } });
const AVAIL = () => toc.bodyHeightPx(297);

// 줄 n 개를 root 에 만들고 높이표로 나눈다.
function run(regions, heights, summary = {}, measure = (row) => row.height) {
  const root = new Dom("main");
  const rows = regions.map((r, i) => {
    const row = new Dom("div");
    row.className = "pregion";
    row.height = heights[i];
    row.setAttribute("data-region", r.id);
    return row;
  });
  root.append(...rows);
  const out = print.paginateDoc({ title: "계산서", saved_ms: new Date(2026, 10, 9, 12).getTime(), page: { height_mm: 297 }, regions, ...summary }, root, { document, measure });
  return { root, out };
}
const pagesOf = (root) => root.all("ppage");
const band = (pg, which) => pg.all(which)[0].children.map((s) => s.textContent);

test("golden: 쪽 높이 계산은 A4(297 mm) - 여백 2×15 - 띠 2×8 - 여유 1 = 250 mm", () => {
  assert.ok(Math.abs(toc.bodyHeightPx(297) - (250 * 96) / 25.4) < 1e-9);
});

test("golden: 기본 머리/바닥(Q-H ①) — 왼쪽 제목·오른쪽 '쪽 n / N'·바닥 왼쪽 저장 날짜 YYYY-MM-DD", () => {
  const a = AVAIL();
  const { root, out } = run([region("a"), region("b"), region("c")], [a * 0.6, a * 0.6, a * 0.3]);
  assert.equal(out.pages, 2); // a | b+c
  const pg = pagesOf(root);
  assert.deepEqual(band(pg[0], "phf-head"), ["계산서", "", "쪽 1 / 2"]);
  assert.deepEqual(band(pg[1], "phf-head"), ["계산서", "", "쪽 2 / 2"]);
  assert.deepEqual(band(pg[1], "phf-foot"), ["2026-11-09", "", ""]);
  assert.deepEqual(pg[1].all("pbody")[0].children.map((r) => r.attrs["data-region"]), ["b", "c"]);
});

test("regression: 목차 쪽 번호는 그 제목이 실제로 놓인 쪽과 같다(쪽 나눔 태그 포함)", () => {
  const a = AVAIL();
  const regions = [region("t", ["목차"]), region("a", [], [[1, "서론"]]), region("b", ["쪽나눔"], [[1, "본론"], [2, "세부"]]), region("c", [], [[1, "결론"]])];
  const { root, out } = run(regions, [a * 0.2, a * 0.3, a * 0.3, a * 0.9]);
  // 목차+서론 | 본론(쪽 나눔) | 결론(안 들어가 다음 쪽)
  assert.deepEqual(out.start, [1, 1, 2, 3]);
  const rows = root.all("toc-row").map((r) => r.children.map((c) => c.textContent));
  assert.deepEqual(rows, [["서론", "1"], ["본론", "2"], ["세부", "2"], ["결론", "3"]]);
  const where = (id) => pagesOf(root).findIndex((pg) => pg.all("pregion").some((r) => r.attrs["data-region"] === id)) + 1;
  assert.equal(where("b"), 2);
  assert.equal(where("c"), 3);
  assert.equal(root.all("toc-row")[3].className, "toc-row l1");
  assert.equal(root.all("toc-row")[2].className, "toc-row l2");
});

test("golden: 첫 쪽 다름 — 1쪽은 first 칸, 나머지는 기본 칸", () => {
  const a = AVAIL();
  const hf = { header: { right: "쪽 {page} / {pages}" }, footer: {}, first_page_different: true, first: { header: { center: "표지" } } };
  const { root } = run([region("a"), region("b")], [a * 0.8, a * 0.8], { header_footer: hf });
  const pg = pagesOf(root);
  assert.deepEqual(band(pg[0], "phf-head"), ["", "표지", ""]);
  assert.deepEqual(band(pg[1], "phf-head"), ["", "", "쪽 2 / 2"]);
});

test("edge: 비움(false·enabled:false)이면 띠는 있어도 글이 없고, JSON 글 원문도 읽는다", () => {
  const a = AVAIL();
  for (const hf of [false, null, { enabled: false }]) {
    const { root } = run([region("a")], [a * 0.1], { header_footer: hf });
    assert.deepEqual(band(pagesOf(root)[0], "phf-head"), ["", "", ""]);
  }
  const { root } = run([region("a")], [a * 0.1], { header_footer: JSON.stringify({ header: "머리말" }) });
  assert.deepEqual(band(pagesOf(root)[0], "phf-head"), ["머리말", "", ""]);
});

test("edge: 빈 문서는 1쪽, 첫 영역의 쪽 나눔은 빈 쪽을 만들지 않는다, 쪽보다 큰 영역은 여러 쪽을 쓴다", () => {
  assert.deepEqual(toc.paginate([], 100), { start: [], pages: 1 });
  assert.deepEqual(toc.paginate([{ h: 10, brk: true }, { h: 10, brk: false }], 100), { start: [1, 1], pages: 1 });
  assert.deepEqual(toc.paginate([{ h: 250, brk: false }, { h: 10, brk: false }], 100), { start: [1, 3], pages: 3 });
  assert.deepEqual(toc.paginate([{ h: 100, brk: false }, { h: 1, brk: false }], 100), { start: [1, 2], pages: 2 });
});

test("edge: 연속 보기는 쪽 상자·머리글 없이 흐르고 목차 쪽 번호는 비운다", () => {
  const a = AVAIL();
  const regions = [region("t", ["목차"]), region("a", [], [[1, "서론"]])];
  const { root, out } = run(regions, [a, a], { header_footer: { continuous: true } });
  assert.equal(out.pages, 0);
  assert.equal(pagesOf(root).length, 0);
  assert.equal(root.className, "continuous");
  assert.equal(root.all("toc-num")[0].textContent, "");
});

test("edge: 제목 추출 — 인라인 수식은 latex, 빈 제목은 건너뜀, 중첩 안 제목도 찾는다", () => {
  const body = { type: "doc", content: [{ type: "blockquote", content: [h(2, "안쪽")] }, { type: "heading", attrs: { level: 1 }, content: [{ type: "text", text: "힘 " }, { type: "math_inline", attrs: { latex: "F" } }] }, { type: "heading", attrs: { level: 3 }, content: [] }] };
  assert.deepEqual(toc.headingsOfBody(body), [{ level: 2, text: "안쪽" }, { level: 1, text: "힘 F" }]);
});

// ---- 자유 배치 구역(R-pad-canvas): 화면 자리(mm) 그대로 찍고, 쪽 끝에 걸치는 영역은 다음 쪽 맨 위로 ----
const MM = 96 / 25.4;
const A = () => toc.bodyHeightPx(297) / MM; // 쪽 본문 높이 mm(250)
const placed = (id, canvas) => ({ ...region(id), section: "c", canvas });

test("layoutCanvas: 쪽 안은 화면 자리 그대로, 걸치면 다음 쪽 맨 위, 쪽보다 큰 영역은 이어서 쪽 수를 늘린다", () => {
  assert.deepEqual(toc.layoutCanvas([], 250), { pages: 1, at: [] });
  assert.deepEqual(toc.layoutCanvas([{ y: 10, h: 50 }, { y: 240, h: 30 }, { y: 260, h: 10 }], 250), { pages: 2, at: [{ page: 0, top: 10 }, { page: 1, top: 0 }, { page: 1, top: 10 }] });
  assert.deepEqual(toc.layoutCanvas([{ y: 0, h: 600 }], 250).pages, 3);
  assert.deepEqual(toc.layoutCanvas([{ y: 0, h: 250 }], 250), { pages: 1, at: [{ page: 0, top: 0 }] });
});

test("paginateDoc 자유 배치: 구역 한 덩이는 새 쪽에서 시작해 x·top·width 가 mm 로 붙고 쪽 번호는 놓인 쪽을 따른다", () => {
  const a = A();
  const regions = [region("f"), placed("c1", { x: 10, y: 5, w: 100, h: 40 }), placed("c2", { x: 20, y: a - 10, w: 60, h: 30 }), region("g")];
  const heights = [100, 40 * MM, 30 * MM, 100];
  const { root, out } = run(regions, heights, { sections: [{ id: "c", kind: "canvas" }] });
  assert.equal(out.pages, 4, "흐름 1쪽 + 자유 배치 2쪽(c2 가 걸쳐 다음 쪽) + 흐름 1쪽");
  const bodies = root.all("pbody");
  const at = (id) => bodies.findIndex((b) => b.children.some((r) => r.attrs["data-region"] === id)) + 1;
  assert.deepEqual(["f", "c1", "c2", "g"].map(at), [1, 2, 3, 4]);
  const c1 = bodies[1].children[0], c2 = bodies[2].children[0];
  assert.deepEqual([c1.style.left, c1.style.top, c1.style.width, c1.style.position], ["10mm", "5mm", "100mm", "absolute"]);
  assert.deepEqual([c2.style.left, c2.style.top], ["20mm", "0mm"]);
  assert.ok(c1.className.includes("pcanvas-item"));
});

test("paginateDoc 자유 배치: 흐름 구역이거나 자리가 없으면 지금처럼 흐름, 연속 보기는 relative 상자 안 절대 위치", () => {
  const a = A();
  const flow = run([placed("c1", { x: 1, y: 2, w: 3, h: 4 }), region("g")], [100, 100], { sections: [{ id: "c", kind: "flow" }] });
  assert.equal(flow.out.pages, 1);
  assert.equal(flow.root.all("pbody")[0].children[0].style.position, undefined);
  const none = run([{ ...region("n"), section: "c", canvas: null }], [100], { sections: [{ id: "c", kind: "canvas" }] });
  assert.equal(none.out.pages, 1);
  const cont = run([placed("c1", { x: 10, y: 5, w: 100, h: 40 })], [40 * MM], { sections: [{ id: "c", kind: "canvas" }], header_footer: { continuous: true } });
  const box = cont.root.all("pcanvas")[0];
  assert.equal(box.style.minHeight, "45mm");
  assert.equal(box.children[0].style.top, "5mm");
});

// ---- 자유 배치 1회차 결함 반영(R-pad-canvas 2차) ----
test("stackFree: 자리 없는 영역만 맨 아래 빈 자리에 쌓고, 바닥은 저장 높이가 아니라 잰 높이로 잡는다(4번)", () => {
  const rect = { x: 10, y: 20, w: 80, h: 20 };
  const got = toc.stackFree([{ id: "a", canvas: rect, h: 80 }, { id: "n", canvas: null, h: 12.26 }, { id: "m", canvas: null }]);
  assert.deepEqual([...got], [["n", { x: 0, y: 105, w: 170, h: 12.3 }], ["m", { x: 0, y: 122.3, w: 170, h: 20 }]]);
  assert.equal(toc.stackFree([{ id: "a", canvas: rect }]).size, 0);
  assert.deepEqual(toc.stackFree([{ id: "n", canvas: null, h: 10 }]).get("n"), { x: 0, y: 0, w: 170, h: 10 });
});

test("paginateDoc 자유 배치: 자리 없는 영역은 잰 높이로 맨 아래에 놓이고 문서·편집은 건드리지 않는다(1·2·3·4번 인쇄 쪽)", () => {
  const regions = [placed("c1", { x: 10, y: 20, w: 80, h: 20 }), { ...region("n"), section: "c", canvas: null }];
  const { root } = run(regions, [80 * MM, 30 * MM], { sections: [{ id: "c", kind: "canvas" }] });
  const n = root.all("pbody")[0].children.find((r) => r.attrs["data-region"] === "n");
  assert.deepEqual([n.style.position, n.style.left, n.style.top, n.style.width], ["absolute", "0mm", "105mm", "170mm"]);
  assert.equal(regions[1].canvas, null);
});

test("paginateDoc 자유 배치: 쪽보다 큰 영역은 덩이에서 빼 구역 뒤에 흐름으로 찍는다 — 절대 위치가 머리·바닥글을 덮지 않는다(5번)", () => {
  const regions = [placed("c1", { x: 0, y: 0, w: 100, h: 40 }), placed("big", { x: 20, y: 50, w: 100, h: 60 })];
  const { root, out } = run(regions, [40 * MM, 600 * MM], { sections: [{ id: "c", kind: "canvas" }] });
  assert.equal(out.pages, 4, "덩이 1쪽 + 큰 영역 3쪽");
  const bodies = root.all("pbody");
  const big = bodies[1].children.find((r) => r.attrs["data-region"] === "big");
  assert.ok(big, "큰 영역은 둘째 쪽 본문에서 시작");
  assert.notEqual(big.style.position, "absolute");
  assert.deepEqual([big.style.marginLeft, big.style.width], ["20mm", "100mm"]);
  assert.equal(bodies[0].children[0].attrs["data-region"], "c1");
  assert.equal(bodies[0].children[0].style.position, "absolute");
});

test("paginateDoc 자유 배치: 정수 쪽 수로 세어 27쪽 구역이 28쪽이 되지 않는다(10번)", () => {
  const { out } = run([placed("far", { x: 0, y: 6500, w: 100, h: 20 })], [20 * MM], { sections: [{ id: "c", kind: "canvas" }] });
  assert.equal(out.pages, 27);
  assert.equal(toc.paginate([{ h: 27 * 1234.5678, pages: 27, brk: true }], 1234.5678).pages, 27);
});

test("paginateDoc 자유 배치: 높이를 잴 때 이미 border-box 라 위아래 패딩이 더해지지 않는다 — A4 y=0,h=250mm 는 큰 영역이 아니고 y=10,h=240mm 는 첫 쪽(회귀)", () => {
  // 가짜 measure: min-height 에 CSS 패딩 8px 을 상자 모델대로 더한다(content-box 일 때만)
  const measure = (row) => parseFloat(row.style.minHeight) * MM + (row.style.boxSizing === "border-box" ? 0 : 8);
  for (const [y, hh] of [[0, 250], [10, 240]]) {
    const { root, out } = run([placed("c", { x: 0, y, w: 100, h: hh })], [0], { sections: [{ id: "c", kind: "canvas" }] }, measure);
    const item = root.all("pbody")[0].children.find((r) => r.attrs["data-region"] === "c");
    assert.ok(item, `y=${y} h=${hh}: 첫 쪽에 남는다`);
    assert.equal(item.style.position, "absolute", "큰 영역으로 빠지지 않는다");
    assert.equal(out.pages, 1);
  }
});

// ---- 흐름 구역 영역 크기(R-pad-flowsize): 정한 폭·최소 높이로 찍고 쪽 폭을 넘지 않게, 위치는 흐름 그대로 ----
test("paginateDoc 흐름 크기: width·minHeight·max-width 100% 만 붙고 absolute 는 없으며 자유 배치 구역 영역은 그대로", () => {
  const sized = run([{ ...placed("c1", { x: 0, y: 0, w: 400, h: 30 }), section: "f" }, { ...region("g"), section: "f" }], [100, 100], { sections: [{ id: "f", kind: "flow" }] });
  const [r1, r2] = sized.root.all("pbody")[0].children;
  assert.deepEqual([r1.style.width, r1.style.maxWidth, r1.style.minHeight, r1.style.position], ["400mm", "100%", "30mm", undefined]);
  assert.equal(r2.style.width, undefined, "크기를 안 정한 영역은 그대로");
  assert.equal(sized.out.pages, 1);
});
