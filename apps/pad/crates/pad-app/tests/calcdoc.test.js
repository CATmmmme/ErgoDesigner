// 계산기 팩의 카드·계산서 영역(web/regions/calcdoc.js, R0768): 아홉 조각 · 모르는 조각 · 쪽 나눔 · 다시 열기 정보.
// 실행: node --test crates/pad-app/tests/calcdoc.test.js — 값은 모두 지어낸 것이다.
const test = require("node:test");
const assert = require("node:assert/strict");
const { Element } = require("./common/fake_dom.cjs");
globalThis.padKinds = require("../web/kinds.js");
globalThis.padSelView = { sanitizeSvg: (doc, text) => (text.includes("나쁨") ? null : Object.assign(doc.createElement("svg"), { textContent: "그림" })) };
const D = require("../web/regions/calcdoc.js");

Object.defineProperty(Element.prototype, "lastChild", { configurable: true, get() { return this.children.at(-1) ?? null; } });
const document = { createElement(tag) { return new Element(tag, this); } };
const flat = (n) => [n.textContent, ...n.children.map(flat)].filter(Boolean).join(" ").trim();
const all = (n, pred, out = []) => { if (pred(n)) out.push(n); for (const c of n.children) all(c, pred, out); return out; };
const cls = (c) => (n) => n.className.split(" ").includes(c);
const spec = (over = {}) => ({ v: 1, title: "표본 이송축", label: "표본 계산기", source: { tool: "sample_calc", calc_id: "c-1", format: 3, state: { x: 1 } }, card: [{ k: "text", text: "카드" }], report: [{ k: "text", text: "계산서" }], pack: "PACK v0", saved_at: "2026-12-30 09:00", ...over });
const sheet = (report) => D.print(document, { spec: spec({ report }) });
function card(over) {
  const body = document.createElement("div");
  const row = { body, out: document.createElement("div"), view: { id: "n1", spec: spec(over) } };
  D.def.draw(row);
  return { row, body };
}

const NINE = [
  { k: "head", text: "제목 글", level: 2 }, { k: "text", text: [{ t: "C" }, { t: "0", sub: true }, { t: " 값" }], tone: "warn" },
  { k: "key", label: "주문 형번", text: "A15 +100L", badge: { text: "미완성", tone: "warn" }, note: "2세트" },
  { k: "facts", items: [{ label: "수명", text: "80.90 h", note: "기준 없음" }, { label: "예압", text: "보통", tone: "draft" }] },
  { k: "table", cols: ["블록", { text: "가속", align: "right" }], rows: [["P1", { text: "80.9", strong: true }]] },
  { k: "list", title: "주의", items: ["첫 주의", "둘째 주의"], fold: true }, { k: "step", name: "가속도", ref: "A1-0", expr: "a = V / t = 2^3", result: "5" },
  { k: "fig", svg: "<svg/>", caption: "배치 그림" }, { k: "page" },
];
const WORDS = ["제목 글", "C 0 값", "주문 형번", "A15 +100L", "미완성", "2세트", "80.90 h", "기준 없음", "보통", "가속", "80.9", "첫 주의", "둘째 주의", "가속도", "A1-0", "V ÷ t", "5", "배치 그림"];

test("카드와 계산서가 아홉 조각의 글을 모두 싣고 숫자를 바꾸지 않는다", () => {
  const { body } = card({ card: NINE });
  const paper = sheet(NINE).map(flat).join(" ");
  for (const w of WORDS) {
    assert.ok(flat(body).includes(w), `카드: ${w}\n${flat(body)}`);
    assert.ok(paper.includes(w), `계산서: ${w}\n${paper}`);
  }
  assert.ok(!flat(body).includes("못 그리는"));
  for (const w of ["표본 계산기", "표본 이송축", "계산기로 열기", "문서에 넣은 때 2026-12-30 09:00 · 팩 PACK v0"]) assert.ok(flat(body).includes(w), w);
  assert.equal(all(body, (n) => n.tagName === "sup")[0].textContent, "3");
  assert.equal(all(body, cls("cd-strong"))[0].textContent, "80.9");
  assert.deepEqual(all(body, cls("cd-right")).map((n) => n.textContent), ["가속", "80.9"]);
  assert.equal(all(body, (n) => n.tagName === "details").length, 1, "접는 목록은 화면에서 접힌다");
  assert.equal(sheet(NINE).flatMap((p) => all(p, (n) => n.tagName === "details")).length, 0, "인쇄에서는 펼친다");
});

test("모르는 조각은 대신 보일 글로 보이고, 몇 곳인지 맨 위에 적는다", () => {
  const pieces = [{ k: "text", text: "앞" }, { k: "model3d", alt: "3D 그림 자리" }];
  const { body } = card({ card: pieces });
  assert.match(flat(body), /못 그리는 내용 1곳.*앞.*3D 그림 자리/);
  assert.match(sheet(pieces).map(flat).join(" "), /^이 앱이 못 그리는 내용 1곳은 글로 보입니다\. 앞 3D 그림 자리/);
});

