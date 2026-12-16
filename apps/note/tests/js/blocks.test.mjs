// 2차 A 블록 편집 시험: 블록 경계·손잡이 이동/바꾸기/복제/삭제 결과 md·접기 토글 md·/ 메뉴 삽입 md·@멘션 삽입·실시간 미리보기 분석·열.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const applyEdit = (text, e) => text.slice(0, e.from) + e.insert + text.slice(e.to);
const M = await import(web("blocks/model.js"));
const L = await import(web("blocks/livescan.js"));
const R = await import(web("markdown.js"));

const DOC = [
  "---",            // 0
  "title: 시험",    // 1
  "---",            // 2
  "# 제목",         // 3
  "",               // 4
  "첫 문단 한 줄",  // 5
  "이어지는 줄",    // 6
  "",               // 7
  "- 하나",         // 8
  "  - 하나의 아이", // 9
  "- 둘",           // 10
  "- [ ] 할 일",    // 11
  "",               // 12
  "```js",          // 13
  "let a = 1;",     // 14
  "```",            // 15
  "",               // 16
  "> [!note]- 접힌 토글", // 17
  "> 속 글",        // 18
  "",               // 19
  "| a | b |",      // 20
  "| --- | --- |",  // 21
  "| 1 | 2 |",      // 22
  "",               // 23
  "---",            // 24
  "끝",             // 25
].join("\n");

const kinds = (t) => M.parseBlocks(t).blocks.map((b) => `${b.kind}:${b.start}-${b.end}`).join(" ");

// ---------- 블록 경계 ----------
test("블록 경계: 머리말·제목·문단·목록(하위 포함)·펜스·콜아웃·표·구분선", () => {
  assert.equal(kinds(DOC), "frontmatter:0-2 heading:3-3 paragraph:5-6 list:8-9 list:10-10 list:11-11 code:13-15 callout:17-18 table:20-22 hr:24-24 paragraph:25-25");
  const tree = M.parseBlocks(DOC);
  const one = M.blockStartingAt(tree, 8);
  assert.equal(one.children.length, 1);
  assert.equal(one.children[0].start, 9);
  assert.equal(M.blockAtLine(tree, 9).start, 9, "하위 줄은 가장 안쪽 블록");
  assert.equal(M.blockAtLine(tree, 6).start, 5, "문단 둘째 줄은 문단");
  assert.equal(M.blockAtLine(tree, 7), null, "빈 줄은 블록 아님");
  assert.equal(M.blockStartingAt(tree, 11).sub, "todo");
  assert.equal(M.blockStartingAt(tree, 17).fold, "-");
});

test("블록 경계: 열·odb 펜스, 빈 줄 건너 이어지는 목록 하위", () => {
  assert.equal(kinds("```columns\na\n---col---\nb\n```\n```odb\nsource: ''\n```"), "columns:0-4 db:5-7");
  assert.equal(kinds("- a\n\n  이어짐\n- b"), "list:0-2 list:3-3");
  assert.equal(kinds("문단\n# 제목"), "paragraph:0-0 heading:1-1");
  assert.equal(kinds("> 인용\n게으른 줄\n\n다음"), "quote:0-1 paragraph:3-3");
  // 공백 4칸 들여 쓴 펜스는 닫는 줄이 아니다(CommonMark 4.5 예제 137)
  assert.equal(kinds("```\na\n    ```\nb\n```"), "code:0-4");
  assert.equal(M.deleteBlock("```\na\n    ```\nb\n```", 0).text, "");
  assert.equal(kinds("```\na\n   ```\nb"), "code:0-2 paragraph:3-3");
});

// ---------- 손잡이: 옮기기 ----------
test("손잡이 이동: 문단을 제목 앞으로(빈 줄 띄움)", () => {
  const r = M.moveBlock("# 제목\n\n문단 A\n\n문단 B", 4, 0, "before");
  assert.equal(r.text, "문단 B\n\n# 제목\n\n문단 A");
  assert.equal(r.line, 0);
});

