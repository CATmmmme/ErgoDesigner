// 수식 입력 화면 계약 시험(design-plan §8.1·§8.6) — 구현자 시험(web_app.test.js)과 따로, 규칙에서 출발한다.
// 실행: node --test crates/pad-app/tests/web_contract.test.js
// boot(DOM·IPC 흉내)는 web_app.test.js 의 것을 그대로 쓴다: 그 파일에서 시험 앞 도구 부분만 잘라 평가한다.
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");

const text = fs.readFileSync(path.join(__dirname, "web_app.test.js"), "utf8");
const cut = (from, to) => {
  const a = text.indexOf(from);
  const b = text.indexOf(to, a);
  assert.ok(a >= 0 && b > a, `web_app.test.js 에서 ${from} 구간을 못 찾음`);
  return text.slice(a, b);
};
const tools = `${cut("const SRC =", 'test("저장 대화상자')}\n${cut("const mview =", "const ipc =")}\nconst ipc = (app) => app.calls.filter((c) => c.cmd.startsWith("doc_") && c.cmd !== "doc_take_pending");`;
const { boot, mview, rpcs, update, summary, settle, ipc } = new Function("fs", "path", "vm", "__dirname", `${tools}\nreturn { boot, mview, rpcs, update, summary, settle, ipc };`)(fs, path, vm, __dirname);

const names = (app) => ipc(app).map((c) => c.cmd);

test("확정 뒤 Ctrl+Z 는 doc_undo 한 번이고 MathLive 에 넘기지 않는다", async () => {
  const app = boot({ withMath: true, rpc: rpcs({ doc_undo: () => update(["r1"], { changed: [mview("r1", "x", "x")] }) }) });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "x", "x")]));
  const row = app.row("r1");
  app.focusIn(row.stat);
  row.field.value = "a";
  app.keyIn(row.field, "Enter");
  await settle();
  assert.deepEqual(names(app), ["doc_latex_to_text", "doc_apply"]);
  const e = app.docKey("z", { ctrlKey: true });
  await settle();
  assert.equal(e.defaultPrevented, true);
  assert.deepEqual(names(app), ["doc_latex_to_text", "doc_apply", "doc_undo"], "확정 한 번 + undo 한 번");
});

test("수식칸은 하나만 열린다: 다른 영역을 누르면 앞 칸은 닫히고 포커스 없는 영역은 정적이다", async () => {
  const app = boot({ withMath: true, rpc: rpcs() });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "x", "x"), mview("r2", "y", "y"), mview("r3", "z", "z")]));
  const [a, b, c] = ["r1", "r2", "r3"].map((id) => app.row(id));
  app.focusIn(a.stat);
  assert.equal(a.mode, "field");
  app.leave(a.field); // 브라우저는 새로 누르기 전에 앞 칸의 focusout 을 낸다
  app.focusIn(b.stat);
  assert.equal(b.mode, "field");
  assert.notEqual(a.mode, "field", "앞 칸이 열린 채 남지 않는다");
  assert.equal(c.mode, "static");
  const open = ["r1", "r2", "r3"].filter((id) => app.row(id).mode === "field");
  assert.deepEqual(open, ["r2"]);
  assert.equal(app.state.active, b.field);
});

test("바꾸지 않은 수식칸은 새 문서로 떠나도 IPC 가 없다", async () => {
  const app = boot({ withMath: true, rpc: rpcs({ doc_new: () => summary("d2") }) });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "x", "x")]));
  const row = app.row("r1");
  app.focusIn(row.stat);
  app.get("new").onclick();
  await settle();
  assert.equal(app.cmds("doc_latex_to_text").length, 0, "값이 그대로면 변환도 안 한다");
  assert.equal(app.cmds("doc_apply").length, 0);
});

test("트레이 끝내기: 열린 수식칸의 미확정 글을 먼저 확정하고, 변환이 실패하면 창을 없애지 않는다", async () => {
  const app = boot({ withMath: true, rpc: rpcs({ doc_latex_to_text: () => new Error("목록 밖") }) });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "x", "x")]));
  const row = app.row("r1");
  app.focusIn(row.stat);
  row.field.value = "bad";
  await app.quitWindow();
  await settle();
  assert.equal(app.state.destroyed, 0);
  assert.equal(app.cmds("doc_apply").length, 0);
  assert.equal(row.field.value, "bad", "입력은 그대로");
});

test("트레이 끝내기: 미확정 글이 확정되면 doc_apply 한 번 뒤에 저장 여부를 묻는다", async () => {
  const app = boot({ withMath: true, rpc: rpcs() });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "x", "x")]));
  const row = app.row("r1");
  app.focusIn(row.stat);
  row.field.value = "typed";
  const closing = app.quitWindow(); // 저장 여부 질문에 답하기 전에는 끝나지 않는다
  await settle();
  assert.deepEqual(names(app), ["doc_latex_to_text", "doc_apply"]);
  assert.equal(app.get("ask").hidden, false, "확정되어 저장 안 한 변경이 생겼으니 묻는다");
  app.pick("취소").onclick();
  await closing;
  assert.equal(app.state.destroyed, 0, "취소하면 닫지 않는다");
});

test("열기: 열린 수식칸의 미확정 글이 확정되지 않으면 doc_open 을 부르지 않는다", async () => {
  const app = boot({ withMath: true, openTo: "C:/b.odpad", rpc: rpcs({ doc_latex_to_text: () => new Error("목록 밖"), doc_open: () => summary("d2") }) });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "x", "x")]));
  const row = app.row("r1");
  app.focusIn(row.stat);
  row.field.value = "bad";
  await app.get("open").onclick();
  await settle();
  assert.equal(app.cmds("doc_open").length, 0);
  assert.equal(app.current().id, "d1");
  assert.equal(row.field.value, "bad");
});

test("변환 실패는 doc_apply 를 한 번도 부르지 않고, 다시 Enter 해도 같다(재시도마다 변환만)", async () => {
  const app = boot({ withMath: true, rpc: rpcs({ doc_latex_to_text: () => new Error("목록 밖") }) });
  await settle();
  app.show(summary("d1", "C:/a.odpad", [mview("r1", "x", "x")]));
  const row = app.row("r1");
  app.focusIn(row.stat);
  row.field.value = "\\href{u}{x}";
  app.keyIn(row.field, "Enter");
  await settle();
  app.keyIn(row.field, "Enter");
  await settle();
  assert.equal(app.cmds("doc_apply").length, 0);
  assert.equal(row.field.value, "\\href{u}{x}");
});
