// 편집 화면 3단계(글 영역 ProseMirror) 시험. 가짜 ProseMirror 가 아니라 web/vendor/prosemirror 의 동봉본(model·state·history·commands·keymap)을
// node 에서 그대로 돌린다: web/textmodel.js 의 TextDoc 이 화면 없이 같은 상태·history 를 쥔다. 뷰(DOM)만 흉내 낸 El 이 대신한다.
// 실행: node --test crates/pad-app/tests/web_text.test.js
// boot(DOM·IPC 흉내)는 web_app.test.js 의 것을 그대로 쓴다(web_contract.test.js 와 같은 방식으로 도구 부분만 잘라 평가).
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");

const source = fs.readFileSync(path.join(__dirname, "web_app.test.js"), "utf8");
const cut = (from, to) => {
  const a = source.indexOf(from);
  const b = source.indexOf(to, a);
  assert.ok(a >= 0 && b > a, `web_app.test.js 에서 ${from} 구간을 못 찾음`);
  return source.slice(a, b);
};
const tools = cut("const SRC =", 'test("저장 대화상자');
const { boot, summary, update, settle } = new Function("fs", "path", "vm", "__dirname", `${tools}\nreturn { boot, summary, update, settle };`)(fs, path, vm, __dirname);

const web = path.join(__dirname, "..", "web");
const esm = (...parts) => import(`file:///${path.join(web, ...parts).replaceAll("\\", "/")}`);
let model;
let history;
let TextSelection;
test.before(async () => {
  model = await esm("textmodel.js");
  history = await esm("vendor", "prosemirror", "prosemirror-history", "index.js");
  TextSelection = (await esm("vendor", "prosemirror", "prosemirror-state", "index.js")).TextSelection;
});

const para = (...texts) => ({ type: "paragraph", content: texts.map((text) => ({ type: "text", text })) });
const docOf = (...blocks) => ({ type: "doc", content: blocks });
const hello = docOf(para("안녕"));
const tview = (id, body) => ({ section: "s", id, kind: "text", source: "", body });
const ipc = (app) => app.calls.filter((c) => c.cmd.startsWith("doc_") && c.cmd !== "doc_take_pending");
const names = (app) => ipc(app).map((c) => c.cmd);

// 동봉 ProseMirror 상태(TextDoc)를 가짜 편집기 요소에 단다. el.doc 으로 사용자가 치고 되돌리는 일을 흉내 낸다.
const withText = () => ({
  canon: (body) => model.canon(body),
  attach(el, canonJson) {
    const t = new model.TextDoc(canonJson);
    el.doc = t;
    Object.defineProperty(el, "value", { get: () => t.value, set: (v) => (t.value = v) });
    el.resetHistory = () => t.resetHistory();
    el.closeHistory = () => t.closeHistory();
  },
});
const type = (el, s) => el.doc.apply(el.doc.state.tr.insertText(s)); // 커서(문서 맨 앞 글 안)에 친다
const undoIn = (el) => history.undo(el.doc.state, (tr) => el.doc.apply(tr));
// Rust 흉내: set_body 를 받아 그 body 로 영역을 바꿔 답한다.
const rustText = (extra = {}) => ({
  doc_apply: (a) => update(["t1"], { changed: [tview("t1", JSON.parse(a.op.body))] }),
  ...extra,
});

async function opened(opts = {}, body = hello) {
  const app = boot({ withText: withText(), rpc: rustText(), ...opts });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [tview("t1", body)]));
  return app;
}

test("canon: 빈 글은 빈 문단, 같은 글은 같은 문자열, 모르는 노드·마크·값은 null(그대로 보존)", () => {
  assert.equal(model.canon(null), JSON.stringify(docOf({ type: "paragraph" })));
  assert.equal(model.canon(hello), JSON.stringify(hello));
  assert.equal(model.canon(JSON.parse(model.canon(hello))), model.canon(hello), "정규형은 다시 읽어도 같다");
  const list = docOf({ type: "bullet_list", content: [{ type: "list_item", content: [para("가")] }] });
  assert.notEqual(model.canon(list), null);
  assert.notEqual(model.canon(docOf({ type: "heading", attrs: { level: 3 }, content: [{ type: "text", text: "제목", marks: [{ type: "strong" }] }] })), null);
  for (const bad of [
    docOf({ type: "code_block", content: [{ type: "text", text: "x" }] }), // 스키마에 없는 노드
    docOf({ type: "paragraph", content: [{ type: "text", text: "x", marks: [{ type: "code" }] }] }), // 없는 마크
    docOf({ type: "paragraph", attrs: { align: "center" }, content: [{ type: "text", text: "x" }] }), // 읽다 버려질 값
    docOf({ type: "paragraph", content: [{ type: "mystery" }] }),
    { type: "paragraph" }, // doc 이 아니다
    {},
    { type: "doc", content: [] }, // 내용 규칙(block+)을 어긴다
  ]) {
    assert.equal(model.canon(bad), null, JSON.stringify(bad));
  }
  assert.notEqual(model.canon(docOf({ type: "paragraph", content: [], attrs: {} })), null, "빈 배열·빈 객체는 PM 이 생략할 뿐 값을 잃지 않는다");
});

