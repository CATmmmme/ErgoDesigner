// 구매품북 카드 계산 칸(R0737 1b) 화면 시험: 줄 판정(marks·mark_parts·mark_notes)·calc 열·항목 bk_* 요약·bk_none 한 줄, 입력이 없으면 예전 DOM 그대로.
// 표본: fixtures/partcalc_deep_groove.json — 선정기 가지 partbook-calc 의 정답지(handbook_cases.jsonl partbook:calc 첫 사례, 지어낸 가상 카드)에서 표 세 줄과 bk_* 항목만 자른 응답.
// 실행: node --test crates/pad-app/tests/partcalc_view.test.js
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");

const view = require("../web/selectorview.js");
const clone = (x) => JSON.parse(JSON.stringify(x));

// ---- 가짜 DOM(요소·속성·글만) ----
class Node {
  constructor(tag, ns) { this.tag = tag; this.ns = ns; this.children = []; this.attrs = {}; this.className = ""; this.own = ""; this.dataset = {}; this.listeners = {}; this.style = {}; this.hidden = false; this.open = false; }
  append(...xs) { this.children.push(...xs.map((x) => (typeof x === "string" ? Object.assign(new Node("#text"), { own: x }) : x))); }
  setAttribute(k, v) { this.attrs[k] = String(v); if (k === "class") this.className = String(v); }
  removeAttribute(k) { delete this.attrs[k]; }
  addEventListener(t, f) { this.listeners[t] = f; }
  focus() { Node.active = this; }
  set textContent(v) { this.own = String(v); this.children = []; }
  get textContent() { return this.own + this.children.map((c) => c.textContent).join(""); }
}
const doc = { createElement: (t) => new Node(t), createElementNS: (ns, t) => new Node(t, ns), createTextNode: (t) => Object.assign(new Node("#text"), { own: t }) };
const all = (n, out = []) => (out.push(n), n.children.forEach((c) => all(c, out)), out);
const byClass = (n, c) => all(n).filter((e) => String(e.className).split(" ").includes(c));
const texts = (n, c) => byClass(n, c).map((e) => e.textContent);
const FXP = JSON.parse(fs.readFileSync(path.join(__dirname, "fixtures", "partcalc_deep_groove.json"), "utf8")).report;
const strip = (rep) => { // 계산 입력이 없을 때의 응답: 새 키가 하나도 없다
  const r = clone(rep);
  r.items = r.items.filter((i) => !i.key.startsWith("bk_"));
  for (const t of r.card.tables) for (const k of ["marks", "mark_parts", "mark_notes", "calc"]) delete t[k];
  return r;
};
const sig = (b) => all(b).map((n) => `${n.tag}.${n.className}|${n.own}`).join("\n");

test("입력 없음: 계산 키가 없는 응답은 판정·계산 열·요약이 하나도 안 생기고 표 칸 수가 예전과 같다(화면·인쇄)", () => {
  for (const opts of [{ pick: {} }, {}]) {
    const box = view.drawCard(doc, strip(FXP), opts);
    for (const c of ["hb-judge", "hb-j", "hb-calc", "hb-calc-v", "hb-why"]) assert.equal(byClass(box, c).length, 0, c);
    const cols = FXP.card.tables[0].columns.length;
    const head = byClass(box, "sel-head")[0];
    assert.equal(head.children.length, cols);
  }
});

test("줄 판정: marks 가 있으면 줄마다 판정 글자(충족 ✓·미달 ✗·판정 못 함 –)가 나오고 색만으로 주지 않는다", () => {
  const t = FXP.card.tables[0];
  for (const opts of [{ pick: {} }, {}]) {
    const box = view.drawCard(doc, FXP, opts);
    const chips = byClass(box, "hb-j");
    assert.equal(chips.length, t.rows.length);
    assert.deepEqual(chips.map((c) => c.textContent), t.marks.map((m) => ({ "충족": "✓ 충족", "미달": "✗ 미달" }[m] || "– 판정 못 함")));
    assert.deepEqual(chips.map((c) => c.className), t.marks.map((m) => `hb-j hb-j-${{ "충족": "ok", "미달": "ng" }[m] || "na"}`));
    // 표 머리: 원래 열 + 판정 + calc 열(P·필요 Cr·Lh·fh·fs), 줄마다 칸 수가 머리와 같다
    const heads = byClass(byClass(box, "hb-grid")[0], "sel-head")[0].children.map((h) => h.textContent);
    assert.deepEqual(heads, [...t.columns, "판정", ...t.calc.columns]);
    const trs = all(byClass(box, "hb-grid")[0]).filter((n) => n.tag === "tr" && n.className !== "sel-head");
    assert.ok(trs.every((r) => r.children.length === heads.length));
    // calc 값: null 은 "–", 수는 천 단위 쉼표·1000 이상은 정수·그 밑은 소수 셋째 자리까지
    const v = byClass(trs[0], "hb-calc-v").map((c) => c.textContent);
    assert.deepEqual(v, ["2,500", "–", "32,000", "4", "7.2"]);
  }
});

