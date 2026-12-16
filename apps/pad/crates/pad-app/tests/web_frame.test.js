// 창 틀(탭 줄) 연결 시험: app.js 가 window.padFrame 이 있을 때 여러 문서를 탭으로 열어 두고, 탭 전환·닫기·창 닫기·되살림을 올바르게 하는가.
// boot(DOM·IPC 흉내)는 web_app.test.js 의 것을 그대로 쓴다(web_contract.test.js 와 같은 방식). 탭 상태 논리는 진짜 web/tabs.js, 화면 그리기만 대역이다(그리기는 browser_smoke.mjs).
// 실행: node --test crates/pad-app/tests/web_frame.test.js
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");

const text = fs.readFileSync(path.join(__dirname, "web_app.test.js"), "utf8");
const a = text.indexOf("const SRC =");
const b = text.indexOf('test("저장 대화상자', a);
assert.ok(a >= 0 && b > a, "web_app.test.js 에서 boot 구간을 못 찾음");
const { boot, summary, settle, update } = new Function("fs", "path", "vm", "__dirname", `${text.slice(a, b)}\nreturn { boot, summary, settle, update };`)(fs, path, vm, __dirname);

const ctx = { window: {} };
vm.runInNewContext(fs.readFileSync(path.join(__dirname, "..", "web", "tabs.js"), "utf8"), ctx);
const T = ctx.window.padTabs;

// frame.js 대역: 진짜 탭 모델(tabs.js)을 쓰고 DOM 만 뺀다. 메서드 모양은 frame.js 의 window.padFrame 과 같다.
function fakeFrame() {
  let model = T.create();
  let saved = T.parse("");
  const f = {
    hooks: null,
    mount(h) {
      f.hooks = h;
    },
    load(t) {
      saved = T.parse(t);
      model = T.create(saved);
    },
    restoreList: () => ({ tabs: saved.tabs, active: saved.active }),
    track(info) {
      if (info) model.upsert(info);
      model.activate(info ? info.id : null);
    },
    untrack: (id) => model.remove(id),
    has: (id) => !!model.tab(id),
    ids: () => model.tabs.map((t) => t.id),
    snapshot: (activeId) => model.snapshot(activeId),
    model: () => model,
    flashed: [],
    flashTab(id) {
      f.flashed.push(id);
    },
  };
  return f;
}

const ids = (f) => JSON.stringify(f.ids());
const reg = (id) => ({ section: "s", id, kind: "math", source: "x" });
// 문서 d1·d2·d3 를 연다: doc_open 은 경로에 따라 요약, doc_summary 는 id 로 요약.
const docs = { "C:/a.odpad": summary("d1", "C:/a.odpad", [reg("r1")]), "C:/b.odpad": summary("d2", "C:/b.odpad", [reg("r2")]), "C:/c.odpad": summary("d3", "C:/c.odpad", [reg("r3")]) };
const byId = (id) => Object.values(docs).find((d) => d.id === id);
const rpc = (extra = {}) => ({ doc_open: ({ path: p }) => (docs[p] ? { ...docs[p] } : new Error(`${p}: 없음`)), doc_summary: ({ id }) => ({ ...byId(id) }), ...extra });

async function twoTabs(extra = {}) {
  const frame = fakeFrame();
  const app = boot({ withFrame: frame, rpc: rpc(extra) });
  await settle();
  app.show({ ...docs["C:/a.odpad"] });
  app.show({ ...docs["C:/b.odpad"] });
  return { app, frame };
}

test("새 문서·열기는 앞 문서를 닫지 않고 탭으로 더한다(저장 질문도 없다)", async () => {
  const frame = fakeFrame();
  const app = boot({ withFrame: frame, rpc: rpc({ doc_new: () => summary("d9", null, [reg("n1")]), doc_apply: () => update(["r1"], { id: "d1", changed: [{ ...reg("r1"), source: "y" }] }) }) });
  await settle();
  app.show({ ...docs["C:/a.odpad"] });
  app.row("r1").input.value = "y"; // 확정 안 된 편집이 있어도
  await app.get("new").onclick();
  await settle();
  assert.equal(ids(frame), '["d1","d9"]');
  assert.equal(app.current().id, "d9");
  assert.equal(app.cmds("doc_close").length, 0, "앞 문서는 닫히지 않는다");
  assert.equal(app.get("ask-buttons").children.length, 0, "탭에 남는 문서라 저장 여부를 묻지 않는다");
  assert.equal(app.cmds("doc_apply").length, 1, "하지만 확정 안 된 편집은 Rust 에 보낸다");
});

