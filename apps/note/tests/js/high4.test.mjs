// 높음 4건 재현(설계도 검증 wf_6063412b-bc9, 기준 e475be1): 입력·원본이 사라지는 길 H1~H4.
// 지금 코드에서는 실패해야 하는 시험이다(고치기는 따로). app.js 는 loop137 처럼 실제 함수 본문을 글로 잘라 가짜 S·실제 MemoryVault·실제 SyncClient 로 돌린다.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web, srcFn, srcCut } from "./harness.mjs";
import { FakeServer } from "./fakeserver.mjs";
import { attachSession, sessionShims } from "./appsession.mjs";

globalThis.document ??= { addEventListener() {} }; // fileview.js 가 불러오는 ui.js 가 문서·창 이벤트를 건다 — decodeText 만 쓴다
globalThis.window ??= { addEventListener() {} };
const app = readFileSync(new URL(web("app.js")), "utf8").replace(/\r\n/g, "\n");
const { MemoryVault, enc, dec } = await import(web("vaultfs.js"));
const { VaultIndex } = await import(web("vaultindex.js"));
const { singleFlight } = await import(web("singleflight.js"));
const { rewriteLinks, noteName, basename, dirname, extname } = await import(web("links.js"));
const { SyncClient, conflictName, copyNamed, isBig } = await import(web("sync.js"));
const { mergeText } = await import(web("merge3.js"));
const { decodeText } = await import(web("fileview.js"));
const C = await import(web("vaultcrypto.js"));

const cut = (from, to) => srcCut(app, from, to);
const fn = (name) => srcFn(app, name);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const SAVE_WAIT = 900; // 입력 저장 디바운스 700ms 보다 길게

/** 잘라 낸 app.js 조각을 가짜 환경에서 돌린다. 모르는 이름을 부르면 어떤 이름인지 알려 주며 실패한다 */
function load(src, ret, S, extra = {}) {
  const toasts = [];
  const base = {
    S, toasts, HTML_SCRIPTS: { move() {}, forget() {}, release() {} }, toast: (m) => toasts.push(m), paneDocSync() {}, paneMarkDirty() {}, updateStatus() {}, renderTabs() {}, renderSide() {}, renderRight() {}, renderFiles() {}, renderSync() {},
    refreshDbViews() {}, refreshEmbedsOf() {}, scheduleAutoSync() {}, tellShellNoteSync() {}, afterNoteSaved() {}, addSnapshot: async () => {}, debounce: (f) => f, HOME_PATH: ".odyssey/home.md",
    isSpecial: (p) => !p || p.startsWith("::"), isNote: (p) => extname(p) === "md", isCanvas: (p) => extname(p) === "canvas", basename, dirname, noteName,
    ...sessionShims(S), singleFlight, flushWorkspace: async () => true, indexGen: () => { const vault = S.vault, index = S.index; return () => S.vault === vault && S.index === index; }, flushBeforeLeave: async () => true, showTab: async () => {}, diagramOverlayOpen: () => false, inkOpen: () => false, mergeText, conflictName, copyNamed, isBig, decodeText, phoneUi: () => false, ...extra,
  };
  attachSession(S, SESSION_SRC(), base); // S.v: app.js 의 newSession 원문이 만든 볼트 세션(같은 S 에 올린 조각들의 대역을 모아 씀)
  const scope = new Proxy(base, {
    has: (t, k) => typeof k === "string" && (k in t || !(k in globalThis)),
    get: (t, k) => { if (k === Symbol.unscopables) return undefined; if (k in t) return t[k]; throw new Error("시험 환경에 없는 이름: " + String(k)); },
  });
  return { ...new Function("c", `with(c){${src};return {${ret}}}`)(scope), toasts };
}
const SAVE_SRC = () => cut("// ---------- 저장 ----------", "async function flushBeforeLeave");
const SESSION_SRC = () => cut("const liveIndex = ", "function onDocChange");
const freshS = (vault) => ({ vault, meta: { id: "t" }, index: new VaultIndex(), docs: new Map(), ws: { tabs: [], active: 0, side: "files", wide: {} }, view: null, sync: null, settings: { hiddenPages: [] } });
const hasText = async (v, needle) => { for (const f of (await v.list())) if (f.kind === "file" && dec.decode(await v.read(f.path)).includes(needle)) return true; return false; };
const noteVault = async (files) => { const v = new MemoryVault("t"); for (const [p, t] of Object.entries(files)) await v.writeText(p, t); return v; };

// ---------- H1. 캐시만 지워지고 편집기가 남아 입력이 사라진다 ----------
test("H1a: goHistory — 다른 칸에 같은 노트가 열려 있으면 캐시를 지우지 않아 그 칸 입력이 저장된다", async () => {
  const v = await noteVault({ "a.md": "base", "b.md": "other" });
  const S = freshS(v);
  S.index.setFiles(await v.list());
  S.ws.tabs = [{ path: "a.md", back: ["b.md"] }, { path: "a.md" }]; S.ws.active = 0;
  S.docs.set("a.md", { text: "base", saved: "base", dirty: false });
  const e = load(SAVE_SRC() + fn("goHistory"), "onDocChange, goHistory", S);
  await e.goHistory(-1);
  assert.equal(S.ws.tabs[0].path, "b.md");
  e.onDocChange("a.md", "base TYPED"); // 다른 칸(두 번째 탭)에서 계속 입력
  assert.equal(S.docs.get("a.md")?.dirty, true, "dirty 가 잡혀야 한다(캐시 항목이 없어 onDocChange 가 말없이 돌아감)");
  await sleep(SAVE_WAIT);
  assert.equal(await v.readText("a.md"), "base TYPED");
});

test("H1b: syncNow — 동기화 묘비(removed)가 저장 안 된 입력이 있는 노트에 오면 입력이 사라지지 않는다", async () => {
  const v = await noteVault({ "x.md": "base" });
  const S = freshS(v);
  S.index.setFiles(await v.list());
  S.ws.tabs = [{ path: "x.md" }]; S.ws.active = 0;
  S.docs.set("x.md", { text: "base", saved: "base", dirty: false });
  const save = load(SAVE_SRC(), "onDocChange", S);
  const empty = { pulled: [], merged: [], removed: [], conflicts: [], undecryptable: [], skipped: [], pushed: [], deletedRemote: [] };
  S.sync = { sync: async () => { save.onDocChange("x.md", "base TYPED-DURING-SYNC"); await v.trash("x.md"); return { ...empty, removed: ["x.md"] }; } };
  const e = load(fn("syncNow") + fn("pullHook"), "syncNow", S, {
    SyncError: class extends Error {}, MassDeleteError: class extends Error {}, WrongPasswordError: class extends Error {}, flushAll: async () => {}, refreshFiles: async () => {}, reloadDoc: async () => {}, clearInterval() {},
  });
  await e.syncNow(true);
  await sleep(SAVE_WAIT);
  const kept = S.docs.get("x.md");
  const survives = (kept && kept.text.includes("TYPED-DURING-SYNC")) || (await hasText(v, "TYPED-DURING-SYNC"));
  assert.ok(survives, "입력이 문서 캐시에도, 볼트 어느 파일(노트·충돌 사본·.trash)에도 없다");
});

test("H1c: reloadDoc — 읽기가 한 번 실패해도 캐시를 지우지 않아 그 뒤 입력이 저장된다", async () => {
  const v = await noteVault({ "n.md": "base" });
  const S = freshS(v);
  S.index.setFiles(await v.list());
  S.docs.set("n.md", { text: "base", saved: "base", dirty: false });
  const real = v.readText.bind(v), realRead = v.read.bind(v); let failed = false;
  v.read = async (p) => { if (!failed) { failed = true; throw new Error("잠금(os error 32)"); } return realRead(p); }; // 문서는 바이트로 읽는다(decodeText)
  const e = load(SAVE_SRC() + fn("reloadDoc"), "onDocChange, reloadDoc", S);
  await e.reloadDoc("n.md");
  e.onDocChange("n.md", "base TYPED");
  await sleep(SAVE_WAIT);
  assert.equal(await real("n.md"), "base TYPED");
});

// ---------- H2. 받기 vs 저장 안 된 입력 ----------
test("H2: syncNow 받기 — 디스크에 안 내려간 입력이 있는 노트에 다른 기기 판이 와도 두 변경이 모두 남는다", async () => {
  const drive = new FakeServer();
  const api = (name) => drive.api(name);
  const { header, keys } = await C.createVaultHeader("합성 볼트 암호", { name: "scrypt", N: 16, r: 1, p: 1 });
  await api("A기기").initVaultHeader(header);
  const bases = () => { const m = new Map(); return { get: async (id) => m.get(id) || null, put: async (id, b) => { m.set(id, b); }, del: async (id) => { m.delete(id); } }; };
  const A = new MemoryVault("A"), B = new MemoryVault("B");
  const ca = new SyncClient({ vault: A, api: api("A기기"), keys, deviceName: "A기기", baseStore: bases() });
  const cb = new SyncClient({ vault: B, api: api("B기기"), keys, deviceName: "B기기", baseStore: bases() });
  const BASE = "# 제목\n\n첫 문단\n둘째 문단\n셋째 문단\n";
  await A.writeText("노트.md", BASE);
  await ca.sync(); await cb.sync();
  // B 가 마지막 문단을 고쳐 올린다
  await B.writeText("노트.md", BASE.replace("셋째 문단", "셋째 문단 B-EDIT"));
  await cb.sync();
  // A: 열린 노트, 동기화 시작(flushAll) 뒤에 친 입력이 아직 디스크에 없다
  const S = freshS(A); S.sync = ca;
  S.index.setFiles(await A.list());
  S.ws.tabs = [{ path: "노트.md" }]; S.ws.active = 0;
  S.docs.set("노트.md", { text: BASE, saved: BASE, dirty: false });
  const save = load(SAVE_SRC(), "onDocChange, flushAll, saveDoc, savingDocs, pendingSave", S);
  const realSync = ca.sync.bind(ca);
  ca.sync = async () => { save.onDocChange("노트.md", BASE.replace("첫 문단", "첫 문단 A-EDIT")); return realSync(); };
  const e = load(fn("syncNow") + fn("pullHook") + fn("reloadDoc"), "syncNow", S, { ...save, SyncError: class extends Error {}, MassDeleteError: class extends Error {}, WrongPasswordError: class extends Error {}, refreshFiles: async () => { S.index.setFiles(await A.list()); }, clearInterval() {} });
  await e.syncNow(true);
  await sleep(SAVE_WAIT);
  ca.sync = realSync;
  await e.syncNow(true); // 이어서 한 번 더(말없이 덮으면 여기서 서버까지 덮는다)
  await sleep(SAVE_WAIT);
  await cb.sync();
  for (const side of ["A", "B"]) {
    const vault = side === "A" ? A : B;
    assert.ok(await hasText(vault, "A-EDIT"), `${side} 볼트에 A 의 변경이 없다`);
    assert.ok(await hasText(vault, "B-EDIT"), `${side} 볼트에 B 의 변경이 없다(말없이 덮임)`);
  }
});

// ---------- H3. 바깥 변경 ----------
const WATCH_SRC = () => cut("const WATCH_MAX = 200;", "// ---------- 틀:");
async function watched(v, dirty) {
  const S = freshS(v);
  const list = await v.list();
  S.index.setFiles(list);
  for (const f of list) if (f.kind === "file") S.index.setNote(f.path, await v.readText(f.path));
  S.ws.tabs = [{ path: "x.md" }]; S.ws.active = 0;
  const d = { text: "base", saved: "base", dirty: false };
  S.docs.set("x.md", d);
  const save = load(SAVE_SRC() + fn("reloadDoc"), "onDocChange, writeDoc, reloadDoc", S);
  if (dirty) save.onDocChange("x.md", "base TYPED");
  const e = load(WATCH_SRC(), "refreshWatched, refreshFiles", S, { ...save, ORDER_PATH: ".odyssey/order.json", TYPES_PATH: ".odyssey/types.json", forgetTypes() {}, loadOrder: async () => {}, followExternal: () => ({ changed: false }) });
  return { S, d, e, save };
}

test("H3a: 바깥에서 고친 열린 노트(dirty 아님)가 감시 경로를 거치면 편집본이 디스크 글로 바뀐다", async () => {
  const v = await noteVault({ "x.md": "base" });
  const { d, e } = await watched(v, false);
  await v.writeText("x.md", "EXTERNAL");
  await e.refreshWatched(["x.md"]);
  await sleep(50);
  assert.equal(d.text, "EXTERNAL", "감시 경로가 색인만 고치고 열린 문서는 옛 글 그대로");
});