test("TextDoc: 치면 value 가 바뀌고, 내부 undo 는 처음으로 되돌리며, resetHistory 뒤에는 되돌릴 것이 없다", () => {
  const base = model.canon(hello);
  const t = new model.TextDoc(base);
  assert.equal(t.value, base);
  t.apply(t.state.tr.insertText("가"));
  assert.notEqual(t.value, base);
  assert.equal(history.undo(t.state, (tr) => t.apply(tr)), true);
  assert.equal(t.value, base, "미확정 중 내부 undo 가 Rust 판과 같은 글로 돌아온다");
  t.apply(t.state.tr.insertText("나"));
  const typed = t.value;
  t.resetHistory();
  assert.equal(t.value, typed, "history 만 비우고 글·선택은 그대로");
  assert.equal(history.undo(t.state, () => {}), false, "확정 뒤 내부 undo 스택은 비어 있다");
  t.value = base;
  assert.equal(t.value, base, "Rust 판으로 통째로 바꾼다");
});

test("단축키: 굵게·기울임·제목 1~6·글머리 목록·번호 목록·문단·Enter·Mod-z (동봉 keymap 을 가짜 view 로 돌린다)", () => {
  const press = (t, init) => {
    const event = { key: "", code: "", keyCode: 0, ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, ...init, preventDefault() {} };
    const view = { get state() { return t.state; }, dispatch: (tr) => t.apply(tr) };
    return t.state.plugins.some((p) => p.props.handleKeyDown && p.props.handleKeyDown(view, event));
  };
  const first = (t) => JSON.parse(t.value).content[0];
  const t = new model.TextDoc(model.canon(hello));
  for (const level of [1, 2, 3, 4, 5, 6]) {
    assert.equal(press(t, { key: String(level), ctrlKey: true, shiftKey: true }), true, `제목 ${level}`);
    assert.deepEqual([first(t).type, first(t).attrs.level], ["heading", level]);
  }
  assert.equal(press(t, { key: "0", ctrlKey: true, shiftKey: true }), true);
  assert.equal(first(t).type, "paragraph");
  assert.equal(press(t, { key: "8", ctrlKey: true, shiftKey: true }), true);
  assert.equal(first(t).type, "bullet_list");
  assert.equal(model.canon(JSON.parse(t.value)), t.value, "단축키가 만든 글도 우리 스키마로 다시 읽힌다");
  const n = new model.TextDoc(model.canon(hello));
  assert.equal(press(n, { key: "9", ctrlKey: true, shiftKey: true }), true);
  assert.equal(first(n).type, "ordered_list");
  // 굵게·기울임은 선택이 있어야 한다: 글 "안녕" 전체.
  for (const [key, mark] of [["b", "strong"], ["i", "em"]]) {
    const m = new model.TextDoc(model.canon(hello));
    m.apply(m.state.tr.setSelection(TextSelection.create(m.state.doc, 1, 3)));
    assert.equal(press(m, { key, ctrlKey: true }), true, key);
    assert.deepEqual(first(m).content[0].marks, [{ type: mark }]);
  }
  // Enter 는 목록 항목을 나누고, Mod-z 는 history 를 부른다.
  assert.equal(press(n, { key: "Enter" }), true);
  assert.equal(first(n).content.length, 2, "항목이 둘로 나뉜다");
  assert.equal(press(n, { key: "z", ctrlKey: true }), true);
  assert.equal(first(n).content.length, 1, "Mod-z 가 방금 나눈 것을 되돌린다");
});

