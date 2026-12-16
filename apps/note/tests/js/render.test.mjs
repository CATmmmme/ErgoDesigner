import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const { renderMarkdown } = await import(web("markdown.js"));
const { sanitizeHtml, safeUrl } = await import(web("sanitize.js"));

const html = (t) => renderMarkdown(t, { resolve: (x) => (x === "있음" ? "있음.md" : null) }).html;
// 실제 태그만 뜯어 본다(escape 된 글 속의 "onerror=" 는 글일 뿐이라 괜찮다)
const noDanger = (h) => {
  const tagRe = /<([a-zA-Z][a-zA-Z0-9-]*)([^<>]*)>/g;
  let m;
  while ((m = tagRe.exec(h))) {
    const name = m[1].toLowerCase();
    assert.ok(!["script", "iframe", "object", "embed", "svg", "style", "math", "base", "meta", "link"].includes(name), "위험 태그: " + h);
    const attrRe = /\s([^\s="'<>]+)(?:\s*=\s*"([^"]*)")?/g;
    let a;
    while ((a = attrRe.exec(m[2]))) {
      assert.ok(!/^on/i.test(a[1]), "on* 속성: " + h);
      if (/^(href|src|data-vault-src|data-href)$/i.test(a[1]) && a[2] !== undefined) {
        const v = a[2].replace(/&#x([0-9a-f]+);/gi, (_, x) => String.fromCharCode(parseInt(x, 16))).replace(/[\s\u0000-\u001f]/g, "");
        assert.ok(!/^(javascript|vbscript|data):/i.test(v), "위험 주소: " + h);
      }
    }
  }
};

// XSS 사례
const XSS = [
  "<script>alert(1)</script>",
  "<img src=x onerror=alert(1)>",
  '<a href="javascript:alert(1)">x</a>',
  '<a href="jav&#x61;script:alert(1)">x</a>',
  '<a href="  java\tscript:alert(1)">x</a>',
  "<svg onload=alert(1)><circle/></svg>",
  '<iframe src="https://evil"></iframe>',
  "<div style=\"background:url(javascript:alert(1))\" onclick=\"x()\">d</div>",
  "<scr<script>ipt>alert(1)</script>",
  '<math><mi xlink:href="javascript:alert(1)">x</mi></math>',
  "<a href=\"data:text/html;base64,PHNjcmlwdD5hbGVydCgxKTwvc2NyaXB0Pg==\">d</a>",
  "<details open ontoggle=alert(1)>",
  "<IMG SRC=JaVaScRiPt:alert(1)>",
  "<style>body{display:none}</style>",
  "<!-- <script>alert(1)</script> -->",
];

test("정화기: XSS 사례 15개 모두 막음", () => {
  for (const x of XSS) noDanger(sanitizeHtml(x));
});

test("마크다운 안 XSS(블록·줄 안·링크)도 막음", () => {
  for (const x of XSS) noDanger(html(x));
  for (const x of XSS) noDanger(html("앞 글 " + x + " 뒤 글"));
  noDanger(html("[눌러](javascript:alert(1))"));
  noDanger(html("![그림](javascript:alert(1))"));
  noDanger(html("<javascript:alert(1)>"));
  noDanger(html("[[a\" onmouseover=\"alert(1)]]"));
  noDanger(html("#태그\"onmouseover=alert(1)"));
});

test("허용 태그는 남는다·바깥 링크는 새 창 noopener", () => {
  const h = sanitizeHtml('<b>굵게</b> <a href="https://ex.com" title="t">링크</a> <kbd>Ctrl</kbd>');
  assert.match(h, /<b>굵게<\/b>/);
  assert.match(h, /<a href="https:\/\/ex.com" title="t" class="external-link" target="_blank" rel="noopener noreferrer">/);
  assert.match(h, /<kbd>Ctrl<\/kbd>/);
  assert.equal(safeUrl("mailto:a@b.c"), "mailto:a@b.c");
  assert.equal(safeUrl("vbscript:x"), null);
});

test("상속 속성 이름(constructor)은 허용 태그·언어가 아니다", async () => {
  const { highlight } = await import(web("highlight.js"));
  assert.equal(sanitizeHtml("<constructor x>ok</constructor><toString>t</toString>"), "okt");
  assert.equal(highlight("x<", "constructor"), "x&lt;");
  assert.equal(highlight("x", "__proto__"), "x");
});

test("setext 제목: 문단 다음 --- 는 h2, 빈 줄 뒤 --- 는 구분선, 밑줄에서 문단이 끝남", () => {
  assert.match(html("hello\n---"), /^<h2 [^>]*>hello<\/h2>$/);
  assert.match(html("hello\n===\nworld"), /^<h1 [^>]*>hello<\/h1><p [^>]*>world<\/p>$/);
  assert.match(html("a\n\n---"), /<hr /);
  assert.match(html("a\n* * *"), /<p [^>]*>a<\/p><hr /);
});

test("바깥 그림은 불러오지 않는다(추적 막기)", () => {
  assert.ok(!/src=/.test(sanitizeHtml('<img src="https://tracker/x.png">')));
  assert.match(html("![](https://tracker/x.png)"), /external-link/);
});

test("GFM: 표·할 일·코드 강조·취소선·형광·위키 링크·태그", () => {
  const h = html("| a | b |\n|---|:-:|\n| [[있음\\|별]] | `x|y` |\n\n- [ ] 일\n- [x] 끝\n\n```js\nconst a = 1;\n```\n~~지움~~ ==형광== [[없음]] #태그");
  assert.match(h, /<table>/);
  assert.match(h, /<th align="center">b<\/th>/);
  assert.match(h, /data-href="있음" href="#">별<\/a>/);
  assert.match(h, /<code>x\|y<\/code>/);
  assert.match(h, /type="checkbox" class="task-box" data-line="4"/);
  assert.match(h, /checked/);
  assert.match(h, /<span class="hl-kw">const<\/span>/);
  assert.match(h, /<del>지움<\/del>/);
  assert.match(h, /<mark>형광<\/mark>/);
  assert.match(h, /is-unresolved" data-href="없음"/);
  assert.match(h, /class="tag" data-tag="태그"/);
});

test("제목 목록·머리말은 본문에 안 나옴", () => {
  const r = renderMarkdown("---\ntitle: 숨김\n---\n# 하나\n## 둘\n본문");
  assert.deepEqual(r.headings.map((h) => [h.level, h.text, h.line]), [[1, "하나", 3], [2, "둘", 4]]);
  assert.ok(!r.html.includes("숨김"));
});

test("알림 블록·인용", () => {
  const h = html("> [!warning] 조심\n> 안\n\n> 그냥 인용");
  assert.match(h, /class="callout" data-callout="warning"/);
  assert.match(h, /<blockquote/);
});

// ---- 앱 사이 링크(R0726): `ergo://(note|pad|hub)/…` 만 통과 ----
const ERGO_OK = ["ergo://note/설계/축.md#하중", "ergo://pad/%EC%B6%95/a.odpad#r12", "ergo://hub/task/20261204-ab12", "ERGO://note/a.md"];
const ERGO_BAD = ["ergo:", "ergo:foo", "ergo://", "ergo://note", "ergo://note/", "ergo://viewer/a.dwg", "ergo:///note/a.md", "ergo:/note/a.md", "ergo://evil/note/a.md", "xergo://note/a.md", "ergo-x://note/a.md", "ergo://note/ "];
test("sanitize: safeUrl 은 ergo://(note|pad|hub)/ 꼴만 받는다", () => {
  for (const u of ERGO_OK) assert.equal(safeUrl(u), u, u);
  for (const u of ERGO_BAD) assert.equal(safeUrl(u), null, u);
  assert.equal(safeUrl("https://a.b/c"), "https://a.b/c"); // 옛 허용은 그대로
  assert.equal(safeUrl("javascript:alert(1)"), null);
  assert.equal(safeUrl("er\tgo://note/a.md"), null); // 지워야 ergo 가 되는 글은 링크가 아니다(결함 찾기 1회차 3)
  assert.equal(safeUrl("ergo://note/a&#x2e;md"), "ergo://note/a.md");
});
test("sanitize: <a href=ergo://…> 는 새 창 링크가 아니라 ergo-link", () => {
  const h = sanitizeHtml('<a href="ergo://note/a.md#h" onclick="x()">가</a>');
  assert.match(h, /^<a class="ergo-link" data-ergo="ergo:\/\/note\/a\.md#h" data-ergo-app="note" href="#">가<\/a>$/);
  assert.doesNotMatch(h, /target=|onclick|external-link/);
  assert.equal(sanitizeHtml('<a href="ergo://viewer/x">가</a>'), "<a>가</a>"); // 안 되는 주소는 href 를 버린다
  assert.equal(sanitizeHtml('<a href="ergo:foo">가</a>'), "<a>가</a>");
  assert.match(sanitizeHtml('<a href="https://a.b">가</a>'), /class="external-link" target="_blank"/); // 옛 동작 그대로
  assert.equal(sanitizeHtml('<img src="ergo://note/a.png">'), "<img>", "그림 src 는 ergo 도 막는다");
});
test("markdown: [이름](ergo://…) 는 ergo-link 조각, 그 밖의 ergo: 는 글만", () => {
  const h = html('[축 › 하중](ergo://note/%EC%B6%95.md#%ED%95%98%EC%A4%91) 와 [d = 42.3 mm](ergo://pad/a.odpad#r12 "패드 2026-12-04")');
  assert.match(h, /<a class="ergo-link" data-ergo="ergo:\/\/note\/%EC%B6%95\.md#%ED%95%98%EC%A4%91" data-ergo-app="note" href="#">축 › 하중<\/a>/);
  assert.match(h, /<a class="ergo-link" data-ergo="ergo:\/\/pad\/a\.odpad#r12" data-ergo-app="pad" href="#" title="패드 2026-12-04">d = 42\.3 mm<\/a>/);
  assert.doesNotMatch(h, /target="_blank"/);
  for (const bad of ["ergo://viewer/a.dwg", "ergo:foo", "ergo://note"]) {
    const g = html(`[글](${bad})`);
    assert.doesNotMatch(g, /<a /, bad);
    assert.match(g, /글/);
  }
  noDanger(html("[눌러](ergo://hub/task/x)\n\n![그림](ergo://pad/a.odpad)"));
  // 결함 찾기 1회차 11: 그림 표기 `![..](ergo://…)` 는 링크로 그리지 않고 쓴 글자 그대로(그림으로도 불러오지 않는다)
  const g = html("![그림](ergo://pad/a.odpad#r1)");
  assert.doesNotMatch(g, /ergo-link|<img|<a /);
  assert.match(g, /!\[그림\]\(ergo:\/\/pad\/a\.odpad#r1\)/);
  // 2회차 4: 제목·꺾쇠가 든 꼴도 쓴 글자 그대로
  const g2 = html('![그림](ergo://pad/a.odpad "이름표")');
  assert.doesNotMatch(g2, /<img|<a /);
  assert.ok(g2.includes('![그림](ergo://pad/a.odpad "이름표")') || g2.includes("![그림](ergo://pad/a.odpad &quot;이름표&quot;)"), g2);
  const g3 = html("![그림](<ergo://note/설계 초안.md>)");
  assert.doesNotMatch(g3, /<img|<a /);
  assert.ok(g3.includes("![그림](&lt;ergo://note/설계 초안.md&gt;)"), g3);
});
test("sanitize: ergo 링크의 공백은 %20 으로, 제어·서식 문자가 있으면 링크 거절(지워서 다른 주소로 읽지 않는다)", () => {
  assert.equal(safeUrl("ergo://note/설계 초안.md"), "ergo://note/설계%20초안.md");
  assert.equal(safeUrl("  ergo://note/a b.md  "), "ergo://note/a%20b.md", "양 끝 공백은 떼고");
  for (const bad of ["ergo://note/a\tb.md", "ergo://note/a\nb.md", "ergo://note/a\u0000b", "ergo://note/a\u202eb.md", "ergo://note/a\u200bb.md", "ergo://note/a\ufeffb", "er\ngo://note/a.md", "er\u0000go://note/a.md"])
    assert.equal(safeUrl(bad), null, JSON.stringify(bad));
  // 2회차 1: 보이는 글을 속이지 않는 서식 문자(ZWJ·ZWNJ·변형 선택자·태그 문자·소프트 하이픈)는 받는다 — 볼트 이름·👩‍🔧 같은 이모지 경로가 막히지 않게
  for (const ok of ["ergo://note/%F0%9F%91%A9\u200d%F0%9F%94%A7.md", "ergo://note/a\u200cb.md", "ergo://note/\u2764\ufe0f.md", "ergo://note/a\u{e0067}b.md", "ergo://note/a\u00adb.md"])
    assert.equal(safeUrl(ok), ok, JSON.stringify(ok));
  for (const bad of ["\u200e", "\u200f", "\u202a", "\u202d", "\u2066", "\u2069", "\u061c"])
    assert.equal(safeUrl("ergo://note/a" + bad + "b.md"), null, JSON.stringify(bad));
  // 꺾쇠 꼴 마크다운 링크
  const h = html("[초안](<ergo://note/설계 초안.md#제목 하나>) 끝");
  assert.match(h, /data-ergo="ergo:\/\/note\/설계%20초안\.md#제목%20하나"/);
  assert.match(h, />초안<\/a>/);
  const bad = html("[초안](<ergo://note/설계\u202e초안.md>)");
  assert.doesNotMatch(bad, /<a /);
});
test("markdown: 괄호·공백이 든 노트 이름도 부호화한 링크는 한 덩어리", () => {
  const h = html("[설계 (초안)](ergo://note/%EC%84%A4%EA%B3%84%20%28%EC%B4%88%EC%95%88%29.md) 끝");
  assert.match(h, /data-ergo="ergo:\/\/note\/%EC%84%A4%EA%B3%84%20%28%EC%B4%88%EC%95%88%29\.md"/);
  assert.match(h, /설계 \(초안\)<\/a> 끝/);
});

// ---- 요청함·자료실 링크는 R0739 로 걷었다 — 옛 글 속 `ergo://inbox|library` 는 링크가 아니다 ----
test("sanitize: ergo://inbox|library 는 받지 않는다(R0739)", () => {
  for (const u of ["ergo://inbox/20261205-143012-a1b2", "ergo://library/it-5d21c0aa", "ergo://library/it-5d21c0aa#출처", "ERGO://INBOX/20261205-143012-a1b2", "ergo://inbox/x"]) assert.equal(safeUrl(u), null, u);
  assert.equal(safeUrl("ergo://note/a.md"), "ergo://note/a.md", "note·pad·hub 는 그대로");
});
test("markdown·sanitize: 걷은 inbox·library 링크는 이름만 글자로 남는다", () => {
  const h = html("[요청](ergo://inbox/20261205-143012-a1b2) 과 [출처](ergo://library/it-5d21c0aa#%EC%B6%9C%EC%B2%98)");
  assert.doesNotMatch(h, /ergo-link|data-ergo/);
  assert.match(h, /요청/);
  assert.match(h, /출처/);
  noDanger(h);
  assert.equal(sanitizeHtml('<a href="ergo://inbox/20261205-143012-a1b2">가</a>'), "<a>가</a>");
  assert.equal(sanitizeHtml('<img src="ergo://library/it-5d21c0aa">'), "<img>");
});

await run();