test("H3b: 바깥에서 고친 열린 노트가 dirty 이면 다음 저장이 바깥 판을 말없이 덮지 않는다", async () => {
  const v = await noteVault({ "x.md": "base" });
  const { e, save } = await watched(v, true);
  await v.writeText("x.md", "base\nEXTERNAL");
  await e.refreshWatched(["x.md"]);
  await save.writeDoc("x.md");
  assert.ok(await hasText(v, "EXTERNAL"), "바깥 판이 디스크 어디에도 없다(저장이 덮음, 병합·충돌 사본 없음)");
});

// ---------- H4. 비 UTF-8 노트 ----------
const CP949 = new Uint8Array([0x5b, 0x5b, 0x4f, 0x6c, 0x64, 0x5d, 0x5d, 0x20, 0xc7, 0xd1, 0xb1, 0xdb, 0x0a]); // "[[Old]] 한글\n" (CP949)
const same = (a, b) => a.length === b.length && a.every((x, i) => x === b[i]);

test("H4a: CP949 바이트 .md 를 열면 bad(읽기 전용)이고 쓰기가 일어나지 않는다", async () => {
  const v = new MemoryVault("t"); await v.write("cp.md", CP949);
  const S = freshS(v);
  const e = load(fn("loadDoc") + SAVE_SRC(), "loadDoc, onDocChange, writeDoc", S);
  const d = await e.loadDoc("cp.md");
  assert.equal(d.bad, true, "노트 갈래는 decodeText 를 안 써서 bad 표시가 없다");
  d.text += "x"; d.dirty = true;
  await e.writeDoc("cp.md");
  assert.ok(same(await v.read("cp.md"), CP949), "원본 바이트가 바뀜");
});

test("H4b: 이름 바꾸기 링크 고침이 CP949 노트(열지 않음) 바이트를 바꾸지 않는다", async () => {
  const v = new MemoryVault("t");
  await v.writeText("Old.md", "본문");
  await v.write("cp.md", CP949);
  const S = freshS(v);
  const list = await v.list();
  S.index.setFiles(list);
  for (const f of list) if (f.kind === "file") S.index.setNote(f.path, await v.readText(f.path));
  Object.assign(S, { order: {}, orderMtime: 0, settings: { bookmarks: [], hiddenPages: [] }, ws: { ...S.ws, open: {}, wide: {}, recent: [] } });
  const TS = { undo: [] };
  const src = fn("movePath") + 'const MOVE_JOB = ".odyssey/local/move-job.json";' + fn("finishMove");
  const e = load(src, "movePath", S, {
    TS, normPath: (p) => p, cloneOrder: (o) => o, remapOrder: (o) => o, orderText: () => "", saveOrder: async () => {}, saveSettings: async () => {}, saveWorkspace() {}, pushUndo: (u) => u,
    remapHidden: (h) => h, remapPaths: (a) => a, subFolderOf: (p) => p.replace(/\.md$/, ""), rewriteLinks, refreshFiles: async () => {}, isManual: () => false, ORDER_PATH: ".odyssey/order.json"
  });
  await e.movePath("Old.md", "New.md", { quiet: true, record: false });
  assert.ok(await v.exists("New.md"), "이름 바꾸기 자체가 안 됨: " + JSON.stringify(e.toasts));
  assert.ok(!e.toasts.some((m) => /못했어요|먼저 복구|이미 있어요/.test(m)), "movePath 가 오류로 끝나면(null) 아래 확인을 건너뛰고도 통과한다: " + JSON.stringify(e.toasts)); // 'UTF-8 이 아닌 노트…' 안내는 정상
  assert.ok(same(await v.read("cp.md"), CP949), "열지 않은 CP949 노트 바이트가 링크 고침으로 바뀜");
});

// ---------- R1~R6. 고침(c3b3feb)에 대한 Codex 반대 계열 검토 결함 6건 ----------
// 700ms 저장 예약은 가짜 타이머로 — fire() 가 예약된 저장을 바로 돌린다
const fakeTimers = () => { let n = 0; const m = new Map(); return { setTimeout: (f) => { m.set(++n, f); return n; }, clearTimeout: (i) => m.delete(i), async fire() { for (const [i, f] of [...m]) { m.delete(i); await f(); } } }; };
const gate = () => { let open; const p = new Promise((r) => { open = r; }); return { p, open }; };
const EMPTY = { pulled: [], merged: [], removed: [], conflicts: [], undecryptable: [], skipped: [], pushed: [], deletedRemote: [] };
const SYNC_X = { SyncError: class extends Error {}, MassDeleteError: class extends Error {}, WrongPasswordError: class extends Error {}, clearInterval() {} };

test("R1: 받은 파일을 쓴 뒤 reloadDoc 전에 자동 저장이 돌아도 상대 기기 변경이 사라지지 않는다", async () => {
  const drive = new FakeServer();
  const api = (name) => drive.api(name);
  const { header, keys } = await C.createVaultHeader("합성 볼트 암호", { name: "scrypt", N: 16, r: 1, p: 1 });
  await api("A기기").initVaultHeader(header);
  const bases = () => { const m = new Map(); return { get: async (id) => m.get(id) || null, put: async (id, b) => { m.set(id, b); }, del: async (id) => { m.delete(id); } }; };
  const A = new MemoryVault("A"), B = new MemoryVault("B");
  const ca = new SyncClient({ vault: A, api: api("A기기"), keys, deviceName: "A기기", baseStore: bases() });
  const cb = new SyncClient({ vault: B, api: api("B기기"), keys, deviceName: "B기기", baseStore: bases() });
  const BASE = "# 제목\n\n첫 문단\n둘째 문단\n셋째 문단\n";
  await A.writeText("노트.md", BASE); await ca.sync(); await cb.sync();
  await B.writeText("노트.md", BASE.replace("셋째 문단", "셋째 문단 B-EDIT")); await cb.sync();
  const T = fakeTimers();
  const S = freshS(A); S.sync = ca;
  S.index.setFiles(await A.list());
  S.ws.tabs = [{ path: "노트.md" }]; S.ws.active = 0;
  S.docs.set("노트.md", { text: BASE, saved: BASE, dirty: false });
  const save = load(SAVE_SRC(), "onDocChange, flushAll, saveDoc, savingDocs, pendingSave", S, T);
  const realSync = ca.sync.bind(ca);
  ca.sync = async () => { save.onDocChange("노트.md", BASE.replace("첫 문단", "첫 문단 A-EDIT")); return realSync(); };
  // 받기가 끝나고 목록을 다시 읽는 동안 700ms 가 지나 자동 저장이 돈다
  const e = load(fn("syncNow") + fn("pullHook") + fn("reloadDoc"), "syncNow", S, { ...save, ...SYNC_X, refreshFiles: async () => { S.index.setFiles(await A.list()); await T.fire(); } });
  await e.syncNow(true);
  ca.sync = realSync;
  await T.fire();
  await e.syncNow(true);
  await T.fire();
  await cb.sync();
  for (const [side, vault] of [["A", A], ["B", B]]) {
    assert.ok(await hasText(vault, "A-EDIT"), `${side} 볼트에 A 의 변경이 없다`);
    assert.ok(await hasText(vault, "B-EDIT"), `${side} 볼트에 B 의 변경이 없다(자동 저장이 받은 판을 덮고 reloadDoc 은 메아리로 봄)`);
  }
});

test("R2: 묘비 처리 전에 자동 저장이 끝나도 남은 편집기의 이후 입력이 저장된다", async () => {
  const v = await noteVault({ "x.md": "base" });
  const S = freshS(v);
  S.index.setFiles(await v.list());
  S.ws.tabs = [{ path: "x.md" }]; S.ws.active = 0;
  S.docs.set("x.md", { text: "base", saved: "base", dirty: false });
  const T = fakeTimers();
  const save = load(SAVE_SRC(), "onDocChange, writeDoc", S, T);
  S.sync = { sync: async () => { save.onDocChange("x.md", "base TYPED"); await v.trash("x.md"); return { ...EMPTY, removed: ["x.md"] }; } };
  const e = load(fn("syncNow") + fn("pullHook"), "syncNow", S, { ...SYNC_X, flushAll: async () => {}, reloadDoc: async () => {}, refreshFiles: async () => { await T.fire(); } }); // 목록 읽는 사이 자동 저장이 파일을 되살리고 dirty 를 끈다
  await e.syncNow(true);
  save.onDocChange("x.md", "base TYPED AFTER"); // 초점 편집기가 남아 있으면 계속 입력된다
  await T.fire();
  assert.ok(await hasText(v, "AFTER"), "이후 입력이 저장되지 않음(탭·캐시는 지워졌고 편집기만 남음)");
});

const remoteSetup = async (v, extra = {}) => {
  const S = freshS(v);
  S.index.setFiles(await v.list());
  S.ws.tabs = [{ path: "n.md" }]; S.ws.active = 0;
  S.docs.set("n.md", { text: "A", saved: "A", dirty: false });
  const T = fakeTimers();
  const e = load(SAVE_SRC() + fn("reloadDoc"), "onDocChange, saveDoc, reloadDoc", S, { ...T, ...extra });
  e.onDocChange("n.md", "MINE");
  return { S, T, e, d: S.docs.get("n.md") };
};

test("R3: 충돌 사본을 만드는 사이 저장이 끝나면 저장 기준(d.saved)이 디스크와 어긋나지 않는다", async () => {
  const v = await noteVault({ "n.md": "A" });
  const g = gate(), seen = gate();
  const realExists = v.exists.bind(v);
  v.exists = async (p) => { if (p !== "n.md") { seen.open(); await g.p; } return realExists(p); };
  const { e, d } = await remoteSetup(v);
  await v.writeText("n.md", "REMOTE"); // 바깥(다른 기기) 판 — 한 줄이 겹쳐 합치지 못함
  const p = e.reloadDoc("n.md");
  await seen.p; // 충돌 사본 이름 확인에서 멈춤
  await e.saveDoc("n.md"); // 그 사이 내 편집이 디스크에 저장됨
  g.open(); await p;
  assert.equal(await v.readText("n.md"), "MINE");
  assert.equal(d.saved, "MINE", "저장 기준이 디스크 내용과 다름(" + d.saved + ") — 이후 본문을 바꿔도 변경 없음으로 판정됨");
});

test("R4: 열려 있던 UTF-8 노트가 바깥에서 CP949 로 바뀌면 그 뒤 저장이 원본 바이트를 덮지 않는다", async () => {
  const v = await noteVault({ "n.md": "base" });
  const S = freshS(v);
  S.index.setFiles(await v.list());
  const T = fakeTimers();
  const e = load(fn("loadDoc") + SAVE_SRC() + fn("reloadDoc"), "loadDoc, onDocChange, writeDoc, reloadDoc", S, T);
  await e.loadDoc("n.md");
  await v.write("n.md", CP949);
  await e.reloadDoc("n.md");
  e.onDocChange("n.md", "base TYPED");
  await e.writeDoc("n.md");
  assert.ok(same(await v.read("n.md"), CP949), "CP949 원본이 UTF-8 글로 덮임(bad 표시 없이 편집 가능 상태 유지)");
});

test("R5: 끊긴 이동 복구(linkEdits 기록 있음)도 CP949 노트 바이트를 바꾸지 않는다", async () => {
  const v = new MemoryVault("t");
  await v.writeText("New.md", "본문"); // 이미 옮겨 둔 뒤 끊김
  await v.write("cp.md", CP949);
  const S = freshS(v);
  Object.assign(S, { order: {}, orderMtime: 0, settings: { bookmarks: [], hiddenPages: [] } });
  const before = await v.readText("cp.md"); // 옛 판이 기록한 대체 문자 본문
  const job = { from: "Old.md", to: "New.md", subFrom: null, subTo: null, renames: [["Old.md", "New.md"]], linking: ["cp.md"],
    linkEdits: [{ path: "cp.md", before, after: before.replace("[[Old]]", "[[New]]"), count: 1 }] };
  const e = load('const MOVE_JOB = ".odyssey/local/move-job.json";' + fn("finishMove"), "finishMove", S, {
    remapOrder: (o) => o, orderText: () => "", saveOrder: async () => {}, saveSettings: async () => {}, remapHidden: (h) => h, rewriteLinks,
  });
  await e.finishMove(job, ["Old.md", "cp.md"], null);
  assert.ok(same(await v.read("cp.md"), CP949), "복구 경로가 비 UTF-8 검사를 건너뛰고 대체 문자 본문을 씀");
});