test("탭 전환: 지금 문서의 편집을 먼저 보내고 그 문서 요약을 다시 그린다", async () => {
  const { app, frame } = await twoTabs({ doc_apply: () => update(["r2"], { id: "d2", changed: [{ ...reg("r2"), source: "z" }] }) });
  app.row("r2").input.value = "z";
  frame.hooks.activate("d1");
  await settle();
  assert.deepEqual(app.calls.filter((c) => ["doc_apply", "doc_summary"].includes(c.cmd)).map((c) => c.cmd), ["doc_apply", "doc_summary"], "편집 확정이 먼저");
  assert.equal(app.cmds("doc_summary")[0].args.id, "d1");
  assert.equal(app.current().id, "d1");
  assert.equal(app.row("r1").view.id, "r1");
  assert.equal(app.cmds("doc_close").length, 0);
  assert.equal(frame.model().active, "d1", "탭 줄의 현재 탭도 따라간다");
  frame.hooks.activate("d1"); // 이미 보는 탭이면 아무것도 하지 않는다
  await settle();
  assert.equal(app.cmds("doc_summary").length, 1);
});

test("탭 전환 중 확정이 실패하면(그 문서에 못 닿으면) 전환하지 않는다", async () => {
  const { app, frame } = await twoTabs({ doc_apply: () => new Error("저널 실패") });
  app.row("r2").input.value = "z";
  frame.hooks.activate("d1");
  await settle();
  assert.equal(app.current().id, "d2");
  assert.equal(app.cmds("doc_summary").length, 0);
});

test("탭 닫기: 깨끗한 탭은 바로 닫고 오른쪽(없으면 왼쪽) 이웃 문서를 보인다", async () => {
  const { app, frame } = await twoTabs();
  app.show({ ...docs["C:/c.odpad"] });
  frame.hooks.closeTab("d2"); // 보고 있지 않은 가운데 탭
  await settle();
  assert.deepEqual(app.cmds("doc_close").map((c) => c.args.id), ["d2"]);
  assert.equal(ids(frame), '["d1","d3"]');
  assert.equal(app.current().id, "d3", "닫은 탭 대신 현재 탭은 그 뒤 보던 문서(d3)에서 시작한다");
  frame.hooks.closeTab("d3");
  await settle();
  assert.equal(app.current().id, "d1", "마지막 탭을 닫으면 왼쪽 이웃");
  frame.hooks.closeTab("d1");
  await settle();
  assert.equal(app.current(), null, "탭이 없으면 빈 화면");
  assert.equal(ids(frame), "[]");
  assert.deepEqual(app.cmds("doc_close").map((c) => c.args.id), ["d2", "d3", "d1"]);
});

test("문서 내보내기: 탭 메뉴 훅이 그 탭으로 옮겨 형식 확장자의 저장 대화상자 → doc_export 에 id·형식·고른 경로를 넘긴다, 취소는 아무것도 안 보낸다, 모르는 형식은 대화상자도 없다", async () => {
  const frame = fakeFrame();
  let picked = "C:/out.docx";
  const app = boot({ withFrame: frame, rpc: rpc({ dialog_pick: () => picked, doc_export: ({ path: p }) => ({ path: p, format: "docx", bytes: 9, skipped: [{ region: "x", kind: "selector" }] }) }) });
  await settle();
  app.show({ ...docs["C:/a.odpad"] });
  app.show({ ...docs["C:/b.odpad"] });
  frame.hooks.exportDoc("d1", "docx");
  await settle();
  assert.deepEqual(app.cmds("dialog_pick").map((c) => c.args), [{ filter: "Word 문서(docx)", exts: ["docx"], saving: true }]);
  assert.deepEqual(app.cmds("doc_export").map((c) => c.args), [{ id: "d1", format: "docx", path: "C:/out.docx" }]);
  assert.equal(app.current().id, "d1");
  assert.equal(app.cmds("doc_save").length + app.cmds("doc_save_as").length, 0, "문서 저장 상태는 건드리지 않는다");
  assert.match(app.note().textContent, /Word 문서\(docx\)로 내보냈습니다: C:\/out\.docx.*옮기지 못한 영역 1개/);
  for (const format of ["tex", "md", "html", "odpadz"]) {
    frame.hooks.exportDoc("d1", format);
    await settle();
  }
  assert.deepEqual(app.cmds("doc_export").map((c) => c.args.format), ["docx", "tex", "md", "html", "odpadz"]);
  assert.deepEqual(app.cmds("dialog_pick").map((c) => c.args.exts[0]), ["docx", "tex", "md", "html", "odpadz"]);
  picked = null;
  frame.hooks.exportDoc("d1", "md");
  await settle();
  frame.hooks.exportDoc("d1", "pdf");
  await settle();
  assert.equal(app.cmds("doc_export").length, 5, "취소·모르는 형식은 명령 없음");
  assert.equal(app.cmds("dialog_pick").length, 6, "pdf 는 대화상자를 열지 않는다");
});

