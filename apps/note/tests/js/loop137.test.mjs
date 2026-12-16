// 학술팀 137회 지적 재현(loop137 A.md 1~7번).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web, srcFn, srcCut } from "./harness.mjs";
globalThis.document ??= { addEventListener() {} }; globalThis.window ??= { addEventListener() {} }; // fileview.js(decodeText)가 불러오는 ui.js 용
const { decodeText } = await import(web("fileview.js"));
const { mergeText } = await import(web("merge3.js"));
const { conflictName, copyNamed, isBig } = await import(web("sync.js"));
const { attachSession } = await import("./appsession.mjs");
const src = (m) => readFileSync(new URL(web(m)), "utf8").replace(/\r\n/g, "\n");
const app = src("app.js");
// 실제 함수 본문을 표지(시작 글·끝 글)로 잘라 쓴다 — 줄 번호에 기대지 않게
const cut = srcCut;
const fn = (name) => srcFn(app, name);
const tick = () => new Promise((r) => setTimeout(r, 0));
/** 가짜 S 에 app.js newSession 원문이 만든 볼트 세션(S.v)을 단다 — 화면 쪽 고리는 빈 대역 */
const withSession = (S, toasts) => {
  const none = () => {};
  attachSession(S, cut(app, "const liveIndex = ", "function onDocChange"), { S, debounce: (f) => f, renderRight: none, HOME_PATH: "home.md", showTab: none, paneShowAll: none, toast: (m) => toasts.push(m), paneDocSync: none, paneMarkDirty: none, updateStatus: none,
    scheduleAutoSync: none, afterNoteSaved: none, addSnapshot: async () => {}, renderSide: none, flushWorkspace: async () => true, mergeText, isBig, copyNamed, decodeText });
};

// ---------- 1. 바깥 바뀜 다시 읽기가 기다리는 사이 친 본문을 덮지 않는다 ----------
test("1: reloadDoc — 읽는 사이 입력하면 새 입력 유지, 읽기 실패해도 저장 안 된 문서는 남김", async () => {
  for (const fail of [false, true]) {
    let done, bad;
    const d = { text: "before", saved: "before", dirty: false };
    // 문서는 바이트로 읽는다(UTF-8 판별). 겹치면 바깥 판은 충돌 사본으로 남고 화면의 새 입력은 그대로
    const written = new Map(); // 사본 파일만 센다 — 겹친 뒤 화면의 편집 저장(n.md)은 옛 시험 모형에서 writeDoc 이 없어 실패하던 것을 이 모형에서도 실패로 둔다(dirty 유지)
    const index = { files: new Map(), addFile() {}, setNote() {} };
    const S = { docs: new Map([["n.md", d]]), index, vault: { read: () => new Promise((r, j) => { done = r; bad = j; }), exists: async (p) => written.has(p), writeText: async (p, t) => { if (p === "n.md") throw new Error("본문 저장은 이 시험 밖"); written.set(p, t); }, stat: async () => ({ mtime: 1, size: 1 }) }, view: null, ws: {} };
    const toasts = [];
    S.meta = { id: "t" };
    withSession(S, toasts); // 경로별 디스크 작업 줄·다시 읽기는 볼트 세션(docdisk.js) — app.js 의 newSession 원문이 만든다
    const reload = (p) => S.v.reload(p);
    const p = reload("n.md"); await tick(); // 줄에서 읽기가 시작된 뒤에 입력
    d.text = "NEW INPUT"; d.dirty = true;
    if (fail) bad(new Error("EIO")); else done(new TextEncoder().encode("external"));
    await p;
    assert.equal(fail ? toasts.length : [...written.values()].join(), fail ? 1 : "external");
    assert.equal(S.docs.get("n.md"), d);
    assert.equal(d.text, "NEW INPUT");
    assert.equal(d.dirty, true);
  }
});

