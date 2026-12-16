// 판 세션(web/board/session.js): 편집 순서 가드와 자동 저장 예약. app.js 의 vm 시험(web_app.test.js)이 화면 쪽 이어짐을 보고, 여기는 모듈 하나만 본다.
const test = require("node:test");
const assert = require("node:assert/strict");
const S = require("../web/board/session.js");
globalThis.document = { hidden: false, addEventListener() {} }; // create() 가 창 숨김·돌아옴 귀를 단다

const make = (over = {}) => {
  const calls = [], patched = [], flushed = [];
  const state = { current: null, questions: 0 };
  const session = S.create({
    current: () => state.current, boardUI: () => ({ pending: () => false, status() {}, active: false }), frame: () => null, fileIO: () => null, questions: () => state.questions, busy: new Map(),
    invoke: async (cmd, args) => { calls.push([cmd, args]); await over.delay?.(cmd, args); if (over.fail?.(cmd)) throw new Error("x"); return { dirty: false, can_undo: true, can_redo: false, seq: 1, tag: args?.op?.tag }; },
    say() {}, toolOf: () => null, show() {}, hold() {}, release() {}, paintHeader() {}, flush: async () => { flushed.push(calls.length); return true; }, pending: () => false,
    patch: (u) => patched.push(u.tag), arrange() {}, paintSel() {}, dim() {}, settleJump() {},
  });
  return { session, calls, state, patched, flushed };
};

test("isBoardSummary: board 키가 있어도 .odpad 는 판이 아니고 경로 없는 새 판은 판이다", () => {
  assert.equal(S.isBoardSummary({ board: {}, path: "a.odboard" }), true);
  assert.equal(S.isBoardSummary({ board: {} }), true);
  assert.equal(S.isBoardSummary({ board: {}, path: "a.odpad" }), false);
  assert.equal(S.isBoardSummary({ board: null, path: "a.odboard" }), false);
  assert.equal(S.isBoardSummary(null), false);
});

test("enqueue: 앞 일이 실패해도 뒤 일은 차례대로 돈다", async () => {
  const { session } = make();
  const order = [];
  const a = session.enqueue(async () => { await new Promise((r) => setTimeout(r, 10)); order.push("a"); throw new Error("a"); });
  const b = session.enqueue(async () => { order.push("b"); return 2; });
  await assert.rejects(a);
  assert.equal(await b, 2);
  assert.deepEqual(order, ["a", "b"]);
  await session.idle();
});

test("rust: 지금 문서가 없으면 보내지 않고 false", async () => {
  const { session, calls } = make();
  assert.equal(await session.rust("doc_apply", { op: {} }), false);
  assert.equal(calls.length, 0);
});

test("자동 저장 예약: 깨끗하거나 저장 자리 없는 판은 예약하지 않고, 고친 판은 BOARD_SAVE_MS 뒤 doc_save(auto)", async (t) => {
  t.mock.timers.enable({ apis: ["setTimeout"] });
  const { session, calls, state } = make();
  const doc = { id: "d1", board: {}, path: "a.odboard", dirty: false, rows: new Map(), seq: 0 };
  state.current = doc;
  session.boardSaveSoon(doc);
  assert.equal(session.boardAuto.timers.size, 0, "깨끗한 판");
  doc.dirty = true; doc.path = null;
  session.boardSaveSoon(doc);
  assert.equal(session.boardAuto.timers.size, 0, "저장 자리 없는 판");
  doc.path = "a.odboard";
  session.boardSaveSoon(doc);
  assert.equal(session.boardAuto.timers.size, 1);
  t.mock.timers.tick(S.BOARD_SAVE_MS);
  await session.idle();
  await new Promise((r) => setImmediate(r));
  assert.deepEqual(calls.map((c) => [c[0], c[1].auto]), [["doc_save", true]]);
});

// 설계서 15.7 ⑤ '입력 잃음 방지' 두 건 — 모듈 단위로 본다. 화면 쪽 같은 약속은 web_app.test.js('같은 영역의 연속 확정 응답이…' 등)가 옮기기 전후 모두 통과한다.
test("떠나기 전 flush: 확정(flush)을 마친 뒤에야 저장하고, 계산 중인 줄의 마지막 입력도 그 확정에 실려 저장에 든다", async () => {
  const { session, calls, state, flushed } = make();
  const doc = { id: "d1", board: {}, path: "a.odboard", dirty: true, rows: new Map(), seq: 0 };
  state.current = doc;
  assert.equal(await session.flushBoard(), true);
  assert.deepEqual(flushed, [0], "저장 전에 확정을 먼저 불렀다");
  assert.deepEqual(calls.map((c) => c[0]), ["doc_save"]);
});

test("응답 순서 가드: 느린 앞 응답이 뒤 편집을 덮지 않고, 응답 때 문서가 바뀌었으면 화면은 건드리지 않는다", async () => {
  let release;
  const gate = new Promise((r) => { release = r; });
  const { session, state, patched, calls } = make({ delay: (cmd, args) => (args.op.tag === "first" ? gate : null) });
  state.current = { id: "d1", rows: new Map() };
  const first = session.rust("doc_apply", { op: { tag: "first" } });
  const second = session.rust("doc_apply", { op: { tag: "second" } });
  await new Promise((r) => setImmediate(r));
  assert.deepEqual(calls.map((c) => c[1].op.tag), ["first"], "앞 일이 끝나기 전엔 뒤 일을 보내지 않는다");
  state.current = { id: "d2", rows: new Map() }; // 응답이 오기 전에 탭이 바뀜
  release();
  await Promise.all([first, second]);
  assert.deepEqual(calls.map((c) => c[1].op.tag), ["first", "second"]);
  assert.deepEqual(patched, [], "지금 문서가 아니면 화면을 갱신하지 않는다");
  state.current = { id: "d1", rows: new Map() };
  await session.rust("doc_apply", { op: { tag: "third" } });
  assert.deepEqual(patched, ["third"]);
});
