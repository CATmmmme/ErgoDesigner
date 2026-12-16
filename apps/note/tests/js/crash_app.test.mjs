// 실제 app 함수 본문을 VM에 올리고 파일시스템·UI 경계만 대역으로 바꾼다(함수 복제 구현 없음).
import assert from "node:assert/strict";
import vm from "node:vm";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";
globalThis.document ??= { addEventListener() {} }; globalThis.window ??= { addEventListener() {} }; // fileview.js(decodeText)가 불러오는 ui.js 용
const source = readFileSync(new URL(web("app.js")), "utf8").replace(/\r\n/g, "\n");
const fn = (name) => {
  const start = source.search(new RegExp(`(?:async )?function ${name}\\(`));
  assert.ok(start >= 0, name); return source.slice(start, source.indexOf("\n}", start) + 2);
};
// 경로별 디스크 작업 줄·동기화 보류는 볼트 세션(docdisk.js)이 맡는다 — 세션을 만드는 app.js 의 실제 문장(newSession)을 그대로 올린다
const sessionBlock = (() => { const a = source.indexOf("const liveIndex = "); return source.slice(a, source.indexOf("function onDocChange", a)); })();
const { MemoryVault } = await import(web("vaultfs.js"));
const { openSession } = await import(web("docdisk.js"));
const { mergeText } = await import(web("merge3.js"));
const { copyNamed, isBig } = await import(web("sync.js"));
const { decodeText } = await import(web("fileview.js"));
const O = await import(web("pages/order.js"));
const { remapHidden } = await import(web("pages/hide.js"));
const { remapPaths } = await import(web("favorites.js"));
const { rewriteLinks, basename } = await import(web("links.js"));
const { othersToClose, canCloseTab } = await import(web("panes/tree.js"));
const tick = () => new Promise((r) => setImmediate(r));
const MOVE_JOB = ".odyssey/local/move-job.json";
function app() {
  const timers = new Map(); let serial = 0;
  const ctx = vm.createContext({ S: { vault: new MemoryVault(), docs: new Map(), meta: { id: "fake" }, index: { files: new Map(), addFile() {}, setNote() {} }, ws: { tabs: [{ path: "a.md" }, { path: "b.md" }], active: 0 } },
    setTimeout: (f) => { timers.set(++serial, f); return serial; }, clearTimeout: (id) => timers.delete(id),
    toast: (...a) => ctx.messages.push(a), messages: [], dialogs: [], answer: false,
    dialog: async (opts) => { ctx.dialogs.push(opts); return typeof ctx.answer === "function" ? ctx.answer() : ctx.answer; }, h: (...a) => a,
    basename, HOME_PATH: ".odyssey/home.md", NEW_TAB: "::new", MOVE_JOB, HTML_SCRIPTS: { release() {}, forget() {}, move() {}, restore() {}, clear() {} }, ...O, remapHidden, remapPaths, rewriteLinks,
    paneMarkDirty() {}, paneDocSync() {}, updateStatus() {}, scheduleAutoSync() {}, afterNoteSaved() {}, addSnapshot: async () => {},
    openSession, debounce: (f) => f, renderSide() {}, renderRight() {}, paneShowAll() {}, mergeText, copyNamed, isBig, decodeText,
    renderTabs() {}, showTab() {}, paneAfterClose: () => 0, canCloseTab, PINNED_CLOSE_MSG: "고정", othersToClose, sameP: () => true,
  });
  vm.runInContext(sessionBlock + `let workspaceTimer, workspacePending = null, workspaceWriting = null;\n` +
    ["saveWorkspace", "flushWorkspace", "saveDoc", "flushAll", "flushBeforeLeave", "closeTab", "closeOtherTabs", "openVault", "saveOrder", "saveSettings", "finishMove", "resumeMove", "readJson", "trashPaths"].map(fn).join("\n"), ctx);
  ctx.timers = timers;
  ctx.S.v = ctx.newSession(ctx.S.vault, ctx.S.meta);
  return ctx;
}
const dirty = (a, path = "a.md", text = "새 글") => { a.S.docs.set(path, { text, saved: "옛 글", dirty: true }); return a.S.docs.get(path); };

