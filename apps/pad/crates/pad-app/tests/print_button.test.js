// 'PDF' 단추 시험(app.js exportPdf): 저장 대화상자 → doc_print_pdf, 취소·오류·미확정 편집. boot(DOM·IPC 흉내)는 web_app.test.js 의 것을
// web_contract.test.js 와 같은 방식으로 잘라 쓴다(PDF 저장 대화상자는 Rust 명령 dialog_save_pdf 라 boot 가 state.saveArgs 에 남긴다).
// 실행: node --test crates/pad-app/tests/print_button.test.js
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");

const source = fs.readFileSync(path.join(__dirname, "web_app.test.js"), "utf8");
const a = source.indexOf("const SRC =");
const b = source.indexOf('test("저장 대화상자', a);
assert.ok(a >= 0 && b > a, "web_app.test.js 에서 도구 구간을 못 찾음");
const tools = source.slice(a, b);
const { boot, summary, region, settle } = new Function("fs", "path", "vm", "__dirname", `${tools}\nreturn { boot, summary, region, settle };`)(fs, path, vm, __dirname);

const pdfCalls = (app) => app.cmds("doc_print_pdf");

test("문서가 없으면 PDF 단추는 꺼져 있고, 문서를 열면 켜진다", async () => {
  const app = boot();
  await settle();
  app.show(summary("d1", "C:/a.odpad"));
  assert.equal(app.get("pdf").disabled, false);
});

test("PDF 단추: PDF 저장 대화상자(Rust 가 문서 id 로 .odpad → .pdf 기본 이름) → doc_print_pdf(id, path) → 성공 글", async () => {
  const app = boot({ saveTo: "C:/out/a.pdf", rpc: { doc_print_pdf: () => null } });
  await settle();
  app.show(summary("d1", "C:/a.odpad"));
  await app.get("pdf").onclick();
  assert.deepEqual(JSON.parse(JSON.stringify(app.state.saveArgs)), [{ cmd: "dialog_save_pdf", args: { id: "d1" } }]);
  assert.deepEqual(pdfCalls(app).map((c) => c.args), [{ id: "d1", path: "C:/out/a.pdf" }]);
  assert.match(app.note().textContent, /PDF 로 내보냈습니다: C:\/out\/a\.pdf/);
  assert.equal(app.get("pdf").disabled, false);
});

test("저장 대화상자를 취소하면 인쇄하지 않는다", async () => {
  const app = boot({ saveTo: null });
  await settle();
  app.show(summary("d1"));
  await app.get("pdf").onclick();
  assert.equal(pdfCalls(app).length, 0);
});

test("인쇄가 실패하면 오류 글을 보이고 단추를 다시 켠다", async () => {
  const app = boot({ saveTo: "C:/out/a.pdf", rpc: { doc_print_pdf: () => new Error("PDF 쓰기: 시간 초과(120초)") } });
  await settle();
  app.show(summary("d1"));
  await app.get("pdf").onclick();
  assert.match(app.note().textContent, /시간 초과/);
  assert.equal(app.note().className, "error");
  assert.equal(app.get("pdf").disabled, false);
});

test("만드는 중에는 단추가 꺼지고 두 번째 누름은 두 번째 인쇄를 만들지 않는다", async () => {
  let finish;
  const slow = new Promise((r) => (finish = r));
  const app = boot({ saveTo: "C:/out/a.pdf", rpc: { doc_print_pdf: () => slow } });
  await settle();
  app.show(summary("d1"));
  const first = app.get("pdf").onclick();
  await settle();
  assert.equal(app.get("pdf").disabled, true);
  await app.get("pdf").onclick();
  assert.equal(pdfCalls(app).length, 1);
  finish(null);
  await first;
  assert.equal(app.get("pdf").disabled, false);
});

test("확정 안 된 편집은 인쇄 전에 먼저 Rust 로 간다", async () => {
  const app = boot({ saveTo: "C:/out/a.pdf", rpc: { doc_apply: () => ({ id: "d1", order: ["r1"], changed: [region("r1", "y")], results: {}, can_undo: true, can_redo: false, dirty: true, focus: null }) } });
  await settle();
  app.show(summary("d1", null, [region("r1", "x")]));
  const row = app.row("r1");
  row.input.value = "y"; // 글 입력칸에 친 아직 확정 안 된 글
  await app.get("pdf").onclick();
  const order = app.calls.map((c) => c.cmd).filter((c) => c === "doc_apply" || c === "doc_print_pdf");
  assert.deepEqual(order, ["doc_apply", "doc_print_pdf"]);
});

