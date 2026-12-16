// 보드 6단계(폰 판 보기만, 보드 설계서 16절)의 순수 논리: 카드 목록 listOf(읽는 순서·묶음 이름)와 판 세션의 읽기 전용 막이(rust 가 편집을 안 보내고 자동 저장을 예약하지 않음).
// 화면(360px 폭·44px·눌러도 편집 0)은 board_phone.mjs 가 실제 앱으로 본다.
const test = require("node:test");
const assert = require("node:assert/strict");
const P = require("../web/board/phone_list.js");
const S = require("../web/board/session.js");
globalThis.document = { hidden: false, addEventListener() {} };

const card = (id, x, y, over = {}) => ({ id, kind: "memo", x, y, width: 100, height: 100, title: id, regions: ["r" + id], ...over });
const reading = (cards) => [...cards].sort((a, b) => a.y - b.y || a.x - b.x);

test("listOf: 읽는 순서(order)대로 한 줄, order 에 없는 빈 카드는 뺀다", () => {
  const model = { cards: [card("a", 0, 0), card("b", 200, 0), card("c", 400, 0, { regions: [], title: "" })], groups: [] };
  assert.deepEqual(P.listOf(model, ["b", "a"], reading).map((x) => x.card.id), ["b", "a"]);
  assert.deepEqual(P.listOf(model, [], reading).map((x) => x.card.id), ["a", "b"], "order 가 없으면 판의 자리대로(영역도 제목도 없는 카드는 뺌)");
  assert.deepEqual(P.listOf(null, [], reading), []);
});

test("listOf: 묶음 이름은 카드가 가장 작은 묶음 틀로 들어갈 때 한 번, 틀 밖으로 나가면 끊긴다", () => {
  const model = {
    cards: [card("a", 0, 0), card("b", 150, 0), card("c", 600, 0), card("d", 0, 300)],
    groups: [{ id: "g1", label: "축", x: -10, y: -10, width: 400, height: 200 }, { id: "g2", label: "", x: -10, y: -10, width: 200, height: 200 }],
  };
  const out = P.listOf(model, ["a", "b", "c", "d"], reading);
  assert.deepEqual(out.map((x) => (x.type === "group" ? `[${x.label}]` : x.card.id)), ["[묶음]", "a", "[축]", "b", "c", "d"], "a 는 작은 틀 g2(이름 없음 → '묶음'), b 는 g1 에만 든다");
});

const makeSession = (readOnly) => {
  const calls = [];
  const state = { current: { id: "d1", board: {}, path: "a.odboard", dirty: true, rows: new Map(), seq: 0 } };
  const session = S.create({
    current: () => state.current, boardUI: () => ({ pending: () => false, status() {}, active: true }), frame: () => null, fileIO: () => null, questions: () => 0, busy: new Map(),
    invoke: async (cmd, args) => { calls.push([cmd, args]); return { dirty: false, can_undo: true, can_redo: false, seq: 1, tag: "t" }; },
    say() {}, toolOf: () => null, show() {}, hold() {}, release() {}, paintHeader() {}, flush: async () => true, pending: () => false,
    patch() {}, arrange() {}, paintSel() {}, dim() {}, settleJump() {}, readOnly,
  });
  return { session, calls, state };
};

test("읽기 전용: rust 는 편집을 Rust 로 보내지 않고 false, 자동 저장도 예약하지 않는다", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const ro = makeSession(() => true);
  assert.equal(await ro.session.rust("doc_apply", { op: { op: "set_source" } }), false);
  ro.session.boardSaveSoon(ro.state.current);
  assert.equal(ro.session.boardAuto.timers.size, 0);
  t.mock.timers.tick(60000);
  assert.deepEqual(ro.calls, []);
  const rw = makeSession(() => false);
  assert.equal(await rw.session.rust("doc_apply", { op: { op: "set_source" } }) !== false, true, "읽기 전용이 아니면 그대로 보낸다");
  assert.equal(rw.calls.some(([cmd]) => cmd === "doc_apply"), true);
});

test("읽기 전용: 즉시 저장 길(boardSaveNow·flushBoard·boardSave)도 doc_save 를 안 보낸다", async () => {
  const ro = makeSession(() => true);
  assert.equal(await ro.session.boardSaveNow(ro.state.current), false);
  assert.equal(await ro.session.flushBoard(), true, "확정할 것이 없으면 true — 떠나기는 막지 않는다");
  await ro.session.boardSave("d1");
  assert.deepEqual(ro.calls.filter(([cmd]) => cmd === "doc_save"), [], "저장 명령 0");
  const rw = makeSession(() => false);
  assert.equal(await rw.session.boardSaveNow(rw.state.current), true, "읽기 전용이 아니면 저장한다");
  assert.equal(rw.calls.filter(([cmd]) => cmd === "doc_save").length, 1);
});