test("줄 판정: 화면은 판정 글자를 누르면 세 갈래·근거 한 줄이 펼치고(details), 인쇄는 전부 이어서 찍는다", () => {
  const t = FXP.card.tables[0];
  const live = view.drawCard(doc, FXP, { pick: {} });
  const whys = byClass(live, "hb-why");
  assert.equal(whys.length, t.rows.length);
  assert.equal(whys[1].children[0].tag, "summary");
  assert.deepEqual(texts(whys[1], "hb-why-t"), ["속도 ✓ 충족", t.mark_notes[1]]);
  const print = view.drawCard(doc, FXP, {});
  assert.equal(byClass(print, "hb-why").length, 0);
  assert.deepEqual(texts(print, "hb-why-t").slice(0, 2), ["속도 – 판정 못 함", t.mark_notes[0]]);
  // 세 갈래 글 순서: 수명·속도·정적
  assert.equal(view.drawCard(doc, { ...FXP, card: { ...FXP.card, tables: [{ ...t, mark_parts: [{ static: "미달", life: "충족", speed: "판정 못 함" }, {}, {}] }] } }, {}).textContent.includes("수명 ✓ 충족 · 속도 – 판정 못 함 · 정적 ✗ 미달"), true);
});

test("계산 요약: 항목 bk_* 값 한 줄 + 계산 근거(화면은 접힘, 인쇄는 글)", () => {
  const live = view.drawCard(doc, FXP, { pick: {} });
  const line = texts(live, "hb-calc-line");
  assert.equal(line.length, 1);
  assert.ok(line[0].includes("2,500") && line[0].includes("충족 1줄"));
  assert.equal(byClass(live, "hb-calc-basis").length, 1);
  assert.equal(texts(live, "hb-calc-basis-sum")[0], "계산 근거");
  const print = view.drawCard(doc, FXP, {});
  assert.ok(texts(print, "hb-note").some((x) => x.startsWith("계산 근거: P = X·Fr")));
});

test("근거 없음: bk_none 이면 한 줄만 보이고 표는 예전 모양(판정 열 없음)", () => {
  const rep = strip(FXP);
  rep.items = [{ key: "bk_none", name: "계산 칸", value_text: "근거 없음", note: "이 카드에는 베어링 수명 계산 칸이 없습니다(깊은홈 볼·테이퍼 롤러·베어링 유닛 카드만)." }];
  for (const opts of [{ pick: {} }, {}]) {
    const box = view.drawCard(doc, rep, opts);
    assert.deepEqual(texts(box, "hb-calc-none"), ["계산 칸 — 근거 없음. 이 카드에는 베어링 수명 계산 칸이 없습니다(깊은홈 볼·테이퍼 롤러·베어링 유닛 카드만)."]);
    assert.equal(byClass(box, "hb-j").length, 0);
    assert.equal(byClass(box, "hb-calc-line").length, 0);
  }
});

test("모양이 틀린 판정·calc 는 건너뛴다: marks 비거나 배열 아님이면 예전 표, calc 가 없으면 판정 열만", () => {
  const base = strip(FXP);
  const orig = sig(view.drawCard(doc, base, { pick: {} }));
  for (const marks of [[], null, "충족", {}]) {
    const r = clone(base); r.card.tables[0].marks = marks;
    assert.equal(sig(view.drawCard(doc, r, { pick: {} })), orig, JSON.stringify(marks));
  }
  const r = clone(FXP); delete r.card.tables[0].calc;
  const heads = byClass(byClass(view.drawCard(doc, r, {}), "hb-grid")[0], "sel-head")[0].children.map((h) => h.textContent);
  assert.deepEqual(heads, [...FXP.card.tables[0].columns, "판정"]);
});