test("문서 내보내기: 그림을 옮기지 못했다는 알림이 오면 성공 글과 함께 오류 줄로 보인다", async () => {
  const frame = fakeFrame();
  const app = boot({ withFrame: frame, rpc: rpc({ dialog_pick: () => "C:/o.html", doc_export: ({ path: p }) => ({ path: p, format: "html", bytes: 9, skipped: [], notice: "그림 2개를 옮기지 못했습니다" }) }) });
  await settle();
  app.show({ ...docs["C:/a.odpad"] });
  frame.hooks.exportDoc("d1", "html");
  await settle();
  assert.match(app.note().textContent, /내보냈습니다.*그림 2개를 옮기지 못했습니다/);
  assert.equal(app.note().className, "error");
});

test("문서 내보내기: 폰 파일 앱 저장 창을 취소하면(`{cancelled:true}`) 성공 알림이 나오지 않는다", async () => {
  const frame = fakeFrame();
  const app = boot({ withFrame: frame, rpc: rpc({ dialog_pick: () => "/cache/pad-stage/1/계산서.md", doc_export: () => ({ cancelled: true }) }) });
  await settle();
  app.show({ ...docs["C:/a.odpad"] });
  frame.hooks.exportDoc("d1", "md");
  await settle();
  assert.equal(app.cmds("doc_export").length, 1);
  assert.doesNotMatch(app.note().textContent, /내보냈습니다|undefined/);
});

test("문서 내보내기: Rust 거절 글은 그대로 오류 줄에 나온다", async () => {
  const frame = fakeFrame();
  const refusal = "계산하지 않은 편집이 있습니다 — 먼저 계산(F9)한 뒤 내보내세요";
  const app = boot({ withFrame: frame, rpc: rpc({ dialog_pick: () => "C:/o.html", doc_export: () => new Error(refusal) }) });
  await settle();
  app.show({ ...docs["C:/a.odpad"] });
  frame.hooks.exportDoc("d1", "html");
  await settle();
  assert.ok(app.note().textContent.includes(refusal), app.note().textContent);
  assert.equal(app.note().className, "error");
});

test("탭 닫기: 이웃 탭으로 넘어가는 사이에 빈 화면 카드가 번쩍이지 않고, 마지막 탭을 닫으면 카드가 뜬다(결함 찾기 1회차 5번)", async () => {
  const frame = fakeFrame();
  const app = boot({ withFrame: frame, withEmptyStart: true, rpc: rpc({}) });
  await settle();
  app.show({ ...docs["C:/a.odpad"] });
  app.show({ ...docs["C:/b.odpad"] });
  const host = app.get("empty-start");
  let hidden = host.hidden;
  const seen = [];
  Object.defineProperty(host, "hidden", { get: () => hidden, set: (v) => { hidden = v; seen.push(v); } });
  frame.hooks.closeTab("d2");
  await settle();
  assert.equal(app.current().id, "d1");
  assert.ok(!seen.includes(false), `이웃이 있으면 카드를 한 번도 보이지 않는다: ${JSON.stringify(seen)}`);
  frame.hooks.closeTab("d1");
  await settle();
  assert.equal(app.current(), null);
  assert.equal(hidden, false, "마지막 탭을 닫으면 카드가 보인다");
});

test("이미 열려 있는 문서를 다시 열라는 대기열 항목: 탭 안은 알림 없이 그 탭을 그대로 두고, 단독판은 알린다(결함 찾기 1회차 9번)", async () => {
  for (const embedded of [true, false]) {
    const frame = fakeFrame();
    const again = { opened: { ...docs["C:/a.odpad"] } };
    const app = boot({ withFrame: frame, embedded, pending: [{ opened: { ...docs["C:/a.odpad"] } }, again], rpc: rpc({}) });
    await settle();
    await settle();
    assert.equal(app.current().id, "d1");
    assert.deepEqual(app.toasts.map((t) => t.text), embedded ? [] : ["이미 열려 있는 문서입니다"], `embedded=${embedded}`);
    assert.deepEqual(frame.flashed, embedded ? ["d1"] : [], `탭 안은 그 문서 탭을 밝힌다 — embedded=${embedded}`);
  }
});

