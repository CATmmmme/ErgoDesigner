// 높음 4건 재현(설계도 검증 wf_6063412b-bc9, 기준 e475be1): 입력·원본이 사라지는 길 H1~H4.
// 지금 코드에서는 실패해야 하는 시험이다(고치기는 따로). app.js 는 loop137 처럼 실제 함수 본문을 글로 잘라 가짜 S·실제 MemoryVault 로 돌린다.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web, srcFn, srcCut } from "./harness.mjs";
import { attachSession, sessionShims } from "./appsession.mjs";

globalThis.document ??= { addEventListener() {} }; // fileview.js 가 불러오는 ui.js 가 문서·창 이벤트를 건다 — decodeText 만 쓴다
globalThis.window ??= { addEventListener() {} };
const app = readFileSync(new URL(web("app.js")), "utf8").replace(/\r\n/g, "\n");
const { MemoryVault, dec } = await import(web("vaultfs.js"));
const { VaultIndex } = await import(web("vaultindex.js"));
const { singleFlight } = await import(web("singleflight.js"));
const { rewriteLinks, noteName, basename, dirname, extname } = await import(web("links.js"));
const { copyNamed } = await import(web("conflict.js"));
const { mergeText } = await import(web("merge3.js"));
const { decodeText } = await import(web("fileview.js"));

const cut = (from, to) => srcCut(app, from, to);
const fn = (name) => srcFn(app, name);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const SAVE_WAIT = 900; // 입력 저장 디바운스 700ms 보다 길게

/** 잘라 낸 app.js 조각을 가짜 환경에서 돌린다. 모르는 이름을 부르면 어떤 이름인지 알려 주며 실패한다 */
function load(src, ret, S, extra = {}) {
  const toasts = [];
  const base = {
    S, toasts, HTML_SCRIPTS: { move() {}, forget() {}, release() {} }, toast: (m) => toasts.push(m), paneDocSync() {}, paneMarkDirty() {}, updateStatus() {}, renderTabs() {}, renderSide() {}, renderRight() {}, renderFiles() {},
    refreshDbViews() {}, refreshEmbedsOf() {}, afterNoteSaved() {}, addSnapshot: async () => {}, debounce: (f) => f, HOME_PATH: ".odyssey/home.md",
    isSpecial: (p) => !p || p.startsWith("::"), isNote: (p) => extname(p) === "md", isCanvas: (p) => extname(p) === "canvas", basename, dirname, noteName,
    ...sessionShims(S), singleFlight, flushWorkspace: async () => true, indexGen: () => { const vault = S.vault, index = S.index; return () => S.vault === vault && S.index === index; }, flushBeforeLeave: async () => true, showTab: async () => {}, diagramOverlayOpen: () => false, inkOpen: () => false, mergeText, decodeText, phoneUi: () => false, ...extra,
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
  const e = load(src, "movePath", S, { tellMoved() {},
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
  const { BIG_FILE: SYNC_MAX_FILE } = await import(web("conflict.js"));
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
  const { BIG_FILE: SYNC_MAX_FILE } = await import(web("conflict.js"));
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



await run();
