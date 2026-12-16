// 노트 안 카드·끌어 양옆 배치(사용자 2026-10-24): 열 펜스 읽기·쓰기 왕복, 폭 옵션, 끌어 놓기(옆에·새 열·열 안·꺼내기·지우기),
// 하나 남으면 풀기, 안쪽 펜스 길이, 카드 콜아웃 분석·읽기 화면 HTML, 페이지 카드 노트 고르기 줄.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const C = await import(web("blocks/columns.js"));
const L = await import(web("blocks/livescan.js"));
const S = await import(web("blocks/slashmenu.js"));
const { renderMarkdown } = await import(web("markdown.js"));

const blk = (start) => ({ type: "block", start });
const drop = (text, src, dst) => C.dropBlock(text, src, dst).text;

// ---------- 폭 옵션 ----------
test("폭: 여는 줄 w=30,70 읽기 · 개수가 다르면 같은 폭(null)", () => {
  assert.deepEqual(C.parseWidths("```columns w=30,70"), [30, 70]);
  assert.equal(C.parseWidths("```columns"), null);
  assert.equal(C.widthsFor("```columns w=30,70", 3), null);
  assert.deepEqual(C.widthsFor("````columns w=20,30,50", 3), [20, 30, 50]);
});
test("폭: 5 단위·합 100 으로, 거의 같으면 옵션 없음", () => {
  assert.deepEqual(C.normWidths([300, 700]), [30, 70]);
  assert.deepEqual(C.normWidths([20, 50]), [30, 70]);
  assert.equal(C.normWidths([401, 399]), null);
  assert.equal(C.normWidths([1, 1, 1]), null);
  const w = C.normWidths([10, 10, 80]);
  assert.equal(w.reduce((a, b) => a + b, 0), 100);
});
test("폭: 여는 줄에 쓰기·지우기(다른 글은 그대로)", () => {
  assert.equal(C.setOpenWidths("```columns", [1, 3]), "```columns w=25,75");
  assert.equal(C.setOpenWidths("```columns w=25,75", [1, 1]), "```columns");
  assert.equal(C.setOpenWidths("```columns w=25,75 x", [2, 3]), "```columns w=40,60 x");
});

// ---------- 읽기·쓰기 왕복 ----------
test("열 펜스 읽기 → 쓰기 왕복은 글자 그대로(빈 줄·폭 옵션 포함)", () => {
  const t = "```columns w=40,60\n## 왼쪽\n\n- 하나\n---col---\n\n오른쪽 글\n\n```";
  const lines = t.split("\n");
  const c = C.readColumns(lines, 0, lines.length - 1);
  assert.equal(c.cols.length, 2);
  assert.deepEqual(c.widths, [40, 60]);
  assert.equal(C.writeColumns(c).join("\n"), t);
});
test("안쪽에 ``` 펜스가 있으면 바깥 펜스를 늘린다", () => {
  const out = C.newColumns([["```js", "x", "```"], ["글"]]).join("\n");
  assert.equal(out, "````columns\n```js\nx\n```\n---col---\n글\n````");
});
test("열 안 블록 목록(붙은 목록 항목은 한 덩어리 — 번호가 이어지게)", () => {
  assert.deepEqual(C.colItems(["# 제목", "", "문단", "", "- a", "- b"]).map((x) => [x.start, x.end]), [[0, 0], [2, 2], [4, 5]]);
  assert.deepEqual(C.colItems(["1. a", "   - 안", "2. b", "", "- c"]).map((x) => [x.start, x.end]), [[0, 2], [4, 4]]);
});