// ---------- 2. 옛 볼트 동기화 결과를 새 볼트 탭·문서에 쓰지 않는다 ----------
test("2: syncNow — A 동기화가 B 로 바꾼 뒤 끝나도 B 탭·저장 안 된 문서 유지, 401 도 B 동기화 안 끔", async () => {
  const { SyncError } = await import(web("sync.js"));
  for (const outcome of ["ok", "401"]) {
    let done, bad;
    const S = { vault: "A", meta: { id: "t" }, sync: { sync: () => new Promise((r, j) => { done = r; bad = j; }) }, ws: { side: "files", tabs: [] }, docs: new Map(), index: { files: new Map() } };
    withSession(S, []); // S.vault 를 바꾸면 옛 세션이 닫힌다(pullHook·hold 가 쓴다)
    const c = { S, SyncError, WrongPasswordError: class extends Error {}, updateStatus() {}, flushAll: async () => {}, refreshFiles: async () => {}, reloadDoc: async () => {},
      refreshEmbedsOf() {}, renderTabs() {}, renderFiles() {}, renderSync() {}, toast() {}, clearInterval() {} };
    const sync = new Function("c", "with(c){" + fn("syncNow") + fn("pullHook") + ";return syncNow}")(c);
    const p = sync(true);
    await tick();
    const bSync = { sync: async () => {} };
    S.vault = "B"; S.sync = bSync; S.ws.tabs = [{ path: "same.md" }]; S.docs.set("same.md", { text: "B UNSAVED", dirty: true });
    if (outcome === "ok") done({ pulled: [], merged: [], removed: ["same.md"], conflicts: [], undecryptable: [], skipped: [], pushed: [], deletedRemote: [] });
    else bad(new SyncError("unauthorized", 401));
    await p;
    assert.equal(S.ws.tabs.length, 1);
    assert.equal(S.docs.get("same.md")?.text, "B UNSAVED");
    assert.equal(S.sync, bSync);
  }
});

// ---------- 3. DB 칸 편집은 요청한 볼트에서 읽고 그 볼트에만 쓴다 ----------
test("3: dbEdit — A 를 읽는 사이 B 로 바꾸면 A 에 저장, B 그대로", async () => {
  const { createVaultEditor } = await import(web("db/frontmatter.js"));
  let done, started;
  const gate = new Promise((r) => { started = r; });
  const files = { A: "---\nx: 1\n---\nA body", B: "---\nx: 1\n---\nB body" };
  const A = { readText: () => { started(); return new Promise((r) => { done = r; }); }, writeText: async (p, t) => { files.A = t; } };
  const B = { readText: async () => files.B, writeText: async (p, t) => { files.B = t; } };
  const S = { docs: new Map(), ws: { tabs: [] }, view: null, vault: A };
  const c = { S, createVaultEditor, isNote: () => true, isCanvas: () => false, onDocChange: (p, t) => { const d = S.docs.get(p); d.text = t; d.dirty = true; },
    saveDoc: async (p) => S.vault.writeText(p, S.docs.get(p).text) };
  const edit = new Function("c", "with(c){" + fn("loadDoc") + cut(app, "let dbWriting = 0;", "const coverUrls") + ";return dbEdit}")(c);
  const p = edit("same.md", "x", 2, 1);
  await gate;
  S.vault = B;
  done(files.A);
  await p;
  assert.equal(files.B, "---\nx: 1\n---\nB body");
  assert.equal(files.A, "---\nx: 2\n---\nA body");
});

// ---------- 4. 그림 덮어쓰기는 그림 보기를 연 볼트에만 ----------
test("4: saveEditedImage — 원본 검사 사이 볼트를 바꿔도 B 에 쓰기 0 회, A 에 백업·저장", async () => {
  let done;
  const writes = { A: [], B: [] };
  const vault = (k, stat) => ({ stat, mkdir: async () => {}, read: async () => new Uint8Array([k === "A" ? 64 : 66]), write: async (p, b) => writes[k].push([p, ...b]) });
  const A = vault("A", () => new Promise((r) => { done = r; }));
  const S = { vault: A };
  const c = { S, basename: (p) => p, uniquePath: async (v, p) => p, editedName: (p) => p, toast() {}, refreshFiles: async () => {}, scheduleAutoSync() {} };
  const save = new Function("c", "with(c){" + fn("saveEditedImage") + ";return saveEditedImage}")(c);
  const p = save("a.png", new Uint8Array([65]), { overwrite: true }, { mtime: 1, vault: A });
  S.vault = vault("B", async () => ({ mtime: 2 }));
  A.stat = async () => ({ mtime: 3 });
  done({ mtime: 1 });
  await p;
  assert.deepEqual(writes.B, []);
  assert.deepEqual(writes.A, [[".trash/a.png", 64], ["a.png", 65]]);
  // 그림 보기는 열 때의 볼트를 저장 함수에 넘긴다
  assert.match(app, /const seen = \{ mtime: st && st\.mtime, vault: S\.vault \};/u);
});