test("blur 확정 한 번은 doc_apply(set_body) 한 번이고, 응답이 오면 Rust 판과 같아진다", async () => {
  const app = await opened();
  const row = app.row("t1");
  assert.equal(row.mode, "text");
  const el = app.texts()[0];
  app.focusIn(el);
  type(el, "가");
  assert.deepEqual(names(app), [], "치는 동안은 IPC 가 없다");
  app.leave(el);
  await settle();
  assert.deepEqual(names(app), ["doc_apply"]);
  const call = ipc(app)[0].args;
  assert.equal(call.id, "d1");
  assert.deepEqual(call.op.op, "set_body");
  assert.equal(call.op.region, "t1");
  assert.equal(typeof call.op.body, "string", "body 는 JSON 문자열");
  assert.equal(JSON.parse(call.op.body).content[0].content[0].text, "가안녕");
  assert.equal(call.op.body, el.value, "보낸 글이 편집기 정규형 그대로");
  assert.equal(row.view.body.content[0].content[0].text, "가안녕", "응답이 Rust 판을 갱신했다");
  assert.equal(app.current().dirty, true);
  assert.equal(row.inflight, 0);
});

test("바뀐 것이 없으면 blur 해도 IPC 가 없다(빈 글 영역도)", async () => {
  const app = await opened();
  const el = app.texts()[0];
  app.focusIn(el);
  app.leave(el);
  type(el, "x");
  undoIn(el); // 쳤다가 되돌려 처음 글로
  app.leave(el);
  await settle();
  assert.deepEqual(names(app), []);
  const blank = await opened({}, null);
  const empty = blank.texts()[0];
  assert.equal(empty.value, model.canon(null));
  blank.focusIn(empty);
  blank.leave(empty);
  await settle();
  assert.deepEqual(names(blank), [], "빈 body 는 빈 문단과 같은 글이다");
});

test("미확정 중 Ctrl+Z 는 IPC 없이 편집기에 맡기고, 처음으로 돌아온 뒤 Ctrl+Z 는 doc_undo 한 번이다", async () => {
  const app = await opened({ rpc: rustText({ doc_undo: () => update(["t1"], { changed: [tview("t1", hello)] }) }) });
  const el = app.texts()[0];
  app.focusIn(el);
  type(el, "가");
  const first = app.docKey("z", { ctrlKey: true });
  await settle();
  assert.equal(first.defaultPrevented, false, "편집기(ProseMirror)가 받도록 막지 않는다");
  assert.equal(first.stopped, false);
  assert.deepEqual(names(app), []);
  assert.equal(undoIn(el), true, "편집기의 history 가 되돌린다");
  const second = app.docKey("z", { ctrlKey: true });
  await settle();
  assert.equal(second.defaultPrevented, true);
  assert.equal(second.stopped, true, "편집기가 한 번 더 되돌리지 못하게 전파를 끊는다");
  assert.deepEqual(names(app), ["doc_undo"]);
});

test("확정 뒤에는 내부 history 가 비어 있고 Ctrl+Z 는 doc_undo 한 번이다", async () => {
  const app = await opened({ rpc: rustText({ doc_undo: () => update(["t1"], { changed: [tview("t1", hello)] }) }) });
  const el = app.texts()[0];
  app.focusIn(el);
  type(el, "가");
  app.leave(el);
  await settle();
  assert.equal(undoIn(el), false, "확정하면서 내부 undo 를 비웠다");
  app.docKey("z", { ctrlKey: true });
  await settle();
  assert.deepEqual(names(app), ["doc_apply", "doc_undo"]);
  assert.equal(el.value, model.canon(hello), "undo 응답이 편집기를 Rust 판으로 되돌린다");
});

test("응답을 기다리는 동안 더 친 글은 응답이 덮지 않고, 남은 글은 다음 확정으로 간다", async () => {
  let release;
  const gate = new Promise((r) => (release = r));
  const app = await opened({
    rpc: rustText({
      doc_apply: async (a) => {
        await gate;
        return update(["t1"], { changed: [tview("t1", JSON.parse(a.op.body))] });
      },
    }),
  });
  const el = app.texts()[0];
  app.focusIn(el);
  type(el, "가");
  const sent = el.value;
  app.leave(el);
  await settle();
  app.focusIn(el);
  type(el, "나"); // 응답 전 재입력
  const typed = el.value;
  release();
  await settle();
  assert.equal(el.value, typed, "응답이 사용자가 더 친 글을 덮지 않는다");
  assert.notEqual(typed, sent);
  assert.equal(app.row("t1").view.body.content[0].content[0].text, "가안녕", "Rust 판은 먼저 보낸 글");
  app.leave(el);
  await settle();
  assert.equal(app.cmds("doc_apply").length, 2, "남은 글은 다음 확정 한 번으로 간다");
  assert.equal(JSON.parse(app.cmds("doc_apply")[1].args.op.body).content[0].content[0].text, "가나안녕", "커서는 확정 뒤에도 그 자리");
});

