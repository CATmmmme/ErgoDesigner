// 3차 B 노션식 블록 시험: 줄 끝 색 표시 읽기·쓰기, 넓힌 바꾸기(코드·토글 제목·페이지), 여러 블록 옮기기·복제·삭제·바꾸기·색,
// 콜아웃 아이콘, 목차·진행도, 카드 줄, 서식 감싸기, AI 부탁 글, 수식(MathML)·도식(SVG) 그리기와 XSS, 읽기 화면 HTML, 실시간 미리보기 분석.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const N = await import(web("blocks/notion.js"));
const X = await import(web("blocks/mdext.js"));
const L = await import(web("blocks/livescan.js"));
const D = await import(web("blocks/diagram.js"));
const S = await import(web("blocks/slashmenu.js"));
const E = await import(web("blocks/exportcss.js"));
const { renderMarkdown } = await import(web("markdown.js"));

const html = (t) => renderMarkdown(t, { resolve: (x) => (x === "있음" ? "있음.md" : x === "a.pdf" ? "a.pdf" : null) }).html;

// 아주 작은 가짜 DOM — 그리기 함수가 만든 요소·속성·글을 그대로 모은다(innerHTML 은 없다: 쓰면 바로 실패)
class FakeEl {
  constructor(tag, ns, doc) { this.tagName = tag; this.ns = ns; this.attrs = {}; this.children = []; this._text = ""; this.ownerDocument = doc; this.className = ""; }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  getAttribute(k) { return this.attrs[k]; }
  append(...k) { for (const c of k) this.children.push(typeof c === "string" ? Object.assign(new FakeEl("#text", null, this.ownerDocument), { _text: c }) : c); }
  replaceChildren(...k) { this.children = []; this._text = ""; this.append(...k); }
  set textContent(v) { this.children = []; this._text = String(v); }
  get textContent() { return this._text + this.children.map((c) => c.textContent).join(""); }
  set innerHTML(_) { throw new Error("innerHTML 을 쓰면 안 된다"); }
  all() { return [this, ...this.children.flatMap((c) => c.all())]; }
}
class FakeDoc {
  createElementNS(ns, tag) { return new FakeEl(tag, ns, this); }
  createElement(tag) { return new FakeEl(tag, null, this); }
}
const fakeBox = () => { const d = new FakeDoc(); return d.createElement("div"); };
const BAD_TAGS = new Set(["script", "foreignobject", "iframe", "object", "embed", "a", "image", "use", "style", "img", "animate", "set"]);
const assertSafeTree = (root) => {
  for (const e of root.all()) {
    assert.ok(!BAD_TAGS.has(String(e.tagName).toLowerCase()), "위험 요소: " + e.tagName);
    for (const k of Object.keys(e.attrs)) {
      assert.ok(!/^on/i.test(k), "on* 속성: " + k);
      assert.ok(!/^(href|xlink:href|src|style)$/i.test(k), "주소·스타일 속성: " + k);
    }
  }
};

const XSS = ["<script>alert(1)</script>", "<img src=x onerror=alert(1)>", "javascript:alert(1)", "\"><svg onload=alert(1)>", "</text><script>x</script>"];

// ---------- 색 표시 ----------
test("색 표시 읽기: 글자·배경·카드 종류·맞춤·폭, ^id 앞도 된다, 모르는 글자는 표시가 아니다", () => {
  const m = N.parseMarks("빨간 글 {.red .bg-yellow}");
  assert.equal(m.fg, "red"); assert.equal(m.bg, "yellow");
  assert.equal(N.parseMarks("문단 {.blue} ^abc").fg, "blue");
  assert.equal(N.parseMarks("![[a.png]] {.w-50 .center}").width, "w-50");
  assert.equal(N.parseMarks("글 {.onclick}"), null);
  assert.equal(N.parseMarks("글 {.red} 뒤에 더"), null);
  assert.equal(N.parseMarks("{.red}").fg, "red");
  assert.equal(N.stripMarks("굵게 {.green}").text, "굵게");
});

