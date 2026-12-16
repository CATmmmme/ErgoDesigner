// 글 영역(편집 화면 3단계) 화면 계약 시험 — 구현자 시험(web_text.test.js)과 따로, design-plan 1.3·8.6 과 영역 표(108줄)에서 출발한다.
// 실행: node --test crates/pad-app/tests/text_contract.test.js
// 동봉 ProseMirror 상태(TextDoc)를 node 에서 그대로 돌리고 DOM·IPC 는 web_app.test.js 의 boot 흉내를 쓴다(창 없음).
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
test.before(async () => {
  model = await esm("textmodel.js");
});

const para = (...texts) => ({ type: "paragraph", content: texts.map((text) => ({ type: "text", text })) });
const docOf = (...blocks) => ({ type: "doc", content: blocks });
const hello = docOf(para("안녕"));
const tview = (id, body) => ({ section: "s", id, kind: "text", source: "", body });
const ipc = (app) => app.calls.filter((c) => c.cmd.startsWith("doc_") && c.cmd !== "doc_take_pending");
const names = (app) => ipc(app).map((c) => c.cmd);

const withText = () => ({
  canon: (body) => model.canon(body),
  attach(el, canonJson) {
    const t = new model.TextDoc(canonJson);
    el.doc = t;
    Object.defineProperty(el, "value", { get: () => t.value, set: (v) => (t.value = v) });
    el.resetHistory = () => t.resetHistory();
  },
});
const type = (el, s) => el.doc.apply(el.doc.state.tr.insertText(s));
// Rust 흉내: set_body 를 받아 그 영역을 그 body 로 바꿔 답한다(영역 id 는 op 가 정한다).
const rustText = (extra = {}, ids = ["t1"]) => ({
  doc_apply: (a) => update(ids, { changed: [tview(a.op.region, JSON.parse(a.op.body))] }),
  ...extra,
});

async function opened(regions, opts = {}) {
  const { rpc, ...rest } = opts;
  const app = boot({ withText: withText(), rpc: { ...rustText({}, regions.map((r) => r.id)), ...rpc }, ...rest });
  await settle();
  app.show(summary("d1", "C:/a.odpad", regions));
  return app;
}
const one = (body) => [tview("t1", body)];

test("우리 스키마로 읽히는 body 는 열기만 하고 포커스를 줬다 떠나도 doc_apply 도 저장 안 함 표시도 없다", async () => {
  const readable = [
    null, // 빈 글
    hello,
    { content: [{ content: [{ text: "안녕", type: "text" }], type: "paragraph" }], type: "doc" }, // 키 순서가 다르다
    docOf({ type: "paragraph", attrs: {}, content: [{ type: "text", text: "빈 attrs" }] }),
    docOf({ type: "heading", attrs: { level: 1 }, content: [{ type: "text", text: "제목", marks: [{ type: "em" }, { type: "strong" }] }] }), // 마크 순서는 스키마 순서(em, strong)
    docOf({ type: "ordered_list", content: [{ type: "list_item", content: [para("가"), { type: "bullet_list", content: [{ type: "list_item", content: [para("나")] }] }] }] }),
  ];
  for (const body of readable) {
    const app = await opened(one(body));
    assert.equal(app.row("t1").mode, "text", JSON.stringify(body));
    const el = app.texts()[0];
    for (let i = 0; i < 3; i++) {
      app.focusIn(el);
      app.leave(el);
    }
    await settle();
    assert.deepEqual(names(app), [], `열기만 한 글: ${JSON.stringify(body)}`);
    assert.equal(app.current().dirty, false);
    assert.equal(app.row("t1").inflight, 0);
  }
});