test("떠나기 전 flush 가 글 영역 미확정을 set_body 로 확정한다(실패하면 떠나지 않는다)", async () => {
  const app = await opened({ rpc: rustText({ doc_new: () => summary("d2") }) });
  const el = app.texts()[0];
  app.focusIn(el);
  type(el, "가");
  app.get("new").onclick(); // blur 없이 곧장 새 문서로
  await settle();
  assert.deepEqual(names(app), ["doc_apply"], "새 문서 전에 확정이 먼저 가고, 저장 안 함이 되었으니 묻는다");
  assert.equal(app.get("ask").hidden, false);
  app.pick("버림").onclick();
  await settle();
  assert.deepEqual(names(app), ["doc_apply", "doc_new", "doc_close"], "옛 문서는 새 문서가 뜬 뒤 닫는다");
  assert.equal(JSON.parse(app.cmds("doc_apply")[0].args.op.body).content[0].content[0].text, "가안녕");

  const bad = await opened({ rpc: rustText({ doc_apply: () => new Error("저널 실패"), doc_new: () => summary("d2") }) });
  const text = bad.texts()[0];
  bad.focusIn(text);
  type(text, "가");
  const typed = text.value;
  await bad.get("new").onclick();
  await settle();
  assert.equal(bad.cmds("doc_new").length, 0, "확정 못 한 글이 있으면 새 문서로 가지 않는다");
  assert.equal(bad.current().id, "d1");
  assert.equal(text.value, typed, "친 글은 그대로");
});

test("못 읽는 body(모르는 노드·마크)는 편집기를 열지 않고 그대로 보존하며 IPC 도 없다", async () => {
  const code = docOf({ type: "code_block", content: [{ type: "text", text: "x = 1" }] });
  const app = await opened({}, code);
  const row = app.row("t1");
  assert.equal(row.mode, "keep");
  assert.equal(app.texts().length, 0, "편집기를 만들지 않는다");
  assert.equal(row.text, null);
  assert.match(row.body.children[0].textContent, /그대로 보존/);
  await app.get("new").onclick();
  await settle();
  assert.equal(app.cmds("doc_apply").length, 0, "건드리지 않았으니 저장 때 원문이 그대로 남는다");
  // 편집기가 없으면(padText 없음) 읽을 수 있는 글도 같다.
  const bare = boot({ rpc: rustText() });
  await settle();
  bare.show(summary("d1", "C:/a.odpad", [tview("t1", hello)]));
  assert.equal(bare.row("t1").mode, "keep");
});

test("Enter 는 글 영역에서 확정이 아니다(편집기가 줄을 나눈다)", async () => {
  const app = await opened();
  const el = app.texts()[0];
  app.focusIn(el);
  type(el, "가");
  const e = app.keyIn(el, "Enter");
  await settle();
  assert.equal(e.defaultPrevented, false);
  assert.equal(e.stopped, false);
  assert.deepEqual(names(app), []);
  const esc = app.keyIn(el, "Escape");
  assert.equal(esc.defaultPrevented, false);
});

test("Rust 응답(되돌리기·다시 하기)이 글 영역을 새 body 로 맞춘다 — 친 글이 없을 때만", async () => {
  const other = docOf(para("다른 글"));
  const app = await opened({ rpc: rustText({ doc_undo: () => update(["t1"], { changed: [tview("t1", other)] }) }) });
  const el = app.texts()[0];
  app.get("undo").onclick();
  await settle();
  assert.equal(el.value, model.canon(other));
  assert.equal(app.row("t1").mode, "text", "편집기는 그대로 둔다");
  assert.equal(app.texts().length, 1);
  app.focusIn(el);
  type(el, "!");
  const typed = el.value;
  app.get("undo").onclick();
  await settle();
  assert.equal(el.value, typed, "미확정 글은 undo 응답이 덮지 않는다");
});

test("글 영역 더하기: insert_region kind text, 새 영역은 편집기가 포커스를 받는다", async () => {
  const fresh = tview("t2", null);
  const app = await opened({
    rpc: rustText({
      doc_apply: (a) => (a.op.op === "insert_region" ? update(["t1", "t2"], { changed: [fresh], focus: "t2" }) : update(["t1"])),
    }),
  });
  assert.equal(app.get("add-text").disabled, false);
  app.get("add-text").onclick();
  await settle();
  assert.deepEqual(app.cmds("doc_apply")[0].args.op, { op: "insert_region", kind: "text", after: "t1" });
  const second = app.row("t2");
  assert.equal(second.mode, "text");
  assert.equal(second.text.value, model.canon(null));
  assert.equal(app.state.active, second.text, "새 글 영역에 포커스");
  assert.equal(app.get("add-text").disabled, false);
});

