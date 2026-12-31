// 교재 인용 영역(web/regions/cite.js)·대화상자 순수 부분(web/books/cite_dialog.js)·틀 답 검사(web/books/state.js) 시험. 실행: node --test crates/pad-app/tests/cite_region.test.js
// 자료는 모두 지어낸 것이다(사용자 자료·사내 자료 없음). 실제 DOMParser 정화와 화면은 books_screen.mjs(실제 Chrome)가 본다.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { Element } = require("./common/fake_dom.cjs");

const kinds = require("../web/kinds.js");
globalThis.padKinds = kinds;
globalThis.padBookState = require("../web/books/state.js");
const cite = require("../web/regions/cite.js");
const D = require("../web/books/cite_dialog.js");
const S = globalThis.padBookState;

const document = { createElement(tag) { return new Element(tag, this); } };
const flat = (n) => (n.textContent || "") + (n.children || []).map(flat).join(" ");
const findAll = (n, pred, out = []) => { if (pred(n)) out.push(n); for (const c of n.children || []) findAll(c, pred, out); return out; };

const SPEC = {
  v: 1, use: "접촉 응력 확인",
  book: { pack: "BOOK", pack_version: "v0.1.0", book: "physbook", book_title: "물리역학", chapter: "hertz", chapter_title: "① 헤르츠 접촉", chapter_sha256: "a".repeat(64) },
  items: [{ anchor: "step4", kind: "step", title: "④ 점접촉 공식", text: "본문 글", eqs: [{ id: "eq-hertz-a", text: "a = (3FR/4E*)^(1/3)", tex: "", note: "출처 식" }], figure_svg: "<svg xmlns=\"http://www.w3.org/2000/svg\"><circle r=\"3\"/></svg>" }, { anchor: "step5", kind: "step", title: "⑤ 선접촉", text: "", eqs: [] }],
  values: [{ id: "F", label: "하중 F", unit: "N", value: 100, shown: "100 N", role: "in" }, { id: "a", label: "접촉 반폭 a", unit: "mm", value: 0.149, shown: "0.149 mm", role: "out" }],
  refs: [{ book: "지어낸 문헌 A", where: "3장", url: "", checked: false, note: "원문 열람 못 함" }, { book: "지어낸 문헌 B", where: "", url: "", checked: true, note: "" }],
  cited_at: "2026-12-07 02:10",
};

function setup(spec = SPEC, edit) {
  const ops = [];
  const row = { view: { id: "c1", kind: "cite", spec }, out: new Element("output", document), body: document.createElement("div"), edit: edit || (async (op) => { ops.push(op); return true; }) };
  cite.def.draw(row);
  return { row, ops };
}

test("golden: 칩 줄은 교재·장·첫 단계(외 n)·판 — 활용 한 줄과 값 칩(입력→결과)", () => {
  assert.deepEqual(cite.chipTexts(SPEC), ["물리역학", "① 헤르츠 접촉", "④ 점접촉 공식 외 1", "판 v0.1.0"]);
  const { row } = setup();
  const text = flat(row.body);
  assert.match(text, /하중 F 100 N/);
  assert.match(text, /→/);
  assert.match(text, /접촉 반폭 a 0\.149 mm/);
  const chips = findAll(row.body, (n) => /^cite-chip /.test(n.className));
  assert.deepEqual(chips.map((c) => c.className), ["cite-chip direct", "cite-chip result"]);
  assert.equal(row.out.hidden, true);
  assert.equal(row.mode, "keep");
});

test("golden: 활용 칸을 고치면 kind op 한 개 — 전체 spec 에 use 만 바뀐다", async () => {
  const { row, ops } = setup();
  const input = findAll(row.body, (n) => n.tagName === "input")[0];
  input.value = "새 활용";
  input.fire("blur");
  await new Promise((r) => setTimeout(r, 0));
  assert.equal(ops.length, 1);
  assert.deepEqual(ops[0], { op: "kind", kind: "cite", region: "c1", spec: { ...SPEC, use: "새 활용" } });
  input.fire("blur"); // 같은 글이면 다시 보내지 않는다
  await new Promise((r) => setTimeout(r, 0));
  assert.equal(ops.length, 1);
});