test("R6: 충돌 사본 처리 중 볼트를 바꾸면 옛 볼트 내용이 새 볼트 색인에 들어가지 않는다", async () => {
  const oldV = await noteVault({ "n.md": "A" });
  const g = gate(), seen = gate();
  const realExists = oldV.exists.bind(oldV);
  oldV.exists = async (p) => { if (p !== "n.md") { seen.open(); await g.p; } return realExists(p); };
  const { S, e } = await remoteSetup(oldV);
  await oldV.writeText("n.md", "OLD-REMOTE");
  const p = e.reloadDoc("n.md");
  await seen.p;
  S.vault = new MemoryVault("new"); S.index = new VaultIndex(); S.docs = new Map(); // 볼트를 바꿈
  g.open(); await p;
  assert.equal(S.index.files.size, 0, "새 색인에 옛 볼트 파일이 들어감: " + [...S.index.files.keys()]);
  assert.ok(![...S.index.notes.values()].some((n) => JSON.stringify(n).includes("OLD-REMOTE")), "새 색인에 옛 볼트 본문이 들어감");
});


// ---------- R7~R15. 6295b83 위 Codex 2차 검토 결함 9건 ----------
async function devices(opts = {}) {
  const drive = new FakeServer();
  const api = (name) => drive.api(name);
  const { header, keys } = await C.createVaultHeader("합성 볼트 암호", { name: "scrypt", N: 16, r: 1, p: 1 });
  await api("A기기").initVaultHeader(header);
  const bases = () => { const m = new Map(); return { get: async (id) => m.get(id) || null, put: async (id, b) => { m.set(id, b); }, del: async (id) => { m.delete(id); } }; };
  const A = new MemoryVault("A"), B = new MemoryVault("B");
  const ca = new SyncClient({ vault: A, api: api("A기기"), keys, deviceName: "A기기", baseStore: bases(), saveState: opts.saveState });
  const cb = new SyncClient({ vault: B, api: api("B기기"), keys, deviceName: "B기기", baseStore: bases() });
  const BASE = "# 제목\n\n첫 문단\n둘째 문단\n셋째 문단\n";
  await A.writeText("노트.md", BASE); await ca.sync(); await cb.sync();
  await B.writeText("노트.md", BASE.replace("셋째 문단", "셋째 문단 B-EDIT")); await cb.sync();
  return { A, B, ca, cb, BASE };
}
/** A 기기 앱 모형: 노트 열림, 동기화 시작 뒤(flushAll 다음) 입력이 생기고 받기가 일어나는 syncNow. hook 은 받기 뒤 목록 읽는 사이에 불린다 */
async function appOnA(d, hook) {
  const T = fakeTimers();
  const S = freshS(d.A); S.sync = d.ca;
  S.index.setFiles(await d.A.list());
  S.ws.tabs = [{ path: "노트.md" }]; S.ws.active = 0;
  S.docs.set("노트.md", { text: d.BASE, saved: d.BASE, dirty: false });
  const save = load(SAVE_SRC(), "onDocChange, flushAll, saveDoc, savingDocs, pendingSave", S, T);
  const realSync = d.ca.sync.bind(d.ca);
  d.ca.sync = async () => { save.onDocChange("노트.md", d.BASE.replace("첫 문단", "첫 문단 A-EDIT")); return realSync(); };
  const e = load(fn("syncNow") + fn("pullHook") + fn("reloadDoc"), "syncNow", S, { ...save, ...SYNC_X, refreshFiles: async () => { S.index.setFiles(await d.A.list()); await hook?.({ T, save, S }); } });
  const finish = async () => { d.ca.sync = realSync; await T.fire(); await e.syncNow(true); await T.fire(); await d.cb.sync(); };
  return { T, S, save, e, finish };
}
const bothKept = async (d) => {
  for (const [side, vault] of [["A", d.A], ["B", d.B]]) {
    assert.ok(await hasText(vault, "A-EDIT"), `${side} 볼트에 A 의 변경이 없다`);
    assert.ok(await hasText(vault, "B-EDIT"), `${side} 볼트에 B 의 변경이 없다(상대 변경이 말없이 덮임)`);
  }
};

test("R7: 받기와 재읽기 사이의 명시적 flushAll(Ctrl+S·탭 닫기)도 받은 판을 덮지 않는다", async () => {
  const d = await devices();
  const a = await appOnA(d, async ({ save }) => { await save.flushAll(); });
  await a.e.syncNow(true);
  await a.finish();
  await bothKept(d);
});

test("R8: 받기는 끝났는데 동기화 상태 저장(saveState)이 실패해도 받은 판이 덮이지 않는다", async () => {
  const box = { fail: false };
  const d = await devices({ saveState: async () => { if (box.fail) { box.fail = false; throw new Error("상태 저장 실패"); } } });
  const a = await appOnA(d);
  box.fail = true;
  await a.e.syncNow(true);
  await a.finish();
  await bothKept(d);
});

/** n.md 를 열어 두고 저장 안 된 편집 "MINE" 이 있는 상태. 디스크는 아직 "A" */
const remoteSetup2 = async (v, extra = {}) => {
  const S = freshS(v);
  S.index.setFiles(await v.list());
  S.ws.tabs = [{ path: "n.md" }]; S.ws.active = 0;
  S.docs.set("n.md", { text: "A", saved: "A", dirty: false });
  const T = fakeTimers();
  const e = load(SAVE_SRC() + fn("reloadDoc"), "onDocChange, saveDoc, writeDoc, flushAll, reloadDoc", S, { ...T, ...extra });
  e.onDocChange("n.md", "MINE");
  return { S, T, e, d: S.docs.get("n.md") };
};

test("R9: 비 UTF-8 로 바뀐 걸 처리하며 사본을 만드는 사이 친 입력이 사라지지 않는다", async () => {
  const v = await noteVault({ "n.md": "A" });
  const g = gate(), seen = gate(), real = v.exists.bind(v);
  v.exists = async (p) => { if (p !== "n.md") { seen.open(); await g.p; } return real(p); };
  const { e, S } = await remoteSetup2(v);
  await v.write("n.md", CP949);
  const p = e.reloadDoc("n.md");
  await seen.p;
  e.onDocChange("n.md", "MINE AFTER"); // 사본 이름 확인 중 계속 입력
  g.open(); await p;
  const kept = S.docs.get("n.md")?.text.includes("AFTER") || (await hasText(v, "AFTER"));
  assert.ok(kept, "추가 입력(AFTER)이 메모리·모든 파일에서 사라짐");
});

test("R10: 비 UTF-8 로 바뀐 뒤 충돌 사본 만들기가 실패해도 다음 저장이 원본 바이트를 덮지 않는다", async () => {
  const v = await noteVault({ "n.md": "A" });
  const real = v.exists.bind(v);
  v.exists = async (p) => { if (p !== "n.md") throw new Error("사본 이름 확인 실패"); return real(p); };
  const { e, T } = await remoteSetup2(v);
  await v.write("n.md", CP949);
  await e.reloadDoc("n.md");
  await T.fire();
  assert.ok(same(await v.read("n.md"), CP949), "CP949 원본이 UTF-8 MINE 으로 덮임");
});

test("R11: 겹친 reloadDoc 두 번이 서로 다른 바깥 판을 같은 사본 이름에 덮어쓰지 않는다", async () => {
  const v = await noteVault({ "n.md": "A" });
  const g = gate(), real = v.exists.bind(v); let calls = 0;
  const two = gate();
  v.exists = async (p) => { if (p !== "n.md") { if (++calls >= 2) two.open(); await g.p; } return real(p); };
  const { e } = await remoteSetup2(v);
  await v.writeText("n.md", "REMOTE1");
  const p1 = e.reloadDoc("n.md");
  await sleep(20);
  await v.writeText("n.md", "REMOTE2");
  const p2 = e.reloadDoc("n.md");
  await Promise.race([two.p, sleep(150)]); // 줄 세우는 고침이면 둘째는 첫째가 끝나길 기다린다
  g.open(); await Promise.all([p1, p2]);
  assert.ok(await hasText(v, "REMOTE1"), "첫 바깥 판(REMOTE1)이 사본에서 사라짐");
  assert.ok(await hasText(v, "REMOTE2"), "둘째 바깥 판(REMOTE2)이 사라짐");
});

test("R12: 옛 볼트 동기화의 목록 갱신 중 새 볼트로 바꿔도 옛 삭제 결과가 새 볼트 같은 경로 탭·캐시를 지우지 않는다", async () => {
  const oldV = await noteVault({ "x.md": "old" }), newV = await noteVault({ "x.md": "new" });
  const S = freshS(oldV);
  S.ws.tabs = [{ path: "x.md" }];
  S.sync = { sync: async () => ({ ...EMPTY, removed: ["x.md"] }) };
  const e = load(fn("syncNow") + fn("pullHook"), "syncNow", S, { ...SYNC_X, flushAll: async () => {}, reloadDoc: async () => {}, refreshFiles: async () => {
    S.vault = newV; S.index = new VaultIndex(); S.docs = new Map([["x.md", { text: "new", saved: "new", dirty: false }]]); S.ws.tabs = [{ path: "x.md" }]; // 목록 읽는 사이 볼트 전환
  } });
  await e.syncNow(true);
  assert.equal(S.ws.tabs.length, 1, "새 볼트의 탭이 지워짐");
  assert.ok(S.docs.has("x.md"), "새 볼트의 문서 캐시가 지워짐");
});

test("R13: 같은 노트를 두 칸에 연 채 비 UTF-8 로 바뀌면 다른 칸 편집기도 읽기 전용이 된다(입력이 받아지지 않거나 칸이 다시 그려짐)", async () => {
  const v = await noteVault({ "n.md": "A" });
  const redraws = [];
  const S = freshS(v);
  S.index.setFiles(await v.list());
  S.ws.tabs = [{ path: "n.md", pane: "p1" }, { path: "n.md", pane: "p2" }]; S.ws.active = 0;
  S.docs.set("n.md", { text: "A", saved: "A", dirty: false });
  const T = fakeTimers();
  const e = load(SAVE_SRC() + fn("reloadDoc"), "onDocChange, flushAll, reloadDoc", S, { ...T, paneShowAll: () => { redraws.push(1); return Promise.resolve(); } });
  await v.write("n.md", CP949);
  await e.reloadDoc("n.md");
  e.onDocChange("n.md", "typed in other pane"); // 다른 칸 편집기에서 입력
  const d = S.docs.get("n.md");
  assert.ok(d.bad);
  assert.ok(redraws.length > 0 || !d.dirty, "다른 칸은 그대로 입력을 받는데(dirty=" + d.dirty + ") 읽기 전용으로 다시 그리지도 않음 — 저장 거부로 flushAll 이 영원히 false");
});

test("R14: 새 볼트의 자동 저장이 옛 볼트 동기화가 끝나길 기다리지 않는다", async () => {
  const oldV = await noteVault({ "o.md": "o" }), newV = await noteVault({ "x.md": "NEW" });
  const S = freshS(oldV);
  const T = fakeTimers();
  const hold = gate();
  S.sync = { sync: () => hold.p.then(() => EMPTY) };
  const save = load(SAVE_SRC(), "onDocChange, saveDoc", S, T);
  const e = load(fn("syncNow") + fn("pullHook"), "syncNow", S, { ...SYNC_X, flushAll: async () => {}, reloadDoc: async () => {}, refreshFiles: async () => {} });
  const running = e.syncNow(true); // 옛 볼트 동기화 진행 중
  await sleep(0);
  assert.ok(S.syncing);
  // 볼트를 여는 쪽의 실제 전환 문장들(app.js openVault)을 그대로 돌린다
  const sw = load("function sw(vault, meta){" + cut("S.vault = vault; S.meta = meta;", "if (fresh) await vault.writeText") + "}", "sw", S, {
    VaultIndex, forgetTypes() {}, forgetCovers() {}, forgetEmbeds() {}, liveIndex: { cancel() {} }, forgetDbRows() {}, HTML_SCRIPTS: { clear() {} }, TS: {}, emptySel: () => ({}),
  });
  sw.sw(newV, { id: "new" });
  S.index.setFiles(await newV.list());
  S.docs.set("x.md", { text: "NEW", saved: "NEW", dirty: false });
  save.onDocChange("x.md", "NEW AFTER");
  for (let i = 0; i < 3; i++) await T.fire();
  assert.equal(await newV.readText("x.md"), "NEW AFTER", "새 볼트 자동 저장이 옛 동기화 때문에 미뤄짐(S.syncing 이 새 볼트에도 적용)");
  hold.open(); await running;
});

