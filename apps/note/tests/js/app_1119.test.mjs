// 결함 찾기 2026-11-19 묶음 A(app.js) 재현: 설정 다시 읽기·HTML 내보내기 끼움·다른 기기에서 지운 열린 탭.
// app.js 의 함수 본문을 글로 잘라 가짜 환경에서 돌린다(high4·loop137 과 같은 방식). 기대값은 손으로 정한 것.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web, srcFn, srcCut } from "./harness.mjs";
import { attachSession } from "./appsession.mjs";

globalThis.document ??= { addEventListener() {} }; // fileview.js 가 불러오는 ui.js 가 문서·창 이벤트를 건다
globalThis.window ??= { addEventListener() {} };
const app = readFileSync(new URL(web("app.js")), "utf8").replace(/\r\n/g, "\n");
const { MemoryVault } = await import(web("vaultfs.js"));
const { VaultIndex } = await import(web("vaultindex.js"));
const { FAVORITES_FILE } = await import(web("favorites.js"));
const { decodeText } = await import(web("fileview.js"));
const { mergeText } = await import(web("merge3.js"));
const { copyNamed, isBig, SyncError } = await import(web("sync.js"));

const cut = (from, to) => srcCut(app, from, to);
const fn = (name) => srcFn(app, name);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
/** 잘라 낸 조각을 env 안에서 돌린다 — 모르는 이름은 어떤 이름인지 알려 주며 실패 */
const load = (src, ret, env) => {
  const scope = new Proxy(env, {
    has: (t, k) => typeof k === "string" && (k in t || !(k in globalThis)),
    get: (t, k) => { if (k === Symbol.unscopables) return undefined; if (k in t) return t[k]; throw new Error("시험 환경에 없는 이름: " + String(k)); },
  });
  return new Function("c", `with(c){${src};return {${ret}}}`)(scope);
};

test("설정: 다른 기기가 바꾼 app.json 을 목록 다시 읽기에서 받고, 이 기기에서 저장해도 그 값을 덮지 않는다", async () => {
  const vault = new MemoryVault();
  await vault.writeText(FAVORITES_FILE, JSON.stringify({ bookmarks: ["a.md"] }));
  const S = { vault, index: new VaultIndex(), orderMtime: 0, typesMtime: 0 };
  S.index.setFiles(await vault.list());
  const env = { S, toast() {}, ORDER_PATH: ".odyssey/order.json", TYPES_PATH: ".odyssey/types.json",
    indexGen: () => { const v = S.vault, i = S.index; return () => S.vault === v && S.index === i; },
    followExternal: () => ({ changed: false }), loadOrder: async () => {}, forgetTypes() {}, readChanged: async () => {} };
  const f = load(fn("readJson") + fn("loadSettings") + fn("saveSettings") + fn("refreshFilesNow"), "loadSettings, saveSettings, refreshFilesNow", env);
  env.refreshFiles = () => f.refreshFilesNow();
  await f.loadSettings();
  assert.deepEqual(S.settings.bookmarks, ["a.md"]);
  await sleep(5); // 다른 기기 판이 동기화로 들어옴(시각이 달라짐)
  await vault.writeText(FAVORITES_FILE, JSON.stringify({ bookmarks: ["a.md", "b.md"] }));
  await f.refreshFilesNow();
  assert.deepEqual(S.settings.bookmarks, ["a.md", "b.md"], "다른 기기 즐겨찾기가 안 보임");
  S.settings.bookmarks.push("c.md");
  await f.saveSettings();
  assert.deepEqual(JSON.parse(await vault.readText(FAVORITES_FILE)).bookmarks, ["a.md", "b.md", "c.md"], "옛 값으로 덮어 다른 기기 즐겨찾기가 사라짐");
});