test("edge: 응답이 같은 spec 이면 다시 그리지 않고, 바뀌면 그린다", () => {
  const { row } = setup();
  const before = row.body.children[0].children[1].children[0];
  cite.def.update(row);
  assert.equal(row.body.children[0].children[1].children[0], before);
  row.view = { ...row.view, spec: { ...SPEC, use: "다른 글" } };
  cite.def.update(row);
  assert.notEqual(row.body.children[0].children[1].children[0], before);
});

test("golden: 상태 판정 — 같은 판·바뀜·팩 없음·앵커 사라짐·별칭·읽기 실패(4-5 표)", () => {
  assert.deepEqual([cite.judge(SPEC, { state: "same", anchors: { present: ["step4", "step5"], missing: [], alias: {} } })].map((j) => [j.chip, j.openOk]), [["", true]]);
  const changed = cite.judge(SPEC, { state: "changed", anchors: { present: ["step4"], missing: [], alias: {} } });
  assert.equal(changed.chip, "교재가 바뀌었어요 — 인용 당시 글");
  const miss = cite.judge(SPEC, { state: "missing" });
  assert.deepEqual([miss.chip, miss.openOk], ["팩 없음", false]);
  assert.match(miss.hint, /BOOK\) 팩이 제공되지 않아/);
  assert.doesNotMatch(miss.hint, /가져오/);
  const gone = cite.judge(SPEC, { state: "same", anchors: { present: [], missing: ["step4"], alias: {} } });
  assert.deepEqual([gone.chip, gone.gone, gone.openOk], ["그 단계가 없어졌어요", true, true]);
  const alias = cite.judge(SPEC, { state: "changed", anchors: { present: [], missing: ["step4"], alias: { step4: "step4b" } } });
  assert.equal(alias.anchor, "step4b");
  assert.equal(alias.gone, false);
  const none = cite.judge(SPEC, null);
  assert.deepEqual([none.chip, none.openOk], ["", false]);
});

test("golden: 인쇄는 머리·활용·값 표·글·식·출처 전부 — 미확인 출처에만 '원문 미확인'", () => {
  const box = cite.print(document, { id: "c1", spec: SPEC }, {});
  const text = flat(box);
  for (const want of ["물리역학", "① 헤르츠 접촉", "판 v0.1.0", "인용 2026-12-07 02:10", "활용:", "접촉 응력 확인", "하중 F", "입력", "결과", "100 N", "0.149 mm", "본문 글", "a = (3FR/4E*)^(1/3)", "출처 식", "지어낸 문헌 A", "지어낸 문헌 B", "그때 교재 화면 값"]) assert.ok(text.includes(want) || text.includes(want.replace("그때 교재", "인용 당시 교재")), want);
  const unchecked = findAll(box, (n) => /cite-unchecked/.test(n.className));
  assert.equal(unchecked.length, 1, "미확인 출처 하나에만");
  assert.equal(unchecked[0].textContent, "원문 미확인");
});

test("security: 문서에서 읽은 그림도 정화를 못 거치면 그리지 않는다(원문 SVG 를 그대로 넣지 않음)", () => {
  const spec = { ...SPEC, items: [{ ...SPEC.items[0], figure_svg: "<svg xmlns=\"http://www.w3.org/2000/svg\" onload=\"x()\"><script>x()</script></svg>" }] };
  const box = cite.print(document, { id: "c", spec }, {});
  assert.equal(findAll(box, (n) => n.tagName === "img").length, 0);
  assert.match(flat(box), /그림을 그릴 수 없어요/);
  assert.ok(!flat(box).includes("onload"));
});

