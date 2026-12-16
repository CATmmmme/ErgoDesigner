// 사용자 2026-10-25 마무리: 카드 색 통일(캔버스·내보내기) · 고정 탭은 닫히지 않음 · 숨긴 페이지 경로 따라가기·휴지통·바깥 옮김 ·
// 글 카드 위젯(원문 고치기로만) · 숨긴 줄 끝 속성 지키기(markguard) · 숨긴 페이지는 그래프·홈에서 빠짐 · 발췌 글에서 {.…} 속성 빼기
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web, applyChanges } from "./harness.mjs";

const T = await import(web("panes/tree.js"));
const Hd = await import(web("pages/hide.js"));
const G = await import(web("blocks/markguard.js"));
const L = await import(web("blocks/livescan.js"));
const N = await import(web("blocks/notion.js"));
const E = await import(web("blocks/exportcss.js"));
const P = await import(web("pages/core.js"));
const GL = await import(web("graphlayout.js"));
const read = (rel) => readFileSync(new URL("../../" + rel, import.meta.url), "utf8").replace(/\r\n/g, "\n");
const strip = (css) => css.replace(/\/\*[\s\S]*?\*\//g, "");

// ---------- 1) 카드 색 통일 ----------
test("카드 색: 캔버스 카드 바탕 = --bg-card, 딥에서는 --bgimg-raised(카드 바탕 진하기)", () => {
  const app = strip(read("web/css/app.css"));
  assert.match(app, /\.cv-node \{ position: absolute; background: var\(--bg-card\);/);
  const deep = strip(read("web/css/deep.css"));
  assert.match(deep, /\.cv-node\) \{ background: var\(--bgimg-raised\); \}/);
});
test("카드 색: 내보내기 글 카드·페이지 카드 바탕 = --bg-card, 값은 지금 테마에서 읽어 넣는다", () => {
  assert.match(E.BLOCKS_EXPORT_CSS, /\.callout\[data-callout="card"\]\{background:var\(--bg-card\);/);
  assert.match(E.BLOCKS_EXPORT_CSS, /\.nb-pagecard\{background:var\(--bg-card\);/);
  assert.ok(!/--bg-raised/.test(E.BLOCKS_EXPORT_CSS), "내보내기 카드에 옛 회색이 남지 않게");
  assert.ok(E.BLOCKS_EXPORT_VARS.includes("--bg-card"));
});

// ---------- 2) 고정 탭은 닫히지 않음 ----------
test("고정 탭: canCloseTab 은 고정이면 거짓, 알림 문구", () => {
  assert.equal(T.canCloseTab({ path: "a.md", pinned: true }), false);
  assert.equal(T.canCloseTab({ path: "a.md" }), true);
  assert.equal(T.canCloseTab(undefined), true);
  assert.equal(T.PINNED_CLOSE_MSG, "고정된 탭이에요. 먼저 고정을 풀어 주세요");
});
test("고정 탭: 모든 닫기 길(closeTab)이 막고, 가운데 누르기도 closeTab 으로 간다", () => {
  const app = read("web/js/app.js");
  assert.match(app, /async function closeTab\(i\) \{\n  const t = S\.ws\.tabs\[i\];\n  if \(!canCloseTab\(t\)\) \{ toast\(PINNED_CLOSE_MSG/);
  const panes = read("web/js/panes/panes.js");
  assert.match(panes, /auxclick", \(e\) => \{ if \(e\.button === 1\) \{ e\.preventDefault\(\); H\.closeTab\(idx\(t\)\); \}/);
  const spec = read("SPEC.md");
  assert.ok(!spec.includes("Ctrl+W 는 지금 탭이면 고정이어도 닫는다"));
});

// ---------- 3) 숨긴 페이지 경로 따라가기 ----------
test("숨김 따라가기: 이름 바꾸기·옮기기(파일)", () => {
  assert.deepEqual(Hd.remapHidden(["가.md", "나.md"], [{ from: "가.md", to: "다/가2.md" }]), ["나.md", "다/가2.md"]);
});
test("숨김 따라가기: 폴더 옮기면 그 안 항목도(하위 경로까지)", () => {
  assert.deepEqual(Hd.remapHidden(["폴더/깊이/x.md", "폴더/y.md", "밖.md"], [{ from: "폴더", to: "새/폴더" }]), ["밖.md", "새/폴더/깊이/x.md", "새/폴더/y.md"]);
  assert.deepEqual(Hd.remapHidden(["폴더2/z.md"], [{ from: "폴더", to: "새" }]), ["폴더2/z.md"], "이름 앞부분만 같은 폴더는 그대로");
});
test("숨김 따라가기: 페이지를 옮기면 하위 폴더 항목도(따로 한 쌍), 겹치면 정리", () => {
  const out = Hd.remapHidden(["가/하위.md", "나.md"], [{ from: "가.md", to: "새.md" }, { from: "가", to: "새" }]);
  assert.deepEqual(out, ["나.md", "새/하위.md"]);
  assert.deepEqual(Hd.remapHidden(["a.md", "b/c.md"], [{ from: "b", to: "a" }]), ["a.md"], "새 자리가 이미 가려지면 하나로");
});
test("숨김 휴지통: 지운 것과 그 안은 빼고, 되살릴 때 쓸 목록을 돌려준다", () => {
  const r = Hd.dropHidden(["가.md", "폴더/x.md", "남음.md"], ["폴더", "가.md"]);
  assert.deepEqual(r.list, ["남음.md"]);
  assert.deepEqual(r.dropped, ["가.md", "폴더/x.md"]);
});
test("숨김 바깥 옮김: 같은 이름이 하나 새로 생기면 따라가고, 휴지통이면 빼고, 애매하면 그대로", () => {
  const before = new Set(["가.md", "나.md", "폴더", "폴더/x.md"]);
  let fx = Hd.followExternal(["가.md"], before, new Set(["나.md", "폴더", "폴더/x.md", "보관/가.md"]));
  assert.deepEqual(fx, { list: ["보관/가.md"], changed: true });
  fx = Hd.followExternal(["가.md"], before, new Set(["나.md", "폴더", "폴더/x.md", ".trash/가.md"]));
  assert.deepEqual(fx, { list: [], changed: true });
  fx = Hd.followExternal(["가.md"], before, new Set(["나.md", "폴더", "폴더/x.md", "a/가.md", "b/가.md"]));
  assert.equal(fx.changed, false);
  fx = Hd.followExternal(["가.md"], before, new Set(["나.md", "폴더", "폴더/x.md", "새이름.md"]));
  assert.equal(fx.changed, false, "이름까지 바뀐 바깥 옮김은 알 수 없어 그대로");
  fx = Hd.followExternal(["폴더"], before, new Set(["가.md", "나.md", "옮김/폴더", "옮김/폴더/x.md"]));
  assert.deepEqual(fx.list, ["옮김/폴더"]);
});
test("숨김 따라가기: app.js 이름 바꾸기·휴지통·되살리기·파일 감시가 쓴다", () => {
  const app = read("web/js/app.js");
  assert.match(app, /remapHidden\(S\.settings\.hiddenPages, \[\{ from, to \}, \.\.\.\(subTo \? \[\{ from: subFrom, to: subTo \}\] : \[\]\)\]\)/);
  assert.match(app, /dropHidden\(S\.settings\.hiddenPages, goneSet\)/);
  assert.match(app, /hidden: hid\.dropped/);
  assert.match(app, /followExternal\(S\.settings\.hiddenPages, beforeAll/);
});

// ---------- 6) 그래프·7) 홈에서 숨김 ----------
const gInput = () => ({
  notes: new Map([
    ["가.md", { links: [{ resolved: "나.md" }, { resolved: "숨김/다.md" }], tags: [] }],
    ["나.md", { links: [{ resolved: "숨김/다.md" }], tags: [] }],
    ["숨김/다.md", { links: [{ resolved: "가.md" }], tags: [] }],
    ["숨김.md", { links: [], tags: [] }],
  ]),
  files: ["가.md", "나.md", "숨김/다.md", "숨김.md"],
});
test("그래프: 숨긴 노트(하위 포함)와 그 연결선을 뺀다", () => {
  const out = Hd.graphWithoutHidden(gInput(), ["숨김.md"]);
  assert.deepEqual([...out.notes.keys()], ["가.md", "나.md"]);
  assert.deepEqual(out.notes.get("가.md").links.map((l) => l.resolved), ["나.md"]);
  assert.deepEqual(out.files, ["가.md", "나.md"]);
  const g = GL.buildGraph(out.notes, out.files, { showAttachments: true });
  assert.deepEqual(g.nodes.map((n) => n.id).sort(), ["가.md", "나.md"]);
  assert.equal(g.links.length, 1);
});
test("그래프: 숨김이 없으면 그대로, 지역 그래프의 지금 노트는 숨겼어도 가운데에 남긴다", () => {
  const inp = gInput();
  assert.equal(Hd.graphWithoutHidden(inp, []), inp);
  const out = Hd.graphWithoutHidden(gInput(), ["숨김.md"], "숨김/다.md");
  assert.ok(out.notes.has("숨김/다.md"));
  assert.ok(!out.notes.has("숨김.md"));
});
test("그래프·홈: 앱이 숨김을 거르고(칩 '숨긴 페이지' 기본 끔), 홈 최근·즐겨찾기에서 뺀다", () => {
  const gv = read("web/js/graphview.js");
  assert.equal(GL.GRAPH_DEFAULTS.showHidden, false); // 10-25 그래프 설정 패널: 칩 → 패널 스위치
  assert.match(gv, /toggle\("showHidden", "숨긴 페이지"\)/);
  assert.match(gv, /this\.opts\.input\(this\.s\)/);
  const app = read("web/js/app.js");
  assert.match(app, /gs && gs\.showHidden \? input : graphWithoutHidden\(input, S\.settings\.hiddenPages, keep\)/);
  assert.match(app, /isHidden: \(p\) => userHidden\(p\)/);
  const views = read("web/js/pages/views.js");
  assert.match(views, /const recent = H\.recent\(\)\.filter\(shown\)/);
  assert.match(views, /const favs = H\.favorites\(\)\.filter\(shown\);/);
});

// ---------- 4) 글 카드 위젯 ----------
test("글 카드: 맨 위 층 [!card] 는 통째 자리(cardbox), 안쪽 카드·페이지 카드는 아님", () => {
  const s = L.scanDoc("앞\n\n> [!card|🗂] 제목\n> 본문 **굵게**\n\n> [!note] 바깥\n> > [!card] 안쪽\n\n> [!card-page] [[가]]");
  const boxes = s.regions.filter((r) => r.type === "cardbox");
  assert.equal(boxes.length, 1);
  assert.deepEqual([boxes[0].start, boxes[0].end], [2, 3]);
  assert.equal(boxes[0].source, "> [!card|🗂] 제목\n> 본문 **굵게**");
  assert.ok(s.regions.some((r) => r.type === "pagecard"));
});
test("글 카드·열: 끔이면 더블클릭·화살표로 원문이 안 열리고, 원문 수정 켬이면 예전처럼", () => {
  const lp = read("web/js/blocks/livepreview.js");
  assert.match(lp, /class CardBoxWidget extends WidgetType/);
  assert.match(lp, /if \(!isRawEdit\(view\.state\)\) return; e\.preventDefault\(\); editAt\(view, wrap, off\);/);
  assert.match(lp, /if \(raw\) spots = spots\.filter\(\(s\) => s\.type !== "cardbox"\);/);
  assert.match(lp, /case "cardbox": return new CardBoxWidget\(s, path\);/);
  const ctx = read("web/js/blocks/ctxedit.js");
  assert.match(ctx, /\[".cm-lp-cardwidget", "카드"\]/);
  const es = read("web/js/blocks/editstate.js");
  assert.match(es, /export const rawEditField/);
});

// ---------- 5) 숨긴 줄 끝 속성 지키기 ----------
const DOC = "빨간 문단 {.red}\n다음 줄\n끝 {.pink .bg-pink}";
const marksOf = (doc) => G.markSpans(doc.split("\n"), (_i, t) => { const m = N.parseMarks(t); return m ? [m.from, m.to] : null; });
test("속성 자리: 줄마다 parseMarks 자리를 문서 위치로", () => {
  const m = marksOf(DOC);
  assert.deepEqual(m.map((x) => DOC.slice(x.from, x.to)), [" {.red}", " {.pink .bg-pink}"]);
});
test("속성 커서: 속성 안·뒤로 오면 앞으로, 앞에서 → 는 다음 줄 처음으로", () => {
  const m = marksOf(DOC);
  const [a] = m;
  assert.equal(G.clampHead(0, a.to, m, DOC.length), a.from, "End·클릭으로 줄 끝");
  assert.equal(G.clampHead(0, a.from + 3, m, DOC.length), a.from, "속성 안");
  assert.equal(G.clampHead(a.from, a.to, m, DOC.length), a.to + 1, "→ 로 지나가기");
  assert.equal(G.clampHead(a.to + 1, a.to, m, DOC.length), a.from, "← 로 윗줄 끝");
  assert.equal(G.clampHead(0, 2, m, DOC.length), 2, "속성 밖은 그대로");
  const b = m[1];
  assert.equal(G.clampHead(b.from, b.to, m, DOC.length), b.from, "마지막 줄은 앞에 머문다");
});
test("속성 입력: 속성 뒤 글은 앞으로, 속성 앞 줄 바꿈은 뒤로(색은 원래 줄에)", () => {
  const m = marksOf(DOC);
  const [a] = m;
  assert.equal(G.guardInsert(a.to, "가", m), a.from);
  assert.equal(G.guardInsert(a.from, "\n", m), a.to);
  assert.equal(G.guardInsert(a.from, "가", m), a.from);
  assert.equal(G.guardInsert(3, "\n", m), 3);
  const t = DOC.slice(0, a.to) + "\n" + DOC.slice(a.to);
  assert.equal(t.split("\n")[0], "빨간 문단 {.red}", "Enter 를 앞에서 눌러도 첫 줄 속성 그대로");
});
test("속성 지우기: 다음 줄 처음 Backspace → 두 줄 잇고 속성은 이은 줄 끝", () => {
  const m = marksOf(DOC);
  const [a] = m;
  const g = G.guardDelete(DOC, a.to, a.to + 1, m);
  assert.equal(applyChanges(DOC, g.changes), "빨간 문단다음 줄 {.red}\n끝 {.pink .bg-pink}");
  assert.equal(g.anchor, a.from);
});
test("속성 지우기: 속성만 지우려 함(Delete) → 다음 줄과 잇기, 마지막 줄이면 막기", () => {
  const m = marksOf(DOC);
  const [a, b] = m;
  assert.equal(applyChanges(DOC, G.guardDelete(DOC, a.from, a.to, m).changes), "빨간 문단다음 줄 {.red}\n끝 {.pink .bg-pink}");
  assert.deepEqual(G.guardDelete(DOC, b.from, b.to, m), { block: true });
});
test("속성 지우기: 이을 줄에 속성이 있으면 원래 줄 속성을 남긴다", () => {
  const d = "가 {.red}\n나 {.blue}";
  const m = marksOf(d);
  const g = G.guardDelete(d, m[0].to, m[0].to + 1, m);
  assert.equal(applyChanges(d, g.changes), "가나 {.red}");
});
test("속성 지우기: 글에서 속성 안까지 걸치면 속성 앞까지만, 다른 지우기는 그대로", () => {
  const m = marksOf(DOC);
  const [a] = m;
  const g = G.guardDelete(DOC, 2, a.from + 2, m);
  assert.equal(applyChanges(DOC, g.changes).split("\n")[0], "빨간 {.red}");
  assert.equal(G.guardDelete(DOC, 0, 2, m), null);
  assert.equal(G.guardDelete(DOC, 0, DOC.length, m), null, "전체 지우기는 그대로");
});
test("속성 지키기: 편집기에 atomic range·거르개·Enter 가 붙고, 커서 줄에서도 속성은 숨김(원문 수정 끔)", () => {
  const lp = read("web/js/blocks/livepreview.js");
  assert.match(lp, /EditorView\.atomicRanges\.of/);
  assert.match(lp, /EditorState\.transactionFilter\.of/);
  assert.match(lp, /if \(mk && mk\[1\] > mk\[0\] && !raw\) out\.push\(hideDeco\.range/);
  assert.match(lp, /return \[lpField, lineDecos, markFilter, markAtoms, enterKey,/);
  const app = read("web/js/app.js");
  assert.match(app, /localStorage\.getItem\("odyssey\.rawEdit"\) === "1"/);
  assert.match(app, /"원문 수정 끄기" : "원문 수정 켜기"/);
  assert.match(app, /sw\("set-raw-edit"/); // 설정 창 갈래 배치 뒤 스위치(2026-10-25)
});

// ---------- 5 보탬) 발췌 글에서 {.…} 속성 빼기 ----------
test("발췌: 홈 카드·찾기 발췌 글에서 줄 끝 속성을 뺀다", () => {
  assert.equal(P.snippetOf("음 {.pink .bg-pink}\n둘째"), "음");
  assert.equal(P.snippetOf("# 제목 {.red}"), "제목");
  assert.equal(P.snippetOf("값 {중괄호} 그대로"), "값 {중괄호} 그대로");
  const items = P.finderItems("음", { recent: [], search: () => [{ path: "가.md", matches: [{ text: "음 {.pink .bg-pink}", line: 0 }] }], suggest: () => [] });
  assert.equal(items.find((x) => x.path === "가.md").sub, "음");
});

await run();
