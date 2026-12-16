// HTML 내보내기 용지 색 고르기(사용자 2026-11-21): 흰 종이(기본)·어두운 판, 마지막 값 기억.
// 화면에서 잰 실제 색은 screen.mjs 의 '내보내기 용지' 시험. 여기서는 순수 부분·app.js 함수 본문(가짜 환경).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web, srcFn } from "./harness.mjs";

globalThis.document ??= { addEventListener() {} };
globalThis.window ??= { addEventListener() {} };
const E = await import(web("exportnote.js"));
const app = readFileSync(new URL(web("app.js")), "utf8").replace(/\r\n/g, "\n");
const fn = (name) => srcFn(app, name);
const mem = () => { const m = new Map(); return { getItem: (k) => (m.has(k) ? m.get(k) : null), setItem: (k, v) => m.set(k, String(v)), m }; };

test("용지 기억: 처음엔 흰 종이, 어두운 판을 고르면 기억하고, 흰 종이로 되돌리면 흰 종이", () => {
  const st = mem();
  assert.equal(E.readExportPaper(st), "white");
  E.saveExportPaper(st, "dark");
  assert.equal(st.m.get(E.EXPORT_PAPER_KEY), "dark");
  assert.equal(E.readExportPaper(st), "dark");
  E.saveExportPaper(st, "white");
  assert.equal(E.readExportPaper(st), "white");
  E.saveExportPaper(st, "아무거나");
  assert.equal(E.readExportPaper(st), "white", "모르는 값은 흰 종이");
  assert.equal(E.readExportPaper(null), "white");
  assert.equal(E.readExportPaper({ getItem() { throw new Error("막힘"); } }), "white", "저장소를 못 써도 흰 종이");
  E.saveExportPaper({ setItem() { throw new Error("막힘"); } }, "dark"); // 던지지 않는다
  assert.deepEqual(E.EXPORT_PAPERS.map((p) => p[0]), ["white", "dark"]);
});

test("exportVars: 흰 종이는 읽는 동안만 data-print(인쇄와 같은 값), 어두운 판은 앱 화면 값 — 끝나면 원래대로", () => {
  const seen = [];
  const root = { dataset: {} };
  const getComputedStyle = () => ({ getPropertyValue: (k) => { seen.push([k, root.dataset.print]); return root.dataset.print ? "WHITE" : "DARK"; } });
  const env = { root, getComputedStyle, BLOCKS_EXPORT_VARS: ["--c-red"] };
  const f = new Function("c", `with(c){${fn("exportVars")};return exportVars}`)(env);
  const w = f("white");
  assert.equal(w["--bg"], "WHITE"); assert.equal(w["--c-red"], "WHITE");
  assert.equal(root.dataset.print, undefined, "읽고 나면 data-print 를 푼다");
  assert.ok(seen.length > 0 && seen.every(([, p]) => p === "1"), "흰 종이는 읽는 내내 data-print");
  seen.length = 0;
  const d = f("dark");
  assert.equal(d["--bg"], "DARK"); assert.equal(d["--text"], "DARK");
  assert.ok(seen.length > 0 && seen.every(([, p]) => p === undefined), "어두운 판 읽는 동안 data-print 없음");
  root.dataset.print = "1"; // 이미 인쇄 중이면 그 상태를 건드리지 않는다
  f("dark"); assert.equal(root.dataset.print, "1");
});

test("메뉴·명령: HTML 내보내기는 흰 종이·어두운 판 둘, 고른 값을 내보내기에 넘기고 기억한다", () => {
  assert.equal((app.match(/EXPORT_PAPERS\.map/g) || []).length, 2, "더 보기 메뉴 + 명령 팔레트");
  assert.match(fn("exportHtml"), /withAppDefaults\(\(\) => exportVars\(paper\)\)/, "화면의 대표색·테마를 굽지 않는다(R0660 W2·R0662)");
  assert.match(fn("exportHtml"), /saveExportPaper\(localStorage, paper\)/);
  assert.match(app, /checked: readExportPaper\(localStorage\) === k, run: \(\) => exportHtmlWaiting\(path, k\)/);
  assert.match(fn("exportHtml"), /paper = "white"/, "기본은 흰 종이");
});

test("흰 종이 값은 한 곳: 내보내기 코드에 색 값이 따로 없고 인쇄의 :root[data-print] 가 원본", () => {
  const src = readFileSync(new URL(web("exportnote.js")), "utf8");
  assert.doesNotMatch(src, /#[0-9a-fA-F]{6}\b|rgba?\(|\bhsl\(/, "exportnote.js 에 색 값 없음");
  assert.match(fn("printNote"), /root\.dataset\.print = "1"/);
  assert.match(fn("exportVars"), /root\.dataset\.print = "1"/);
});

await run();
