// 결함 찾기 2026-11-19 묶음 A(app.js) 재현: 설정 다시 읽기·HTML 내보내기 끼움.
// app.js 의 함수 본문을 글로 잘라 가짜 환경에서 돌린다(high4·loop137 과 같은 방식). 기대값은 손으로 정한 것.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web, srcFn, srcCut } from "./harness.mjs";

globalThis.document ??= { addEventListener() {} }; // fileview.js 가 불러오는 ui.js 가 문서·창 이벤트를 건다
globalThis.window ??= { addEventListener() {} };
const app = readFileSync(new URL(web("app.js")), "utf8").replace(/\r\n/g, "\n");
const { MemoryVault } = await import(web("vaultfs.js"));
const { VaultIndex } = await import(web("vaultindex.js"));
const { FAVORITES_FILE } = await import(web("favorites.js"));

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

await run();
