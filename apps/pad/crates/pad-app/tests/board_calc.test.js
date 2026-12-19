// web/board/calc_card.js 시험(보드 3단계): 참조 글자·값 칩·줄 순서·오류 안내·대입값 접힘·글 끼우기. 값은 모두 지어낸 것.
// 오류 글은 엔진(pad-core recompute.rs)이 영역 결과에 주는 꼴 그대로다: parse_error · "순환 의존 영역: r1, r2"(cycle) · "같은 범위에 이름 F이 중복됩니다: r1, r2"(duplicate_name).
// 실행: node --test crates/pad-app/tests/board_calc.test.js
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");
const K = require(path.join(__dirname, "..", "web", "board", "calc_card.js"));
const M = require(path.join(__dirname, "..", "web", "board", "board_model.js"));

test("키 → 필드 경로: Rust key_path 와 같다(점은 중첩, 숫자 조각은 앞 조각의 첨자)", () => {
  assert.deepEqual(K.keyPath("C"), ["C"]);
  assert.deepEqual(K.keyPath("life.L10"), ["life", "L10"]);
  assert.deepEqual(K.keyPath("lead.0"), ["lead_0"]);
  assert.deepEqual(K.keyPath("a.1.b"), ["a_1", "b"]);
  assert.equal(K.refOf("lmguide1", "C"), "lmguide1.C");
  assert.equal(K.refOf("r3", "life.L10"), "r3.life.L10");
});

test("참조 글자 → 수식칸 LaTeX: 이름마다 첨자, 첨자 안 밑줄은 글자", () => {
  assert.equal(K.refLatex("F_b"), "F_{b}");
  assert.equal(K.refLatex("r3.C"), "r3.C");
  assert.equal(K.refLatex("lmguide1.life.L10"), "lmguide1.life.L10");
  assert.equal(K.refLatex("F_a_b"), "F_{a\\_b}");
});

const rows = {
  c1: { view: { kind: "math", defines: ["F_b", "F_p"] } },
  c2: { view: { kind: "math", defines: [] } },
  s1: { view: { kind: "selector" }, result: { selector: { report: { items: [
    { key: "C", name: "기본 동정격하중", value: 12.5, unit: "kN", value_state: "finite" },
    { key: "life.L10", name: "정격수명", value: 3000, unit: "km", value_state: "finite" },
    { key: "bad", name: "계산 못 함", value: null, value_state: "missing" },
    { key: "C", name: "겹친 키", value: 1, value_state: "finite" },
  ] } } } },
};
const rowOf = (id) => rows[id] ?? null;

test("값 칩: 계산 카드는 줄이 정의한 이름, 셀렉터 카드는 수치 결과(<영역 id>.<키>), 같은 글자는 한 번", () => {
  assert.deepEqual(K.handlesOf({ regions: ["c1", "c2"] }, rowOf).map((h) => h.text), ["F_b", "F_p"]);
  const sel = K.handlesOf({ regions: ["s1"] }, rowOf);
  assert.deepEqual(sel.map((h) => h.text), ["s1.C", "s1.life.L10"], "수가 아닌 값·겹친 키는 뺀다");
  assert.deepEqual([sel[0].label, sel[0].unit], ["기본 동정격하중", "kN"]);
  assert.deepEqual(K.handlesOf({ regions: ["없는줄"] }, rowOf), []);
  assert.deepEqual(K.handlesOf(null, rowOf), []);
});

test("줄 순서: 위·아래 한 칸, 끝이면 null, 원본은 그대로", () => {
  const list = ["a", "b", "c"];
  assert.deepEqual(K.reorder(list, "b", -1), ["b", "a", "c"]);
  assert.deepEqual(K.reorder(list, "b", 1), ["a", "c", "b"]);
  assert.equal(K.reorder(list, "a", -1), null);
  assert.equal(K.reorder(list, "c", 1), null);
  assert.equal(K.reorder(list, "없음", 1), null);
  assert.deepEqual(list, ["a", "b", "c"]);
});

// 판 읽기: 카드 c1(계산, 줄 r1·r2) · 카드 c2(계산, 줄 r3)
const model = M.read({ v: 1, edges: [], nodes: [
  { id: "c1", type: "card", kind: "calc", x: 0, y: 0, width: 300, height: 180, regions: ["r1", "r2"], title: "하중" },
  { id: "c2", type: "card", kind: "calc", x: 400, y: 0, width: 300, height: 180, regions: ["r3"] },
] });
const where = K.whereOf(model, M.titleOf);

test("자리 이름: 같은 카드 안은 '줄 n', 다른 카드는 카드 이름과 n번째 줄, 카드 밖은 따로", () => {
  assert.equal(where("r2", "c1").label, "줄 2");
  assert.equal(where("r3", "c1").label, "계산(c2) 1번째 줄");
  assert.equal(where("r1", "c2").label, "하중(c1) 1번째 줄");
  assert.equal(where("zz", "c1").label, "카드 밖 영역");
});