test("R15: 읽기 전용이던 비 UTF-8 파일이 바깥에서 UTF-8 로 돌아오면 bad 가 풀린다", async () => {
  const v = new MemoryVault("t"); await v.write("n.md", CP949);
  const S = freshS(v);
  S.index.setFiles(await v.list());
  const T = fakeTimers();
  const e = load(fn("loadDoc") + SAVE_SRC() + fn("reloadDoc"), "loadDoc, onDocChange, writeDoc, flushAll, reloadDoc", S, T);
  const d = await e.loadDoc("n.md");
  assert.equal(d.bad, true);
  await v.writeText("n.md", "VALID");
  await e.reloadDoc("n.md");
  assert.equal(d.text, "VALID");
  assert.equal(d.bad, false, "정상 본문이 반영됐는데 bad=true 로 남아 편집이 막힘");
});


// ---------- R16~R23. 5f861ea 위 Codex 3차 검토 결함 8건 ----------
const { parseFrontmatter } = await import(web("links.js"));
/** appOnA 와 같되 닫기(flushBeforeLeave)·머리말 직접 저장(setFrontmatterKey)도 올린다 */
async function appOnA2(d, hook, extra = {}, typed = true) {
  const T = fakeTimers();
  const S = freshS(d.A); S.sync = d.ca;
  S.index.setFiles(await d.A.list());
  S.ws.tabs = [{ path: "노트.md" }]; S.ws.active = 0;
  S.docs.set("노트.md", { text: d.BASE, saved: d.BASE, dirty: false });
  const save = load(SAVE_SRC() + fn("flushBeforeLeave") + fn("loadDoc") + fn("setFrontmatterText") + fn("setFrontmatterKey"),
    "onDocChange, flushAll, saveDoc, savingDocs, pendingSave, COPY_LANE, flushBeforeLeave, setFrontmatterKey", S, { ...T, dialog: async () => false, h() {}, parseFrontmatter, reloadDoc: (p) => e.reloadDoc(p) });
  const realSync = d.ca.sync.bind(d.ca);
  if (typed) d.ca.sync = async () => { save.onDocChange("노트.md", d.BASE.replace("첫 문단", "첫 문단 A-EDIT")); return realSync(); };
  const e = load(fn("syncNow") + fn("pullHook") + fn("reloadDoc"), "syncNow, reloadDoc", S, { ...save, ...SYNC_X, refreshFiles: async () => { S.index.setFiles(await d.A.list()); await hook?.({ T, save, S }); }, ...extra });
  const finish = async () => { d.ca.sync = realSync; await T.fire(); await e.syncNow(true); await T.fire(); await d.cb.sync(); };
  return { T, S, save, e, finish };
}

test("R16: 동기화 중 닫기 대기가 8초를 넘겨 강제 저장해도 상대 판이 사본이나 병합으로 남는다", async () => {
  const d = await devices();
  let closing;
  const a = await appOnA2(d, async ({ T, save }) => {
    closing = save.flushBeforeLeave(); // 닫기: 동기화 끝을 기다린다
    await sleep(5);
    await T.fire(); // 가짜 시계로 8초(SYNC_WAIT_MAX)가 지났다
    await sleep(5);
  });
  await a.e.syncNow(true);
  await closing;
  await a.finish();
  await bothKept(d);
});

test("R17: 머리말·아이콘 직접 저장(setFrontmatterKey)도 받기와 재읽기 사이에 받은 판을 덮지 않는다", async () => {
  const d = await devices();
  const a = await appOnA2(d, async ({ save }) => { await save.setFrontmatterKey("노트.md", "icon", "📄"); });
  await a.e.syncNow(true);
  await a.finish();
  await bothKept(d);
});

test("R18: 동기화 클라이언트가 409 충돌 사본 이름을 골라 쓸 때 앱이 방금 만든 같은 이름 사본을 덮지 않는다", async () => {
  const FIXED = new Date(Date.UTC(2026, 10, 6, 5, 9, 0));
  const drive = new FakeServer();
  const api = (name) => drive.api(name);
  const { header, keys } = await C.createVaultHeader("합성 볼트 암호", { name: "scrypt", N: 16, r: 1, p: 1 });
  await api("A기기").initVaultHeader(header);
  const bases = () => { const m = new Map(); return { get: async (id) => m.get(id) || null, put: async (id, b) => { m.set(id, b); }, del: async (id) => { m.delete(id); } }; };
  const A = new MemoryVault("A"), B = new MemoryVault("B");
  const ca = new SyncClient({ vault: A, api: api("A기기"), keys, deviceName: "A기기", baseStore: bases(), now: () => FIXED });
  const cb = new SyncClient({ vault: B, api: api("B기기"), keys, deviceName: "B기기", baseStore: bases() });
  const BASE = "첫 줄\n";
  await A.writeText("노트.md", BASE); await ca.sync(); await cb.sync();
  await A.writeText("노트.md", "LOCAL-BEFORE\n");
  await B.writeText("노트.md", "REMOTE-SIDE\n"); await cb.sync(); // 같은 줄을 서로 고쳐 합칠 수 없다
  const call = ca.api.call.bind(ca.api); let planted = false;
  ca.api.call = async (method, path, opts) => {
    const r = await call(method, path, opts);
    if (method === "PUT" && r.status === 409 && !planted) { planted = true; await A.writeText(conflictName("노트.md", "A기기", FIXED, () => false), "ONLY_EXTERNAL_COPY"); } // 그 사이 앱이 같은 이름·같은 분의 사본을 만듦
    return r;
  };
  await ca.sync();
  assert.ok(planted, "시험 장치: 409 를 만나지 못함");
  assert.ok(await hasText(A, "ONLY_EXTERNAL_COPY"), "앱이 만든 사본이 클라이언트의 사본 쓰기로 교체돼 사라짐");
});

test("R19: 비 UTF-8 사본 대기 중 정상 UTF-8 로 복구·재읽기된 뒤에 늦은 뒤처리가 깨진 본문을 다시 넣지 않는다", async () => {
  const v = await noteVault({ "n.md": "A" });
  const g = gate(), seen = gate(), real = v.exists.bind(v);
  v.exists = async (p) => { if (p !== "n.md") { seen.open(); await g.p; } return real(p); };
  const { e, S } = await remoteSetup2(v);
  await v.write("n.md", CP949);
  const p1 = e.reloadDoc("n.md"); // 비 UTF-8 → 편집 사본을 만드는 중
  await seen.p;
  await v.writeText("n.md", "MINE"); // 바깥이 정상 UTF-8 로 되돌림(내 글과 같음)
  await e.reloadDoc("n.md");
  g.open(); await p1;
  const d = S.docs.get("n.md");
  assert.ok(d.bad || !d.text.includes(String.fromCharCode(0xFFFD)), "bad=" + d.bad + " 인데 본문이 깨진 글: " + JSON.stringify(d.text));
});

test("R20: 받은 파일 재읽기가 일시적으로 실패해도 저장 보류가 풀려 자동 저장이 받은 판을 덮지 않는다", async () => {
  const d = await devices();
  let failOnce = false;
  const realRead = d.A.read.bind(d.A);
  d.A.read = async (p) => { if (failOnce && p === "노트.md") { failOnce = false; throw new Error("잠금(os error 32)"); } return realRead(p); };
  const a = await appOnA2(d, async () => { failOnce = true; }); // 받기 뒤 재읽기가 한 번 실패
  await a.e.syncNow(true);
  await a.finish();
  await bothKept(d);
});

test("R21: 정상 UTF-8 충돌 사본 만들기가 실패해도 남은 자동 저장이 바깥 판을 사본 없이 덮지 않는다", async () => {
  const v = await noteVault({ "n.md": "A" });
  const real = v.exists.bind(v);
  v.exists = async (p) => { if (p !== "n.md") throw new Error("사본 이름 확인 실패"); return real(p); };
  const { e, T } = await remoteSetup2(v);
  await v.writeText("n.md", "REMOTE");
  await e.reloadDoc("n.md");
  await T.fire();
  assert.ok(await hasText(v, "REMOTE"), "바깥 판(REMOTE)이 볼트 어디에도 없음(자동 저장이 덮음)");
});

test("R22: 비 UTF-8 편집 사본 생성이 한 번 실패해도 오류가 풀린 뒤 다시 읽으면 사본이 생기고 닫기(flushAll)가 풀린다", async () => {
  const v = await noteVault({ "n.md": "A" });
  const real = v.exists.bind(v); let broken = true;
  v.exists = async (p) => { if (p !== "n.md" && broken) throw new Error("일시 오류"); return real(p); };
  const { e } = await remoteSetup2(v);
  await v.write("n.md", CP949);
  await e.reloadDoc("n.md"); // 사본 실패
  broken = false;
  await e.reloadDoc("n.md"); // 다시 시도
  const copies = (await v.list()).filter((f) => f.kind === "file" && f.path !== "n.md" && !f.path.startsWith(".")).map((f) => f.path);
  assert.ok(copies.length === 1 && (await v.readText(copies[0])) === "MINE", "편집 사본이 생기지 않음: " + JSON.stringify(copies));
  assert.equal(await e.flushAll(), true, "저장을 요구하는 닫기·볼트 전환이 풀리지 않음");
});

test("R23: 같은 바깥 판에 대한 겹친 reloadDoc 두 번이 동일한 충돌 사본을 둘 만들지 않는다", async () => {
  const v = await noteVault({ "n.md": "A" });
  const g = gate(), seen = gate(), real = v.exists.bind(v);
  v.exists = async (p) => { if (p !== "n.md") { seen.open(); await g.p; } return real(p); };
  const { e } = await remoteSetup2(v);
  await v.writeText("n.md", "REMOTE");
  const p1 = e.reloadDoc("n.md");
  await seen.p;
  const p2 = e.reloadDoc("n.md"); // 같은 바깥 판을 감시 경로가 다시 알림
  await sleep(30);
  g.open(); await Promise.all([p1, p2]);
  const copies = [];
  for (const f of await v.list()) if (f.kind === "file" && f.path !== "n.md" && (await v.readText(f.path)) === "REMOTE") copies.push(f.path);
  assert.equal(copies.length, 1, "같은 바깥 판 사본이 " + copies.length + "개: " + JSON.stringify(copies));
});


// ---------- R24~R31. c9d4694 위 Codex 4차 검토 결함 8건 ----------
const hasBytes = async (v, bytes) => { for (const f of await v.list()) if (f.kind === "file" && same(await v.read(f.path), bytes)) return true; return false; };

test("R24: 삭제 받기 뒤 목록 갱신 중 아이콘·속성 직접 저장이 dirty 를 꺼도 탭·캐시가 지워져 이후 입력이 사라지지 않는다", async () => {
  const v = await noteVault({ "x.md": "base" });
  const S = freshS(v);
  S.index.setFiles(await v.list());
  S.ws.tabs = [{ path: "x.md" }]; S.ws.active = 0;
  S.docs.set("x.md", { text: "base", saved: "base", dirty: false });
  const T = fakeTimers();
  const save = load(SAVE_SRC() + fn("loadDoc") + fn("setFrontmatterText") + fn("setFrontmatterKey"), "onDocChange, writeDoc, setFrontmatterKey", S, { ...T, parseFrontmatter });
  S.sync = { sync: async () => { save.onDocChange("x.md", "base TYPED"); await v.trash("x.md"); return { ...EMPTY, removed: ["x.md"] }; } };
  const e = load(fn("syncNow") + fn("pullHook"), "syncNow", S, { ...save, ...SYNC_X, flushAll: async () => {}, reloadDoc: async () => {}, refreshFiles: async () => { await save.setFrontmatterKey("x.md", "icon", "📄"); } }); // 목록 읽는 사이 속성 직접 저장이 파일을 되살림
  await e.syncNow(true);
  save.onDocChange("x.md", "base TYPED AFTER"); // 초점 편집기가 남아 있으면 계속 입력된다
  await T.fire();
  assert.ok(await hasText(v, "AFTER"), "이후 입력이 저장되지 않음(탭·캐시는 지워졌고 편집기만 남음)");
});

test("R25: 받은 비 UTF-8 원본 바이트를 재읽기 전 속성 직접 저장이 덮지 않는다", async () => {
  const d = await devices();
  await d.B.write("노트.md", CP949); await d.cb.sync(); // B 가 CP949 로 바꿔 올림
  const a = await appOnA2(d, async ({ save }) => { await save.setFrontmatterKey("노트.md", "icon", "📄"); });
  await a.e.syncNow(true);
  await a.finish();
  assert.ok(await hasBytes(d.A, CP949), "A 볼트에 CP949 원본이 없음(속성 저장이 덮음)");
  assert.ok(await hasBytes(d.B, CP949), "B 볼트에 CP949 원본이 없음");
});

