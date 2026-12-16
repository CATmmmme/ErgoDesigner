// 한 곳에서 찾기 노트 몫(R0726 3단계): `__ergoSearch` 대기열·VaultIndex.search 결과를 껍데기가 받을 줄로 바꾸기·답 보내기(볼트 없음·오류 포함)
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const { whenOf, snippetOf, noteHits, installErgoSearch, answerErgoSearch, DEFAULT_LIMIT } = await import(web("ui/ergosearch.js"));
const { VaultIndex } = await import(web("vaultindex.js"));

/** 지어낸 작은 볼트: 노트 넷(하나는 이름에만 낱말, 하나는 캔버스 파일, 꾸미는 홈 노트) */
function vault() {
  const ix = new VaultIndex();
  const notes = {
    "설계/축.md": "# 축 설계\n축 지름은 25 mm 로 시작한다.\n베어링 수명은 따로 계산한다.\n",
    "회의/주간.md": "주간 회의\n베어링 납기 지연 논의\n",
    "베어링.md": "목록만 있는 노트\n",
    "메모.md": "오늘 할 일: 도면 확인\n",
    ".odyssey/home.md": "베어링 홈 꾸미기 — 앱은 색인에 안 넣지만 혹시 들어 있어도 안 나와야 한다\n",
  };
  ix.setFiles([...Object.keys(notes).map((path, i) => ({ path, kind: "file", mtime: Date.UTC(2026, 11, 1 + i), size: 10 })), { path: "설계", kind: "folder", mtime: 0, size: 0 }]);
  for (const [p, t] of Object.entries(notes)) ix.setNote(p, t);
  return ix;
}

function fakeWin(embedded) {
  const w = { reports: [] };
  if (embedded) w.__ergo = { report: (kind, data) => { w.reports.push([kind, data]); return Promise.resolve(); } };
  return w;
}

test("whenOf: 밀리초·초 모두 날짜로, 모르면 빈 글", () => {
  assert.equal(whenOf(Date.UTC(2026, 11, 8, 12)), "2026-12-08");
  assert.equal(whenOf(Date.UTC(2026, 11, 8, 12) / 1000), "2026-12-08");
  for (const bad of [0, -1, null, undefined, "x", NaN]) assert.equal(whenOf(bad), "", String(bad));
});

test("snippetOf: 낱말 둘레만, 잘린 쪽에 …, 줄바꿈·겹공백은 한 칸", () => {
  const text = "가".repeat(80) + "표적" + "나".repeat(80);
  const s = snippetOf({ text, start: 80, end: 82 });
  assert.ok(s.startsWith("…") && s.endsWith("…") && s.includes("표적"), s);
  assert.equal(snippetOf({ text: "짧은  줄\t끝", start: 0, end: 2 }), "짧은 줄 끝");
  assert.equal(snippetOf(undefined), "");
  assert.equal(snippetOf({ text: 5 }), "");
});

test("noteHits: 낱말 모두·제목 우선·홈 노트 제외, 줄에는 경로·제목·잘라 본 줄·수정일", () => {
  const ix = vault();
  const hits = noteHits(ix, "베어링", 50);
  assert.deepEqual(hits.map((h) => h.path), ["베어링.md", "설계/축.md", "회의/주간.md"]); // 이름에 든 것이 먼저, 홈 노트는 안 나온다
  const axis = hits.find((h) => h.path === "설계/축.md");
  assert.equal(axis.title, "축");
  assert.match(axis.snippet, /베어링 수명/);
  assert.match(axis.when, /^2026-12-\d\d$/);
  assert.deepEqual(noteHits(ix, "베어링 납기", 50).map((h) => h.path), ["회의/주간.md"]);
  assert.deepEqual(noteHits(ix, "path:설계 지름", 50).map((h) => h.path), ["설계/축.md"], "VaultIndex 의 path: 연산도 그대로");
  assert.deepEqual(noteHits(ix, "없는낱말"), []);
  for (const q of ["", "   ", null, undefined]) assert.deepEqual(noteHits(ix, q), [], String(q));
});

test("noteHits: limit 은 0 이하·큰 값·글자로 와도 안전하고 기본값이 있다", () => {
  const ix = vault();
  assert.equal(noteHits(ix, "베어링", 1).length, 1);
  assert.equal(noteHits(ix, "베어링", 0).length, noteHits(ix, "베어링", DEFAULT_LIMIT).length, "0 은 기본값");
  assert.equal(noteHits(ix, "베어링", "2").length, 2);
  assert.equal(noteHits(ix, "베어링", 1e9).length, 3);
  assert.equal(noteHits(ix, "베어링 ".repeat(500), 5).length, 3, "긴 질문은 200자에서 자른다");
});

test("installErgoSearch: 껍데기 안에서만 __ergoSearch 를 세우고, 물으면 search_hits 로 답한다 — 부팅 전(볼트 없음)에도", async () => {
  const w = fakeWin(true);
  const state = { vault: null, index: null, meta: null };
  assert.equal(installErgoSearch(w, state), true);
  await w.__ergoSearch("베어링", 1, 5);
  assert.deepEqual(w.reports[0], ["search_hits", { token: 1, items: [], note: "볼트가 열려 있지 않아요" }]);
  Object.assign(state, { vault: {}, index: vault(), meta: { name: "연구" } }); // 앱은 같은 상태 객체(S)를 고친다
  await w.__ergoSearch("베어링", 2, 5);
  assert.equal(w.reports[1][1].items.length, 3);
  const solo = fakeWin(false);
  assert.equal(installErgoSearch(solo, state), false);
  assert.equal(solo.__ergoSearch, undefined);
});

test("answerErgoSearch: search_hits 로 토큰과 함께 답한다 — 볼트 없음·오류도 답", async () => {
  const w = fakeWin(true);
  await answerErgoSearch(w, { vault: {}, index: vault(), meta: { name: "연구" } }, "베어링", 7, 2);
  const [kind, data] = w.reports[0];
  assert.equal(kind, "search_hits");
  assert.equal(data.token, 7);
  assert.equal(data.vault, "연구");
  assert.equal(data.items.length, 2);
  await answerErgoSearch(w, { vault: null, index: vault(), meta: null }, "베어링", 8, 5);
  assert.deepEqual(w.reports[1][1], { token: 8, items: [], note: "볼트가 열려 있지 않아요" });
  await answerErgoSearch(w, { vault: {}, index: { search() { throw new Error("색인 오류") }, files: new Map() }, meta: {} }, "x", 9, 5);
  assert.deepEqual(w.reports[2][1], { token: 9, items: [], error: "색인 오류" });
  const broken = fakeWin(true);
  broken.__ergo.report = () => Promise.reject(new Error("끊김"));
  await answerErgoSearch(broken, { vault: {}, index: vault(), meta: {} }, "베어링", 1, 5); // 답이 안 가도 던지지 않는다
});

test("앱 연결: app.js 가 S 를 넘겨 __ergoSearch 를 일찍 세운다(소스 확인)", async () => {
  const fs = await import("node:fs");
  const app = fs.readFileSync(new URL("../../web/js/app.js", import.meta.url), "utf8");
  assert.match(app, /installErgoSearch\(window, S\);/);
});

await run();