test("손잡이 이동: 목록 항목은 하위까지 같이, 목록끼리는 붙여서", () => {
  const r = M.moveBlock("- 하나\n  - 아이\n- 둘\n- 셋", 0, 3, "after");
  assert.equal(r.text, "- 둘\n- 셋\n- 하나\n  - 아이");
  assert.equal(r.line, 2);
});

test("손잡이 이동: 하위 항목을 바깥으로 꺼내면 들여쓰기를 맞춘다", () => {
  const r = M.moveBlock("- 하나\n  - 아이\n- 둘", 1, 2, "after");
  assert.equal(r.text, "- 하나\n- 둘\n- 아이");
});

test("손잡이 이동: 제자리·자기 안으로는 그대로", () => {
  const t = "- 하나\n  - 아이\n- 둘";
  assert.equal(M.moveBlock(t, 0, 1, "before").text, t);
  assert.equal(M.moveBlock(t, 0, 2, "before").text, t);
});

test("손잡이 이동: 문단을 맨 끝으로(빈 줄 겹침 정리)", () => {
  const r = M.moveBlock("A\n\nB\n\nC", 0, 4, "after");
  assert.equal(r.text, "B\n\nC\n\nA");
  assert.equal(M.moveBlock("A\n\nB\n", 2, 0, "before").text, "B\n\nA\n", "끝 줄바꿈은 그대로");
});

test("위로·아래로(같은 층 이웃과 자리 바꿈)", () => {
  assert.equal(M.moveBlockBy("- a\n- b\n- c", 1, -1).text, "- b\n- a\n- c");
  assert.equal(M.moveBlockBy("- a\n- b\n- c", 1, +1).text, "- a\n- c\n- b");
  assert.equal(M.moveBlockBy("# 제목\n\n문단", 0, +1).text, "문단\n\n# 제목");
  assert.equal(M.moveBlockBy("- a\n- b", 0, -1).text, "- a\n- b", "맨 위는 그대로");
  // 결함 찾기 2026-11-19: 아래 이웃에 하위 항목이 있어도 그 하위로 들어가지 않고 이웃 뒤 같은 층으로
  assert.equal(M.moveBlockBy("- a\n- b\n  - c", 0, +1).text, "- b\n  - c\n- a");
  assert.equal(M.moveBlockBy("- x\n  - a\n  - b\n    - c\n- y", 1, +1).text, "- x\n  - b\n    - c\n  - a\n- y");
  assert.equal(M.moveBlockBy("para\n\n- b\n  - c", 0, +1).text, "- b\n  - c\n\npara");
});

test("복제·삭제", () => {
  assert.equal(M.duplicateBlock("문단\n\n끝", 0).text, "문단\n\n문단\n\n끝");
  assert.equal(M.duplicateBlock("- a\n  - b\n- c", 0).text, "- a\n  - b\n- a\n  - b\n- c");
  assert.equal(M.deleteBlock("A\n\nB\n\nC", 2).text, "A\n\nC");
  assert.equal(M.deleteBlock("- a\n- b", 0).text, "- b");
});

// ---------- 다른 블록으로 바꾸기(접두어만) ----------
test("바꾸기: 접두어만 바뀐다", () => {
  assert.equal(M.turnInto("글", 0, "h2").text, "## 글");
  assert.equal(M.turnInto("## 글", 0, "text").text, "글");
  assert.equal(M.turnInto("- 글", 0, "todo").text, "- [ ] 글");
  assert.equal(M.turnInto("- [x] 글", 0, "number").text, "1. 글");
  assert.equal(M.turnInto("  - 아이", 0, "bullet").text, "  - 아이");
  assert.equal(M.turnInto("둘\n줄", 0, "quote").text, "> 둘\n> 줄");
  assert.equal(M.turnInto("> 둘\n> 줄", 0, "text").text, "둘\n줄");
  assert.equal(M.turnInto("> [!note]- 제목\n> 속", 0, "h1").text, "# 제목\n속");
  assert.equal(M.turnInto("글", 0, "toggle").text, "> [!note]- 글");
  assert.equal(M.turnInto("```\n코드\n```", 0, "h1").text, "```\n코드\n```", "펜스는 바꾸지 않음");
  assert.equal(M.blockType(M.parseBlocks("- [ ] x").blocks[0]), "todo");
});