test("canon: 모르는 키는 값이 비어도 보존한다(attrs 의 빈 배열·텍스트 노드의 빈 객체) — Codex 1차 1", async () => {
  const future = docOf({ type: "heading", attrs: { level: 1, future: [] }, content: [{ type: "text", text: "A" }] });
  assert.equal(model.canon(future), null, "attrs 의 모르는 빈 배열");
  assert.equal(model.canon(docOf({ type: "heading", attrs: { level: 1, future: {} }, content: [{ type: "text", text: "A" }] })), null, "attrs 의 모르는 빈 객체");
  assert.equal(model.canon(docOf({ type: "paragraph", content: [{ type: "text", text: "A", future: {} }] })), null, "텍스트 노드의 모르는 빈 객체");
  assert.equal(model.canon(docOf({ type: "paragraph", future: [] })), null, "노드의 모르는 빈 배열");
  assert.equal(model.canon(docOf({ type: "paragraph", content: [{ type: "text", text: "A", marks: [{ type: "strong", attrs: { future: 1 } }] }] })), null, "마크의 모르는 attrs");
  const app = await opened({}, future);
  assert.equal(app.row("t1").mode, "keep", "편집기가 열리지 않고 그대로 보존");
  assert.deepEqual(app.texts(), []);
  // 같은 뜻의 생략은 그대로 편집기로 열린다.
  assert.notEqual(model.canon(docOf({ type: "paragraph", attrs: {}, content: [] })), null, "빈 attrs·content 생략");
  assert.notEqual(model.canon(docOf({ type: "heading", content: [{ type: "text", text: "A", marks: [] }] })), null, "기본 level 생략·빈 marks");
});

test("canon: 마크 순서만 다른 body 는 편집기로 열고 스키마 순서로 낸다 — Codex 1차 4", () => {
  const bold = (marks) => docOf({ type: "paragraph", content: [{ type: "text", text: "A", marks }] });
  const asIs = bold([{ type: "strong" }, { type: "em" }]);
  const sorted = model.canon(asIs);
  assert.notEqual(sorted, null);
  assert.deepEqual(JSON.parse(sorted).content[0].content[0].marks, [{ type: "em" }, { type: "strong" }]);
  assert.equal(model.canon(bold([{ type: "em" }, { type: "strong" }])), sorted, "순서가 달라도 같은 글");
  assert.equal(model.canon(bold([{ type: "strong" }, { type: "strong" }])), null, "같은 마크 둘은 다른 뜻");
  assert.equal(model.canon(bold([{ type: "strong" }, { type: "code" }])), null, "모르는 마크");
});

test("canon: 범위 밖 attrs 값(제목 1~6 밖, 정수 아닌 값)은 보존한다 — Codex 1차 5", () => {
  const heading = (level) => docOf({ type: "heading", attrs: { level }, content: [{ type: "text", text: "A" }] });
  for (const level of [1, 2, 6]) assert.notEqual(model.canon(heading(level)), null, `level ${level}`);
  for (const level of [0, 7, 9, -1, 1.5, "2", null]) assert.equal(model.canon(heading(level)), null, `level ${JSON.stringify(level)}`);
  const ordered = (order) => docOf({ type: "ordered_list", attrs: { order }, content: [{ type: "list_item", content: [para("가")] }] });
  assert.notEqual(model.canon(ordered(3)), null);
  assert.equal(model.canon(ordered("x")), null);
});

test("확정이 실패하면 글도 내부 undo 도 그대로 남아 Ctrl+Z 가 된다 — Codex 1차 2", async () => {
  const app = await opened({ rpc: rustText({ doc_apply: () => new Error("저널 실패"), doc_new: () => summary("d2") }) });
  const el = app.texts()[0];
  app.focusIn(el);
  type(el, "가");
  assert.equal(history.undoDepth(el.doc.state), 1);
  const typed = el.value;
  await app.get("new").onclick(); // blur 없이 새 문서로: 확정이 실패해 떠나지 못한다
  assert.deepEqual(names(app), ["doc_apply"]);
  assert.equal(el.value, typed, "글은 그대로");
  assert.equal(history.undoDepth(el.doc.state), 1, "내부 undo 이력도 그대로");
  const key = app.docKey("z", { ctrlKey: true });
  await settle();
  assert.equal(key.defaultPrevented, false, "미확정 글이라 Ctrl+Z 는 편집기 몫");
  assert.deepEqual(names(app), ["doc_apply"], "doc_undo 로 새지 않는다");
  assert.equal(undoIn(el), true);
  assert.equal(el.value, model.canon(hello), "처음 글로 돌아온다");
});