// Codex pad-print 1차 중간 1: 잠금이 확정·대화상자 뒤에 걸려 그 사이 두 번째 누름이 같은 인쇄를 또 냈다.
test("확정 응답을 기다리는 사이 다시 눌러도 인쇄는 하나다", async () => {
  let ack;
  const gate = new Promise((r) => (ack = r));
  const app = boot({ rpc: { doc_apply: () => gate, doc_print_pdf: () => null } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("r1", "x")]));
  app.row("r1").input.value = "y";
  const first = app.get("pdf").onclick();
  await settle();
  const second = app.get("pdf").onclick();
  ack({ id: "d1", order: ["r1"], changed: [region("r1", "y")], results: {}, dirty: true, can_undo: true, can_redo: false });
  await settle();
  app.resolveSave("C:/out.pdf");
  await Promise.all([first, second]);
  assert.equal(pdfCalls(app).length, 1);
  assert.equal(app.get("pdf").disabled, false);
});

// Codex pad-print 1차 중간 2: 대화상자 대기 중 다른 문서가 열리면 앞 문서를 바로 닫아 닫힌 id 로 인쇄했다. 저장처럼 끝난 뒤 닫는다.
test("PDF 저장 대화상자 중 다른 문서가 열리면 앞 문서는 인쇄가 끝난 뒤 닫힌다", async () => {
  const closed = new Set();
  const app = boot({ rpc: { doc_close: ({ id }) => void closed.add(id), doc_print_pdf: ({ id }) => (closed.has(id) ? new Error("문서가 열려 있지 않음") : null) } });
  await settle();
  app.show(summary("d1", "C:/a.odpad"));
  const printing = app.get("pdf").onclick();
  await settle();
  app.queue.push({ opened: summary("d2", "C:/b.odpad") });
  app.notify();
  await settle();
  await settle();
  assert.equal(closed.has("d1"), false, "인쇄 중에는 닫지 않는다");
  app.resolveSave("C:/out.pdf");
  await printing;
  await settle();
  assert.deepEqual(pdfCalls(app).map((c) => c.args), [{ id: "d1", path: "C:/out.pdf" }]);
  assert.doesNotMatch(app.note().textContent, /열려 있지 않음/);
  assert.equal(closed.has("d1"), true, "끝난 뒤에 닫는다");
});

// Codex pad-print 2차 높음: PDF 중 떠났다가 같은 문서를 다시 열면(Rust 가 같은 id) PDF 가 끝날 때 지금 문서를 닫았다.
test("PDF 중 떠났다 다시 연 문서는 PDF 가 끝나도 닫지 않는다", async () => {
  const alive = new Set(["a"]);
  let finish;
  const app = boot({
    saveTo: "C:/out.pdf",
    openTo: "C:/a.odpad",
    rpc: {
      doc_print_pdf: () => new Promise((r) => (finish = r)),
      doc_close: ({ id }) => void alive.delete(id),
      doc_new: () => (alive.add("b"), summary("b", "C:/b.odpad")),
      doc_open: () => (alive.add("a"), summary("a", "C:/a.odpad")),
    },
  });
  await settle();
  app.show(summary("a", "C:/a.odpad"));
  const printing = app.get("pdf").onclick();
  await settle();
  await app.get("new").onclick();
  await settle();
  await app.get("open").onclick();
  await settle();
  finish(null);
  await printing;
  await settle();
  assert.equal(app.current().id, "a");
  assert.equal(alive.has("a"), true, "지금 보이는 문서를 닫으면 안 된다");
  assert.deepEqual(app.cmds("doc_close").map((c) => c.args), [{ id: "b" }]);
});

test("검토 4: 영역 id 가 __proto__ 여도 펼친 도식의 정지 그림이 sceneImages 에 제 칸으로 실린다", async () => {
  const app = boot({ saveTo: "C:/out/a.pdf", rpc: { doc_print_pdf: () => null } });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [region("__proto__"), region("constructor")]));
  const url = "data:image/png;base64,iVBORw0KGgo=";
  app.row("__proto__").sel3d = { snapshot: () => url }; // 펼친 도식 대역(접힌 constructor 영역은 도식 없음)
  await app.get("pdf").onclick();
  const sent = pdfCalls(app)[0].args.sceneImages;
  assert.ok(sent && Object.hasOwn(sent, "__proto__") && sent.__proto__ === url, JSON.stringify(pdfCalls(app)[0].args));
  assert.deepEqual(Object.keys(sent), ["__proto__"]);
});
