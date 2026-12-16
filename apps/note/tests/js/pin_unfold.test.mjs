// 사용자 2026-10-25 세 가지: 탭 고정(web/js/panes/tree.js pinFirst·setPinned·othersToClose·rightToClose),
// 양옆 배치 한 번에 풀기(web/js/blocks/columns.js unfoldColumns), 설정 '카드 바탕' 한 줄(cardbg.js·theme.css·deep.css 값).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";

const T = await import(web("panes/tree.js"));
const C = await import(web("blocks/columns.js"));
const { parseBlocks } = await import(web("blocks/model.js"));

const tab = (path, pane = "a", more = {}) => ({ path, pane, ...more });
const paths = (l) => l.map((t) => t.path);

// ---------- 탭 고정 ----------
test("고정: 고정 탭이 칸마다 왼쪽으로, 나머지 순서는 그대로", () => {
  const tabs = [tab("1"), tab("2", "b"), tab("3", "a", { pinned: true }), tab("4", "b", { pinned: true }), tab("5")];
  const out = T.pinFirst(tabs);
  assert.deepEqual(paths(out.filter((t) => t.pane === "a")), ["3", "1", "5"]);
  assert.deepEqual(paths(out.filter((t) => t.pane === "b")), ["4", "2"]);
  assert.notEqual(out, tabs); // 새 줄
});
test("고정: 고정 탭이 없으면 같은 순서", () => {
  const tabs = [tab("1"), tab("2")];
  assert.deepEqual(paths(T.pinFirst(tabs)), ["1", "2"]);
});
test("고정: 고정 탭은 그룹에 들지 않는다(pinFirst·setPinned 가 group 을 뗀다)", () => {
  const a = tab("1", "a", { pinned: true, group: "g1" });
  T.pinFirst([a]);
  assert.equal(a.group, undefined);
  const b = tab("2", "a", { group: "g1" });
  T.setPinned(b, true);
  assert.equal(b.pinned, true);
  assert.equal(b.group, undefined);
});
test("고정: 풀면 pinned 필드를 지운다(저장 파일 깨끗이)·저장 왕복 그대로", () => {
  const t = T.setPinned(tab("1"), true);
  assert.equal(JSON.parse(JSON.stringify([t]))[0].pinned, true);
  T.setPinned(t, false);
  assert.equal("pinned" in t, false);
});
test("고정: 그룹 붙이기(groupContiguous) 뒤에 pinFirst 해도 그룹은 붙어 있다", () => {
  const tabs = [tab("1", "a", { group: "g" }), tab("2"), tab("3", "a", { group: "g" }), tab("4", "a", { pinned: true })];
  const out = T.pinFirst(T.groupContiguous(tabs));
  assert.deepEqual(paths(out), ["4", "1", "3", "2"]);
});
test("고정: '다른 탭 닫기'는 고정 탭·다른 칸을 빼고", () => {
  const keep = tab("k");
  const tabs = [tab("p", "a", { pinned: true }), keep, tab("x"), tab("y", "b")];
  const same = (u, k) => u.pane === k.pane;
  assert.deepEqual(paths(T.othersToClose(tabs, keep, same)), ["x"]);
  assert.deepEqual(paths(T.othersToClose(tabs, keep)), ["x", "y"]);
  assert.deepEqual(T.othersToClose([keep], keep), []);
});
test("고정: '오른쪽 탭 닫기'는 고정 탭을 빼고, 없는 탭이면 빈 목록", () => {
  const a = tab("a"), b = tab("b", "a", { pinned: true }), c = tab("c");
  assert.deepEqual(paths(T.rightToClose([a, b, c], a)), ["c"]);
  assert.deepEqual(T.rightToClose([a, b, c], c), []);
  assert.deepEqual(T.rightToClose([a], tab("z")), []);
});

// ---------- 양옆 배치 풀기 ----------
test("풀기: 왼쪽 열부터 위→아래로 펼쳐 원래 자리에(앞뒤 빈 줄 하나)", () => {
  const t = "앞 문단\n\n```columns w=30,70\n## 왼쪽\n\n- 하나\n---col---\n오른쪽 글\n```\n\n끝";
  const r = C.unfoldColumns(t, 2);
  assert.equal(r.text, "앞 문단\n\n## 왼쪽\n\n- 하나\n\n오른쪽 글\n\n끝");
  assert.equal(r.line, 2);
});
test("풀기: 앞뒤에 빈 줄이 없으면 하나씩 넣는다·열 셋·빈 열은 건너뜀", () => {
  const t = "앞\n```columns\nA\n---col---\n\n---col---\nC\n```\n뒤";
  const r = C.unfoldColumns(t, 1);
  assert.equal(r.text, "앞\n\nA\n\nC\n\n뒤");
  assert.equal(r.line, 2);
});
test("풀기: 안쪽 코드 펜스·들여쓴 열 내용도 그대로(공통 들여쓰기만 뗌)", () => {
  const t = "````columns\n```js\nx = 1\n```\n---col---\n  둘째\n    더 들임\n````";
  const r = C.unfoldColumns(t, 0);
  assert.equal(r.text, "```js\nx = 1\n```\n\n둘째\n  더 들임");
  assert.equal(r.line, 0);
  // 풀린 결과에는 열 블록이 없다
  assert.ok(!parseBlocks(r.text).blocks.some((b) => b.kind === "columns"));
});
test("풀기: 열 펜스가 아니면 글 그대로", () => {
  const t = "문단\n\n```js\ncode\n```";
  assert.equal(C.unfoldColumns(t, 0).text, t);
  assert.equal(C.unfoldColumns(t, 2).text, t);
  assert.equal(C.unfoldColumns(t, 99).text, t);
});
test("풀기: 모든 열이 비면 펜스만 지운다", () => {
  const r = C.unfoldColumns("앞\n\n```columns\n\n---col---\n\n```\n\n뒤", 2);
  assert.equal(r.text, "앞\n\n뒤");
});
test("풀기: 열 블록 하나뿐인 노트", () => {
  const r = C.unfoldColumns("```columns\n왼\n---col---\n오\n```", 0);
  assert.equal(r.text, "왼\n\n오");
});