test("탭 닫기: 저장 안 한 문서는 묻고, 취소하면 탭이 남는다", async () => {
  const { app, frame } = await twoTabs({ doc_apply: () => update(["r2"], { id: "d2", dirty: true, changed: [{ ...reg("r2"), source: "z" }] }) });
  app.row("r2").input.value = "z";
  const closing = app.get("close").onclick(); // 저장 여부 질문에 답하기 전에는 끝나지 않는다
  await settle();
  assert.equal(app.get("ask").hidden, false);
  app.pick("취소").onclick();
  await closing;
  assert.equal(ids(frame), '["d1","d2"]');
  assert.equal(app.cmds("doc_close").length, 0);
  assert.equal(app.current().id, "d2");
});

test("창 닫기: 탭마다 차례로 묻고 하나라도 취소하면 닫지 않는다, 모두 통과하면 문서를 모두 닫는다", async () => {
  const { app, frame } = await twoTabs();
  frame.model().upsert({ id: "d1", path: "C:/a.odpad", title: "", dirty: true }); // d1 만 저장 안 함(요약으로는 아직 모른다)
  docs["C:/a.odpad"].dirty = true;
  const closing = app.quitWindow();
  await settle();
  assert.equal(app.current().id, "d1", "저장 안 한 탭을 보이며 묻는다");
  assert.equal(app.get("ask").hidden, false);
  app.pick("취소").onclick();
  await closing;
  assert.equal(app.state.destroyed, 0);
  assert.equal(app.cmds("doc_close").length, 0);

  const again = app.quitWindow();
  await settle();
  app.pick("버림").onclick();
  await again;
  await settle();
  assert.equal(app.state.destroyed, 1);
  assert.deepEqual(app.cmds("doc_close").map((c) => c.args.id).sort(), ["d1", "d2"]);
  assert.equal(app.cmds("ui_state_save").length, 1, "닫기 직전 탭 상태를 남긴다");
  docs["C:/a.odpad"].dirty = false;
});

test("시작: 저장된 탭을 순서대로 다시 열고 마지막 현재 탭을 보인다, 열 수 없는 문서는 알리고 뺀다", async () => {
  const saved = JSON.stringify({ v: 1, groups: [{ id: "g1", name: "기계", color: "brown", collapsed: false }], tabs: [{ path: "C:/a.odpad", group: "g1" }, { path: "C:/gone.odpad", group: "g1" }, { path: "C:/b.odpad", group: null }], active: "C:/a.odpad" });
  const frame = fakeFrame();
  const app = boot({ withFrame: frame, rpc: rpc({ ui_state_load: () => saved }), pending: [{ opened: { ...docs["C:/c.odpad"] } }] });
  await settle();
  assert.deepEqual(app.cmds("doc_open").map((c) => c.args.path), ["C:/a.odpad", "C:/gone.odpad", "C:/b.odpad"]);
  assert.equal(ids(frame), '["d1","d2","d3"]', "복원한 탭 뒤에 실행 인자 문서가 붙는다");
  assert.deepEqual(JSON.parse(JSON.stringify(frame.model().tabs.map((t) => t.group))), ["g1", null, null], "모음 소속은 경로로 되살아난다");
  assert.equal(app.current().id, "d3", "실행 인자로 연 문서가 마지막에 보인다");
  assert.match(app.note().textContent, /gone\.odpad/);
  app.frame = frame;
});

test("시작: 옛 .odpad 탭이 거절돼 빠지면 거절 안내 글을 같이 보인다(판 5단계 결함 찾기 1회차 10)", async () => {
  const saved = JSON.stringify({ v: 1, groups: [], tabs: [{ path: "C:/a.odpad", group: null }, { path: "C:/old.odpad", group: null }], active: "C:/a.odpad" });
  const refused = "C:/old.odpad: 옛 계산서(.odpad)는 이제 열지 않습니다 — 파일은 그대로 있고 지우지 않습니다";
  const app = boot({ withFrame: fakeFrame(), rpc: rpc({ ui_state_load: () => saved, doc_open: ({ path: p }) => (p === "C:/old.odpad" ? new Error(refused) : { ...docs[p] }) }) });
  await settle();
  const note = app.note().textContent;
  assert.match(note, /old\.odpad/);
  assert.match(note, /옛 계산서\(\.odpad\)는 이제 열지 않습니다 — 파일은 그대로 있고 지우지 않습니다/);
  assert.equal((note.match(/이제 열지 않습니다/g) || []).length, 1, "안내는 한 번만");
});

test("시작: 복원만 있으면 저장된 현재 탭을 보인다", async () => {
  const saved = JSON.stringify({ v: 1, groups: [], tabs: [{ path: "C:/a.odpad", group: null }, { path: "C:/b.odpad", group: null }], active: "C:/a.odpad" });
  const frame = fakeFrame();
  const app = boot({ withFrame: frame, rpc: rpc({ ui_state_load: () => saved }) });
  await settle();
  assert.equal(app.current().id, "d1");
  assert.equal(app.cmds("doc_summary")[0].args.id, "d1");
  assert.equal(frame.model().active, "d1");
});

