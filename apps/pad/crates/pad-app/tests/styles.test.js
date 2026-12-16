// 글·라벨 스타일·스타일 규칙(web/styles.js)과 textmodel 의 글 스타일 마크 시험. 실행: node --test crates/pad-app/tests/styles.test.js
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");

const web = path.join(__dirname, "..", "web");
const esm = (...parts) => import(`file:///${path.join(web, ...parts).replaceAll("\\", "/")}`);
let S, T, pmState;
test.before(async () => {
  S = await esm("styles.js");
  T = await esm("textmodel.js");
  pmState = await esm("vendor", "prosemirror", "prosemirror-state", "index.js");
});

const sample = {
  version: 1,
  text: [{ name: "강조", font: "serif", size: 16, weight: 700, italic: true, color: "primary-ink" }, { name: "작게", size: 10 }],
  label: { variable: { font: "mono", color: "ok-ink" } },
  rules: { kind: { text: "강조" }, region: { r1: "작게" } },
};

test("해석: 정상", () => {
  const m = S.parse(JSON.stringify(sample));
  assert.deepEqual(m.text[0], { name: "강조", font: "serif", size: 16, weight: 700, italic: true, color: "primary-ink" });
  assert.deepEqual(m.text[1], { name: "작게", font: "app", size: 10, weight: 400, italic: false, color: "text" });
  assert.deepEqual(m.label.variable, { font: "mono", color: "ok-ink" });
  assert.equal(S.serialize(m), JSON.stringify(sample)); // 안 고치면 원문 그대로
});

test("해석: 빈 값·깨진 값은 기본 스타일, 원문 보존", () => {
  for (const raw of ["", undefined, null, "{", "[]", "3", '"x"', "null"]) {
    const m = S.parse(raw);
    assert.deepEqual([m.text, m.label], [[], {}]);
    assert.equal(S.serialize(m), typeof raw === "string" ? raw : "");
    assert.equal(S.cssText(m), "");
  }
  const m = S.parse(JSON.stringify({ text: [5, { name: "" }, { name: "a", size: "큼", color: "#f00", weight: 900 }, { name: "a" }], rules: { kind: { text: "없는이름", bogus: "a" } } }));
  assert.equal(m.text.length, 1); // 모양 밖·빈 이름·중복 이름은 버린다
  assert.deepEqual([m.text[0].size, m.text[0].color, m.text[0].weight], [14, "text", 400]);
  assert.deepEqual(m.rules.kind, {}); // 없는 스타일 이름·모르는 영역 종류를 가리키는 규칙은 버린다
});

test("해석: 모르는 키는 고쳐 쓸 때도 보존", () => {
  const m = S.parse(JSON.stringify({ future: { a: 1 }, rules: { zone: { x: 1 } }, text: [] }));
  m.text.push({ name: "새", font: "app", size: 14, weight: 400, italic: false, color: "text" });
  m.dirty = true;
  const out = JSON.parse(S.serialize(m));
  assert.deepEqual(out.future, { a: 1 });
  assert.deepEqual(out.rules.zone, { x: 1 });
  assert.equal(out.text.length, 1);
  assert.deepEqual(S.parse(S.serialize(m)).text, m.text); // 왕복
});

test("규칙 우선순위: 개별 > 종류 > 기본", () => {
  const m = S.parse(JSON.stringify(sample));
  assert.equal(S.styleFor(m, { id: "r1", kind: "text" }), "작게");
  assert.equal(S.styleFor(m, { id: "r2", kind: "text" }), "강조");
  assert.equal(S.styleFor(m, { id: "r3", kind: "math" }), null);
  assert.equal(S.styleFor(m, { id: "r4", kind: "constructor" }), null); // 프로토타입 키에 속지 않는다
  assert.equal(S.styleFor(m, { id: "toString", kind: "x" }), null);
});

test("CSS: 글꼴·색은 목록·토큰 안에서만", () => {
  const css = S.cssText(S.parse(JSON.stringify(sample)));
  assert.match(css, /\[data-pst="강조"\]\{font-family:serif;font-size:16px;font-weight:700;font-style:italic;color:var\(--primary-ink\)\}/);
  assert.match(css, /\.pad-label-variable\{font-family:var\(--font-mono\) !important;color:var\(--ok-ink\) !important\}/); // 수식 정적 렌더의 인라인 기본값보다 앞선다
  assert.match(S.cssText(S.parse('{"text":[{"name":"a","color":"red;}x"}]}')), /color:var\(--text\)/);
});