// ---------- 접기 ----------
test("토글 접기: -/+ 를 바꿔 저장", () => {
  assert.equal(M.toggleFoldLine("> [!note]- 제목"), "> [!note]+ 제목");
  assert.equal(M.toggleFoldLine("> [!note]+ 제목"), "> [!note]- 제목");
  assert.equal(M.toggleFoldLine(">[!tip]-"), ">[!tip]+");
  assert.equal(M.toggleFoldLine("> [!note] 접기 없음"), null);
  assert.equal(M.toggleFoldLine("> 그냥 인용"), null);
});

// ---------- / 메뉴 ----------
const ids = (q) => M.filterSlash(q).map((x) => x.id);
test("/ 메뉴 검색: 한글·영문·별칭·초성", () => {
  assert.equal(ids("").length, 15);
  assert.deepEqual(ids("제목").slice(0, 3), ["h1", "h2", "h3"]);
  assert.equal(ids("h2")[0], "h2");
  assert.equal(ids("Heading 3")[0], "h3");
  assert.equal(ids("todo")[0], "todo");
  assert.equal(ids("할")[0], "todo");
  assert.equal(ids("코드")[0], "code");
  assert.equal(ids("토글")[0], "toggle");
  assert.equal(ids("db")[0], "db");
  assert.equal(ids("ㅋㅇㅇ")[0], "callout");
  assert.ok(ids("표").includes("table"));
  assert.deepEqual(ids("없는말zz"), []);
});

test("/ 위치: 줄 처음·공백 뒤만", () => {
  assert.deepEqual(M.slashQuery("/제"), { col: 0, query: "제" });
  assert.deepEqual(M.slashQuery("글 /h"), { col: 2, query: "h" });
  assert.equal(M.slashQuery("a/b"), null);
  assert.equal(M.slashQuery("https://x"), null);
  assert.equal(M.slashQuery("/a b"), null);
});

const slash = (text, line, id) => {
  // text 안 line 번째 줄 끝까지가 "/검색어" 를 품고 있다고 보고 고른 결과 md
  const lines = text.split("\n");
  let from = 0;
  for (let i = 0; i < line; i++) from += lines[i].length + 1;
  const lt = lines[line];
  const q = M.slashQuery(lt);
  const item = M.SLASH_ITEMS.find((x) => x.id === id);
  const e = M.slashEdit({ text: lt, from }, line > 0 ? lines[line - 1] : "", q.col, lt.length, item);
  const out = applyEdit(text, e);
  return { text: out, cursor: e.cursor, at: out.slice(0, e.cursor).split("\n").pop() };
};

test("/ 메뉴 삽입 결과 md", () => {
  assert.equal(slash("/제목1", 0, "h1").text, "# ");
  assert.equal(slash("/할", 0, "todo").text, "- [ ] ");
  assert.equal(slash("  /bul", 0, "bullet").text, "  - ");
  assert.equal(slash("/콜", 0, "callout").text, "> [!note] ");
  const tg = slash("/토글", 0, "toggle");
  assert.equal(tg.text, "> [!note]+ \n> ");
  assert.equal(tg.cursor, "> [!note]+ ".length);
  const code = slash("문단\n/코드", 1, "code");
  assert.equal(code.text, "문단\n\n```\n\n```", "문단 바로 아래 펜스는 빈 줄 하나 띄움");
  assert.equal(code.at, "");
  assert.equal(slash("/구분", 0, "divider").text, "---\n");
  assert.equal(slash("문단\n/구분", 1, "divider").text, "문단\n\n---\n", "setext 제목이 되지 않게");
  assert.equal(slash("/표", 0, "table").text, "| 열 1 | 열 2 |\n| --- | --- |\n|  |  |");
  assert.equal(slash("/열", 0, "columns").text, "```columns\n\n---col---\n\n```");
  const db = slash("/db", 0, "db");
  assert.equal(db.text, "```odb\nsource: ''\nview: table\ncolumns: ['@name']\n```");
  assert.equal(db.at, "source: '");
  assert.equal(slash("/본문", 0, "text").text, "");
});