test("껐다 켜기(R0714 상태 기억): 탭 셋을 열고 둘째를 보다 끝내면, 다시 켠 앱이 같은 탭 순서와 같은 현재 탭으로 시작한다", async () => {
  // 1) 첫 실행 — 탭 셋, 가운데(d2)를 보다가 창 끝내기. 끝낼 때 남긴 상태 글이 앱 데이터 폴더의 ui-state.json 이다
  const frame1 = fakeFrame();
  const app1 = boot({ withFrame: frame1, rpc: rpc() });
  await settle();
  for (const p of ["C:/a.odpad", "C:/b.odpad", "C:/c.odpad"]) app1.show({ ...docs[p] });
  frame1.hooks.activate("d2");
  await settle();
  await app1.quitWindow();
  await settle();
  const writes = app1.cmds("ui_state_save");
  assert.ok(writes.length >= 1, "끝낼 때 탭 상태를 남긴다");
  const left = writes.at(-1).args.text;
  // 2) 다시 켬 — 앱 데이터 폴더에서 읽은 그 글만 가지고 시작한다(문서 id 는 새로 매겨지므로 경로로 짝짓는다)
  const frame2 = fakeFrame();
  const app2 = boot({ withFrame: frame2, rpc: rpc({ ui_state_load: () => left }) });
  await settle();
  assert.deepEqual(app2.cmds("doc_open").map((c) => c.args.path), ["C:/a.odpad", "C:/b.odpad", "C:/c.odpad"], "탭 순서 그대로");
  assert.equal(ids(frame2), '["d1","d2","d3"]');
  assert.equal(app2.current().id, "d2", "끝낼 때 보던 탭(둘째)이 다시 보인다");
  assert.equal(frame2.model().active, "d2");
});

test("상태 파일을 못 읽어도 빈 상태로 시작한다", async () => {
  const frame = fakeFrame();
  const app = boot({ withFrame: frame, rpc: rpc({ ui_state_load: () => new Error("읽기 실패") }) });
  await settle();
  assert.equal(app.current(), null);
  assert.match(app.note().textContent, /읽기 실패/);
  assert.equal(app.cmds("doc_open").length, 0);
});

test("탭·모음이 바뀌면 300 ms 쉰 뒤 ui_state_save 로 앱 설정에 남긴다(경로 있는 탭만)", async () => {
  const { app, frame } = await twoTabs();
  frame.hooks.changed();
  frame.hooks.changed();
  assert.equal(app.timers().length, 1, "연달아 바뀌어도 한 번만 예약");
  app.fire();
  await settle();
  const saves = app.cmds("ui_state_save");
  assert.equal(saves.length, 1);
  const state = JSON.parse(saves[0].args.text);
  assert.deepEqual(state.tabs.map((t) => t.path), ["C:/a.odpad", "C:/b.odpad"]);
  assert.equal(state.active, "C:/b.odpad");
});

test("같은 파일을 또 열면 새 탭이 아니라 열려 있는 탭으로 간다", async () => {
  const frame = fakeFrame();
  const app = boot({ withFrame: frame, openTo: "C:/a.odpad", rpc: rpc() });
  await settle();
  app.show({ ...docs["C:/a.odpad"] });
  app.show({ ...docs["C:/b.odpad"] });
  await app.get("open").onclick();
  await settle();
  assert.equal(ids(frame), '["d1","d2"]');
  assert.equal(app.current().id, "d1");
});

// ---- 검토 1차(ui-frame-review) 결함 고침 시험: 건마다 고치기 전에는 실패 ----

test("검토1 저장: 입력 중인 글을 먼저 확정한 뒤 저장한다(Ctrl+S 는 포커스를 옮기지 않는다)", async () => {
  const { app } = await twoTabs({
    doc_apply: () => update(["r2"], { id: "d2", changed: [{ ...reg("r2"), source: "z" }] }),
    doc_save: () => summary("d2", "C:/b.odpad", [reg("r2")], { dirty: false }),
  });
  app.row("r2").input.value = "z";
  await app.get("save").onclick();
  await settle();
  assert.deepEqual(app.calls.filter((c) => ["doc_apply", "doc_save"].includes(c.cmd)).map((c) => c.cmd), ["doc_apply", "doc_save"], "확정이 저장보다 먼저");
  assert.equal(app.current().dirty, false);
});