test("오류 안내: 문법·순환(자기 자신·서로)·이름 두 번 정의·모호한 이름·그 밖은 없음", () => {
  const syn = K.lineNote({ error: "식 끝이 비었습니다", code: "parse_error", origin: "r1" }, "r1", "c1", where);
  assert.equal(syn.kind, "syntax");
  assert.match(syn.text, /문법 오류 — 식 끝이 비었습니다/);
  assert.match(syn.text, /원문 보기/);
  const long = K.lineNote({ error: "가".repeat(200), code: "parse_error", origin: "r1" }, "r1", "c1", where);
  assert.ok(long.text.length < 200, "엔진 글은 80자까지");

  const self = K.lineNote({ error: "순환 의존 영역: r1", code: "cycle", origin: "r1" }, "r1", "c1", where);
  assert.equal(self.kind, "cycle");
  assert.match(self.text, /자기 자신/);
  const two = K.lineNote({ error: "순환 의존 영역: r1, r3", code: "cycle", origin: "r1" }, "r1", "c1", where);
  assert.match(two.text, /줄 1 · 계산\(c2\) 1번째 줄 이\(가\) 서로를 읽습니다/);

  const dup = K.lineNote({ error: "같은 범위에 이름 F_b이 중복됩니다: r1, r3", code: "duplicate_name", origin: "r1" }, "r1", "c1", where);
  assert.equal(dup.kind, "duplicate");
  assert.match(dup.text, /이름 F_b을\(를\) 줄 1 · 계산\(c2\) 1번째 줄 에서 두 번 정의/);

  const amb = K.lineNote({ error: "이름 x이 모호합니다: r1, r3", code: "ambiguous_name", origin: "r1" }, "r1", "c1", where);
  assert.equal(amb.kind, "ambiguous");

  // 다른 영역의 오류를 읽는 중이면 그 자리를 앞에 적는다
  const from = K.lineNote({ error: "x", code: "parse_error", origin: "r3" }, "r1", "c1", where);
  assert.match(from.text, /^계산\(c2\) 1번째 줄 의 오류를 읽는 중 — /);

  assert.equal(K.lineNote({ text: "3", error: undefined }, "r1", "c1", where), null);
  assert.equal(K.lineNote(null, "r1", "c1", where), null);
  assert.equal(K.lineNote({ error: "?", code: "다른 코드" }, "r1", "c1", where), null);
});

test("대입값 접힘: 기본은 펼침, 접으면 fold.steps=true, 펴면 키를 지운다(다른 fold 키·view 키는 그대로)", () => {
  assert.equal(K.stepsFolded({}), false);
  assert.equal(K.stepsFolded(undefined), false);
  const on = K.setStepsFolded({ memo: 1, fold: { evidence: false } }, true);
  assert.deepEqual(on, { memo: 1, fold: { evidence: false, steps: true } });
  assert.equal(K.stepsFolded(on), true);
  assert.deepEqual(K.setStepsFolded(on, false), { memo: 1, fold: { evidence: false } });
  assert.deepEqual(K.setStepsFolded(K.setStepsFolded({}, true), false), {}, "fold 가 비면 키를 뺀다");
  assert.equal(K.stepsOn({ regions: ["a", "b"] }, (id) => ({ view: { show_steps: id === "b" } })), 1);
});

test("글 끼우기: 범위를 바꿔 쓰고 커서는 끼운 글 뒤, 범위가 틀리면 끝에 붙인다", () => {
  assert.deepEqual(K.spliceText("F := a * ", 9, 9, "F_b"), { value: "F := a * F_b", caret: 12 });
  assert.deepEqual(K.spliceText("abc def", 4, 7, "X"), { value: "abc X", caret: 5 });
  assert.deepEqual(K.spliceText("ab", null, null, "X"), { value: "abX", caret: 3 });
  assert.deepEqual(K.spliceText("ab", 5, 9, "X"), { value: "abX", caret: 3 });
  assert.deepEqual(K.spliceText(undefined, 0, 0, "X"), { value: "X", caret: 1 });
});

test("띠: 줄 번호·칩·'+n'·오류 안내, 아무것도 없으면 null", () => {
  const els = [];
  const document = { createElement: (tag) => { const e = { tag, className: "", dataset: {}, children: [], attrs: {}, append(...c) { this.children.push(...c); }, setAttribute(k, v) { this.attrs[k] = v; } }; els.push(e); return e; } };
  assert.equal(K.strip(document, {}), null);
  const box = K.strip(document, { n: 2, handles: [{ text: "F_b", label: "F_b", unit: "" }, { text: "s1.C", label: "동정격하중", unit: "kN" }], more: 3, note: { kind: "cycle", text: "순환" } });
  assert.equal(box.className, "bd-vals");
  assert.deepEqual(box.children.map((c) => c.className), ["bd-ln", "bd-handle", "bd-handle", "bd-more", "bd-note cycle"]);
  assert.equal(box.children[2].dataset.ref, "s1.C");
  assert.match(box.children[2].title, /\(kN\)/);
  assert.equal(box.children[3].textContent, "+3");
});