test("R27: 감시 경로의 재읽기가 한 번 실패해도 닫기 저장이 바깥 판을 사본·병합 없이 덮지 않는다", async () => {
  const v = await noteVault({ "x.md": "base" });
  const S = freshS(v);
  const list = await v.list();
  S.index.setFiles(list);
  for (const f of list) if (f.kind === "file") S.index.setNote(f.path, await v.readText(f.path));
  S.ws.tabs = [{ path: "x.md" }]; S.ws.active = 0;
  S.docs.set("x.md", { text: "base", saved: "base", dirty: false });
  const T = fakeTimers();
  const save = load(SAVE_SRC() + fn("reloadDoc"), "onDocChange, writeDoc, flushAll, reloadDoc", S, T);
  save.onDocChange("x.md", "base TYPED");
  const e = load(WATCH_SRC(), "refreshWatched", S, { ...save, ...T, ORDER_PATH: ".odyssey/order.json", TYPES_PATH: ".odyssey/types.json", forgetTypes() {}, loadOrder: async () => {}, followExternal: () => ({ changed: false }) });
  await v.writeText("x.md", "ONLY_EXTERNAL\nbase");
  const realRead = v.read.bind(v); let n = 0;
  v.read = async (p) => { if (p === "x.md" && ++n === 2) throw new Error("잠금(os error 32)"); return realRead(p); }; // 색인 읽기 다음, 문서 재읽기가 실패
  await e.refreshWatched(["x.md"]);
  await save.flushAll();
  assert.ok(await hasText(v, "ONLY_EXTERNAL"), "바깥 판이 볼트 어디에도 없음(재읽기 실패 뒤 저장이 덮음)");
});

test("R28: 사본을 만드는 중 명시적 저장이 있은 뒤 사본이 실패해도 바깥 판을 잃지 않는다", async () => {
  const v = await noteVault({ "n.md": "A" });
  const g = gate(), seen = gate(), real = v.exists.bind(v);
  v.exists = async (p) => { if (p !== "n.md") { seen.open(); await g.p; throw new Error("사본 실패"); } return real(p); };
  const { e } = await remoteSetup2(v);
  await v.writeText("n.md", "REMOTE");
  const p = e.reloadDoc("n.md");
  await seen.p;
  await Promise.race([e.saveDoc("n.md"), sleep(50)]); // 사본 작성 중 Ctrl+S
  g.open(); await p;
  await e.flushAll();
  assert.ok(await hasText(v, "REMOTE"), "바깥 판(REMOTE)이 볼트 어디에도 없음");
});

test("R29: 사본을 만드는 중 실행 취소로 저장판까지 돌아가도 그 결과가 저장된다", async () => {
  const v = await noteVault({ "n.md": "A" });
  const g = gate(), seen = gate(), real = v.exists.bind(v);
  v.exists = async (p) => { if (p !== "n.md") { seen.open(); await g.p; } return real(p); };
  const { e, T } = await remoteSetup2(v);
  await v.writeText("n.md", "REMOTE");
  const p = e.reloadDoc("n.md");
  await seen.p;
  e.onDocChange("n.md", "A"); // 실행 취소 — 화면은 처음 저장판 "A"
  g.open(); await p;
  await T.fire();
  await e.flushAll();
  assert.equal(await v.readText("n.md"), "A", "화면은 A 인데 디스크는 바깥 판 그대로(dirty 가 꺼져 저장 안 됨)");
});

test("R30: 사본 실패로 보류된 뒤 원본이 바깥에서 지워져도 보류가 풀리고 입력이 남으며 닫기가 가능하다", async () => {
  const v = await noteVault({ "n.md": "A" });
  const real = v.exists.bind(v); let broken = true;
  v.exists = async (p) => { if (p !== "n.md" && broken) throw new Error("일시 오류"); return real(p); };
  const { e } = await remoteSetup2(v);
  await v.writeText("n.md", "REMOTE");
  await e.reloadDoc("n.md"); // 사본 실패 → 보류
  broken = false;
  await v.trash("n.md"); // 원본이 바깥에서 지워짐
  await e.reloadDoc("n.md");
  const closed = await e.flushAll();
  assert.equal(closed, true, "닫기·볼트 전환이 풀리지 않음(재읽기 실패+저장 차단 반복)");
  assert.ok(await hasText(v, "MINE"), "입력(MINE)이 볼트 어디에도 없음");
});

test("R31: 같은 저장소를 가리키는 서로 다른 볼트 객체도 사본 이름이 겹치지 않는다", async () => {
  const v1 = new MemoryVault("공유"), v2 = new MemoryVault("공유");
  v2.files = v1.files; v2.folders = v1.folders; // 같은 저장소를 가리키는 두 객체
  const g = gate(), WHEN = new Date(Date.UTC(2026, 10, 6, 5, 9, 0));
  const w = (v, label) => async (c) => { await g.p; await v.writeText(c, label); };
  const p1 = copyNamed(v1, "n.md", "기기", WHEN, () => false, w(v1, "FIRST"));
  const p2 = copyNamed(v2, "n.md", "기기", WHEN, () => false, w(v2, "SECOND"));
  await sleep(20);
  g.open(); await Promise.all([p1, p2]);
  assert.ok(await hasText(v1, "FIRST"), "첫 사본 내용이 덮여 사라짐");
  assert.ok(await hasText(v1, "SECOND"), "둘째 사본 내용이 없음");
});


// ---------- R32~R35. a2f1087 위 Codex 5차 검토 결함 4건 ----------
test("R32: 감시가 색인용 본문을 읽는 동안 자동 저장이 돌아도 바깥 판을 사본·병합 없이 덮지 않는다", async () => {
  const v = await noteVault({ "x.md": "base" });
  const S = freshS(v);
  const list = await v.list();
  S.index.setFiles(list);
  for (const f of list) if (f.kind === "file") S.index.setNote(f.path, await v.readText(f.path));
  S.ws.tabs = [{ path: "x.md" }]; S.ws.active = 0;
  S.docs.set("x.md", { text: "base", saved: "base", dirty: false });
  const T = fakeTimers();
  const save = load(SAVE_SRC() + fn("reloadDoc"), "onDocChange, writeDoc, flushAll, reloadDoc", S, T);
  save.onDocChange("x.md", "base TYPED");
  const e = load(WATCH_SRC(), "refreshWatched", S, { ...save, ...T, ORDER_PATH: ".odyssey/order.json", TYPES_PATH: ".odyssey/types.json", forgetTypes() {}, loadOrder: async () => {}, followExternal: () => ({ changed: false }) });
  await v.writeText("x.md", "ONLY_EXTERNAL\nbase");
  const g = gate(), seen = gate(), realRead = v.read.bind(v); let first = true;
  v.read = async (p) => { if (p === "x.md" && first) { first = false; seen.open(); await g.p; } return realRead(p); }; // 색인용 본문 읽기가 느림
  const p = e.refreshWatched(["x.md"]);
  await seen.p;
  await T.fire(); // 그 사이 700ms 가 지나 자동 저장
  g.open(); await p;
  await save.flushAll();
  assert.ok(await hasText(v, "ONLY_EXTERNAL"), "바깥 판이 볼트 어디에도 없음(색인 읽기 중 자동 저장이 덮음)");
});

test("R33: 원격 삭제 처리 중 트레이 숨김(강제 저장)이 dirty 를 꺼도 뒤이은 삭제 처리가 탭·캐시를 지워 이후 입력을 잃지 않는다", async () => {
  const v = await noteVault({ "x.md": "base" });
  const S = freshS(v);
  S.index.setFiles(await v.list());
  S.ws.tabs = [{ path: "x.md" }]; S.ws.active = 0;
  S.docs.set("x.md", { text: "base", saved: "base", dirty: false });
  const T = fakeTimers();
  const save = load(SAVE_SRC(), "onDocChange, writeDoc, flushAll", S, T);
  S.sync = { sync: async () => { save.onDocChange("x.md", "base TYPED"); await v.trash("x.md"); return { ...EMPTY, removed: ["x.md"] }; } };
  const e = load(fn("syncNow") + fn("pullHook"), "syncNow", S, { ...SYNC_X, flushAll: async () => {}, reloadDoc: async () => {}, refreshFiles: async () => { await save.flushAll({ force: true }); } }); // 목록 읽는 사이 트레이로 숨김 → 강제 저장
  await e.syncNow(true);
  save.onDocChange("x.md", "base TYPED AFTER_REOPEN"); // 다시 열고 입력
  await T.fire();
  assert.ok(await hasText(v, "AFTER_REOPEN"), "이후 입력이 저장되지 않음(탭·캐시는 지워졌고 편집기만 남음)");
});

test("R34: 받은 판을 기록하는 도중 강제 저장한 편집이 다음 동기화로 상대에게 전달된다", async () => {
  const d = await devices();
  const a = await appOnA2(d, null, {}, false); // 처음엔 입력 없이 받기만
  let state = 0;
  const realWrite = d.A.write.bind(d.A), realStat = d.A.stat.bind(d.A);
  d.A.write = async (p, b, o) => { const r = await realWrite(p, b, o); if (state === 0 && p === "노트.md" && a.S.syncing) state = 1; return r; }; // 받은 판이 디스크에 쓰인 직후
  d.A.stat = async (p) => {
    if (state === 1 && p === "노트.md") {
      state = 2; // _record 의 stat 을 기다리는 사이
      a.save.onDocChange("노트.md", a.S.docs.get("노트.md").text + "A-LATE\n");
      await a.save.flushAll({ force: true });
    }
    return realStat(p);
  };
  await a.e.syncNow(true);
  assert.equal(state, 2, "시험 장치: 기록 도중 끼어들지 못함");
  await a.finish();
  assert.ok(await hasText(d.B, "A-LATE"), "B 에 A 의 늦은 편집이 전달되지 않음(기록이 편집본의 수정 시각·크기를 받은 판 표식에 붙임)");
});

// ---------- R36~R39. 8a62a69 위 Codex 6차 검토 결함 4건 ----------
test("R36: 원격 삭제 처리 중 dirty 확인 뒤 exists() 를 기다리는 사이 친 입력이 볼트에 남고 탭이 닫히지 않는다", async () => {
  const v = await noteVault({ "x.md": "base" });
  const S = freshS(v);
  S.index.setFiles(await v.list());
  S.ws.tabs = [{ path: "x.md" }]; S.ws.active = 0;
  S.docs.set("x.md", { text: "base", saved: "base", dirty: false });
  const T = fakeTimers();
  const save = load(SAVE_SRC(), "onDocChange, writeDoc, flushAll", S, T);
  S.sync = { sync: async () => { await v.trash("x.md"); return { ...EMPTY, removed: ["x.md"] }; } };
  const realExists = v.exists.bind(v);
  v.exists = async (p) => { if (p === "x.md") save.onDocChange("x.md", "base TYPED_DURING_EXISTS"); return realExists(p); }; // dirty=false 를 본 뒤 exists 를 기다리는 사이 입력
  const e = load(fn("syncNow") + fn("pullHook"), "syncNow", S, { ...SYNC_X, flushAll: async () => {}, reloadDoc: async () => {}, refreshFiles: async () => {} });
  await e.syncNow(true);
  await T.fire();
  await save.flushAll();
  assert.ok(await hasText(v, "TYPED_DURING_EXISTS"), "입력이 볼트 어디에도 없음(재확인 없이 탭·문서를 지움)");
  assert.ok(S.ws.tabs.some((t) => t.path === "x.md"), "입력이 있는 탭이 닫힘");
});

test("R37: 이미 시작된 자동 저장의 쓰기가 끝나기 전에 바깥 수정이 와도 바깥 판이 볼트에 남는다", async () => {
  const v = await noteVault({ "x.md": "base" });
  const S = freshS(v);
  const list = await v.list();
  S.index.setFiles(list);
  for (const f of list) if (f.kind === "file") S.index.setNote(f.path, await v.readText(f.path));
  S.ws.tabs = [{ path: "x.md" }]; S.ws.active = 0;
  S.docs.set("x.md", { text: "base", saved: "base", dirty: false });
  const T = fakeTimers();
  const save = load(SAVE_SRC() + fn("reloadDoc"), "onDocChange, writeDoc, flushAll, reloadDoc", S, T);
  save.onDocChange("x.md", "base TYPED");
  const e = load(WATCH_SRC(), "refreshWatched", S, { ...save, ...T, ORDER_PATH: ".odyssey/order.json", TYPES_PATH: ".odyssey/types.json", forgetTypes() {}, loadOrder: async () => {}, followExternal: () => ({ changed: false }) });
  const g = gate(), seen = gate(), realWrite = v.writeText.bind(v);
  v.writeText = async (p, t) => { if (p === "x.md" && t.includes("TYPED")) { seen.open(); await g.p; } return realWrite(p, t); }; // 자동 저장의 쓰기가 느림
  const saving = T.fire(); // 저장 시작
  await seen.p;
  await realWrite("x.md", "ONLY_EXTERNAL\nbase"); // 쓰기가 끝나기 전 바깥 수정
  const watching = e.refreshWatched(["x.md"]);
  await sleep(30);
  g.open(); await Promise.all([saving, watching]);
  await save.flushAll();
  assert.ok(await hasText(v, "ONLY_EXTERNAL"), "바깥 판이 볼트 어디에도 없음(시작된 저장이 뒤늦게 덮음)");
});