test("regression: 인용 영역은 계산에 안 든다 — 출처 줄 없는 인용은 '원문 미확인'으로 드러난다", () => {
  const box = cite.print(document, { id: "c", spec: { ...SPEC, refs: [] } }, {});
  assert.match(flat(box), /원문 미확인/);
  assert.equal(kinds.get("cite").label, "교재 인용");
});

// ---- 대화상자 순수 부분 ----
const CJ = {
  v: 1, book: "physbook", chapter: "hertz", title: "① 헤르츠 접촉",
  anchors: [
    { id: "step3", kind: "step", title: "③ 등가", text: "t3", eqs: [], figs: [], values: [], refs: ["j"] },
    { id: "step4", kind: "step", title: "④ 점접촉", text: "t4", eqs: [{ id: "eq-a", text: "a=…", note: "n" }], figs: ["fig-p"], values: [{ id: "F4", label: "하중 F", unit: "N", role: "in" }, { id: "a4", label: "반지름 a", unit: "µm", role: "out" }, { id: "x4", label: "수 없음", unit: "", role: "out" }], refs: ["j", "k"] },
    { id: "eq-a", kind: "eq", title: "a = …", text: "", step: "step4", note: "식 a", refs: ["k"] },
    { id: "fig-p", kind: "fig", title: "그림 p", text: "", step: "step4" },
  ],
  refs: { j: { book: "문헌 J", where: "1장", url: "", checked: false, note: "" }, k: { book: "문헌 K", where: "", url: "", checked: true, note: "" } },
};
const CH = { pack: "BOOK", pack_version: "v1", book: "physbook", bookTitle: "물리역학", id: "hertz", title: "① 헤르츠 접촉", sha256: "b".repeat(64) };

test("golden: 기본 선택은 마지막 pos 앵커 — 없거나 모르면 첫 단계", () => {
  assert.deepEqual(D.defaultSelection(CJ, "step4"), ["step4"]);
  assert.deepEqual(D.defaultSelection(CJ, "nope"), ["step3"]);
  assert.deepEqual(D.defaultSelection(CJ, null), ["step3"]);
});

test("golden: 단계를 고르면 그 안 식은 따로 안 싣는다 — 값은 정의 순서·그림은 단계에 붙는다·출처는 합쳐 해제 불가", () => {
  const answer = { values: [{ id: "a4", v: 149, s: "149 µm" }, { id: "F4", v: 100, s: "100 N" }, { id: "x4", v: null, s: "없음" }, { id: "zzz", v: 1, s: "1" }], fig: { anchor: "fig-p", svg: "<svg xmlns=\"http://www.w3.org/2000/svg\"/>" } };
  const { spec, skipped } = D.buildSpec({ cite: CJ, selected: ["step4", "eq-a", "fig-p"], chapter: CH, use: "쓴 곳", answer, now: new Date(2026, 11, 7, 2, 10) });
  assert.deepEqual(Object.keys(spec), ["v", "use", "book", "items", "values", "refs", "cited_at"]);
  assert.deepEqual(spec.items.map((i) => i.anchor), ["step4", "fig-p"], "단계가 품은 식은 따로 싣지 않는다");
  assert.deepEqual(spec.items[0].eqs.map((e) => e.id), ["eq-a"]);
  assert.equal(spec.items[1].eqs.length, 0);
  assert.equal(spec.items.find((i) => i.figure_svg).anchor, "fig-p", "그림 앵커를 직접 골랐으면 그 항목에");
  const only = D.buildSpec({ cite: CJ, selected: ["step4"], chapter: CH, answer }).spec;
  assert.equal(only.items.find((i) => i.figure_svg).anchor, "step4", "단계만 골랐으면 그림은 그것을 품은 단계에 붙는다");
  assert.deepEqual(spec.values.map((v) => [v.id, v.value, v.role]), [["F4", 100, "in"], ["a4", 149, "out"]]);
  assert.equal(skipped, 1, "수를 못 읽은 값은 뺀다");
  assert.deepEqual(spec.refs.map((r) => [r.book, r.checked]), [["문헌 J", false], ["문헌 K", true]]);
  assert.equal(spec.cited_at, "2026-12-07 02:10");
  assert.equal(spec.book.chapter_sha256, "b".repeat(64));
  assert.equal(spec.use, "쓴 곳");
});