test("/ 메뉴: 글이 있는 줄이면 아래에 새 블록", () => {
  assert.equal(slash("글 /h2", 0, "h2").text, "글\n\n## ");
  assert.equal(slash("- 하나 /할", 0, "todo").text, "- 하나\n- [ ] ", "목록 아래 목록은 붙여서");
  assert.equal(slash("  - 아이 /bul", 0, "bullet").text, "  - 아이\n  - ");
});

// ---------- @멘션 ----------
test("@멘션: 위치·날짜·삽입", () => {
  assert.deepEqual(M.mentionQuery("@오"), { col: 0, query: "오" });
  assert.deepEqual(M.mentionQuery("회의 @"), { col: 3, query: "" });
  assert.equal(M.mentionQuery("메일a@b"), null);
  const now = new Date(2026, 9, 31, 10, 0);
  const all = M.mentionDates("", now);
  assert.deepEqual(all.map((d) => d.date), ["2026-10-31", "2026-11-01", "2026-10-30"]);
  assert.deepEqual(M.mentionDates("내", now).map((d) => d.label), ["내일"]);
  assert.deepEqual(M.mentionDates("tod", now).map((d) => d.label), ["오늘"]);
  assert.deepEqual(M.mentionDates("ㅇㄴ", now).map((d) => d.label), ["오늘"]);
  const t = "회의 @내";
  const e = M.mentionEdit(0, 3, t.length, "2026-11-01");
  assert.equal(applyEdit(t, e), "회의 [[2026-11-01]]");
  assert.equal(e.cursor, "회의 [[2026-11-01]]".length);
  const e2 = M.mentionEdit(10, 0, 3, "폴더/노트|별칭");
  assert.equal(applyEdit("x".repeat(10) + "@노트 뒤", e2), "x".repeat(10) + "[[폴더/노트|별칭]] 뒤");
});

// ---------- 실시간 미리보기 분석 ----------
const hidden = (text, ops) => { const cut = new Array(text.length).fill(false); for (const [a, b] of ops.hide) for (let k = a; k < b; k++) cut[k] = true; for (const w of ops.widgets) for (let k = w.from; k < w.to; k++) cut[k] = true; return [...text].filter((_, k) => !cut[k]).join(""); };
test("실시간 미리보기: 기호 숨김·꾸밈", () => {
  let t = "## 소제목 **굵게**";
  let o = L.lineOps(t);
  assert.ok(o.cls.includes("cm-lp-h2"));
  assert.equal(hidden(t, o), "소제목 굵게");
  assert.ok(o.marks.some(([a, b, c]) => c === "cm-lp-strong" && t.slice(a, b) === "굵게"));
  t = "[[노트|별칭]] 과 [[다른]] 과 `코드` 와 *기울임* ~~지움~~ ==형광==";
  o = L.lineOps(t);
  assert.equal(hidden(t, o), "별칭 과 다른 과 코드 와 기울임 지움 형광");
  t = "- [x] 끝낸 일";
  o = L.lineOps(t);
  assert.ok(o.cls.includes("cm-lp-done"));
  assert.equal(o.widgets[0].type, "check");
  assert.equal(o.widgets[0].checked, true);
  assert.equal(hidden(t, o), "끝낸 일");
  t = "  - 아이";
  o = L.lineOps(t);
  assert.equal(o.widgets[0].type, "bullet");
  assert.equal(hidden(t, o), "   아이");
  assert.equal(L.lineOps("---").widgets[0].type, "hr");
  t = "`**코드 안**`";
  assert.equal(hidden(t, L.lineOps(t)), "**코드 안**", "코드 안 강조는 그대로");
  // 줄 안 코드는 같은 길이 백틱끼리 짝(CommonMark 6.1), 닫히지 않은 긴 백틱도 선형 시간
  t = "``a`b`` 와 `c`";
  assert.equal(hidden(t, L.inlineOps(t)), "a`b 와 c");
  t = "``열림 `닫힘`";
  assert.equal(hidden(t, L.inlineOps(t)), "``열림 닫힘");
  const ticks = "`".repeat(32000), t0 = performance.now();
  assert.equal(L.inlineOps(ticks).hide.length, 0);
  assert.ok(performance.now() - t0 < 300, "백틱 32000개가 300ms 안(제곱 시간이면 1.5초 넘음)");
});