test("색 쓰기: 바꾸기·지우기(default)·순서 고정·^id 보존", () => {
  assert.equal(N.setLineColor("글", { fg: "red" }), "글 {.red}");
  assert.equal(N.setLineColor("글 {.red}", { bg: "blue" }), "글 {.red .bg-blue}");
  assert.equal(N.setLineColor("글 {.red .bg-blue}", { fg: "default" }), "글 {.bg-blue}");
  assert.equal(N.setLineColor("글 {.bg-blue}", { bg: "default" }), "글");
  assert.equal(N.setLineColor("글 ^id1", { fg: "pink" }), "글 {.pink} ^id1");
  assert.equal(N.writeMarks("글", ["center", "red", "page"]), "글 {.red .page .center}");
  assert.equal(N.NC_COLORS.length, 10);
});

test("블록 색: 첫 줄에만 달고 머리말·구분선은 건너뛴다", () => {
  const t = "---\na: 1\n---\n# 제목\n\n- 하나\n- 둘\n\n---";
  const out = N.colorBlocks(t, [0, 3, 5, 8], { fg: "red" });
  const ls = out.split("\n");
  assert.equal(ls[0], "---"); assert.equal(ls[3], "# 제목 {.red}"); assert.equal(ls[5], "- 하나 {.red}"); assert.equal(ls[6], "- 둘"); assert.equal(ls[8], "---");
  assert.deepEqual(N.lineColor(ls[3]), { fg: "red", bg: null });
});

// ---------- 넓힌 바꾸기 ----------
test("바꾸기: Ctrl+Alt+0~9 자리(노션 순서)", () => {
  assert.deepEqual(N.CTRL_ALT_DIGIT, { 0: "text", 1: "h1", 2: "h2", 3: "h3", 4: "todo", 5: "bullet", 6: "number", 7: "toggle", 8: "code", 9: "page" });
});

test("바꾸기: 문단 → 코드 → 문단, 색 표시는 따라간다", () => {
  const a = N.turnIntoEx("let a = 1 {.red}", 0, "code");
  assert.equal(a.text, "``` {.red}\nlet a = 1\n```");
  const b = N.turnIntoEx(a.text, 0, "text");
  assert.equal(b.text, "let a = 1 {.red}");
  const c = N.turnIntoEx(a.text, 0, "h2");
  assert.equal(c.text, "## let a = 1 {.red}");
});

test("바꾸기 → 코드: 안에 ``` 가 있으면 더 긴 펜스로 감싸 한 코드 블록", async () => {
  const { parseBlocks } = await import(web("blocks/model.js"));
  const t = N.turnIntoEx("> ```\n> hello\n> ```", 0, "code").text;
  assert.equal(t, "````\n```\nhello\n```\n````");
  assert.deepEqual(parseBlocks(t).blocks.map((b) => b.kind), ["code"]);
});

test("바꾸기: 토글 제목 1~3·페이지 카드·토글 제목 → 콜아웃", () => {
  const a = N.turnIntoEx("제목 글", 0, "toggle-h2");
  assert.match(a.text, /^> \[!toggle-h2\][+-] 제목 글/);
  assert.equal(N.blockTypeEx({ kind: "callout", callout: "toggle-h2" }), "toggle-h2");
  const b = N.turnIntoEx(a.text, 0, "toggle-h1");
  assert.match(b.text, /^> \[!toggle-h1\][+-] 제목 글/);
  const c = N.turnIntoEx(b.text, 0, "callout");
  assert.match(c.text, /^> \[!note\] 제목 글/);
  const p = N.turnIntoEx("새 [기획] 글", 0, "page");
  assert.equal(p.text, "[[새 기획 글]] {.page}");
  assert.equal(N.cardOf(p.text).type, "page");
  const i = N.turnIntoEx("> [!tip|🔥] 불\n> 속", 0, "toggle-h3");
  assert.match(i.text, /^> \[!toggle-h3\|🔥\]\+ 불/);
});