test("R39: 감시 경로의 일반 재읽기에서 20MB 넘는 큰 노트는 메모리 3방향 병합(mergeText)을 하지 않는다", async () => {
  const { SYNC_MAX_FILE } = await import(web("sync.js"));
  const big = "0123456789abcdef\n".repeat(Math.ceil((SYNC_MAX_FILE + 1) / 17));
  const saved = "base\n" + big;
  const v = await noteVault({ "x.md": saved });
  const S = freshS(v);
  S.index.setFiles(await v.list());
  S.ws.tabs = [{ path: "x.md" }]; S.ws.active = 0;
  S.docs.set("x.md", { text: saved, saved, dirty: false });
  let bigMerges = 0;
  const spy = (path, base, mine, theirs) => { if (theirs.length > SYNC_MAX_FILE) { bigMerges++; return null; } return mergeText(path, base, mine, theirs); };
  const T = fakeTimers();
  const save = load(SAVE_SRC() + fn("reloadDoc"), "onDocChange, reloadDoc", S, { ...T, mergeText: spy });
  save.onDocChange("x.md", "MINE\n" + saved);
  const e = load(WATCH_SRC(), "refreshWatched", S, { ...save, ...T, ORDER_PATH: ".odyssey/order.json", TYPES_PATH: ".odyssey/types.json", forgetTypes() {}, loadOrder: async () => {}, followExternal: () => ({ changed: false }) });
  await v.writeText("x.md", saved + "EXTERNAL\n");
  await e.refreshWatched(["x.md"]);
  assert.equal(bigMerges, 0, "상한 넘는 노트를 감시 재읽기에서 메모리 병합함(" + bigMerges + "회)");
});


// ---------- R40~R43. fd3d04f 위 Codex 7차 검토 결함 4건 ----------
test("R40: 이미 시작된 자동 저장의 쓰기가 끝나기 전에 바깥에서 CP949 로 고쳐도 원본 바이트가 볼트 어딘가에 그대로 남는다", async () => {
  const v = await noteVault({ "x.md": "base" });
  const S = freshS(v);
  const list = await v.list();
  S.index.setFiles(list);
  for (const f of list) if (f.kind === "file") S.index.setNote(f.path, await v.readText(f.path));
  S.ws.tabs = [{ path: "x.md" }]; S.ws.active = 0;
  S.docs.set("x.md", { text: "base", saved: "base", dirty: false });
  const T = fakeTimers();
  const save = load(SAVE_SRC() + fn("reloadDoc"), "onDocChange, writeDoc, flushAll, reloadDoc", S, T);
  save.onDocChange("x.md", "base TYPED");
  const e = load(WATCH_SRC(), "refreshWatched", S, { ...save, ...T, ORDER_PATH: ".odyssey/order.json", TYPES_PATH: ".odyssey/types.json", forgetTypes() {}, loadOrder: async () => {}, followExternal: () => ({ changed: false }) });
  const g = gate(), seen = gate(), realWrite = v.writeText.bind(v);
  v.writeText = async (p, t) => { if (p === "x.md" && t.includes("TYPED")) { seen.open(); await g.p; } return realWrite(p, t); }; // 자동 저장의 쓰기가 느림
  const saving = T.fire();
  await seen.p;
  await v.write("x.md", CP949); // 쓰기가 끝나기 전 바깥에서 CP949 로 고침
  const watching = e.refreshWatched(["x.md"]);
  await sleep(30);
  g.open(); await Promise.all([saving, watching]);
  await save.flushAll();
  assert.ok(await hasBytes(v, CP949), "CP949 원본 바이트가 볼트 어디에도 없음(U+FFFD 대체 글 사본만 남음)");
});

test("R42: 비 UTF-8 편집 사본 생성이 한 번 실패한 뒤 원본이 바깥에서 지워져도 오류가 풀린 뒤 몇 번 다시 읽으면 입력이 남고 flushAll 이 true 가 된다", async () => {
  const v = await noteVault({ "n.md": "A" });
  const real = v.exists.bind(v); let broken = true;
  v.exists = async (p) => { if (p !== "n.md" && broken) throw new Error("일시 오류"); return real(p); };
  const { e } = await remoteSetup2(v);
  await v.write("n.md", CP949);
  await e.reloadDoc("n.md"); // 사본 실패 → 보류
  broken = false;
  await v.trash("n.md"); // 원본이 바깥에서 지워짐
  let closed = false;
  for (let i = 0; i < 3 && !closed; i++) { await e.reloadDoc("n.md"); closed = await e.flushAll(); }
  assert.ok(await hasText(v, "MINE"), "입력(MINE)이 볼트 어디에도 없음(bad 가 남아 저장을 계속 거부)");
  assert.equal(closed, true, "재읽기·저장 3회 뒤에도 flushAll 이 false(영구 보류)");
});

test("R43: 큰 기준본(20MB 초과)을 바깥에서 작게 줄여도 메모리 3방향 병합(mergeText)을 하지 않는다", async () => {
  const { SYNC_MAX_FILE } = await import(web("sync.js"));
  const saved = "0123456789abcdef\n".repeat(Math.ceil((SYNC_MAX_FILE + 1) / 17));
  const v = await noteVault({ "x.md": saved });
  const S = freshS(v);
  S.index.setFiles(await v.list());
  S.ws.tabs = [{ path: "x.md" }]; S.ws.active = 0;
  S.docs.set("x.md", { text: saved, saved, dirty: false });
  let merges = 0;
  const spy = () => { merges++; return null; };
  const T = fakeTimers();
  const e = load(SAVE_SRC() + fn("reloadDoc"), "onDocChange, reloadDoc", S, { ...T, mergeText: spy });
  e.onDocChange("x.md", "MINE\n" + saved);
  await v.writeText("x.md", "SMALL!!"); // 바깥에서 7바이트로 줄임
  await e.reloadDoc("x.md");
  assert.equal(merges, 0, "큰 기준본·편집본을 메모리에서 병합함(" + merges + "회)");
});

test("R44: 감시가 CP949 본문을 읽은 뒤 원본 바이트를 다시 읽기 전에 진행 중 자동 저장이 끝나도 CP949 원본 바이트가 볼트 어딘가에 그대로 남는다", async () => {
  const v = await noteVault({ "x.md": "base" });
  const S = freshS(v);
  const list = await v.list();
  S.index.setFiles(list);
  for (const f of list) if (f.kind === "file") S.index.setNote(f.path, await v.readText(f.path));
  S.ws.tabs = [{ path: "x.md" }]; S.ws.active = 0;
  S.docs.set("x.md", { text: "base", saved: "base", dirty: false });
  const T = fakeTimers();
  const save = load(SAVE_SRC() + fn("reloadDoc"), "onDocChange, writeDoc, flushAll, reloadDoc", S, T);
  save.onDocChange("x.md", "base TYPED");
  const e = load(WATCH_SRC(), "refreshWatched", S, { ...save, ...T, ORDER_PATH: ".odyssey/order.json", TYPES_PATH: ".odyssey/types.json", forgetTypes() {}, loadOrder: async () => {}, followExternal: () => ({ changed: false }) });
  const g = gate(), seen = gate(), realWrite = v.writeText.bind(v), realRead = v.read.bind(v);
  v.writeText = async (p, t) => { if (p === "x.md" && t.includes("TYPED")) { seen.open(); await g.p; } return realWrite(p, t); };
  const saving = T.fire();
  await seen.p;
  await v.write("x.md", CP949);
  v.read = async (p) => { const b = await realRead(p); if (p === "x.md" && same(b, CP949)) { v.read = realRead; g.open(); await saving; } return b; }; // CP949 를 읽은 직후(읽기가 한 번이어도 두 번이어도) 저장이 끝남
  await e.refreshWatched(["x.md"]);
  await save.flushAll();
  assert.ok(await hasBytes(v, CP949), "CP949 원본 바이트가 볼트 어디에도 없음(seen.bytes 가 빠져 U+FFFD 사본만 남음)");
});

test("R47: 설치형 묶음 감시(readTexts)에서도 CP949 본문을 읽은 뒤 원본 바이트를 다시 읽기 전에 진행 중 자동 저장이 끝나도 CP949 원본 바이트가 볼트 어딘가에 그대로 남는다", async () => {
  const v = await noteVault({ "x.md": "base", "y.md": "other" });
  v.readTexts = (paths) => Promise.all(paths.map((p) => v.readText(p))); // 설치형 묶음 읽기
  const S = freshS(v);
  S.index.setFiles(await v.list());
  S.index.setNote("x.md", "base"); // y.md 는 색인에 없어 변경으로 잡힌다
  S.ws.tabs = [{ path: "x.md" }]; S.ws.active = 0;
  S.docs.set("x.md", { text: "base", saved: "base", dirty: false });
  const T = fakeTimers();
  const save = load(SAVE_SRC() + fn("reloadDoc"), "onDocChange, writeDoc, flushAll, reloadDoc", S, T);
  save.onDocChange("x.md", "base TYPED");
  const e = load(WATCH_SRC(), "refreshWatched", S, { ...save, ...T, ORDER_PATH: ".odyssey/order.json", TYPES_PATH: ".odyssey/types.json", forgetTypes() {}, loadOrder: async () => {}, followExternal: () => ({ changed: false }) });
  const g = gate(), seen = gate(), realWrite = v.writeText.bind(v), realRead = v.read.bind(v);
  v.writeText = async (p, t) => { if (p === "x.md" && t.includes("TYPED")) { seen.open(); await g.p; } return realWrite(p, t); };
  const saving = T.fire();
  await seen.p;
  await v.write("x.md", CP949);
  v.read = async (p) => { const b = await realRead(p); if (p === "x.md" && same(b, CP949)) { v.read = realRead; g.open(); await saving; } return b; }; // CP949 를 읽은 직후 저장이 끝남
  await e.refreshWatched(["x.md", "y.md"]);
  await save.flushAll();
  assert.ok(await hasBytes(v, CP949), "CP949 원본 바이트가 볼트 어디에도 없음(묶음 읽기 결과를 버리고 다시 읽어 편집본만 기록)");
});

test("R48: 설치형 묶음 감시에서 나머지 묶음 읽기를 기다리는 사이 열린 노트의 진행 중 저장이 끝나도 열린 노트의 바깥 UTF-8 변경이 볼트 어딘가에 남는다", async () => {
  const v = await noteVault({ "x.md": "base", "y.md": "other" });
  const S = freshS(v);
  S.index.setFiles(await v.list());
  S.index.setNote("x.md", "base"); // y.md 는 색인에 없어 변경으로 잡힌다
  S.ws.tabs = [{ path: "x.md" }]; S.ws.active = 0;
  S.docs.set("x.md", { text: "base", saved: "base", dirty: false });
  const T = fakeTimers();
  const save = load(SAVE_SRC() + fn("reloadDoc"), "onDocChange, writeDoc, flushAll, reloadDoc", S, T);
  save.onDocChange("x.md", "base TYPED");
  const e = load(WATCH_SRC(), "refreshWatched", S, { ...save, ...T, ORDER_PATH: ".odyssey/order.json", TYPES_PATH: ".odyssey/types.json", forgetTypes() {}, loadOrder: async () => {}, followExternal: () => ({ changed: false }) });
  const g = gate(), seen = gate(), realWrite = v.writeText.bind(v);
  v.writeText = async (p, t) => { if (p === "x.md" && t.includes("TYPED")) { seen.open(); await g.p; } return realWrite(p, t); };
  const saving = T.fire();
  await seen.p;
  await v.writeText("x.md", "OUTER"); // 바깥에서 UTF-8 로 수정
  v.readTexts = async (paths) => { g.open(); await saving; return Promise.all(paths.map((p) => v.readText(p))); }; // 묶음 읽기를 기다리는 사이 저장이 끝남
  await e.refreshWatched(["x.md", "y.md"]);
  await save.flushAll();
  assert.ok(await hasText(v, "OUTER"), "바깥 변경(OUTER)이 볼트 어디에도 없음(열린 노트를 묶음 읽기 뒤에 읽어 저장에 덮인 판을 봄)");
});