test("판 모델: 계산·표·시트 카드 기본 크기와 종류 이름", () => {
  assert.deepEqual(M.sizeOf("table"), [380, 240]);
  assert.deepEqual(M.sizeOf("sheet"), [480, 300]);
  assert.deepEqual(M.sizeOf("calc"), [300, 180]);
  // regression_: 새 선정기·부품 카드는 접혀도 도식이 보이는 높이로 놓인다(실제 팩 실측 필요 높이 420·430 + 여유)
  assert.ok(M.sizeOf("selector")[1] >= 430 && M.sizeOf("parts")[1] >= 440);
  const op = M.addCardOp("table", { x: 10, y: 20 });
  assert.deepEqual(op, { op: "add_card", kind: "table", x: 10, y: 20, width: 380, height: 240 });
  assert.equal(M.cardKindOf({ kind: "math" }), "calc");
});

// ---- 결함 찾기 1회차 1: 불완전한 선정 결과의 칩 ----
const incRows = {
  s1: { view: { kind: "selector" }, result: { selector: { complete: false, verdict_label: "확인 필요", validity: "partial", report: { items: [
    { key: "fs_LM", name: "안전율", value: 33.9, unit: "", value_state: "finite" } ] } } } },
  s2: { view: { kind: "selector" }, result: { selector: { complete: true, report: { items: [
    { key: "fs_radial", name: "정적 안전율", value: 12, unit: "", value_state: "finite" } ] } } } },
  c1: { view: { kind: "math", defines: ["q"], reads: ["s1.fs_LM", "s2.fs_radial"] } },
};
const incOf = (id) => incRows[id] ?? null;

test("불완전한 선정 결과의 칩은 표시가 붙고(끌기는 됨), 완전한 결과의 칩은 그대로", () => {
  const [a] = K.handlesOf({ regions: ["s1"] }, incOf), [b] = K.handlesOf({ regions: ["s2"] }, incOf);
  assert.match(a.incomplete, /확인 필요/);
  assert.equal(a.text, "s1.fs_LM", "참조 글자는 그대로 — 끌어 놓기는 된다");
  assert.equal(b.incomplete, undefined);
  const doc = { createElement: (tag) => { const e = { tag, className: "", dataset: {}, children: [], attrs: {}, append(...c) { this.children.push(...c); }, setAttribute(k, v) { this.attrs[k] = v; } }; return e; } };
  const box = K.strip(doc, { handles: [a, b] });
  assert.deepEqual(box.children.map((c) => c.className), ["bd-handle incomplete", "bd-handle"]);
  assert.match(box.children[0].title, /흐린 값: 확인 필요/);
  assert.match(box.children[0].title, /완전하지 않은 값은 계산에 쓸 수 없습니다/);
  assert.doesNotMatch(box.children[1].title, /흐린 값/);
  assert.match(box.children[0].attrs["aria-label"], /확인 필요/, "화면 읽개에도 불완전한 값임을 알린다(결함 찾기 2회차 5)");
  assert.doesNotMatch(box.children[1].attrs["aria-label"], /확인 필요/);
});

test("오류 안내: incomplete_input 은 원인 선정기 카드 이름과 함께", () => {
  const m = M.read({ v: 1, edges: [], nodes: [
    { id: "c1", type: "card", kind: "calc", x: 0, y: 0, width: 300, height: 180, regions: ["c1"], title: "계산" },
    { id: "c3", type: "card", kind: "selector", x: 400, y: 0, width: 300, height: 300, regions: ["s1"], title: "구동기" },
    { id: "c4", type: "card", kind: "selector", x: 800, y: 0, width: 300, height: 300, regions: ["s2"], title: "가이드" },
  ] });
  const w = K.whereOf(m, M.titleOf);
  assert.deepEqual(K.incompleteSources(incRows.c1.view.reads, incOf, w, "c1"), ["구동기(c3)"], "완전한 선정기(s2)는 원인이 아니다");
  const note = K.lineNote({ error: "완전하지 않은 값은 계산에 쓸 수 없습니다", code: "incomplete_input", origin: "c1" }, "c1", "c1", w, ["구동기(c3)"]);
  assert.equal(note.kind, "incomplete");
  assert.match(note.text, /불완전한 값 — 구동기\(c3\) 의 선정이 '확인 필요'/);
  const bare = K.lineNote({ error: "x", code: "incomplete_input", origin: "c1" }, "c1", "c1", w);
  assert.match(bare.text, /읽는 값이 완전하지 않아서/);
});

test("띠: '+n' 은 단추이고 펼치면 '접기'", () => {
  const doc = { createElement: (tag) => { const e = { tag, className: "", dataset: {}, children: [], attrs: {}, append(...c) { this.children.push(...c); }, setAttribute(k, v) { this.attrs[k] = v; } }; return e; } };
  const closed = K.strip(doc, { handles: [{ text: "a", label: "a", unit: "" }], more: 3 });
  const more = closed.children.at(-1);
  assert.equal(more.tag, "button");
  assert.equal([more.className, more.textContent, more.attrs["aria-expanded"]].join("|"), "bd-more|+3|false");
  const open = K.strip(doc, { handles: [{ text: "a", label: "a", unit: "" }], more: 0, open: true });
  assert.equal([open.children.at(-1).textContent, open.children.at(-1).attrs["aria-expanded"]].join("|"), "접기|true");
});