// ---------- 여러 블록 ----------
const MULTI = "# 가\n\n문단 나\n\n- 다1\n- 다2\n\n끝 라";
test("여러 블록: 맨 위 층 고르기", () => {
  assert.deepEqual(N.topBlocksIn(MULTI, 1, 5).map((b) => b.start), [2, 4, 5]); // 목록 항목은 한 줄씩 블록
});
test("여러 블록: 위·아래로 옮기기(이어진 세 블록)", () => {
  const r = N.moveBlocks(MULTI, [2, 4, 5], -1);
  assert.equal(r.text, "문단 나\n\n- 다1\n- 다2\n\n# 가\n\n끝 라");
  assert.deepEqual(r.starts, [0, 2, 3]);
  const d = N.moveBlocks(MULTI, [2, 4, 5], 1);
  assert.equal(d.text, "# 가\n\n끝 라\n\n문단 나\n\n- 다1\n- 다2");
  assert.deepEqual(N.moveBlocks(MULTI, [0], -1).text, MULTI);
});
test("여러 블록: 복제·삭제·한꺼번에 바꾸기·색", () => {
  const dup = N.duplicateBlocks(MULTI, [0, 2]);
  assert.equal(dup.text, "# 가\n\n문단 나\n\n# 가\n\n문단 나\n\n- 다1\n- 다2\n\n끝 라");
  assert.deepEqual(dup.starts, [4, 6]);
  const del = N.deleteBlocks(MULTI, [2, 4, 5]);
  assert.equal(del.text, "# 가\n\n끝 라");
  assert.equal(del.line, 2);
  const tb = N.turnBlocks(MULTI, [2, 7], "h3");
  assert.match(tb.text, /### 문단 나/); assert.match(tb.text, /### 끝 라/);
  assert.equal(N.colorBlocks(MULTI, [0, 7], { bg: "gray" }).split("\n")[7], "끝 라 {.bg-gray}");
  assert.equal(N.deleteBlocks("# 하나", [0]).text, "");
});
test("여러 블록: 붙은 목록 항목을 바꿔도 블록마다 따로·고른 것만 다시 고름(결함 찾기 2026-11-19)", () => {
  const src = "- a\n- b\n\n문단";
  const t = N.turnBlocks(src, [0, 1], "text");
  assert.equal(t.text, "a\n\nb\n\n문단");
  assert.deepEqual(t.starts, [0, 2]);
  assert.equal(N.deleteBlocks(t.text, t.starts).text, "문단");
  const q = N.turnBlocks(src, [0, 1], "quote");
  assert.equal(q.text, "> a\n\n> b\n\n문단");
  assert.deepEqual(q.starts, [0, 2]);
  for (const id of ["toggle", "callout"]) {
    const r = N.turnBlocks(src, [0, 1], id);
    assert.deepEqual(N.topBlocksIn(r.text, 0, 99).map((b) => b.kind), ["callout", "callout", "paragraph"], id);
    assert.deepEqual(r.starts, [0, 2], id);
  }
  // 고르지 않은 목록 항목 뒤에 붙은 본문은 그 항목의 이어 쓰기가 되지 않게
  const l = N.turnBlocks("- x\n- a", [1], "text");
  assert.equal(l.text, "- x\n\na");
  assert.deepEqual(l.starts, [2]);
});

// ---------- 콜아웃 아이콘 ----------
test("콜아웃 아이콘: 읽기·달기·떼기, 괄호·줄바꿈은 걸러 넣는다", () => {
  assert.equal(N.calloutIcon("> [!note|💡]+ 제목"), "💡");
  assert.equal(N.calloutIcon("> [!note] 제목"), null);
  assert.equal(N.setCalloutIcon("> [!note]- 제목", "🔥"), "> [!note|🔥]- 제목");
  assert.equal(N.setCalloutIcon("> [!note|🔥]- 제목", ""), "> [!note]- 제목");
  assert.equal(N.setCalloutIcon("> [!note] 제목", "a]|[b\n"), "> [!note|ab] 제목");
  assert.equal(N.setCalloutIcon("그냥 줄", "x"), null);
});

// ---------- 목차·진행도 ----------
test("목차: 제목 1~3 + 토글 제목, 펜스 안은 뺀다, 표시·^id 는 지운다", () => {
  const t = "# 하나 {.red}\n\n```\n# 코드 속\n```\n\n## 둘 ^abc\n\n#### 넷\n\n> [!toggle-h3]+ 셋\n> 속";
  assert.deepEqual(N.tocEntries(t), [{ level: 1, text: "하나", line: 0 }, { level: 2, text: "둘", line: 6 }, { level: 3, text: "셋", line: 10 }]);
});
test("진행도: 펜스·머리말 밖 할 일만, 인용 안도 센다", () => {
  const t = "---\nx: - [ ] 아님\n---\n- [ ] 가\n- [x] 나\n  - [X] 다\n```\n- [ ] 코드\n```\n> - [ ] 인용";
  assert.deepEqual(N.taskProgress(t), { done: 2, total: 4 });
});

// ---------- 카드 줄 ----------
test("카드 줄: 끼움·그림·파일·페이지·북마크", () => {
  assert.equal(N.cardOf("![[노트]]").type, "embed");
  assert.equal(N.cardOf("![[노트#^abc]]").sub, "^abc");
  assert.equal(N.cardOf("![[a.png]] {.w-50 .center}").type, "image");
  assert.equal(N.cardOf("![[a.pdf]]").type, "file");
  assert.equal(N.cardOf("![[노트]] {.file}").type, "file");
  assert.equal(N.cardOf("[[페이지|별칭]] {.page}").title, "별칭");
  assert.equal(N.cardOf("[[페이지]]"), null);
  assert.equal(N.cardOf("[제목](https://a.b/c) {.bookmark}").url, "https://a.b/c");
  assert.equal(N.cardOf("https://a.b {.bookmark}").url, "https://a.b");
  assert.equal(N.cardOf("글 [[a]] {.page}"), null);
  assert.deepEqual(N.bookmarkParts("https://Ex.COM/p?q=1"), { scheme: "https", host: "ex.com", path: "/p?q=1" });
  assert.equal(N.bookmarkParts("javascript:alert(1)"), null);
});

// ---------- 서식 감싸기 ----------
test("서식: 굵게·밑줄·취소선·코드 감싸기와 다시 누르면 풀기, 링크", () => {
  const t = "가 나다 라";
  const b = N.wrapEdit(t, 2, 4, "bold");
  assert.deepEqual(b, { from: 2, to: 4, insert: "**나다**", selFrom: 4, selTo: 6 });
  const t2 = "가 **나다** 라";
  assert.deepEqual(N.wrapEdit(t2, 4, 6, "bold"), { from: 2, to: 8, insert: "나다", selFrom: 2, selTo: 4 });
  assert.equal(N.wrapEdit(t, 2, 4, "underline").insert, "<u>나다</u>");
  assert.equal(N.wrapEdit(t, 2, 4, "strike").insert, "~~나다~~");
  assert.equal(N.wrapEdit("~~나다~~", 0, 6, "strike").insert, "나다");
  assert.equal(N.wrapEdit(t, 2, 4, "code").insert, "`나다`");
  assert.equal(N.wrapEdit(t, 2, 4, "link").insert, "[나다]()");
  assert.equal(N.wrapEdit("https://x.y", 0, 11, "link").insert, "[](https://x.y)");
});

// ---------- / 메뉴 ----------
test("/ 메뉴: 2차 15가지 + 3차 14가지(도식 짧은 문법·계산식 포함) + 카드 2 + 속성 = 32, id 겹침 없음", () => {
  assert.equal(S.SLASH_ITEMS.length, 32);
  assert.equal(new Set(S.SLASH_ITEMS.map((x) => x.id)).size, 32);
  for (const id of ["toggle-h1", "toggle-h2", "toggle-h3", "toc", "page", "bookmark", "image", "file", "math", "calc", "mermaid", "diagram", "button", "progress"]) assert.ok(S.SLASH_ITEMS.some((x) => x.id === id), id);
});

// ---------- 수식 ----------

// ---------- 도식 ----------
test("도식 읽기: 순서도(모양·화살표 이름표·&·이어 쓰기), 무시한 줄 알림", () => {
  const d = D.parseDiagram("graph LR\n  A[시작] -->|예| B{판단}\n  B --> C((끝)) & D>깃발]\n  A-.->B ==> E\n  click A callback\n  style A fill:#f00");
  assert.equal(d.type, "flow"); assert.equal(d.dir, "LR");
  const ids = d.nodes.map((n) => n.id).sort();
  assert.deepEqual(ids, ["A", "B", "C", "D", "E"]);
  assert.equal(d.nodes.find((n) => n.id === "B").shape, "diamond");
  assert.equal(d.nodes.find((n) => n.id === "C").shape, "circle");
  assert.ok(d.edges.some((e) => e.from === "A" && e.to === "B" && e.label === "예"));
  assert.ok(d.edges.some((e) => e.from === "B" && e.to === "E" && e.kind === "thick"));
  assert.ok(d.notes.length >= 2);
  const L2 = D.layoutDiagram(d);
  assert.ok(L2.width > 0 && L2.height > 0);
});
test("도식 읽기: 순서 도식·원 그래프·모르는 종류", () => {
  const s = D.parseDiagram("sequenceDiagram\n  participant A as 사용자\n  A->>B: 안녕\n  B-->>A: 응\n  Note over A,B: 메모");
  assert.equal(s.type, "sequence");
  assert.deepEqual(s.parts.map((p) => p.id), ["A", "B"]);
  assert.equal(s.parts[0].label, "사용자");
  assert.equal(s.steps.filter((x) => x.kind === "msg").length, 2);
  const p = D.parseDiagram("pie title 비율\n  \"가\" : 3\n  \"나\" : 1");
  assert.equal(p.type, "pie"); assert.equal(p.title, "비율"); assert.equal(p.slices.length, 2);
  assert.equal(D.parseDiagram("gantt\n  title x").type, "unknown");
});
test("도식 XSS: 이름표·제목·참가자에 넣은 태그는 글자로만, SVG 안 위험 요소·on*·주소 속성 없음", () => {
  for (const x of XSS) {
    const q = x.replace(/[\[\]{}()|"]/g, "");
    for (const src of [
      `graph TD\n  A["${q}"] -->|${q}| B(${q})`,
      `sequenceDiagram\n  participant A as ${q}\n  A->>B: ${q}\n  Note over A: ${q}`,
      `pie title ${q}\n  "${q}" : 1`,
      `flowchart LR\n  click A "javascript:alert(1)"\n  A --> B`,
      `${q}\n  A --> B`,
    ]) {
      const box = fakeBox();
      D.renderDiagram(box, src);
      assertSafeTree(box);
    }
  }
  const box = fakeBox();
  const r = D.renderDiagram(box, "graph TD\n  A[\"<img src=x onerror=alert(1)>\"] --> B");
  assert.equal(r.ok, true);
  assert.match(box.textContent, /<img src=x onerror=alert\(1\)>/);
});

// ---------- 읽기 화면 HTML ----------
test("읽기 화면: 색 표시는 숨기고 클래스로(문단·제목·목록·인용)", () => {
  assert.equal(html("빨간 글 {.red}"), '<p class="nc-fg-red" data-line="0">빨간 글</p>');
  assert.match(html("## 제목 {.bg-blue}"), /<h2 class="nc-bg-blue"[^>]*>제목<\/h2>/);
  assert.match(html("- 항목 {.green}"), /<li class="nc-fg-green"[^>]*>항목<\/li>/);
  assert.match(html("> 인용 {.purple}"), /<blockquote class="nc-fg-purple"/);
  assert.match(html("글 {.onclick} 그대로"), /글 \{\.onclick\} 그대로/);
});
test("읽기 화면: 콜아웃 아이콘·토글 제목·카드·위젯 자리", () => {
  assert.match(html("> [!note|💡] 콜아웃\n> 속"), /<span class="callout-icon">💡<\/span>콜아웃/);
  assert.match(html("> [!toggle-h2]+ 토글 제목\n> 속"), /<details class="callout is-foldable toggle-heading th2"[^>]*open><summary class="callout-title">토글 제목<\/summary>/);
  assert.match(html("[[있음]] {.page}"), /class="internal-link nb-page-card" data-href="있음"/);
  assert.match(html("[[없음]] {.page}"), /nb-page-card is-unresolved/);
  assert.match(html("[사이트](https://example.com/a) {.bookmark}"), /<a class="external-link nb-bookmark" href="https:\/\/example\.com\/a" target="_blank" rel="noopener noreferrer">/);
  assert.match(html("![[그림.png]] {.w-50 .center}"), /nb-card-image nb-w-50 nb-align-center/);
  assert.match(html("![[a.pdf]] {.file}"), /nb-file-card[\s\S]*data-vault-file="a\.pdf"/);
  assert.match(html("```toc\n```"), /<div class="nb-widget nb-fence-toc" data-nb="toc"/);
  assert.match(html("```progress\n```"), /data-nb="progress"/);
  assert.match(html("```mermaid\ngraph TD\nA-->B\n```"), /data-nb="mermaid"[^>]*><pre class="nb-src">graph TD\nA--&gt;B<\/pre>/);
  // 다른 앱처럼 원문 줄은 남는다 — 표시 없는 끼움은 원래 길
  assert.doesNotMatch(html("![[노트]]"), /nb-card/);
});
test("읽기 화면 XSS: 카드·색·위젯·아이콘·가짜 클래스", () => {
  const cases = [
    "[나쁨](javascript:alert(1)) {.bookmark}",
    "[x](data:text/html,<script>alert(1)</script>) {.bookmark}",
    "[[<img src=x onerror=alert(1)>]] {.page}",
    "![[<svg onload=alert(1)>.png]] {.w-50}",
    "> [!note|<img src=x onerror=alert(1)>] 제목\n> 속",
    "> [!note|\"><script>alert(1)</script>] 제목",
    "```mermaid\ngraph TD\nA[<script>alert(1)</script>]-->B\n```",
    "```toc\n<script>alert(1)</script>\n```",
    "<span class=\"nb-widget nc-fg-red\" data-nb=\"toc\">가짜</span>",
    "<p class=\"nb-rendered\">x</p> {.red}",
    "$$\n\\text{<script>alert(1)</script>}\n$$",
  ];
  for (const c of cases) {
    const h = html(c);
    // 실제 태그·속성만 뜯어 본다(escape 된 글 속 "onerror=" 는 글일 뿐)
    const tagRe = /<([a-zA-Z][a-zA-Z0-9-]*)((?:\s+[^\s="'<>\/]+(?:="[^"]*")?)*)\s*\/?>/g;
    let m;
    while ((m = tagRe.exec(h))) {
      assert.ok(!["script", "iframe", "object", "embed", "svg", "math", "style"].includes(m[1].toLowerCase()), c + " → " + h);
      for (const a of m[2].matchAll(/\s([^\s="'<>\/]+)(?:="([^"]*)")?/g)) {
        assert.ok(!/^on/i.test(a[1]), c + " → " + h);
        if (/^(href|src)$/i.test(a[1])) assert.ok(!/^\s*(javascript|data|vbscript):/i.test(a[2] || ""), c + " → " + h);
      }
    }
  }
  assert.doesNotMatch(html("<span class=\"nb-widget\" data-nb=\"toc\">x</span>"), /nb-widget/);
});

// ---------- mdext ----------
test("mdext: 표시 → 클래스, 콜아웃 머리 읽기, 위젯 펜스 이름", () => {
  assert.deepEqual(X.markAttr("글 {.red .bg-blue}"), { text: "글", cls: " nc-fg-red nc-bg-blue" });
  assert.deepEqual(X.markAttr("글"), { text: "글", cls: "" });
  assert.deepEqual(X.calloutHead("[!Tip|🔥]- 제목"), { kind: "tip", icon: "🔥", fold: "-", title: "제목" });
  assert.deepEqual([...X.NB_FENCES].sort(), ["diagram", "mermaid", "progress", "toc"]);
});

// ---------- 실시간 미리보기 분석 ----------
test("실시간 미리보기: 블록 색은 블록 모든 줄에, 표시 자리는 숨김", () => {
  const t = "> [!note|💡]+ 제목 {.bg-yellow}\n> 속 줄";
  const s = L.scanDoc(t);
  assert.equal(s.info[0].bg, "yellow"); assert.equal(s.info[1].bg, "yellow");
  assert.equal(s.info[0].icon, "💡");
  const o = L.lineOps(s.lines[0], s.info[0]);
  assert.ok(o.cls.includes("nc-bg-yellow"));
  assert.ok(o.hide.some(([a, b]) => s.lines[0].slice(a, b).includes("{.bg-yellow}")));
  const head = o.widgets.find((w) => w.type === "callout-head");
  assert.equal(head.icon, "💡"); assert.equal(head.empty, false);
});
test("실시간 미리보기: 토글 제목·카드·위젯 펜스·수식 자리", () => {
  const t = "> [!toggle-h1]+ \n> 속\n\n[[있음]] {.page}\n\n```toc\n```\n\n```mermaid\ngraph TD\nA-->B\n```\n\n$$\nx^2\n$$\n\n```progress\n```";
  const s = L.scanDoc(t);
  const o = L.lineOps(s.lines[0], s.info[0]);
  assert.ok(o.cls.includes("cm-lp-toggleh") && o.cls.includes("cm-lp-th1"));
  assert.equal(o.widgets[0].empty, true);
  assert.equal(s.info[3].card.type, "page");
  assert.deepEqual(s.regions.map((r) => r.type).sort(), ["math", "mermaid", "progress", "toc"]);
  assert.equal(s.regions.find((r) => r.type === "math").source, "x^2");
});
test("실시간 미리보기: 밑줄 <u> 는 태그를 숨기고 꾸민다", () => {
  const r = L.inlineOps("가 <u>밑줄</u> 나");
  assert.ok(r.marks.some(([a, b, c]) => c === "cm-lp-u" && "가 <u>밑줄</u> 나".slice(a, b) === "밑줄"));
  assert.equal(r.hide.length, 2);
});

// ---------- 내보내기 CSS ----------
test("내보내기 CSS: 값은 var() 만(hex·px 없음), 10색 변수 모두 읽어 간다", () => {
  assert.doesNotMatch(E.BLOCKS_EXPORT_CSS, /#[0-9a-f]{3,8}\b/i);
  assert.doesNotMatch(E.BLOCKS_EXPORT_CSS, /\d+px/);
  for (const c of ["gray", "brown", "orange", "yellow", "green", "blue", "purple", "pink", "red"]) {
    assert.ok(E.BLOCKS_EXPORT_VARS.includes(`--c-${c}`) && E.BLOCKS_EXPORT_VARS.includes(`--c-${c}-bg`), c);
    assert.match(E.BLOCKS_EXPORT_CSS, new RegExp(`\\.nc-fg-${c}\\{color:var\\(--c-${c}\\)\\}`));
  }
  assert.doesNotMatch(E.BLOCKS_EXPORT_CSS, /nb-src\{display:none\}/); // 내보내기에선 원문을 보인다(빈 것만 숨김)
});

await run();