// ---------- 카드 바탕 막대 ----------
const strip = (s) => s.replace(/\/\*[\s\S]*?\*\//g, "");
test("카드 바탕: cardbg.js 는 --bgimg-card 한 값(0~60%, 1 단위)·저장 odyssey.card(R0645, 옛 BG_KNOBS 막대는 뺌)", async () => {
  const js = readFileSync(new URL("../../web/js/ui/cardbg.js", import.meta.url), "utf8");
  assert.match(js, /const PROP = "--bgimg-card";/);
  assert.match(js, /CARD_MIN = 0, CARD_MAX = 60/);
  assert.match(js, /aria-label": "카드 바탕"/);
});
test("카드 바탕: theme.css 기본 15%(옛 0.5×30% 와 같음)", () => {
  const theme = strip(readFileSync(new URL("../../web/css/theme.css", import.meta.url), "utf8"));
  assert.match(theme, /--bgimg-card:\s*15%;/);
});
test("카드 바탕: deep.css 는 카드 바탕을 그대로 퍼센트로(0 이면 투명)", () => {
  const css = strip(readFileSync(new URL("../../web/css/deep.css", import.meta.url), "utf8"));
  assert.match(css, /--bgimg-raised:\s*color-mix\(in srgb, var\(--bg-card\) var\(--bgimg-card\), transparent\);/);
  assert.ok(!/calc\(var\(--bgimg-card\)/.test(css), "옛 곱셈 매핑이 남지 않게");
});

// ---------- 카드 색 = 양쪽 칸 색(사용자 2026-10-25 '회색 말고 다른 메뉴 색과') ----------
test("카드 색: --bg-card = var(--card)(토큰 card = 양쪽 칸 rail 과 같은 값), 홈·노트·DB 카드가 --bg-card 를 쓴다", () => {
  const theme = strip(readFileSync(new URL("../../web/css/theme.css", import.meta.url), "utf8"));
  assert.match(theme, /--bg-card:\s*var\(--card\);/);
  const pages = strip(readFileSync(new URL("../../web/css/pages.css", import.meta.url), "utf8"));
  assert.match(pages, /\.home-card \{[^}]*background: var\(--bg-card\)/);
  const db = strip(readFileSync(new URL("../../web/css/db.css", import.meta.url), "utf8"));
  assert.match(db, /\.odb-card \{ background: var\(--bg-card\)/);
  assert.match(db, /\.odb-list-item \{ background: var\(--bg-card\)/);
  const blocks = strip(readFileSync(new URL("../../web/css/blocks.css", import.meta.url), "utf8"));
  assert.match(blocks, /\.cm-lp-cardbox \{ background: var\(--bgimg-raised, var\(--bg-card\)\)/);
});

// ---------- 목록에서 숨기기(사용자 2026-10-25) ----------
const Hd = await import(web("pages/hide.js"));
test("숨기기: 같은 경로·폴더 안·페이지 하위('가.md' → '가/…')를 가린다", () => {
  const list = ["가.md", "폴더"];
  assert.ok(Hd.isHiddenPage(list, "가.md"));
  assert.ok(Hd.isHiddenPage(list, "가/나.md"));
  assert.ok(Hd.isHiddenPage(list, "폴더/깊이/다.md"));
  assert.ok(!Hd.isHiddenPage(list, "가나.md"));
  assert.ok(!Hd.isHiddenPage(list, "폴더2/x.md"));
  assert.ok(!Hd.isHiddenPage(null, "가.md"));
});
test("숨기기: 더하기는 중복·이미 가린 것 빼고, 새 항목이 가리는 하위 항목은 지운다(이름순)", () => {
  let l = Hd.setHiddenPages([], ["나.md", "가/하위.md"], true);
  assert.deepEqual(l, ["가/하위.md", "나.md"]);
  l = Hd.setHiddenPages(l, ["가.md"], true);
  assert.deepEqual(l, ["가.md", "나.md"]);
  assert.deepEqual(Hd.setHiddenPages(l, ["가/또.md", "나.md"], true), ["가.md", "나.md"]);
});
test("숨기기: 풀기는 그 항목만, 옛 값(배열 아님·빈 글)은 정리", () => {
  assert.deepEqual(Hd.setHiddenPages(["가.md", "나.md"], ["가.md"], false), ["나.md"]);
  assert.deepEqual(Hd.setHiddenPages("x", ["다.md"], true), ["다.md"]);
  assert.deepEqual(Hd.setHiddenPages(["", 3, "라.md"], [], true), ["라.md"]);
});
test("숨기기: 지금 볼트에 있는 것만 센다(지운·옮긴 것 제외)", () => {
  const have = new Set(["가.md", "폴더"]);
  assert.deepEqual(Hd.liveHidden(["가.md", "없음.md", "폴더"], (p) => have.has(p)), ["가.md", "폴더"]);
  assert.deepEqual(Hd.liveHidden(undefined, () => true), []);
});

await run();
