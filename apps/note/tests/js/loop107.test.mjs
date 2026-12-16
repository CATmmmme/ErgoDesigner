// 학술팀 107회 지적 재현(loop107 A.md 1~10번).
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

// 창을 띄우지 않고 표 보기를 부르기 위한 최소 DOM: 만든 요소와 건 이벤트를 기억한다(loop85 와 같은 꼴)
const made = [];
class E {
  constructor(t) { this.tagName = t; this.children = []; this.dataset = {}; this.ev = {}; this.attrs = {}; this.style = {}; this.classList = { add() {}, remove() {}, toggle() {} }; made.push(this); }
  setAttribute(k, v) { this.attrs[k] = v; }
  append(...x) { this.children.push(...x); }
  replaceChildren(...x) { this.children = x; }
  addEventListener(k, f) { this.ev[k] = f; }
  removeEventListener() {}
  replaceWith() {}
  remove() {}
  focus() {}
  querySelector() { return null; }
  getBoundingClientRect() { return { width: 100, height: 100 }; }
}
globalThis.Node = E;
globalThis.window = { addEventListener() {} };
globalThis.document = {
  documentElement: { style: {} }, body: new E("body"), activeElement: null,
  addEventListener() {}, removeEventListener() {},
  createElement: (t) => new E(t), createElementNS: (_, t) => new E(t), createTextNode: (t) => t,
};

const L = await import(web("links.js"));
const { inline } = await import(web("markdown.js"));
const K = "`";

// ---------- 1. 노트 이름 바꾸기가 캔버스 file 참조도 고친다 ----------
test("1: 캔버스 파일 노드 file 이 새 이름으로, 나머지 필드는 그대로", async () => {
  const { parseCanvas, canvasFileRefs } = await import(web("jsoncanvas.js"));
  const doc = { nodes: [
    { id: "n", type: "file", file: "A.md", subpath: "#h", x: 0, y: 0, width: 100, height: 100, color: "1", extra: { k: 1 } },
    { id: "t", type: "text", text: "[[A]] 와 [[C]]", x: 0, y: 0, width: 10, height: 10 },
    { id: "o", type: "file", file: "C.md", x: 0, y: 0, width: 10, height: 10 },
  ], edges: [], top: "keep" };
  const r = L.rewriteLinks(JSON.stringify(doc), "C.canvas", ["A.md", "C.md", "C.canvas"], new Map([["A.md", "B.md"]]), ["B.md", "C.md", "C.canvas"]);
  const back = parseCanvas(r.text);
  assert.deepEqual(canvasFileRefs(back), [{ file: "B.md", subpath: "#h" }, { file: "C.md", subpath: null }]);
  assert.equal(r.count, 2);
  assert.deepEqual(back.nodes[0].extra, { k: 1 });
  assert.equal(back.nodes[0].color, "1");
  assert.equal(back.top, "keep");
  assert.equal(back.nodes[1].text, "[[B]] 와 [[C]]");
  // 바뀔 것이 없으면 글을 그대로(서식 유지), 망가진 캔버스는 손대지 않는다
  const same = JSON.stringify(doc);
  assert.deepEqual(L.rewriteLinks(same, "C.canvas", ["A.md", "C.canvas"], new Map([["X.md", "Y.md"]]), ["A.md", "C.canvas"]), { text: same, count: 0 });
  assert.deepEqual(L.rewriteLinks("{망가짐", "C.canvas", ["A.md"], new Map([["A.md", "B.md"]]), ["B.md"]), { text: "{망가짐", count: 0 });
});

// ---------- 2. 노트 자체를 옮겨도 상대 위키 링크가 원래 대상을 가리킨다 ----------
test("2: 옮긴 노트의 [[./A]] 는 옛 대상 old/A.md 를 그대로 가리킨다", () => {
  const a = ["old/S.md", "old/A.md", "new/A.md"], b = ["new/S.md", "old/A.md", "new/A.md"];
  for (const [src, want] of [["[[./A]]", "[[../old/A]]"], ["![[./A#제목|별]]", "![[../old/A#제목|별]]"]]) {
    const r = L.rewriteLinks(src, "old/S.md", a, new Map([["old/S.md", "new/S.md"]]), b, "new/S.md");
    assert.equal(r.text, want);
    assert.equal(r.count, 1);
    assert.equal(L.makeResolver(b).resolve(L.extractLinks(r.text)[0].target, "new/S.md"), "old/A.md");
  }
  // 상대가 아닌 위키 링크는 그대로
  assert.equal(L.rewriteLinks("[[A]]", "old/S.md", a, new Map([["old/S.md", "new/S.md"]]), b, "new/S.md").count, 0);
});

// ---------- 3. CSV 바깥 바뀜 뒤 구분자·줄바꿈을 다시 잰다 ----------
test("3: setText 로 ; 구분·CRLF 글이 오면 2×2 표, 칸 고치기가 다른 열을 지우지 않는다", async () => {
  const { sheetView } = await import(web("fileview.js"));
  const v = sheetView({ path: "x.csv", text: "a,b\n", onChange() {} });
  v.setText("a;b\r\nc;d\r\n");
  const t = made.filter((e) => e.tagName === "table").at(-1);
  assert.deepEqual(t.children.map((r) => r.children.slice(1).map((c) => c.textContent)), [["a", "b"], ["c", "d"]]);
  t.ev.input({ target: { closest: () => ({ dataset: { r: "0", c: "0" }, textContent: "A" }) } });
  assert.equal(v.getText(), "A;b\r\nc;d\r\n");
  v.destroy();
});