test("HTML 내보내기: 열리지 않은 노트 끼움(![[b]])은 본문을 다 읽은 뒤에 직렬화한다", async () => {
  class El {
    constructor(attrs = {}) { this.attrs = attrs; this.dataset = {}; this.kids = []; this.innerHTML = ""; this.embeds = []; this.classList = { add() {}, contains: () => false }; }
    append(...k) { this.kids.push(...k); }
    replaceWith() {}
    addEventListener() {}
    querySelector() { return null; }
    querySelectorAll(sel) { return sel.includes(".embed-note[data-embed]") ? this.embeds : []; }
  }
  const embed = new El(); embed.dataset.embed = "b";
  const h = (tag, attrs = {}, ...kids) => { const e = new El(attrs); e.kids.push(...kids); if (attrs.class === "preview") e.embeds = [embed]; return e; };
  const S = { view: { kind: "note", path: "a.md" }, docs: new Map([["a.md", { text: "![[b]]" }]]), index: { resolve: (t) => t + ".md" },
    vault: { readText: (p) => new Promise((r) => setTimeout(() => r(p === "b.md" ? "끼운 본문" : ""), 5)) } }; // 파일 읽기는 매크로태스크
  const env = { S, h, loadDoc: async () => {}, renderMarkdown: (text) => ({ html: `<p>${text}</p>`, frontmatter: { present: false } }),
    mountWidgets() {}, mountHomeSlots() {}, enhancePreview() {}, isNote: (p) => p.endsWith(".md"), isCanvas: () => false };
  const src = fn("renderPreview") + fn("hydratePreview") + cut("async function exportHtml(", "  const imgSrc") + "  return pv;\n}";
  const f = load(src, "exportHtml", env);
  await f.exportHtml("a.md");
  const body = embed.kids.find((k) => k.attrs.class === "embed-body");
  assert.equal(body?.innerHTML, "<p>끼운 본문</p>", "끼운 노트 본문 없이 직렬화됨");
  assert.equal(S.view.path, "a.md", "내보내기 뒤 원래 보기로 돌아가야 함");
});

/** 동기화가 n.md 를 지운 결과를 돌려주는 가짜 환경에서 syncNow 원문을 돌린다 */
async function syncRemoved(tabs, active) {
  const vault = { exists: async () => false, read: async () => new Uint8Array(), writeText: async () => {}, stat: async () => ({ mtime: 1, size: 1 }) };
  const S = { vault, meta: { id: "t" }, ws: { side: "files", tabs, active }, docs: new Map([["n.md", { text: "saved", saved: "saved", dirty: false }]]),
    index: { files: new Map(), addFile() {}, setNote() {} }, view: { path: tabs[active].path, kind: "note" } };
  const none = () => {};
  const shows = [];
  attachSession(S, cut("const liveIndex = ", "function onDocChange"), { S, debounce: (f) => f, renderRight: none, HOME_PATH: "home.md", showTab: none, paneShowAll: none, toast: none, paneDocSync: none, paneMarkDirty: none, updateStatus: none,
    scheduleAutoSync: none, afterNoteSaved: none, addSnapshot: async () => {}, renderSide: none, flushWorkspace: async () => true, mergeText, isBig, copyNamed, decodeText });
  S.sync = { sync: async () => ({ pulled: [], merged: [], removed: ["n.md"], conflicts: [], undecryptable: [], skipped: [], pushed: [], deletedRemote: [] }) };
  const env = { S, tellShellNoteSync: none, MassDeleteError: class extends Error {}, SyncError, WrongPasswordError: class extends Error {}, NEW_TAB: "::new", updateStatus() {}, flushAll: async () => {}, refreshFiles: async () => {}, reloadDoc: async () => {},
    refreshEmbedsOf() {}, renderTabs() {}, renderFiles() {}, renderSync() {}, toast() {}, clearInterval() {}, showTab: (i, force) => shows.push([i, force]), basename: (p) => p };
  const f = load(fn("syncNow") + fn("pullHook"), "syncNow", env);
  await f.syncNow(true);
  return { S, shows };
}

test("동기화 삭제: 다른 기기에서 지운 열린 노트 탭을 닫으면 남은 탭을 다시 보인다(편집기가 남지 않게)", async () => {
  const { S, shows } = await syncRemoved([{ path: "a.md" }, { path: "n.md" }], 1);
  assert.deepEqual(S.ws.tabs, [{ path: "a.md" }]);
  assert.equal(S.ws.active, 0);
  assert.equal(S.docs.has("n.md"), false);
  assert.deepEqual(shows, [[0, true]], "지운 노트의 편집기가 화면에 남음");
});

test("동기화 삭제: 앞쪽 탭이 지워져도 보던 탭(a.md)을 계속 가리킨다", async () => {
  const { S, shows } = await syncRemoved([{ path: "n.md" }, { path: "a.md" }], 1);
  assert.deepEqual(S.ws.tabs, [{ path: "a.md" }]);
  assert.equal(S.ws.active, 0, "active 가 탭 수를 넘음");
  assert.deepEqual(shows, [[0, true]]);
});

test("동기화 삭제: 하나뿐인 탭이 지워지면 새 탭 하나를 연다", async () => {
  const { S, shows } = await syncRemoved([{ path: "n.md" }], 0);
  assert.deepEqual(S.ws.tabs, [{ path: "::new" }]);
  assert.equal(S.ws.active, 0);
  assert.deepEqual(shows, [[0, true]]);
});

await run();