test("쪽 나눔: 첫 덩어리와 page 뒤만 새 쪽, 제목은 다음 조각과 한 덩어리, 긴 표는 머리 줄을 되풀이한다", () => {
  const rows = Array.from({ length: 30 }, (_, i) => [`r${i}`]);
  const parts = sheet([{ k: "head", text: "큰 제목" }, { k: "text", text: "글" }, { k: "page" }, { k: "head", text: "표 제목", level: 2 }, { k: "table", cols: ["줄"], rows }]);
  assert.deepEqual(parts.map((p) => p.printBreak), [true, true, false, false]);
  assert.deepEqual(parts.map((p) => p.className), ["pregion calcdoc", "pcont calcdoc", "pcont calcdoc", "pcont calcdoc"]);
  assert.match(flat(parts[0]), /큰 제목 글/);
  assert.match(flat(parts[1]), /표 제목 줄 r0/);
  assert.match(flat(parts[2]), /^줄 r12/);
  assert.match(flat(parts[3]), /^줄 r24.*팩 PACK v0$/, "맺음말은 마지막 덩어리에 붙는다");
  // 제목만 남은 끝, 연달아 나온 page
  const tail = sheet([{ k: "text", text: "글" }, { k: "page" }, { k: "page" }, { k: "head", text: "끝 제목" }]);
  assert.deepEqual(tail.map((p) => p.printBreak), [true, true]);
});

test("긴 식은 ' + ' 에서 나뉘고 이름은 첫 덩어리에만, 글은 하나도 잃지 않는다", () => {
  const expr = Array.from({ length: 600 }, (_, i) => `x${i}`).join(" + ");
  const parts = sheet([{ k: "step", name: "합", expr, result: "1" }]);
  assert.ok(parts.length > 1);
  assert.equal(parts.filter((p) => flat(p).includes("합")).length, 1);
  assert.equal(parts.flatMap((p) => all(p, cls("cd-expr"))).map((n) => n.children.map((c) => c.textContent).join("")).join(""), expr);
  const solid = "9".repeat(4000);
  assert.equal(sheet([{ k: "step", name: "긴 수", expr: solid, result: "1" }]).flatMap((p) => all(p, cls("cd-expr"))).map((n) => n.children.map((c) => c.textContent).join("")).join(""), solid);
});

test("항목 표: 짧은 값은 둘씩, 긴 값과 홀로 남은 값은 줄 전체", () => {
  const items = ["가", "나", "긴".repeat(30), "다"].map((text, i) => ({ label: `L${i}`, text }));
  const rows = all(sheet([{ k: "facts", items }])[0], (n) => n.tagName === "tr");
  assert.deepEqual(rows.map((r) => r.children.length), [4, 2, 2]);
  assert.deepEqual(rows.map((r) => r.children.at(-1).attrs.colspan), [undefined, "3", "3"]);
});

test("그림은 검사를 지난 것만 그리고, 못 지나면 설명과 알림을 남긴다", () => {
  const { body } = card({ card: [{ k: "fig", svg: "<나쁨/>", caption: "배치" }] });
  assert.match(flat(body), /그림을 그리지 못했습니다 배치/);
});

test("망가진 영역도 던지지 않고, 문서의 내용을 지우지 않는다고 알린다", () => {
  for (const bad of [{ card: null }, { card: "x" }, { card: [null, { k: "table" }, { k: "facts", items: [null] }, { k: "text", text: { t: 1 } }] }]) card(bad);
  assert.match(flat(card({ card: [] }).body), /보존합니다/);
  assert.equal(sheet(null).length, 1);
  for (const p of [{ k: "table" }, { k: "list" }, { k: "step" }, { k: "key" }, {}]) sheet([p]);
});

test("카드를 누르면 다시 열고, 바뀐 영역만 다시 그린다", () => {
  const opened = [];
  D.connect({ open: (id) => opened.push(id) });
  const { row, body } = card({ card: NINE });
  const box = body.children[0];
  box.fire("click");
  let stopped = 0;
  all(body, (n) => n.tagName === "button")[0].fire("click", { stopPropagation: () => { stopped += 1; } });
  assert.deepEqual([opened, stopped], [["n1", "n1"], 1]);
  const was = box.children[0];
  D.def.update(row);
  assert.equal(box.children[0], was);
  row.view.spec = spec({ title: "고친 이름" });
  D.def.update(row);
  assert.match(flat(body), /고친 이름/);
  D.connect(null);
  assert.deepEqual(D.linkInfo("n1", spec()), { regionId: "n1", tool: "sample_calc", calcId: "c-1", format: 3, state: { x: 1 }, title: "표본 이송축", savedAt: "2026-12-30 09:00" });
});