test("edge: 식만 고르면 식 항목(eqs 에 자기 자신)·값 없이·출처는 그 앵커 것·그림 후보 순서", () => {
  const { spec } = D.buildSpec({ cite: CJ, selected: ["eq-a"], chapter: CH });
  assert.deepEqual(spec.items.map((i) => [i.anchor, i.kind, i.eqs.length]), [["eq-a", "eq", 1]]);
  assert.deepEqual(spec.values, []);
  assert.deepEqual(spec.refs.map((r) => r.book), ["문헌 K"]);
  assert.deepEqual(D.requestAnchors(CJ, ["step3", "step4"], true), ["fig-p", "step3", "step4"], "그림 후보가 앞 — 하네스는 첫 fig 하나만 돌려준다");
  assert.deepEqual(D.requestAnchors(CJ, ["step4"], false), ["step4"]);
});

test("edge: 글이 한도를 넘으면 줄이고 표시한다(Rust 한도 32 KiB)", () => {
  const big = { ...CJ, anchors: [{ ...CJ.anchors[0], text: "가".repeat(20000) }] };
  const { spec } = D.buildSpec({ cite: big, selected: ["step3"], chapter: CH });
  assert.ok(Buffer.byteLength(spec.items[0].text) <= D.MAX_TEXT);
  assert.match(spec.items[0].text, /이하 줄임/);
});

// ---- 틀의 cite 답 검사(state.js) ----
const FRAME = {};
const ev = (obj) => ({ source: FRAME, origin: "null", data: typeof obj === "string" ? obj : JSON.stringify({ ns: "ergo-book/1", ...obj }) });
const req = (at = 1000) => S.citeRequest("n1", ["F4", "a4"], ["fig-p"], at);
const fakeClean = (svg) => (svg.includes("<script") ? null : svg);

test("golden: cite 답 — nonce 맞고 2초 안이면 받는다, 값은 요청한 id 만, 그림은 요청한 앵커만", () => {
  const r = req();
  const got = S.accept(ev({ t: "cite", nonce: "n1", values: { F4: { v: 100, s: "100 N" }, a4: { s: "149 µm" }, zzz: { v: 1, s: "x" } }, fig: { anchor: "fig-p", svg: "<svg/>" } }), FRAME, null, 1500, r, fakeClean);
  assert.deepEqual(got, { t: "cite", values: [{ id: "F4", v: 100, s: "100 N" }, { id: "a4", v: null, s: "149 µm" }], fig: { anchor: "fig-p", svg: "<svg/>" } });
});

test("security: cite 답 거절 — 요청 없음·nonce 다름·재사용·2초 뒤·다른 출처", () => {
  const ok = { t: "cite", nonce: "n1", values: { F4: { v: 1, s: "1" } } };
  assert.equal(S.accept(ev(ok), FRAME, null, 1500, null), null, "요청 없이 온 cite");
  assert.equal(S.accept(ev({ ...ok, nonce: "n2" }), FRAME, null, 1500, req()), null);
  const r = req();
  assert.ok(S.accept(ev(ok), FRAME, null, 1500, r));
  assert.equal(S.accept(ev(ok), FRAME, null, 1600, r), null, "한 번 쓰면 폐기");
  assert.equal(S.accept(ev(ok), FRAME, null, 3500, req()), null, "2초 지남");
  assert.equal(S.accept({ ...ev(ok), source: {} }, FRAME, null, 1500, req()), null);
  assert.equal(S.accept({ ...ev(ok), origin: "https://x" }, FRAME, null, 1500, req()), null);
});

