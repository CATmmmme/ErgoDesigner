// 학술팀 49회 지적 재현(loop49 A.md 1~6번). UI 의존성은 최소 가짜 객체, 소스 변환은 메모리에서만.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";

globalThis.document ??= { addEventListener() {} };
globalThis.window ??= { addEventListener() {} };
const src = (m) => readFileSync(new URL(`../../web/js/${m}`, import.meta.url), "utf8");
const dataModule = (code) => import("data:text/javascript," + encodeURIComponent(code));

// ---------- 2. pdfviewer·fileview: 쪽 번호는 32비트로 감지 않고 범위로 자른다 ----------
test("2: 4294967297 쪽은 마지막 쪽, NaN 은 1쪽", async () => {
  const { pageNumber } = await import(web("pdfviewer.js"));
  assert.deepEqual([11, 4294967297, Infinity, NaN, -3, 2.9, "4"].map((n) => pageNumber(n, 10)), [10, 10, 10, 1, 1, 2, 4]);
  assert.equal(pageNumber(4294967297), 4294967297, "쪽 수를 모르면 안전한 정수까지");
  const F = await import(web("fileview.js"));
  assert.equal(F.addMemo("x", "책.pdf", 4294967297, "a").trim().split("\n").pop(), "- [[책.pdf#page=4294967297]] a");
});

// ---------- 3. graphlayout: 지역 그래프 중심이 노드에 없으면 무관한 노드를 보이지 않는다 ----------
test("3: 지운 노트·링크 없는 첨부가 중심이면 빈 그래프", async () => {
  const L = await import(web("graphlayout.js"));
  const notes = new Map([["unrelated.md", { links: [] }]]), files = ["unrelated.md", "image.png"];
  for (const center of ["deleted.md", "image.png"]) assert.deepEqual(L.buildGraph(notes, files, { center }).nodes, [], center);
  assert.deepEqual(L.buildGraph(notes, files, { center: "unrelated.md" }).nodes.map((n) => n.id), ["unrelated.md"]);
});

// ---------- 4. ui/recovery: 늦게 끝난 비교는 대상이 바뀌었으면 버린다 ----------
const nodes = []; // 같은 data: 모듈은 한 번만 평가되므로 h 는 하나를 공유
function h(tag, a = {}) {
  const e = { tag, ...a, value: a.value || "", dataset: {}, events: {}, append() {}, replaceChildren() {}, insertBefore() {}, addEventListener(k, f) { this.events[k] = f; }, remove() {} };
  nodes.push(e); return e;
}
async function recoveryScreen() {
  const { inspectRecovery, restoreRecovery } = await import(web("recovery.js"));
  const { MemoryVault } = await import(web("vaultfs.js"));
  nodes.length = 0;
  globalThis.T49 = { h, dialog: () => new Promise(() => {}), toast() {}, fmtBytes: String, fmtTime: String, diffLines: () => [], splitLines: (s) => [s], inspectRecovery, discardRecovery() {} };
  const { recoveryUI } = await dataModule("const {h,dialog,toast,fmtBytes,fmtTime,diffLines,splitLines,inspectRecovery,discardRecovery}=globalThis.T49;" + src("ui/recovery.js").replace(/^import .*;\r?\n/gm, ""));
  const stem = "x".repeat(80), A = stem + "A.md", B = stem + "B.md", temp = "." + stem + ".00000000-0000-0000-0000-000000000000.odtmp", v = new MemoryVault();
  for (const p of [A, B, temp]) await v.writeText(p, p === temp ? "recovered" : "original");
  const c = { stem, tempPath: temp, targetPath: null, targetPaths: [A, B], mtime: 1, size: 9 };
  v.recoveryCandidates = async () => [c];
  let release = () => {};
  const stat = v.stat.bind(v);
  const hold = () => { const gate = new Promise((r) => { release = r; }); v.stat = async (p) => { if (p === temp) await gate; return stat(p); }; };
  v.recoverTemp = (cand, snap) => restoreRecovery(v, cand, snap);
  recoveryUI({ vault: v, active: () => true, beforeRestore: async () => {}, afterRestore: async () => {} }).show();
  await new Promise(setImmediate);
  const el = { pick: nodes.find((e) => e.tag === "select"), input: nodes.find((e) => e["aria-label"] === "복구 대상 경로"),
    compare: nodes.find((e) => e.text === "비교"), restore: nodes.find((e) => e.text === "복구") };
  return { v, A, B, el, hold, release: () => release() };
}
test("4: A 비교 중 B 로 바꾸면 A 결과로 복구하지 않는다", async () => {
  const { v, A, B, el, hold, release } = await recoveryScreen();
  el.pick.value = A; el.pick.events.change();
  hold();
  const pending = el.compare.events.click();
  assert.equal(el.pick.disabled, true, "비교 중에는 선택 목록도 잠금");
  el.pick.value = B; el.pick.events.change();
  release(); await pending;
  assert.equal(el.restore.disabled, true, "늦은 결과로 복구 단추를 켜지 않는다");
  await el.restore.events.click();
  assert.equal(await v.readText(A), "original");
  assert.equal(await v.readText(B), "original");
});
test("4: 대상이 그대로면 비교 결과로 복구", async () => {
  const { v, A, B, el } = await recoveryScreen();
  el.pick.value = B; el.pick.events.change();
  await el.compare.events.click();
  assert.equal(el.restore.disabled, false);
  await el.restore.events.click();
  assert.equal(await v.readText(B), "recovered");
  assert.equal(await v.readText(A), "original");
});

// ---------- 6. slashmenu: 페이지 카드 고르기는 커서 뒤 글을 지우지 않는다 ----------
test("6: > [!card-page] foo┃ KEEP 에서 고르면 KEEP 은 카드 아래 줄로", async () => {
  const s = src("blocks/slashmenu.js");
  const m = await dataModule(s.slice(s.indexOf("const PAGE_CARD_Q"), s.indexOf("/** / 도식:")));
  const { pageCardOf } = await import(web("blocks/livescan.js"));
  let text = "> [!card-page] foo KEEP", sel = null;
  const pos = text.indexOf(" KEEP"), line = () => ({ text, from: 0, to: text.length, number: 1 });
  const state = { doc: { lineAt: line }, selection: { main: { head: pos } } };
  const view = { state, dispatch({ changes: c, selection }) { text = text.slice(0, c.from) + c.insert + text.slice(c.to); sel = selection.anchor; } };
  const r = m.slashSource({ suggest: () => [{ label: "Target", apply: "Target" }] })({ state, pos });
  r.options[0].apply(view, null, r.from, pos);
  assert.equal(text, "> [!card-page] [[Target]]\n\nKEEP");
  assert.equal(sel, text.indexOf("KEEP"));
  const lines = text.split("\n");
  assert.deepEqual(pageCardOf(lines, 0, 0), { target: "Target", alias: "" }, "카드는 링크 하나만");
  text = "> [!card-page] foo";
  m.slashSource({ suggest: () => [{ label: "T", apply: "T" }] })({ state, pos: text.length }).options[0].apply(view, null, 15, text.length);
  assert.equal(text, "> [!card-page] [[T]]\n\n", "뒤 글이 없으면 전과 같다");
});

await run();