test("검토1 저장: 확정이 문서에 못 닿으면 저장하지 않는다", async () => {
  const { app } = await twoTabs({ doc_apply: () => new Error("저널 실패"), doc_save: () => summary("d2", "C:/b.odpad", [], { dirty: false }) });
  app.row("r2").input.value = "z";
  await app.get("save").onclick();
  await settle();
  assert.equal(app.cmds("doc_save").length, 0, "이전 내용을 저장 완료로 표시하면 안 된다");
});

const recoverQ = { journal: "C:/a.odpad.journal", path: "C:/a.odpad", applied: 2, warnings: [] };
const restoreWithRecovery = async (active) => {
  const saved = JSON.stringify({ v: 1, groups: [], tabs: [{ path: "C:/a.odpad", group: null }, { path: "C:/b.odpad", group: null }], active });
  const frame = fakeFrame();
  const app = boot({
    withFrame: frame,
    rpc: rpc({
      ui_state_load: () => saved,
      doc_open: ({ path: p }) => (p === "C:/a.odpad" ? { recover: recoverQ } : { ...docs[p] }),
      doc_recover: () => ({ ...docs["C:/a.odpad"], dirty: true }),
    }),
  });
  await settle();
  app.pick("복구").onclick(); // 앞 탭 저널 복구에 답한 뒤 뒤 탭이 열린다
  await settle();
  await settle();
  return { app, frame };
};

test("검토2 시작 복원: 앞 탭을 복구하고 뒤 탭을 열어도 선택 탭·본문이 저장된 현재 탭 하나로 맞는다(뒤 탭이 현재 탭)", async () => {
  const { app, frame } = await restoreWithRecovery("C:/b.odpad");
  assert.equal(app.current().id, "d2");
  assert.equal(frame.model().active, "d2");
});

test("검토2 시작 복원: 복구한 앞 탭이 저장된 현재 탭이면 뒤 탭을 열어도 그 탭이 보이고 선택된다", async () => {
  const { app, frame } = await restoreWithRecovery("C:/a.odpad");
  assert.equal(app.current().id, "d1");
  assert.equal(frame.model().active, "d1", "탭 줄의 선택이 본문과 같다");
});