// ---------- 끌어 놓기 ----------
test("블록을 다른 블록 오른쪽에 → 새 columns 2열", () => {
  assert.equal(drop("A\n\nB", blk(2), { type: "side", line: 0, side: "right" }), "```columns\nA\n---col---\nB\n```");
});
test("왼쪽에 → 끈 블록이 앞 열", () => {
  assert.equal(drop("A\n\nB", blk(2), { type: "side", line: 0, side: "left" }), "```columns\nB\n---col---\nA\n```");
});
test("안 바꾼 줄은 그대로(앞뒤 글·빈 줄)", () => {
  assert.equal(drop("# T\n\nA\n\nB\n\n끝", blk(4), { type: "side", line: 2, side: "right" }), "# T\n\n```columns\nA\n---col---\nB\n```\n\n끝");
});
test("도식 펜스·수식도 옆에 놓인다(안쪽 펜스면 바깥이 ````)", () => {
  const t = "글\n\n```diagram\n흐름도\n가 --> 나\n```\n\n$$\nx^2\n$$";
  const r = drop(t, blk(7), { type: "side", line: 2, side: "right" });
  assert.equal(r, "글\n\n````columns\n```diagram\n흐름도\n가 --> 나\n```\n---col---\n$$\nx^2\n$$\n````");
  // 읽기 화면도 2열로
  assert.equal((renderMarkdown(r).html.match(/class="column[" ]/g) || []).length, 2);
});
test("카드(콜아웃)도 옆에", () => {
  const t = "> [!card] 제목\n> 본문\n\n> [!card-page] [[노트]]";
  assert.equal(drop(t, blk(3), { type: "side", line: 0, side: "right" }), "```columns\n> [!card] 제목\n> 본문\n---col---\n> [!card-page] [[노트]]\n```");
});
test("3열: 있는 열 묶음 끝에 새 열", () => {
  assert.equal(drop("```columns\nA\n---col---\nB\n```\n\nC", blk(6), { type: "newcol", fence: 0, index: 2 }), "```columns\nA\n---col---\nB\n---col---\nC\n```");
  assert.equal(drop("```columns\nA\n---col---\nB\n```\n\nC", blk(6), { type: "newcol", fence: 0, index: 0 }), "```columns\nC\n---col---\nA\n---col---\nB\n```");
});
test("열 안 다른 자리로(같은 열 아래로)", () => {
  const t = "```columns\nA\n\nB\n---col---\nC\n```";
  assert.equal(drop(t, { type: "col", fence: 0, col: 0, item: 0 }, { type: "incol", fence: 0, col: 0, index: 2 }), "```columns\nB\n\nA\n---col---\nC\n```");
});
test("다른 열로 옮기기", () => {
  const t = "```columns\nA\n\nB\n---col---\nC\n```";
  assert.equal(drop(t, { type: "col", fence: 0, col: 0, item: 1 }, { type: "incol", fence: 0, col: 1, index: 0 }), "```columns\nA\n---col---\nB\n\nC\n```");
});
test("열 밖으로 끌어내면 풀리고, 하나 남으면 펜스도 푼다", () => {
  const t = "```columns\nA\n---col---\nB\n```";
  assert.equal(drop(t, { type: "col", fence: 0, col: 1, item: 0 }, { type: "flow", line: 0, where: "after" }), "A\n\nB");
  assert.equal(drop("앞\n\n" + t, { type: "col", fence: 2, col: 0, item: 0 }, { type: "flow", line: 0, where: "before" }), "A\n\n앞\n\nB");
});
test("3열에서 하나 빼면 2열, 폭은 남은 비율로", () => {
  const t = "```columns w=20,30,50\nA\n---col---\nB\n---col---\nC\n```";
  assert.equal(drop(t, { type: "col", fence: 0, col: 1, item: 0 }, { type: "flow", line: 0, where: "after" }), "```columns w=30,70\nA\n---col---\nC\n```\n\nB");
});
test("열 안 블록 지우기 → 하나 남으면 풀기", () => {
  assert.equal(drop("```columns\nA\n---col---\nB\n```\n\n끝", { type: "col", fence: 0, col: 0, item: 0 }, { type: "delete" }), "B\n\n끝");
});
test("열 묶음 옆·자기 옆에는 놓지 않는다(글 그대로)", () => {
  const t = "```columns\nA\n---col---\nB\n```\n\nC";
  assert.equal(drop(t, blk(6), { type: "side", line: 0, side: "right" }), t);
  assert.equal(drop("A\n\nB", blk(0), { type: "side", line: 0, side: "right" }), "A\n\nB");
  assert.equal(drop(t, blk(0), { type: "incol", fence: 0, col: 0, index: 0 }), t);
});
test("블록 사이 끌기는 전과 같다(moveBlock)", () => {
  assert.equal(drop("A\n\nB\n\nC", blk(0), { type: "flow", line: 4, where: "after" }), "B\n\nC\n\nA");
});
test("놓은 뒤 커서 줄: 새 열 펜스 첫 줄", () => {
  assert.equal(C.dropBlock("# T\n\nA\n\nB", blk(4), { type: "side", line: 2, side: "right" }).line, 2);
});