test("실시간 미리보기: 문서 맥락(펜스·콜아웃·접힘·열)", () => {
  const s = L.scanDoc(DOC);
  assert.equal(s.info[0].ctx, "fm");
  assert.equal(s.info[13].ctx, "fence-open");
  assert.equal(s.info[14].ctx, "fence");
  assert.equal(s.info[15].ctx, "fence-close");
  assert.equal(s.info[17].role, "head");
  assert.equal(s.info[18].role, "body");
  assert.deepEqual(s.regions.filter((r) => r.type === "fold").map((r) => [r.head, r.start, r.end]), [[17, 18, 18]]);
  const head = L.lineOps("> [!note]- 접힌 토글", s.info[17]);
  assert.equal(head.widgets[0].type, "callout-head");
  assert.equal(head.widgets[0].fold, "-");
  assert.equal(hidden("> [!note]- 접힌 토글", head), "접힌 토글");
  const body = L.lineOps("> 속 글", s.info[18]);
  assert.equal(hidden("> 속 글", body), "속 글");
  const code = L.lineOps("**코드**", s.info[14]);
  assert.equal(code.hide.length, 0, "펜스 안은 숨기지 않음");
  const c = L.scanDoc("앞\n\n```columns\n# 왼쪽\n---col---\n- 오른쪽\n```\n");
  assert.deepEqual(c.regions.map((r) => [r.type, r.start, r.end, r.cols]), [["columns", 2, 6, ["# 왼쪽", "- 오른쪽"]]]);
  assert.equal(L.scanDoc("> [!note]+ 펼침\n> 속").regions.length, 0, "펼친 토글은 접는 자리 없음");
});

// ---------- 열·토글 읽기 화면 ----------
test("열: ---col--- 로 나눔, 읽기 화면은 나란히", () => {
  assert.deepEqual(M.splitColumns("a\n---col---\nb\n\n---col---\nc"), ["a", "b", "c"]);
  const h = R.renderMarkdown("```columns\n# 왼쪽\n---col---\n**오른쪽**\n```").html;
  assert.match(h, /<div class="columns" data-line="0"><div class="column"><h1[^>]*data-line="1">왼쪽<\/h1><\/div><div class="column"><p data-line="3"><strong>오른쪽<\/strong><\/p><\/div><\/div>/);
  const x = R.renderMarkdown("```columns\n<img src=x onerror=alert(1)>\n---col---\n<script>alert(1)</script>\n```").html;
  assert.ok(!/onerror|<script/i.test(x), "열 안도 정화: " + x);
});

test("토글 콜아웃 읽기 화면: details(접힘·펼침)", () => {
  const f = R.renderMarkdown("> [!note]- 접힘\n> 속").html;
  assert.match(f, /^<details class="callout is-foldable" data-callout="note" data-fold="-" data-line="0"><summary class="callout-title">접힘<\/summary>/);
  const o = R.renderMarkdown("> [!tip]+ 펼침\n> 속").html;
  assert.match(o, /data-fold="\+" data-line="0" open><summary/);
  assert.match(R.renderMarkdown("> [!note] 보통").html, /^<div class="callout"/);
});

test("최소 변경: 다른 곳만", () => {
  assert.deepEqual(M.minimalChange("abcXdef", "abcYYdef"), { from: 3, to: 4, insert: "YY" });
  assert.deepEqual(M.minimalChange("aaa", "aaa"), { from: 3, to: 3, insert: "" });
});

await run();