test("security: cite 값 검사 — NaN·큰 수·글 수·40자 초과·제어문자·64개 초과", () => {
  const r = () => req();
  const vals = (o) => S.accept(ev({ t: "cite", nonce: "n1", values: o }), FRAME, null, 1500, r());
  assert.deepEqual(vals({ F4: { v: 1e16, s: "x" }, a4: { v: "5", s: "x" } }).values, [], "범위 밖·글 수");
  assert.deepEqual(vals({ F4: { v: null, s: "a".repeat(41) } }).values, [], "40자 초과");
  assert.deepEqual(vals({ F4: { v: 2, s: "\u0007 7 N\u0000" } }).values, [{ id: "F4", v: 2, s: "7 N" }], "제어문자 제거");
  assert.deepEqual(vals(Object.fromEntries(Array.from({ length: 65 }, (_, i) => [`k${i}`, { s: "x" }]))).values, [], "장 값이 64개 넘어도 답은 받고 요청 안 한 id 는 버린다");
  assert.equal(S.accept(ev('{"ns":"ergo-book/1","t":"cite","nonce":"n1","values":{"F4":{"v":1e999,"s":"1"}}}'), FRAME, null, 1500, r()).values.length, 0, "무한대");
});

test("security: cite 그림 — 요청 안 한 앵커·정화 실패·48 KiB 초과는 그림 없이 값만", () => {
  const m = (fig) => S.accept(ev({ t: "cite", nonce: "n1", values: {}, fig }), FRAME, null, 1500, req(), fakeClean);
  assert.equal(m({ anchor: "fig-other", svg: "<svg/>" }).fig, null);
  assert.equal(m({ anchor: "fig-p", svg: "<svg><script>x()</script></svg>" }).fig, null);
  assert.equal(m({ anchor: "fig-p", svg: "<svg>" + "a".repeat(49 * 1024) + "</svg>" }).fig, null);
  assert.equal(m({ anchor: "fig-p", svg: 5 }).fig, null);
});

test("golden: cite?·goto 메시지는 앵커 모양만 싣는다(goto 는 ^[a-z][a-z0-9-]{0,47}$)", () => {
  assert.deepEqual(JSON.parse(S.citeQuery("n1", ["step4", "Bad", "../x", "fig-p"])), { ns: "ergo-book/1", t: "cite?", nonce: "n1", anchors: ["step4", "fig-p"] });
  assert.equal(S.citeQuery("n1", ["Bad"]), null);
  assert.deepEqual(JSON.parse(S.gotoMessage("step4")), { ns: "ergo-book/1", t: "goto", step: "step4" });
  for (const bad of ["Step4", "4step", "a".repeat(49), "", "a b", null, 5]) assert.equal(S.gotoMessage(bad), null, String(bad));
  assert.notEqual(S.gotoMessage("a".repeat(48)), null);
});

test("contract: SVG 허용 요소 목록은 Rust regions/cite.rs SVG_TAGS 와 같다", () => {
  const rs = fs.readFileSync(path.join(__dirname, "../../pad-core/src/regions/cite.rs"), "utf8");
  const body = /pub const SVG_TAGS: \[&str; \d+\] = \[([\s\S]*?)\];/.exec(rs)[1];
  const tags = [...body.matchAll(/"([a-z]+)"/g)].map((x) => x[1]);
  assert.deepEqual(S.SVG_TAGS, tags);
});

test("contract: 영역 키 순서는 Rust KEYS 와 같다", () => {
  const rs = fs.readFileSync(path.join(__dirname, "../../pad-core/src/regions/cite.rs"), "utf8");
  const keys = [.../pub const KEYS: &\[&str\] = &\[([^\]]*)\]/.exec(rs)[1].matchAll(/"([a-z_]+)"/g)].map((x) => x[1]);
  assert.deepEqual(Object.keys(D.buildSpec({ cite: CJ, selected: ["step3"], chapter: CH }).spec), keys);
});