test("R46: 동기화 중 스냅샷 복원을 하면 보류가 풀린 뒤 몇 번의 저장 안에 디스크가 복원한 내용이 된다", async () => {
  const v = await noteVault({ "x.md": "CURRENT" });
  const S = freshS(v);
  S.index.setFiles(await v.list());
  S.ws.tabs = [{ path: "x.md" }]; S.ws.active = 0;
  S.docs.set("x.md", { text: "CURRENT", saved: "CURRENT", dirty: false });
  S.syncing = { vault: v, done: Promise.resolve() };
  const T = fakeTimers();
  const e = load(SAVE_SRC() + fn("loadDoc") + fn("restoreText"), "restoreText, flushAll", S, { ...T, dialog: async () => true, h: (tag, attrs) => attrs, reloadDoc: async () => {} });
  const unhold = S.v.hold("sync"); // 동기화가 받기·지우기를 쓰는 중
  await e.restoreText("x.md", "RESTORE_SELECTED", "스냅샷");
  S.syncing = null; unhold(); // 동기화 끝, 보류 풀림
  for (let i = 0; i < 3; i++) { await T.fire(); await e.flushAll(); }
  const d = S.docs.get("x.md");
  assert.equal(await v.readText("x.md"), "RESTORE_SELECTED", `디스크가 복원본이 아님(dirty=${d?.dirty}, saved=${d?.saved}, 알림=${JSON.stringify(e.toasts)})`);
});

// ---------- R49·R50. 구조 정리 1단계(설계 struct-design.md) 재현: 지금 main 에서는 실패해야 하는 시험 ----------
/** 동기화가 쓰는 앱 조각(startSync·syncNow 와 kv 키 함수)을 한 범위에 묶어 돌린다. kv 는 쓴 키만 모은다 */
async function appForKeys(armFirst) {
  const drive = new FakeServer();
  const { header, keys } = await C.createVaultHeader("합성 볼트 암호", { name: "scrypt", N: 16, r: 1, p: 1 });
  const conf = { server: "http://sync.test", deviceKey: "key-이전", deviceName: "이전", auto: true }; // 시작 동기화를 검사한다. 주기 타이머는 아래 대역으로 막는다.
  await drive.api("이전").initVaultHeader(header);
  const A = new MemoryVault("옛 볼트");
  await A.writeText("노트.md", "# 제목\n본문\n");
  const S = freshS(A); S.meta = { id: "OLD" };
  const g = gate(), seen = gate(), writes = [];
  const gateState = { armed: !!armFirst };
  const fetchImpl = async (u, init) => { if (gateState.armed) { gateState.armed = false; seen.open(); await g.p; } return drive.fetch(u, init); }; // 다음 서버 요청에서 멈춘다
  const store = new Map();
  const T = fakeTimers();
  const src = SAVE_SRC() + fn("reloadDoc") + cut("const tauriInvoke =", "async function restoreSync") + fn("startSync") + fn("pullHook") + fn("syncNow");
  const e = load(src, "startSync, syncNow, flushAll, dropSyncState", S, {
    ...T, ...SYNC_X, setInterval: () => 0, SyncClient, SyncApi: function () { return drive.api("이전", fetchImpl); },
    kvGet: async (st, k) => store.get(st + "/" + k) ?? null, kvSet: async (st, k, v) => { writes.push(k); store.set(st + "/" + k, v); }, kvDel: async (st, k) => { if (gateState.failDel) throw new Error("kv 지우기 실패"); writes.push("del " + k); store.delete(st + "/" + k); },
    toast() {}, refreshFiles: async () => {}, h: (tag, attrs) => attrs, icon() {}, confirmDanger: async () => true, showSide() {},
  });
  // openVault 의 실제 전환 문장들(app.js: S.vault = vault; S.meta = meta; … )
  const sw = load("function sw(vault, meta){" + cut("S.vault = vault; S.meta = meta;", "if (fresh) await vault.writeText") + "}", "sw", S, {
    VaultIndex, forgetTypes() {}, forgetCovers() {}, forgetEmbeds() {}, liveIndex: { cancel() {} }, forgetDbRows() {}, HTML_SCRIPTS: { clear() {} }, TS: {}, emptySel: () => ({}),
  });
  return { store, drive, keys, conf, S, e, sw, g, seen, writes, gateState, fetchImpl, leaked: () => writes.filter((k) => k.replace(/^del /, "").startsWith("NEW")) };
}

test("R49: 일반 동기화를 멈춘 채 볼트를 바꾸고 동기화가 끝나도 새 볼트 kv 키(NEW:*)에 옛 볼트의 동기화 상태·기준본이 쓰이지 않는다", async () => {
  const t = await appForKeys(true);
  await t.e.startSync(t.conf, t.keys); // 첫 동기화가 첫 서버 요청에서 멈춘다
  const running = t.S.syncing;
  assert.ok(running, "시험 장치: 동기화가 시작되지 않음");
  await t.seen.p;
  t.sw.sw(new MemoryVault("새 볼트"), { id: "NEW" }); // 동기화 중 볼트 전환(S.meta.id → NEW)
  t.g.open(); await running.done;
  assert.ok(t.writes.length, "시험 장치: 동기화가 kv 에 아무것도 쓰지 않음");
  assert.deepEqual(t.leaked(), [], "새 볼트 키에 옛 볼트의 동기화 상태·기준본을 씀(startSync 의 baseKey·saveState 가 쓸 때의 S.meta.id 를 읽음)");
});

test("R50: writeNote(블록·DB 칸 고치기 길)는 읽기 전용(bad, CP949)·바깥 판 보류(d.hold) 상태의 열린 노트 디스크를 덮지 않고 입력은 잃지 않는다(saveDoc 과 같게)", async () => {
  const problems = [];
  const setup = async (v) => {
    const S = freshS(v);
    S.index.setFiles(await v.list());
    const T = fakeTimers();
    const e = load(fn("loadDoc") + SAVE_SRC() + fn("reloadDoc") + fn("writeNote"), "loadDoc, onDocChange, writeDoc, saveDoc, flushAll, reloadDoc, writeNote", S, { ...T, refreshFiles: async () => {}, dialog: async () => false });
    return { S, e };
  };
  const kept = (S, v, p, needle) => (S.docs.get(p)?.dirty && S.docs.get(p).text.includes(needle)) || hasText(v, needle);
  { // 읽기 전용(bad)
    const v = new MemoryVault("t"); await v.write("cp.md", CP949);
    const { S, e } = await setup(v);
    const d = await e.loadDoc("cp.md");
    assert.equal(d.bad, true, "시험 장치: bad 가 아님");
    await e.writeNote("cp.md", "AGENT-TEXT").catch(() => {}); // 읽기 전용(bad) 노트에는 쓰지 않는다 — 오류든 조용한 거절이든 원본 바이트가 그대로여야 한다
    if (!same(await v.read("cp.md"), CP949)) problems.push("bad: CP949 원본 바이트가 writeNote 에 덮임");
    const w = await setup(v); // 문서가 닫혀 있어도(캐시 없음) 같다
    await w.e.writeNote("cp.md", "AGENT-TEXT").catch(() => {});
    if (!same(await v.read("cp.md"), CP949)) problems.push("bad(닫힘): CP949 원본 바이트가 덮임");
  }
  { // 바깥 판 보류: 겹치는 바깥 수정 + 사본 만들기 실패 → d.hold 가 남는다(reloadDoc 이 만드는 실제 상태)
    const v = await noteVault({ "n.md": "줄1\n줄2\n줄3\n" });
    const { S, e } = await setup(v);
    S.docs.set("n.md", { text: "줄1\nMINE\n줄3\n", saved: "줄1\n줄2\n줄3\n", dirty: true });
    await v.writeText("n.md", "줄1\nTHEIRS\n줄3\n");
    const real = v.exists.bind(v); let broken = true;
    v.exists = async (p) => { if (p !== "n.md" && broken) throw new Error("일시 오류"); return real(p); };
    await e.reloadDoc("n.md");
    assert.ok(S.docs.get("n.md").hold, "시험 장치: 바깥 판 보류(d.hold)가 만들어지지 않음 " + JSON.stringify(e.toasts ?? []));
    await e.writeNote("n.md", "줄1\nAGENT-TEXT\n줄3\n").catch((err) => problems.push("outer: writeNote 예외 " + err.message));
    if ((await v.readText("n.md")) !== "줄1\nTHEIRS\n줄3\n") problems.push("outer: 보류 중인 바깥 판이 writeNote 에 덮임");
    if (!(await kept(S, v, "n.md", "AGENT-TEXT"))) problems.push("outer: writeNote 입력(AGENT-TEXT)이 메모리·볼트 어디에도 없음");
  }
  assert.deepEqual(problems, []);
});

// ---------- R51~R53. Codex 1차 검토(struct-review.out) 높음 3건 ----------
const trashEnv = () => ({ TS: { undo: [] }, topLevel: (x) => x, isFolderPath: () => false, confirmDanger: async () => true, cloneOrder: (x) => x, subFolderOf: () => null, dropHidden: () => ({ dropped: [], list: [] }),
  pushUndo: (u, x) => [...u, x], dropFromOrder: (x) => x, orderText: JSON.stringify, saveOrder: async () => {}, saveSettings: async () => {}, remapPaths: (x) => x, NEW_TAB: "::new", refreshFiles: async () => {} });

test("R51: trashPaths — 휴지통 이동을 기다리는 사이 친 입력은 문서와 함께 버리지 않고 볼트에 남긴다", async () => {
  const v = await noteVault({ "n.md": "BASE\n" });
  const S = freshS(v); S.order = {};
  S.index.setFiles(await v.list());
  S.ws.tabs = [{ path: "n.md" }]; S.ws.active = 0;
  S.docs.set("n.md", { text: "BASE\n", saved: "BASE\n", dirty: false });
  const g = gate(), hit = gate(), trash = v.trash.bind(v);
  v.trash = async (p) => { hit.open(); await g.p; return trash(p); };
  const e = load(SAVE_SRC() + fn("trashPaths"), "onDocChange, trashPaths, flushAll", S, { ...fakeTimers(), ...trashEnv() });
  const work = e.trashPaths(["n.md"]);
  await hit.p;
  e.onDocChange("n.md", "USER-TYPED\n"); // 이동을 기다리는 사이 입력
  g.open(); await work;
  await e.flushAll();
  assert.ok((S.docs.get("n.md")?.dirty && S.docs.get("n.md").text.includes("USER-TYPED")) || (await hasText(v, "USER-TYPED")), `입력 USER-TYPED 가 문서·볼트 어디에도 없음 ${JSON.stringify(e.toasts)}`);
});

test("R53: writeNote 저장 뒤 캐시 정리가 바깥 판을 지키는 보류(d.hold)가 있는 문서를 지우지 않는다", async () => {
  const v = await noteVault({ "n.md": "BASE\n" });
  const S = freshS(v);
  S.index.setFiles(await v.list());
  const g = gate(), hit = gate(), put = v.writeText.bind(v);
  v.writeText = async (p, s) => { if (p === "n.md" && s === "AGENT\n") { hit.open(); await g.p; } return put(p, s); }; // writeNote 저장이 쓰기에서 멈춤
  const e = load(fn("loadDoc") + SAVE_SRC() + fn("reloadDoc") + fn("writeNote") + fn("readChanged"), "writeNote, readChanged, flushAll", S, { ...fakeTimers(), refreshFiles: async () => {}, dialog: async () => false });
  const work = e.writeNote("n.md", "AGENT\n");
  await hit.p;
  const cp = new Uint8Array([176, 161, 179, 170]); // 저장 중 바깥에서 CP949 판이 기록됨
  await v.write("n.md", cp);
  const queued = gate(), reload = S.v.reload;
  S.v.reload = (...a) => { const r = reload(...a); queued.open(); return r; };
  const watch = e.readChanged([{ path: "n.md", kind: "file", mtime: 9 }], new Map([["n.md", 0]]));
  await queued.p; // 감시가 바깥 판 바이트를 확보하고 다시 읽기를 예약
  g.open(); await Promise.all([work, watch]);
  await e.flushAll();
  let kept = false;
  for (const f of await v.list()) if (f.kind === "file" && same(await v.read(f.path), cp)) kept = true;
  assert.ok(kept, "감시가 확보했던 바깥 CP949 판이 볼트 어디에도 없음");
});

// ---------- R54. 비 UTF-8 노트의 깨진 글(U+FFFD)이 동기화 길로 사본에 새는 길(ALL=1 시드 168 원인, 688·1452 는 하네스 쪽) ----------
const hasFFFD = async (v) => { for (const f of await v.list()) if (f.kind === "file" && Buffer.from(await v.read(f.path)).includes(Buffer.from([0xef, 0xbf, 0xbd]))) return f.path; return null; };