for (const path of ["a.md", "a.canvas", "a.csv"]) test(`${path}: 일시 실패 뒤 추가 입력 없이 flush 재저장`, async () => {
  const a = app(), d = dirty(a, path); const write = a.S.vault.writeText.bind(a.S.vault); let fail = true;
  a.S.vault.writeText = async (...args) => { if (fail) throw new Error("잠금"); return write(...args); };
  await a.saveDoc(path); assert.equal(d.dirty, true);
  fail = false; assert.equal(await a.flushAll(), true); assert.equal(d.dirty, false); assert.equal(await a.S.vault.readText(path), "새 글");
});
test("진행 중 저장을 기다리고 저장 도중 새 입력도 끝까지 저장", async () => {
  const a = app(), d = dirty(a); let release, writes = 0;
  const gate = new Promise((r) => { release = r; }); const write = a.S.vault.writeText.bind(a.S.vault);
  a.S.vault.writeText = async (...args) => { writes++; if (writes === 1) await gate; return write(...args); };
  const saving = a.saveDoc("a.md"); await tick(); d.text = "저장 중 추가 입력";
  let done = false; const flush = a.flushAll().then((r) => { done = true; return r; });
  await tick(); assert.equal(done, false); assert.equal(d.dirty, true);
  release(); await saving; assert.equal(await flush, true);
  assert.equal(await a.S.vault.readText("a.md"), "저장 중 추가 입력"); assert.equal(d.dirty, false); assert.equal(writes, 2);
});
test("별도 flush가 없으면 저장 도중 새 입력은 dirty로 유지", async () => {
  const a = app(), d = dirty(a); let release;
  a.S.vault.writeText = () => new Promise((r) => { release = r; });
  const p = a.saveDoc("a.md"); await tick(); d.text = "더 새 글"; release(); await p;
  assert.equal(d.saved, "새 글"); assert.equal(d.dirty, true);
});
for (const action of ["closeTab", "closeOtherTabs", "openVault"]) test(`지속 실패: ${action} 차단, 닫지 않음 기본`, async () => {
  const a = app(); const d = dirty(a, "b.md"); a.S.vault.writeText = async () => { throw new Error("디스크 부족"); };
  const before = JSON.stringify(a.S.ws.tabs), vault = a.S.vault;
  const result = action === "openVault" ? await a.openVault({ kind: "idb" }) : await a[action](action === "closeTab" ? 1 : undefined);
  assert.equal(result, false); assert.equal(a.S.vault, vault); assert.equal(a.S.docs.get("b.md"), d); assert.equal(JSON.stringify(a.S.ws.tabs), before);
  const buttons = a.dialogs[0].buttons; assert.equal(buttons.find((b) => b.enter).label, "닫지 않음"); assert.ok(!buttons.some((b) => /그래도/.test(b.label)));
});
test("닫기 확인에서 다시 시도하면 저장 성공 뒤에만 문서 제거", async () => {
  const a = app(); dirty(a, "b.md"); const write = a.S.vault.writeText.bind(a.S.vault); let fail = true;
  a.S.vault.writeText = async (...args) => { if (fail) throw new Error("잠금"); return write(...args); };
  a.answer = () => { fail = false; return true; };
  assert.equal(await a.closeTab(1), true); assert.equal(a.S.docs.has("b.md"), false); assert.equal(await a.S.vault.readText("b.md"), "새 글");
});
const { quitFromTray } = await import(web("ui/tray.js"));
test("실제 flush와 트레이 끝내기: 실패 때 종료 안 함", async () => {
  const a = app(); dirty(a); a.S.vault.writeText = async () => { throw new Error("잠금"); }; let quit = false, warned = false;
  assert.equal(await quitFromTray({ flush: () => a.flushAll(), dirty: () => [...a.S.docs.values()].some((d) => d.dirty), show: async () => {}, warn: () => { warned = true; }, quit: () => { quit = true; } }), false);
  assert.equal(quit, false); assert.equal(warned, true);
});
test("배치 연속 변경 마지막 값 flush, 진행 중 쓰기도 기다림", async () => {
  const a = app(); let release, count = 0;
  const write = a.S.vault.writeText.bind(a.S.vault);
  a.S.ws.active = 1; a.saveWorkspace(); a.S.ws.active = 2; a.saveWorkspace();
  a.S.vault.writeText = async (...args) => { count++; if (count === 1) await new Promise((r) => { release = r; }); return write(...args); };
  const p = a.flushAll(); await tick(); let done = false; const q = a.flushAll().then(() => { done = true; });
  a.S.ws.active = 3; a.saveWorkspace(); await tick(); assert.equal(done, false); release();
  assert.equal(await p, true); await q; assert.equal(JSON.parse(await a.S.vault.readText(".odyssey/workspace.json")).active, 3); assert.equal(count, 2);
});
test("배치 실패는 본문 실패와 구분, 다음 flush로 복구·옛 배치 재개방", async () => {
  const a = app(); await a.S.vault.writeText(".odyssey/workspace.json", '{"active":1}');
  a.S.ws.active = 2; a.saveWorkspace(); const write = a.S.vault.writeText.bind(a.S.vault);
  a.S.vault.writeText = async () => { throw new Error("배치 잠금"); };
  assert.equal(await a.flushAll(), false); assert.match(a.messages.at(-1)[0], /화면 배치/);
  assert.equal(JSON.parse(await a.S.vault.readText(".odyssey/workspace.json")).active, 1);
  a.S.vault.writeText = write; assert.equal(await a.flushAll(), true); assert.equal((await a.readJson(".odyssey/workspace.json", true)).active, 2);
  await write(".odyssey/workspace.json", "깨진 JSON"); await a.readJson(".odyssey/workspace.json", true); assert.match(a.messages.at(-1)[0], /기본 배치/);
});
test("브라우저 떠나기: 배치만 바뀌면 확인 없이 저장 시도, 미저장 본문은 보호", async () => {
  const a = app(); let unload, blocked = false;
  a.window = { addEventListener: (_name, cb) => { unload = cb; } };
  vm.runInContext(source.match(/^window.addEventListener\("beforeunload".*$/m)[0], a);
  a.saveWorkspace(); unload({ preventDefault: () => { blocked = true; } }); await tick();
  assert.equal(blocked, false); assert.ok(await a.S.vault.exists(".odyssey/workspace.json"));
  dirty(a); unload({ preventDefault: () => { blocked = true; } }); assert.equal(blocked, true); await tick();
});

async function moveFixture(stage) {
  const a = app(), v = a.S.vault;
  await v.writeText("A.md", "본문"); await v.writeText("first.md", "[[A]]"); await v.writeText("second.md", "[[A]]");
  a.S.order = O.setFolder(O.emptyOrder(), "", ["A.md", "first.md", "second.md"]);
  a.S.settings = { bookmarks: ["A.md"], hiddenPages: ["A.md"] };
  const job = { from: "A.md", to: "B.md", renames: [["A.md", "B.md"]], linking: ["first.md", "second.md"] };
  await v.writeText(MOVE_JOB, JSON.stringify(job));
  let fails = true;
  const check = (s) => { if (s === stage && fails) { fails = false; throw new Error("주입:" + stage); } };
  const write = v.writeText.bind(v), rename = v.rename.bind(v);
  v.writeText = async (p, ...args) => { check(p); return write(p, ...args); };
  v.rename = async (...args) => { check("rename"); return rename(...args); };
  a.refreshFiles = async () => { check("refresh"); a.S.index.files = new Map((await v.list()).filter((x) => x.kind === "file").map((x) => [x.path, x])); };
  a.S.index.files = new Map(["A.md", "first.md", "second.md"].map((p) => [p, {}]));
  return a;
}
for (const stage of ["rename", ".odyssey/order.json", "first.md", "second.md", ".odyssey/app.json", "refresh"]) test(`이동 ${stage} 실패 기록 보존, 다음 재개에서 완료`, async () => {
  const a = await moveFixture(stage), v = a.S.vault;
  await a.resumeMove(); assert.ok(await v.exists(MOVE_JOB), "실패한 작업 기록을 지우지 않는다");
  await a.refreshFiles(); await a.resumeMove(); assert.equal(await v.exists(MOVE_JOB), false);
  assert.equal(await v.exists("A.md"), false); assert.equal(await v.readText("B.md"), "본문");
  assert.equal(await v.readText("first.md"), "[[B]]"); assert.equal(await v.readText("second.md"), "[[B]]");
  assert.ok((await v.readText(".odyssey/order.json")).includes("B.md")); assert.ok((await v.readText(".odyssey/app.json")).includes("B.md"));
});
test("이동 링크 읽기 실패도 기록 보존", async () => {
  const a = await moveFixture(""); const read = a.S.vault.readText.bind(a.S.vault);
  a.S.vault.readText = async (p) => { if (p === "second.md") throw new Error("읽기 실패"); return read(p); };
  await a.resumeMove(); assert.ok(await a.S.vault.exists(MOVE_JOB));
});
test("이동 링크 수정 후 중단: 상대 링크를 두 번 변환하지 않음", async () => {
  const a = app(), v = a.S.vault;
  await v.writeText("old/A.md", "[대상](../target.md)"); await v.writeText("target.md", "대상");
  a.S.order = O.emptyOrder(); a.S.settings = {};
  const job = { from: "old/A.md", to: "new/deep/B.md", renames: [["old/A.md", "new/deep/B.md"]], linking: ["old/A.md"] };
  await v.writeText(MOVE_JOB, JSON.stringify(job)); a.S.index.files = new Map(["old/A.md", "target.md"].map((p) => [p, {}]));
  let fail = true;
  a.refreshFiles = async () => { if (fail) { fail = false; throw new Error("목록 실패"); } a.S.index.files = new Map((await v.list()).filter((x) => x.kind === "file").map((x) => [x.path, x])); };
  await a.resumeMove(); assert.ok(await v.exists(MOVE_JOB)); const after = await v.readText("new/deep/B.md");
  assert.equal(after, "[대상](../../target.md)");
  await a.refreshFiles(); await a.resumeMove(); assert.equal(await v.exists(MOVE_JOB), false); assert.equal(await v.readText("new/deep/B.md"), after);
});
// loop7 A1: 휴지통으로 옮기기 전에 미저장 본문을 저장하고, 저장 못 하면 옮기지 않는다
function trashApp() {
  const a = app();
  Object.assign(a, { TS: { undo: [] }, topLevel: (x) => x, isSpecial: () => false, isFolderPath: () => false, confirmDanger: async () => true, isNote: () => false,
    dropHidden: () => ({ dropped: [], list: [] }), pushUndo: (u) => u, refreshFiles: async () => {} });
  a.S.ws = { tabs: [{ path: "n.md" }], active: 0 }; a.S.order = O.emptyOrder(); a.S.settings = { hiddenPages: [] }; a.S.index.folders = [];
  return a;
}
test("휴지통: 미저장 본문을 저장한 뒤 옮긴다", async () => {
  const a = trashApp(); await a.S.vault.writeText("n.md", "OLD"); a.S.docs.set("n.md", { text: "NEW", saved: "OLD", dirty: true });
  await a.trashPaths(["n.md"]);
  assert.equal(await a.S.vault.readText(".trash/n.md"), "NEW"); assert.equal(a.S.docs.has("n.md"), false);
});
test("휴지통: 저장 실패면 옮기지 않고 편집본 유지", async () => {
  const a = trashApp(); await a.S.vault.writeText("n.md", "OLD"); a.S.docs.set("n.md", { text: "NEW", saved: "OLD", dirty: true });
  a.S.vault.writeText = async () => { throw new Error("잠금"); };
  await a.trashPaths(["n.md"]);
  assert.equal(await a.S.vault.exists(".trash/n.md"), false); assert.equal(await a.S.vault.readText("n.md"), "OLD"); assert.equal(a.S.docs.get("n.md").text, "NEW");
});
await run();