// ---------- 4. 이름 바꾸기가 쓴 %26 을 추출·렌더링이 다시 읽는다 ----------
test("4: [x](A%26B.md) 는 A&B.md 로 풀린다(추출·렌더링)", () => {
  const r = L.rewriteLinks("[x](A.md)", "S.md", ["A.md"], new Map([["A.md", "A&B.md"]]), ["A&B.md"]);
  assert.equal(r.text, "[x](A%26B.md)");
  const l = L.extractLinks(r.text)[0];
  assert.equal(L.makeResolver(["A&B.md"]).resolve(l.target, "S.md"), "A&B.md");
  // %23 은 앵커가 아니라 이름의 #, 진짜 앵커는 따로
  assert.deepEqual(L.extractLinks("[x](C%23D.md#%EC%A0%9C)").map((x) => [x.target, x.subpath]), [["C#D.md", "제"]]);
  const seen = [];
  inline(r.text, { opts: { resolve: (t) => { seen.push(t); return t; } } });
  assert.deepEqual(seen, ["A&B.md"]);
});

// ---------- 5. 짝 맞는 괄호가 든 목적지 ----------
test("5: [x](B(1).md) 의 목적지는 B(1).md 하나(추출·렌더링)", () => {
  assert.equal(L.extractLinks("[x](B(1).md)")[0].target, "B(1).md");
  assert.equal(L.extractLinks("[x](B(1).md)")[0].end, "[x](B(1).md)".length);
  assert.equal(inline("[x](B(1).md) 뒤"), '<a class="internal-link is-unresolved" data-href="B(1).md" href="#">x</a> 뒤');
  assert.equal(L.extractLinks("[x](B\\(.md)")[0].target, "B(.md"); // 이스케이프한 괄호는 세지 않는다
  assert.equal(L.extractLinks("[x](B(.md)").length, 0); // 짝 없는 여는 괄호는 링크 아님(CommonMark §6.3)
  // 이름 바꾸기도 괄호 목적지를 통째로 바꾼다
  assert.equal(L.rewriteLinks('[x](B(1).md "t")', "S.md", ["B(1).md"], new Map([["B(1).md", "C.md"]]), ["C.md"]).text, '[x](C.md "t")');
});

// ---------- 6. 링크 라벨 안 코드 ----------
test("6: [a `b`](x.md) 의 라벨은 a <code>b</code>", () => {
  assert.equal(inline(`[a ${K}b${K}](x.md)`), '<a class="internal-link is-unresolved" data-href="x.md" href="#">a <code>b</code></a>');
  assert.equal(inline(`${K}c${K} [a ${K}b${K}](https://e.x)`), '<code>c</code> <a class="external-link" href="https://e.x" target="_blank" rel="noopener noreferrer">a <code>b</code></a>');
});

// ---------- 7. CRLF 빈 문단도 코드 묶음 경계 ----------
test("7: CRLF·공백 빈 줄 문단에서도 링크 하나", () => {
  const s = K + "open\n\n[[A]]\n\nclose" + K;
  assert.equal(L.extractLinks(s).length, 1);
  assert.equal(L.extractLinks(s.replaceAll("\n", "\r\n")).length, 1);
  assert.equal(L.extractLinks(s.replace("\n\n", "\n \t\n")).length, 1);
  assert.equal(L.extractLinks(K + "open [[A]] close" + K).length, 0);
});

// ---------- 8. 소문자로 길이가 바뀌는 글자 뒤 언급 자리 ----------
test("8: İ 뒤 '한글' 언급은 원문 [2,4)", () => {
  const s = "İ 한글";
  assert.deepEqual(L.findMentions(s, ["한글"]), [{ start: 2, end: 4, line: 0 }]);
  assert.deepEqual(L.findMentions("x NOTE y", ["note"]), [{ start: 2, end: 6, line: 0 }]);
});

// ---------- 9. 닫히지 않은 HTML 주석 시작 반복(결과만 단언) ----------
test("9: '<!-- ' 반복은 그대로, 닫힌 주석만 가린다", () => {
  const s = "<!-- ".repeat(32000);
  assert.equal(L.maskCode(s), s);
  assert.equal(L.maskCode("a <!-- x\ny --> b <!-- c"), "a" + " ".repeat(7) + "\n" + " ".repeat(5) + " b <!-- c");
  assert.equal(L.maskCode("<!-->x-->"), "         ");
});

// ---------- 10. 언급이 많아도 줄 번호가 맞다(결과만 단언) ----------
test("10: 'Note\\n' 반복의 언급 줄 번호는 0..n-1", () => {
  const n = 32000;
  const hits = L.findMentions("Note\n".repeat(n), ["Note"]);
  assert.equal(hits.length, n);
  assert.ok(hits.every((h, i) => h.line === i && h.start === i * 5));
  assert.deepEqual(L.findMentions("가 a\r\nbb a\n\na", ["a", "bb"]).map((h) => h.line), [1]);
  assert.deepEqual(L.findMentions("xx\nyy xx\nyy", ["yy", "xx"]).map((h) => [h.start, h.line]), [[0, 0], [3, 1], [6, 1], [9, 2]]);
});

await run();