// ---------- 5. 다른 속성 때문에 다시 그려도 확정 안 된 입력은 남는다 ----------
test("5: mountNoteProps — y 만 바뀌면 작성 중인 x 입력 유지·초점, x 가 바깥에서 바뀌면 바깥 값", async () => {
  const { dom, TestElement, walk } = await import("./db/dom.mjs");
  const env = dom();
  globalThis.document = env.document; document.addEventListener = () => {};
  globalThis.window = { addEventListener() {} };
  Object.defineProperty(TestElement.prototype, "classList", { configurable: true, get() { return { add: () => {}, toggle: () => {}, contains: (c) => this.className.split(" ").includes(c) }; } });
  TestElement.prototype.matches = function (s) { return s.startsWith(".") ? this.className.split(" ").includes(s.slice(1)) : this.tagName.toLowerCase() === s; };
  TestElement.prototype.closest = function (s) { for (let n = this; n; n = n.parentNode) if (n.matches(s)) return n; return null; };
  TestElement.prototype.querySelectorAll = function (s) { return walk(this).slice(1).filter((n) => s.split(",").some((x) => n.matches(x.trim()))); };
  TestElement.prototype.querySelector = function (s) { return this.querySelectorAll(s)[0] ?? null; };
  const { setPropsHost, loadTypes } = await import(web("props/host.js"));
  setPropsHost({ readFile: async () => null });
  await loadTypes();
  const { mountNoteProps } = await import(web("props/panel.js"));
  const v = mountNoteProps(env.host, { path: "n.md", text: "---\nx: old\ny: 1\n---\nbody" });
  await Promise.resolve();
  const xInput = () => walk(v.el).find((n) => n.tagName === "INPUT");
  let input = xInput();
  input.value = "NEW INPUT"; input.focus();
  v.update("---\nx: old\ny: 2\n---\nbody");
  assert.equal(xInput().value, "NEW INPUT");
  assert.equal(document.activeElement, xInput());
  input = xInput(); input.value = "DRAFT"; input.focus();
  v.update("---\nx: outside\ny: 2\n---\nbody");
  assert.equal(xInput().value, "outside");
});

// ---------- 6. 끝 날짜 쓰기를 켜고 끝을 비우면 거절(구간을 지우지 않음) ----------
test("6: 날짜 칸 — 끝 날짜 쓰기 켜짐·끝 비움이면 저장 안 함·알림", async () => {
  const { formatDateValue } = await import(web("db/props.js"));
  assert.throws(() => formatDateValue("2026-10-30", ""), /끝 날짜/u);
  assert.equal(formatDateValue("2026-10-30", null), "2026-10-30");
  assert.equal(formatDateValue("", ""), null);
  const { typedCell } = await import(web("db/cells.js"));
  const { dom, TestElement, byTag, byText } = await import("./db/dom.mjs");
  TestElement.prototype.prepend = function (n) { n.parentNode = this; this.children.unshift(n); };
  const { document } = dom(), out = [];
  const cell = typedCell({ path: "n.md", frontmatter: { d: "2026-10-30/2026-10-31" } }, "d", { type: "date" },
    { doc: document, onEdit() {}, save: async (n, p, v) => out.push(v), alive: () => true, redraw() {}, editors: new Set(), flush() {} });
  await byTag(cell, "button")[0].fire("click");
  const inputs = byTag(cell, "input");
  inputs[2].value = "";
  await byText(cell, "저장").fire("click");
  assert.equal(inputs[1].checked, true);
  assert.deepEqual(out, []);
  assert.match(cell.textContent, /끝 날짜를/u);
});

// ---------- 7. 시간대 없는 날짜시각(속성 편집기가 쓰는 꼴)도 달력에 놓는다 ----------
test("7: 달력 — d: 2026-10-30T09:15 는 30 일 칸에(날짜 없음 아님)", async () => {
  const { renderView } = await import(web("db/views.js"));
  const { dom } = await import("./db/dom.mjs");
  for (const d of ["2026-10-30T09:15", "2026-10-30 09:15", "2026-10-30T09:15/2026-10-31T10:00"]) {
    const { host } = dom();
    const v = renderView(host, { view: "calendar", date: "d", columns: ["@name"] }, new Map([["n.md", { text: `---\nd: ${d}\n---\nbody` }]]));
    assert.equal(host.textContent.includes("날짜 없음·잘못된 날짜 · 1"), false, d);
    assert.match(host.textContent, /2026년 10월|2026-10/u);
    v.destroy();
  }
});

await run();