test("CSS 이스케이프: 이름·글꼴 이름에 ; } url( 가 들어와도 문자열 밖으로 못 나간다", () => {
  const evil = 'a";}b{x:url(h)}/*\n<\\';
  const css = S.cssText(S.parse(JSON.stringify({ text: [{ name: evil, font: evil }], label: { unit: { font: evil, color: "text" } } })));
  // 이스케이프된 쌍을 걷어 낸 뒤 남은 따옴표는 문자열 경계(규칙마다 이름 1 + 글꼴 1 = 4, 라벨 글꼴 1 = 2)뿐이다.
  const bare = css.replace(/\\[0-9a-f]+ |\\./g, "");
  assert.equal((bare.match(/"/g) || []).length, 6);
  assert.ok(!/\n./.test(css.split("\n")[0]) && css.split("\n").length === 2); // 줄바꿈이 규칙을 가르지 못한다
  assert.ok(!css.includes("<"));
  for (const rule of css.split("\n")) assert.equal((rule.replace(/"(?:[^"\\]|\\.)*"/g, '""').match(/[{}]/g) || []).length, 2); // 문자열을 비우면 { } 가 한 쌍
  assert.equal(S.cssString('x"y'), '"x\\22 y"');
});

test("글꼴 목록: 일반 글꼴·동봉 글꼴만 열거", () => {
  for (const [id, [label, css]] of Object.entries(S.FONTS)) assert.ok(label && /^(var\(--font(-mono)?\)|sans-serif|serif|system-ui|KaTeX_\w+, (serif|sans-serif|monospace))$/.test(css), id);
  assert.equal(S.cssFont("모름 글꼴"), '"모름 글꼴", sans-serif');
});

const docOf = (...inline) => ({ type: "doc", content: [{ type: "paragraph", content: inline }] });
const make = (doc, from, to) => {
  const td = new T.TextDoc(JSON.stringify(doc));
  td.apply(td.state.tr.setSelection(pmState.TextSelection.create(td.state.doc, from, to)));
  return td;
};

test("textmodel: 글 스타일 입히기·벗기기 왕복", () => {
  const body = docOf({ type: "text", text: "가나다라" });
  const td = make(body, 2, 4);
  assert.equal(T.textStyleAt(td.state), null);
  td.apply(T.setTextStyle(td.state, "강조"));
  assert.deepEqual(JSON.parse(td.value).content[0].content.map((n) => [n.text, n.marks?.[0]?.attrs?.name ?? null]), [["가", null], ["나다", "강조"], ["라", null]]);
  assert.equal(T.canon(JSON.parse(td.value)), td.value); // 편집기로 열 수 있는 같은 뜻
  assert.equal(T.setTextStyle(td.state, "강조"), null); // 이미 그 상태
  td.apply(T.setTextStyle(td.state, "작게")); // 바꿔 입히기는 한 마크만
  assert.deepEqual(JSON.parse(td.value).content[0].content[1].marks, [{ type: "pst", attrs: { name: "작게" } }]);
  td.apply(T.setTextStyle(td.state, null));
  assert.deepEqual(JSON.parse(td.value), body);
  assert.equal(T.setTextStyle(td.state, null), null);
  assert.equal(T.setTextStyle(td.state, ""), null); // 빈 이름 거부
});

test("textmodel: 굵게와 함께 쓰이고 섞인 선택·커서 입력 서식", () => {
  const bold = { type: "text", text: "굵", marks: [{ type: "strong" }] };
  const td = make(docOf(bold, { type: "text", text: "평" }), 1, 3);
  td.apply(T.setTextStyle(td.state, "강조"));
  assert.equal(T.textStyleAt(td.state), "강조");
  assert.ok(JSON.parse(td.value).content[0].content[0].marks.some((m) => m.type === "strong")); // 굵게는 그대로
  const half = make(docOf({ type: "text", text: "가", marks: [{ type: "pst", attrs: { name: "강조" } }] }, { type: "text", text: "나" }), 1, 3);
  assert.equal(T.textStyleAt(half.state), null); // 섞임
  half.apply(T.setTextStyle(half.state, null)); // 섞인 선택도 벗겨진다
  assert.ok(!half.value.includes("pst"));
  const caret = make(docOf({ type: "text", text: "가" }), 2, 2);
  caret.apply(T.setTextStyle(caret.state, "강조"));
  assert.equal(T.textStyleAt(caret.state), "강조");
  caret.apply(T.setTextStyle(caret.state, null));
  assert.equal(T.textStyleAt(caret.state), null);
});

// CSP(style-src 'self')는 인라인 <style> 을 막는다 — 만들기식 스타일시트로 내고, 다시 적용해도 시트는 하나다.
test("regression: apply 는 CSSOM 스타일시트 하나를 갈아 끼우고 <style> 요소를 만들지 않는다", () => {
  globalThis.CSSStyleSheet = class { replaceSync(css) { this.css = css; } };
  try {
    const forbidden = () => { throw new Error("<style> 금지"); };
    const doc = { adoptedStyleSheets: [], createElement: forbidden, getElementById: forbidden };
    S.apply(doc, S.parse(JSON.stringify(sample)));
    assert.match(doc.adoptedStyleSheets[0].css, /\[data-pst="강조"\]/);
    S.apply(doc, S.parse(""));
    assert.equal(doc.adoptedStyleSheets.length, 1);
    assert.equal(doc.adoptedStyleSheets[0].css, "");
  } finally {
    delete globalThis.CSSStyleSheet;
  }
});