test("R54c: 동기화 — 비 UTF-8 로컬 판은 늦은 원격 우선·원본 바이트 휴지통 보존(U+FFFD 없음)", async () => {
  const drive = new FakeServer();
  const api = (name) => drive.api(name);
  const { header, keys } = await C.createVaultHeader("합성 볼트 암호", { name: "scrypt", N: 16, r: 1, p: 1 });
  await api("A기기").initVaultHeader(header);
  const bases = () => { const m = new Map(); return { get: async (id) => m.get(id) || null, put: async (id, b) => { m.set(id, b); }, del: async (id) => { m.delete(id); } }; };
  const A = new MemoryVault("A"), B = new MemoryVault("B");
  const ca = new SyncClient({ vault: A, api: api("A기기"), keys, deviceName: "A기기", baseStore: bases() });
  const cb = new SyncClient({ vault: B, api: api("B기기"), keys, deviceName: "B기기", baseStore: bases() });
  const BASE = "# 제목\n\n첫 문단\n둘째 문단\n셋째 문단\n";
  await A.writeText("n.md", BASE);
  await ca.sync(); await cb.sync();
  await B.writeText("n.md", BASE.replace("셋째 문단", "셋째 문단 B-EDIT"), { mtime: 300 });
  await cb.sync();
  await A.write("n.md", CP949, { mtime: 200 }); // A 는 바깥에서 CP949 로 바뀜
  await ca.sync();
  assert.equal(await hasFFFD(A), null, "A 에 깨진 글(U+FFFD)이 생김");
  assert.ok(await hasText(A, "B-EDIT"), "B 판이 A 에 안 옴");
  let kept = false;
  for (const f of await A.list()) if (f.kind === "file" && same(await A.read(f.path), CP949)) kept = true;
  assert.ok(kept, "A 의 CP949 원본 바이트가 볼트 어디에도 없음");
});

// ---------- R55~. 남은 드문 결함(fix-rare 지시서, 기준 c792170) ----------
test("R55: M1(보류) — 앱 저장소의 동기화 상태를 통째로 잃으면 지운 파일이 서버 판으로 되살아나고, 서버 파일은 지우지 않는다(상태 사본 방식은 서버 삭제 위험이라 안 씀)", async () => {
  const t = await appForKeys(false);
  const A = t.S.vault;
  await A.writeText("지울.md", "# 지울 노트\n");
  await t.e.startSync(t.conf, t.keys); await t.S.syncing.done; // 처음 동기화: 노트.md·지울.md 올림
  await A.remove("지울.md"); // 이 기기에서 지움(아직 동기화 전)
  t.store.clear(); // 앱 저장소(IndexedDB) 상태·기준본을 통째로 잃음
  t.S.sync = null; t.S.syncing = null;
  await t.e.startSync(t.conf, t.keys); await t.S.syncing?.done;
  assert.deepEqual((await A.list()).filter((f) => f.kind === "file" && f.path.endsWith(".md")).map((f) => f.path).sort(), ["노트.md", "지울.md"], "지운 파일이 되살아나지 않음(또는 서버에서 지워짐)");
  assert.equal((await A.list()).some((f) => f.path.startsWith(".odyssey/local/sync-")), false, "상태 사본 파일을 만듦");
});

test("R55b: 동기화 상태를 지운 뒤(세대 번호) 진행 중이던 동기화가 늦게 끝나도 지운 상태를 다시 저장하지 않는다", async () => {
  const t = await appForKeys(true);
  await t.e.startSync(t.conf, t.keys); // 첫 동기화가 첫 서버 요청에서 멈춘다
  const running = t.S.syncing;
  await t.seen.p;
  await t.e.dropSyncState(t.S.v, ["state"]); // 설정 지우기
  t.g.open(); await running.done;
  assert.deepEqual([...t.store.keys()].filter((k) => /:state$/.test(k)), [], "지운 뒤에 끝난 동기화가 상태를 다시 만듦");
});

test("R55c: 설정 지우기(kv 지우기)가 실패하면 세대 번호를 되돌려, 진행 중이던 동기화의 이후 상태 저장이 막히지 않는다", async () => {
  const t = await appForKeys(true);
  await t.e.startSync(t.conf, t.keys);
  const running = t.S.syncing;
  await t.seen.p;
  t.gateState.failDel = true;
  await assert.rejects(t.e.dropSyncState(t.S.v, ["state"]), /kv 지우기 실패/);
  t.gateState.failDel = false;
  t.g.open(); await running.done;
  assert.ok([...t.store.keys()].some((k) => /:state$/.test(k)), "지우기가 실패했는데 세대 번호가 올라가 상태 저장이 막힘");
});

/** 동기화 설정 폼(renderSync·forgetButton)을 가짜 DOM(h)으로 그려 단추 처리기를 직접 부른다. 기다리는 일(등록·암호 풀기·확인 창)은 gate 로 멈추고 그 사이 볼트를 바꾼다 */
async function syncForm({ conf, syncing } = {}) {
  const S = freshS(new MemoryVault("옛 볼트")); S.meta = { id: "OLD" };
  const store = new Map(), writes = [], startCalls = [], g = gate(), seen = gate();
  if (conf) store.set("sync/OLD:conf", conf);
  const el = (tag, attrs, ...kids) => { const n = { tag, attrs: attrs || {}, kids: kids.flat().filter(Boolean), listeners: {}, classList: { remove() {}, add() {} }, style: {}, value: attrs?.value ?? "", checked: attrs?.checked,
    append(...k) { n.kids.push(...k.flat().filter(Boolean)); }, replaceChildren(...k) { n.kids = k.flat().filter(Boolean); }, addEventListener(ev, f) { n.listeners[ev] = f; } }; return n; };
  const find = (n, label) => (n && typeof n === "object" ? (n.kids.includes(label) ? n : n.kids.map((k) => find(k, label)).find(Boolean)) : null);
  const stall = async (v) => { seen.open(); await g.p; return v; };
  const header = { v: 1 };
  class Api { constructor() {} static async pair() { return stall({ device_key: "k", device_id: "d", name: "n" }); } async getVaultHeader() { return header; } }
  const src = cut("// ---------- 동기화 ----------", "const syncReady") + cut("const syncReady", "async function restoreSync") + fn("syncRulesBlock") + cut("const FILTER_LABELS", "async function renderSync") + fn("renderSync") + fn("forgetButton");
  const e = load(src, "renderSync, forgetButton", S, {
    ...SYNC_X, designerSyncOn: () => false, SyncApi: Api, h: el, icon: () => null, paneHead: (t, b) => el("div", {}, t, b), sideEl: el("div"), location: { origin: "http://x" }, guessDeviceName: () => "pc",
    kvGet: async (st, k) => store.get(st + "/" + k) ?? null, kvSet: async (st, k, v) => { writes.push(st + "/" + k); store.set(st + "/" + k, v); }, kvDel: async (st, k) => { writes.push("del " + st + "/" + k); store.delete(st + "/" + k); },
    startSync: async () => { startCalls.push(S.meta.id); }, openVaultHeader: (pw) => stall({ k: pw }), createVaultHeader: async () => ({}), confirmDanger: () => stall(true), toast() {}, showSide() {}, updateStatus() {},
  });
  const sw = load("function sw(vault, meta){" + cut("S.vault = vault; S.meta = meta;", "if (fresh) await vault.writeText") + "}", "sw", S, {
    VaultIndex, forgetTypes() {}, forgetCovers() {}, forgetEmbeds() {}, liveIndex: { cancel() {} }, forgetDbRows() {}, HTML_SCRIPTS: { clear() {} }, TS: {}, emptySel: () => ({}),
  });
  const side = e.__side ?? null;
  return { S, e, sw, g, seen, writes, startCalls, store, el, find, switchVault: () => sw.sw(new MemoryVault("새 볼트"), { id: "NEW" }), leaked: () => writes.filter((k) => k.includes("NEW")) };
}

test("R56: 동기화 설정 폼 — 기기 등록(서버 응답을 기다리는 사이) 볼트를 바꿔도 새 볼트 kv 키에 설정을 쓰지 않고 누른 볼트에 쓴다", async () => {
  const t = await syncForm();
  await t.e.renderSync();
  const side = t.S.__env.sideEl;
  const btn = t.find(side, "기기 등록");
  assert.ok(btn, "시험 장치: 기기 등록 단추를 못 찾음");
  const clicking = btn.attrs.on.click();
  await t.seen.p;
  t.switchVault();
  t.g.open(); await clicking;
  assert.deepEqual(t.leaked(), [], "새 볼트 키에 옛 볼트에서 등록한 기기 설정을 씀(처리기가 쓸 때의 S.meta.id 를 읽음)");
  assert.ok(t.writes.includes("sync/OLD:conf"), "누른(옛) 볼트 키에 설정이 안 써짐");
});

test("R56b: 동기화 설정 폼 — 볼트 암호를 푸는(느린) 사이 볼트를 바꿔도 새 볼트에 기억한 키를 쓰거나 동기화를 시작하지 않는다", async () => {
  const t = await syncForm({ conf: { server: "http://x", deviceKey: "k", deviceId: "d", deviceName: "n", auto: true } });
  await t.e.renderSync();
  const side = t.S.__env.sideEl;
  const go = t.find(side, "볼트 열기");
  assert.ok(go, "시험 장치: 볼트 열기 단추를 못 찾음");
  const pwInput = t.find(side, undefined);
  const inputs = []; (function walk(n) { if (n && typeof n === "object") { if (n.tag === "input") inputs.push(n); n.kids.forEach(walk); } })(side);
  inputs.find((i) => i.attrs.type === "password").value = "비밀번호";
  const clicking = go.listeners.click();
  await t.seen.p;
  t.switchVault();
  t.g.open(); await clicking;
  assert.deepEqual(t.leaked(), [], "새 볼트 키에 옛 볼트 키를 기억시킴");
  assert.deepEqual(t.startCalls, [], "새 볼트에서 옛 볼트의 동기화를 시작함");
});

test("R56c: 동기화 설정 지우기 — 확인 창을 기다리는 사이 볼트를 바꿔도 새 볼트 kv 키·동기화 클라이언트를 건드리지 않는다", async () => {
  const t = await syncForm({ conf: { server: "http://x", deviceKey: "k", deviceId: "d", deviceName: "n", auto: true } });
  const btn = t.e.forgetButton();
  const clicking = btn.attrs.on.click();
  await t.seen.p;
  t.switchVault();
  t.S.sync = "새 볼트 동기화"; t.S.keys = "새 볼트 키";
  t.g.open(); await clicking;
  assert.deepEqual(t.leaked(), [], "새 볼트 키를 지움");
  assert.equal(t.S.sync, "새 볼트 동기화", "새 볼트의 동기화 클라이언트를 끔");
  assert.ok(t.writes.includes("del sync/OLD:conf"), "누른(옛) 볼트의 설정이 안 지워짐");
});


// ---------- H5. 대량 삭제 멈춤 표시(R0739 4c 2회차) ----------
test("H5: 멈춤 표시(massStop·massToasted)는 맞춤이 성공하면 거두고, 그 뒤 두 번째 멈춤도 다시 알린다", async () => {
  const S = freshS(new MemoryVault("A"));
  const MDE = class extends Error { constructor(m) { super(m); this.massDelete = true; } };
  let mode = "stop";
  const empty = { pulled: [], merged: [], removed: [], conflicts: [], undecryptable: [], skipped: [], pushed: [], deletedRemote: [] };
  const client = { area: "note", auto: true, sync: async () => { if (mode === "stop") throw new MDE("볼트의 노트가 사라졌어요"); return empty; }, logError() {} };
  S.sync = client;
  const e = load(fn("syncNow") + fn("pullHook") + fn("reloadDoc"), "syncNow", S, { SyncError: class extends Error {}, MassDeleteError: MDE, WrongPasswordError: class extends Error {}, flushAll: async () => {}, refreshFiles: async () => {}, clearInterval() {} });
  await e.syncNow(true);
  assert.equal(client.massStop, true);
  assert.equal(client.massToasted, true);
  const n1 = e.toasts.length;
  await e.syncNow(true);
  assert.equal(e.toasts.length, n1, "같은 멈춤은 한 번만 알린다");
  mode = "ok";
  await e.syncNow(true);
  assert.equal(client.massStop, false, "맞춤이 성공하면 멈춤 표시를 거둔다(단추도 같이 사라진다)");
  assert.equal(client.massToasted, false);
  mode = "stop";
  await e.syncNow(true);
  assert.equal(client.massStop, true);
  assert.equal(e.toasts.length, n1 + 1, "두 번째 멈춤도 다시 알린다");
});

await run();