test("확정이 Rust 에 닿으면 그 응답에서 내부 undo 를 비운다(응답 전에는 남아 있다)", async () => {
  let release;
  const gate = new Promise((r) => (release = r));
  const app = await opened({
    rpc: rustText({
      doc_apply: async (a) => {
        await gate;
        return update(["t1"], { changed: [tview("t1", JSON.parse(a.op.body))] });
      },
    }),
  });
  const el = app.texts()[0];
  app.focusIn(el);
  type(el, "가");
  app.leave(el);
  await settle();
  assert.equal(history.undoDepth(el.doc.state), 1, "응답 전에는 이력이 있다");
  release();
  await settle();
  assert.equal(history.undoDepth(el.doc.state), 0, "Rust 가 받았다고 답한 뒤 비운다");
});

// 같은 history 그룹(500ms 안)이 되게 시각을 직접 준다. 시간 단언은 없다.
const typeAt = (el, s, time) => el.doc.apply(el.doc.state.tr.insertText(s).setTime(time));
const gated = () => {
  let release;
  const gate = new Promise((r) => (release = r));
  const rpc = rustText({
    doc_apply: async (a) => {
      await gate;
      return update(["t1"], { changed: [tview("t1", JSON.parse(a.op.body))] });
    },
    doc_undo: () => update(["t1"], { changed: [tview("t1", hello)] }),
  });
  return { rpc, release: () => release() };
};

test("응답 전에 이어 쓴 글은 확정 경계에서 갈라져 Ctrl+Z 가 그 글만 되돌리고, 다음 Ctrl+Z 는 Rust 로 간다 — Codex 2차 1", async () => {
  const { rpc, release } = gated();
  const app = await opened({ rpc });
  const el = app.texts()[0];
  app.focusIn(el);
  typeAt(el, "B", 1000);
  app.leave(el);
  await settle();
  app.focusIn(el);
  typeAt(el, "C", 1100); // 응답 전 재입력, 앞 글과 같은 그룹이 될 시각
  release();
  await settle();
  assert.equal(history.undoDepth(el.doc.state), 2, "미정 길이라 이력을 두되 확정 경계에서 갈라져 있다");
  const first = app.docKey("z", { ctrlKey: true });
  assert.equal(first.defaultPrevented, false, "화면 글이 Rust 판과 달라 편집기 몫");
  assert.equal(undoIn(el), true);
  assert.equal(el.doc.state.doc.textContent, "B안녕", "확정한 B 는 남고 C 만 되돌아간다");
  assert.equal(el.value, model.canon(app.row("t1").view.body), "칸이 Rust 판과 같아졌다");
  const second = app.docKey("z", { ctrlKey: true });
  await settle();
  assert.equal(second.defaultPrevented, true);
  assert.equal(app.cmds("doc_undo").length, 1, "두 번째 Ctrl+Z 는 Rust undo");
});

test("응답 전에 켠 굵게는 응답이 내부 undo 를 비워도 남아 다음 글자가 굵다 — Codex 2차 2", async () => {
  const { rpc, release } = gated();
  const app = await opened({ rpc });
  const el = app.texts()[0];
  app.focusIn(el);
  type(el, "B");
  app.leave(el);
  await settle();
  app.focusIn(el);
  const { toggleMark } = await esm("vendor", "prosemirror", "prosemirror-commands", "index.js");
  toggleMark(model.schema.marks.strong)(el.doc.state, (tr) => el.doc.apply(tr)); // 커서에서 굵게: 본문은 안 바뀌고 storedMarks 만 선다
  release();
  await settle();
  assert.equal(history.undoDepth(el.doc.state), 0, "확정 응답이라 이력은 비었다");
  assert.deepEqual(el.doc.state.storedMarks?.map((m) => m.type.name), ["strong"], "입력 서식이 남았다");
  type(el, "C");
  assert.match(el.value, /"marks":\[\{"type":"strong"\}\]/, "C 가 굵다");
});