// ---------- 카드 콜아웃 ----------
test("분석: 글 카드 줄은 cm-lp-cardbox, 빈 제목 자리표시", () => {
  const s = L.scanDoc("> [!card] \n> 본문");
  const head = L.lineOps("> [!card] ", s.info[0]);
  assert.ok(head.cls.includes("cm-lp-cardbox"));
  assert.ok(head.widgets.some((w) => w.type === "callout-head" && w.kind === "card" && w.empty));
  assert.ok(L.lineOps("> 본문", s.info[1]).cls.includes("cm-lp-cardbox"));
  assert.equal(L.CALLOUT_TITLES.card, "제목");
});
test("분석: 페이지 카드 → pagecard 자리(링크 하나일 때만)", () => {
  const r = L.scanDoc("> [!card-page|📘] [[노트/가나|별명]]").regions.find((x) => x.type === "pagecard");
  assert.deepEqual([r.target, r.alias, r.icon], ["노트/가나", "별명", "📘"]);
  assert.ok(L.scanDoc("> [!card-page]\n> [[가나]]").regions.some((x) => x.type === "pagecard" && x.target === "가나"));
  assert.ok(!L.scanDoc("> [!card-page] 가나").regions.some((x) => x.type === "pagecard"));
  assert.ok(!L.scanDoc("> [!card-page] [[가]]\n> 더 쓴 글").regions.some((x) => x.type === "pagecard"));
});
test("분석: 열 자리에 열별 원래 줄·폭", () => {
  const r = L.scanDoc("앞\n\n```columns w=30,70\nA\n\nB\n---col---\nC\n```").regions.find((x) => x.type === "columns");
  assert.deepEqual(r.widths, [30, 70]);
  assert.deepEqual(r.parts, [{ text: "A\n\nB", base: 3 }, { text: "C", base: 7 }]);
});
test("읽기 화면: 글 카드 = callout[data-callout=card], 빈 제목은 비움", () => {
  const h = renderMarkdown("> [!card] \n> 본문").html;
  assert.match(h, /class="callout[^"]*" data-callout="card"/);
  assert.match(h, /<div class="callout-title"><\/div>/);
  assert.match(renderMarkdown("> [!card|🗂] 할 일").html, /callout-icon">🗂<\/span>할 일/);
});
test("읽기 화면: 페이지 카드 = a.internal-link.nb-pagecard(data-href·별명·아이콘)", () => {
  const h = renderMarkdown("> [!card-page|📘] [[가나|별명]]").html;
  assert.match(h, /<a class="internal-link nb-pagecard" data-href="가나" data-alias="별명" data-icon="📘" href="#">/);
  assert.match(renderMarkdown("> [!card-page] <b>x</b>").html, /data-callout="card-page"/); // 링크가 아니면 보통 콜아웃
  assert.doesNotMatch(renderMarkdown("> [!card-page] [[a\"><img src=x onerror=1>]]").html, /<img/);
});
test("읽기 화면: 열 폭 클래스(nb-cw-N), 개수 틀리면 같은 폭", () => {
  assert.match(renderMarkdown("```columns w=30,70\nA\n---col---\nB\n```").html, /class="column nb-cw-30">.*class="column nb-cw-70">/s);
  assert.doesNotMatch(renderMarkdown("```columns w=30,70,10\nA\n---col---\nB\n```").html, /nb-cw-/);
});

// ---------- / 메뉴·노트 고르기 ----------
test("/ 메뉴에 카드·페이지 카드", () => {
  const card = S.SLASH_ITEMS.find((x) => x.id === "card"), page = S.SLASH_ITEMS.find((x) => x.id === "card-page");
  assert.equal(card.ko, "카드");
  assert.equal(card.before + "제목" + card.after, "> [!card] 제목\n> ");
  assert.equal(page.ko, "페이지 카드");
  assert.ok(page.pickPage);
});
test("페이지 카드 줄에서 검색어 자리", () => {
  assert.deepEqual(S.pageCardQuery("> [!card-page] 가나"), { col: 15, query: "가나" });
  assert.deepEqual(S.pageCardQuery("> [!card-page|📘] "), { col: 18, query: "" });
  assert.equal(S.pageCardQuery("> [!card-page] [[가나]]"), null);
  assert.equal(S.pageCardQuery("> [!card] 가나"), null);
});

await run();