test("스키마 밖 노드·마크·attrs 가 든 body 는 편집기를 열지 않고, 포커스·떠나기·창 닫기에도 set_body 가 없고 원문 그대로다", async () => {
  const foreign = [
    docOf({ type: "blockquote", content: [para("인용")] }),
    docOf({ type: "code_block", content: [{ type: "text", text: "x" }] }),
    docOf(para("a"), { type: "mystery", attrs: { k: [1, { z: null }] } }),
    docOf({ type: "paragraph", content: [{ type: "text", text: "링크", marks: [{ type: "link", attrs: { href: "http://x" } }] }] }),
    docOf({ type: "paragraph", content: [{ type: "text", text: "코드", marks: [{ type: "code" }] }] }),
    docOf({ type: "paragraph", attrs: { align: "center" }, content: [{ type: "text", text: "정렬" }] }),
    { type: "doc", content: [{ type: "paragraph", extra: 1 }] },
  ];
  for (const body of foreign) {
    const original = JSON.stringify(body);
    const app = await opened(one(body));
    const row = app.row("t1");
    assert.equal(row.mode, "keep", original);
    assert.equal(app.texts().length, 0, `편집기가 만들어지면 안 된다: ${original}`);
    assert.equal(JSON.stringify(row.view.body), original, "화면이 쥔 원문이 그대로");
    app.blur(row.el); // 행 바깥을 건드려도 처리기가 조용하다
    const closing = app.quitWindow();
    await settle();
    await closing;
    assert.deepEqual(names(app), ["doc_close"], `set_body 없이 닫힌다: ${original}`);
    assert.equal(app.state.destroyed, 1);
  }
});

test("확정은 blur 한 번에 doc_apply(set_body) 한 번이다: 여러 번 친 글도, 같은 글로 다시 blur 해도", async () => {
  const app = await opened(one(hello));
  const el = app.texts()[0];
  app.focusIn(el);
  type(el, "가");
  type(el, "나");
  type(el, "다");
  assert.deepEqual(names(app), [], "치는 동안 IPC 없음");
  app.leave(el);
  await settle();
  assert.deepEqual(names(app), ["doc_apply"]);
  assert.equal(JSON.parse(ipc(app)[0].args.op.body).content[0].content[0].text, "가나다안녕");
  for (let i = 0; i < 3; i++) {
    app.focusIn(el);
    app.leave(el);
  }
  await settle();
  assert.deepEqual(names(app), ["doc_apply"], "Rust 판과 같아진 글은 다시 보내지 않는다");
});

test("글 영역 둘을 각각 확정하면 영역마다 set_body 한 번씩이고 서로 영역 id 가 섞이지 않는다", async () => {
  const app = await opened([tview("t1", hello), tview("t2", docOf(para("둘째")))]);
  const [a, b] = app.texts();
  app.focusIn(a);
  type(a, "A");
  app.leave(a);
  app.focusIn(b);
  type(b, "B");
  app.leave(b);
  await settle();
  const sent = ipc(app).map((c) => [c.cmd, c.args.op.op, c.args.op.region]);
  assert.deepEqual(sent, [["doc_apply", "set_body", "t1"], ["doc_apply", "set_body", "t2"]]);
});

test("미확정 중 Ctrl+Z 는 몇 번을 눌러도 IPC 가 없고, 확정 뒤 Ctrl+Z 는 doc_undo·Ctrl+Y 는 doc_redo 한 번씩이다", async () => {
  const app = await opened(one(hello), { rpc: rustText({ doc_undo: () => update(["t1"], { changed: [tview("t1", hello)] }), doc_redo: () => update(["t1"], { changed: [tview("t1", hello)] }) }) });
  const el = app.texts()[0];
  app.focusIn(el);
  type(el, "가");
  for (let i = 0; i < 3; i++) {
    const e = app.docKey("z", { ctrlKey: true });
    assert.equal(e.defaultPrevented, false, "편집기 몫이라 막지 않는다");
  }
  await settle();
  assert.deepEqual(names(app), []);
  app.leave(el);
  await settle();
  assert.deepEqual(names(app), ["doc_apply"]);
  app.focusIn(el); // 확정 뒤 다시 포커스: 내부 history 는 비어 있어 미확정이 아니다
  app.docKey("z", { ctrlKey: true });
  await settle();
  assert.deepEqual(names(app), ["doc_apply", "doc_undo"]);
  app.docKey("y", { ctrlKey: true });
  await settle();
  assert.deepEqual(names(app), ["doc_apply", "doc_undo", "doc_redo"]);
  app.docKey("z", { ctrlKey: true, shiftKey: true });
  await settle();
  assert.deepEqual(names(app).slice(-1), ["doc_redo"], "Ctrl+Shift+Z 도 redo 한 번");
});