// 경로 범위 2차: 열기·복구가 돌려준 경로 글자가 저장된 탭 글자와 달라도(정규화 등) 모음 소속·선택 탭은 저장된 글자로 이어진다.
test("시작 복원: 돌려준 경로 글자가 저장된 글자와 달라도 탭 모음 소속과 선택 탭이 유지된다", async () => {
  const saved = JSON.stringify({ v: 1, groups: [{ id: "g1", name: "기계", color: "brown", collapsed: false }], tabs: [{ path: "C:/a.odpad", group: "g1" }, { path: "C:/b.odpad", group: null }], active: "C:/a.odpad" });
  const frame = fakeFrame();
  const back = (p) => ({ ...docs[p], path: p.replace(/\//g, "\\") });
  const app = boot({ withFrame: frame, rpc: rpc({ ui_state_load: () => saved, doc_open: ({ path: p }) => back(p) }) });
  await settle();
  assert.deepEqual(JSON.parse(JSON.stringify(frame.model().tabs.map((t) => t.group))), ["g1", null]);
  assert.equal(app.current().id, "d1", "저장된 현재 탭");
  assert.equal(frame.model().active, "d1");
});

test("시작 복원: 복구한 문서의 경로 글자가 저장된 글자와 달라도 저장된 현재 탭이 선택된다", async () => {
  const saved = JSON.stringify({ v: 1, groups: [], tabs: [{ path: "C:/a.odpad", group: null }, { path: "C:/b.odpad", group: null }], active: "C:/a.odpad" });
  const frame = fakeFrame();
  const app = boot({
    withFrame: frame,
    rpc: rpc({
      ui_state_load: () => saved,
      doc_open: ({ path: p }) => (p === "C:/a.odpad" ? { recover: recoverQ } : { ...docs[p] }),
      doc_recover: () => ({ ...docs["C:/a.odpad"], path: "C:\\a.odpad", dirty: true }),
    }),
  });
  await settle();
  app.pick("복구").onclick();
  await settle();
  await settle();
  assert.equal(app.current().id, "d1");
  assert.equal(frame.model().active, "d1", "탭 줄의 선택이 본문과 같다");
});

test("검토5 종료: 상태 저장이 실패하면 알리고 그래도 닫기/취소를 고르게 한다(성공하면 묻지 않음)", async () => {
  const { app } = await twoTabs({ ui_state_save: () => new Error("디스크 가득") });
  let closing = app.quitWindow();
  await settle();
  assert.equal(app.get("ask").hidden, false);
  assert.match(app.get("ask-text").textContent, /디스크 가득/);
  assert.deepEqual(app.get("ask-buttons").children.map((b) => b.textContent), ["그래도 닫기", "취소"]);
  assert.equal(app.state.destroyed, 0, "고르기 전에는 닫히지 않는다");
  app.pick("취소").onclick();
  await closing;
  assert.equal(app.state.destroyed, 0);
  assert.equal(app.cmds("doc_close").length, 0);
  closing = app.quitWindow();
  await settle();
  app.pick("그래도 닫기").onclick();
  await closing;
  await settle();
  assert.equal(app.state.destroyed, 1);
  assert.deepEqual(app.cmds("doc_close").map((c) => c.args.id).sort(), ["d1", "d2"]);
});

test("검토7 종료: 확인하려고 탭을 돌아도 저장되는 현재 탭은 닫기 전에 보던 탭이다", async () => {
  const { app, frame } = await twoTabs();
  frame.hooks.activate("d1");
  await settle();
  assert.equal(app.current().id, "d1");
  await app.quitWindow();
  await settle();
  const state = JSON.parse(app.cmds("ui_state_save").at(-1).args.text);
  assert.equal(state.active, "C:/a.odpad");
  assert.equal(app.state.destroyed, 1);
});

test("검토1 재발: 확정 응답보다 전환 응답이 먼저 와도 처음 문서를 저장한다", async () => {
  let releaseApply, releaseSummary;
  const applyGate = new Promise((r) => (releaseApply = r));
  const summaryGate = new Promise((r) => (releaseSummary = r));
  const { app, frame } = await twoTabs({
    doc_apply: () => applyGate.then(() => update(["r2"], { id: "d2", changed: [{ ...reg("r2"), source: "z" }] })),
    doc_summary: ({ id }) => summaryGate.then(() => ({ ...byId(id) })),
    doc_save: ({ id }) => summary(id, byId(id).path, [], { dirty: false }),
  });
  frame.hooks.activate("d1"); // 전환 요청이 먼저 나가 응답을 기다리는 중에
  await settle();
  app.row("r2").input.value = "z"; // 보던 문서(d2)에 입력하고 저장
  const saving = app.get("save").onclick();
  await settle();
  releaseSummary(); // 전환 응답이 먼저 와서 화면이 d1 로 바뀐다
  await settle();
  assert.equal(app.current().id, "d1");
  releaseApply();
  await saving;
  await settle();
  assert.deepEqual(app.cmds("doc_save").map((c) => c.args.id), ["d2"], "저장 누른 문서(d2)를 저장한다");
});

// Codex pad-an1w 1차 2번: 탭을 보일 때마다 같은 문서의 새 current 객체가 만들어져, 객체를 비교하면 A→B→A 뒤 완료 응답을 버렸다.
test("종류 명령 중 다른 탭에 갔다 돌아와도 완료 응답을 그 문서 id 로 반영해 결과·저장 안 함 표시·닫기 질문이 맞는다", async () => {
  const view = (extra = {}) => ({ section: "s", id: "a1", kind: "include", spec: { kind: "beam" }, stale: false, ...extra });
  const d1 = summary("d1", "C:/a.odpad", [view()], { seq: 1 });
  let release;
  const held = new Promise((r) => (release = r));
  const frame = fakeFrame();
  const app = boot({ withFrame: frame, rpc: rpc({ doc_summary: ({ id }) => (id === "d1" ? { ...d1 } : { ...byId(id) }), doc_kind: () => held }) });
  await settle();
  app.run(`window.padKinds.register("include", { draw() {}, update() {} })`);
  app.show({ ...d1 });
  const call = app.row("a1").call("refresh");
  app.show({ ...docs["C:/b.odpad"] }); // A → B → A (탭 전환은 새 current 를 만든다)
  app.show({ ...d1 });
  release({ status: "completed", message: "", update: update(["a1"], { seq: 2, changed: [view({ spec: { kind: "beam", result: { ms: 2.5 } } })], dirty: true }) });
  await call;
  assert.equal(app.current().dirty, true, "완료 응답이 버려져 저장 안 함 표시가 빠졌다");
  assert.deepEqual(app.row("a1").view.spec.result, { ms: 2.5 });
  // 닫기 질문이 맞다: 저장 안 한 변경이 있으면 묻는다.
  const left = app.fn("leave");
  await settle();
  assert.deepEqual(app.get("ask-buttons").children.map((b) => b.textContent), ["저장", "버림", "취소"]);
  app.pick("취소").onclick();
  assert.equal(await left, false);
});

test("종류 명령이 끝났을 때 그 문서가 안 보이면 건드리지 않고, 다음에 보일 때 Rust 요약으로 그린다", async () => {
  const view = (extra = {}) => ({ section: "s", id: "a1", kind: "include", spec: { kind: "beam" }, stale: false, ...extra });
  const saved = summary("d1", "C:/a.odpad", [view({ spec: { kind: "beam", result: { ms: 2.5 } } })], { seq: 2, dirty: true });
  const frame = fakeFrame();
  let release;
  const held = new Promise((r) => (release = r));
  const app = boot({ withFrame: frame, rpc: rpc({ doc_summary: ({ id }) => (id === "d1" ? { ...saved } : { ...byId(id) }), doc_kind: () => held }) });
  await settle();
  app.run(`window.padKinds.register("include", { draw() {}, update() {} })`);
  app.show(summary("d1", "C:/a.odpad", [view()], { seq: 1 }));
  const call = app.row("a1").call("refresh");
  app.show({ ...docs["C:/b.odpad"] });
  release({ status: "completed", message: "", update: update(["a1"], { seq: 2, changed: [view()], dirty: true }) });
  await call;
  assert.equal(app.current().id, "d2");
  assert.equal(app.current().rows.has("a1"), false, "B 화면에 A 의 영역이 섞였다");
  await app.fn("switchTo", "d1");
  assert.deepEqual(app.row("a1").view.spec.result, { ms: 2.5 });
  assert.equal(app.current().dirty, true);
});

// Codex pad-an1w 2차 3번: 저장도 번호를 올리고 화면이 그 번호를 받아야, 같은 번호의 늦은 완료 응답(dirty=true)이 저장 뒤 깨끗한 표시를 덮지 못한다.
test("종류 명령 완료 응답이 저장보다 늦게 와도 깨끗한 표시를 되돌리지 않는다(탭 왕복 포함)", async () => {
  const view = (extra = {}) => ({ section: "s", id: "a1", kind: "include", spec: { kind: "beam" }, stale: false, ...extra });
  const saved = summary("d1", "C:/a.odpad", [view({ spec: { kind: "beam", result: { ms: 2.5 } } })], { seq: 3, dirty: false });
  let release;
  const held = new Promise((r) => (release = r));
  const frame = fakeFrame();
  const app = boot({ withFrame: frame, rpc: rpc({ doc_summary: ({ id }) => (id === "d1" ? { ...saved } : { ...byId(id) }), doc_kind: () => held, doc_save: () => ({ ...saved }) }) });
  await settle();
  app.run(`window.padKinds.register("include", { draw() {}, update() {} })`);
  app.show(summary("d1", "C:/a.odpad", [view()], { seq: 1 }));
  const call = app.row("a1").call("refresh");
  await app.get("save").onclick(); // Rust 가 완료 응답(seq 2)을 만든 뒤 저장(seq 3)이 먼저 도착
  await settle();
  assert.equal(app.current().dirty, false);
  app.show({ ...docs["C:/b.odpad"] }); // A → B → A
  app.show({ ...saved });
  release({ status: "completed", message: "", update: update(["a1"], { seq: 2, changed: [view({ spec: { kind: "beam", result: { ms: 2.5 } } })], dirty: true }) });
  await call;
  assert.equal(app.current().dirty, false, "늦은 완료 응답이 저장 뒤 깨끗한 표시를 덮었다");
  assert.equal(await app.fn("leave"), true, "저장한 문서인데 닫기 질문이 떴다");
  assert.equal(app.get("ask-buttons").children.length, 0);
});

test("저장 응답의 번호를 화면이 받는다 — 탭을 왕복하지 않아도 같은 번호의 늦은 update 를 다시 적용하지 않는다", async () => {
  const view = (extra = {}) => ({ section: "s", id: "a1", kind: "include", spec: { kind: "beam" }, stale: false, ...extra });
  const saved = summary("d1", "C:/a.odpad", [view({ spec: { kind: "beam", result: { ms: 2.5 } } })], { seq: 3, dirty: false });
  let release;
  const held = new Promise((r) => (release = r));
  const app = boot({ rpc: { doc_summary: () => ({ ...saved }), doc_kind: () => held, doc_save: () => ({ ...saved }) } });
  await settle();
  app.run(`window.padKinds.register("include", { draw() {}, update() {} })`);
  app.show(summary("d1", "C:/a.odpad", [view()], { seq: 1 }));
  const call = app.row("a1").call("refresh");
  await app.get("save").onclick();
  await settle();
  assert.equal(app.current().seq, 3);
  release({ status: "completed", message: "", update: update(["a1"], { seq: 2, changed: [view()], dirty: true }) });
  await call;
  assert.equal(app.current().dirty, false);
});