test("떠나기(새 문서·열기·닫기·창 닫기) 전 글 영역 미확정은 확정되고, 확정이 실패하면 떠나지 않는다", async () => {
  const leaves = {
    새: { click: (app) => app.get("new").onclick(), cmd: "doc_new", rpc: { doc_new: () => summary("d2") } },
    열기: { click: (app) => app.get("open").onclick(), cmd: "doc_open", rpc: { doc_open: () => summary("d2", "C:/b.odpad") }, openTo: "C:/b.odpad" },
    닫기: { click: (app) => app.get("close").onclick(), cmd: "doc_close", rpc: {} },
    창: { click: (app) => app.quitWindow(), cmd: "doc_close", rpc: {} },
  };
  for (const [label, how] of Object.entries(leaves)) {
    // 성공: 확정 op 가 먼저 가고, 저장 안 함이 되었으니 묻고, 버림 뒤에 떠난다.
    const ok = await opened(one(hello), { rpc: rustText(how.rpc), openTo: how.openTo ?? null });
    const el = ok.texts()[0];
    ok.focusIn(el);
    type(el, "가");
    const going = how.click(ok);
    await settle();
    assert.deepEqual(names(ok), ["doc_apply"], `${label}: 떠나기 전에 확정이 먼저`);
    assert.equal(JSON.parse(ok.cmds("doc_apply")[0].args.op.body).content[0].content[0].text, "가안녕");
    ok.pick("버림").onclick();
    await settle();
    await going;
    assert.ok(names(ok).includes(how.cmd), `${label}: 확정 뒤에 떠난다 ${names(ok)}`);
    assert.equal(names(ok)[0], "doc_apply");

    // 실패: Rust 가 거절하면 떠나지 않고 친 글이 그대로 있다.
    const bad = await opened(one(hello), { rpc: { ...rustText(how.rpc), doc_apply: () => new Error("저널 실패") }, openTo: how.openTo ?? null });
    const text = bad.texts()[0];
    bad.focusIn(text);
    type(text, "가");
    const typed = text.value;
    await how.click(bad);
    await settle();
    assert.equal(bad.cmds(how.cmd).length, 0, `${label}: 확정 못 한 글이 있으면 ${how.cmd} 를 부르지 않는다`);
    assert.equal(bad.current().id, "d1");
    assert.equal(bad.state.destroyed, 0, `${label}: 창을 닫지 않는다`);
    assert.equal(text.value, typed, `${label}: 친 글은 그대로`);
    assert.equal(bad.get("ask-buttons").children.length, 0, `${label}: 확정 못 한 채 저장 질문으로 넘어가지 않는다`);
  }
});

test("글 영역 둘 중 하나만 확정에 실패해도 떠나지 않는다(성공한 쪽은 이미 Rust 에 들어갔다)", async () => {
  const app = await opened([tview("t1", hello), tview("t2", docOf(para("둘째")))], {
    rpc: { ...rustText({ doc_new: () => summary("d2") }), doc_apply: (a) => (a.op.region === "t2" ? new Error("실패") : update(["t1", "t2"], { changed: [tview(a.op.region, JSON.parse(a.op.body))] })) },
  });
  const [a, b] = app.texts();
  app.focusIn(a);
  type(a, "A");
  app.focusIn(b);
  type(b, "B");
  await app.get("new").onclick();
  await settle();
  assert.equal(app.cmds("doc_new").length, 0);
  assert.deepEqual(app.cmds("doc_apply").map((c) => c.args.op.region).sort(), ["t1", "t2"]);
  assert.equal(app.current().id, "d1");
  assert.equal(b.value.includes("B"), true, "실패한 쪽의 글은 남아 있다");
});
