// W6-6: 표시 편집은 MathLive 값·확정 입력을 건드리지 않는다. 창 없는 계약 시험.
const test = require("node:test");
const { isImeKeyEvent } = require("../web/ime.js"); // 전역 isImeKeyEvent(조합 중 Enter·Esc 가드) — index.html 의 ime.js 와 같다
const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");
const path = require("node:path");
const SRC = fs.readFileSync(process.env.PAD_MATHFIELD_SOURCE || path.join(__dirname, "../web/mathfield.js"), "utf8");

// 동봉한 MathLive 0.111.4의 순수 변환기를 별도 realm에서 읽는다(창·전역 변경 없음).
const mathlive = {};
vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../web/vendor/mathlive/mathlive.min.js"), "utf8"), {
  HTMLElement: class {}, window: {}, exports: mathlive, module: { exports: mathlive },
});

function setup({ source = "x + 2 =", failCopy = false, realMathml = false } = {}) {
  const writes = [], conversions = [], mathmlConversions = [];
  class Element {
    constructor(tag) {
      this.tag = tag; this.listeners = {}; this.style = {}; this.dataset = {};
      this.macros = {}; this.keybindings = []; this.inlineShortcuts = {}; this.menuItems = [];
      this.value = "x+2="; this.position = 1; this.selection = { ranges: [[0, 1]] };
      this.selected = "x"; this.commands = [];
    }
    addEventListener(k, fn) { (this.listeners[k] ||= []).push(fn); }
    setAttribute(k, v) { this[k] = v; }
    after(el) { this.sibling = el; }
    append(...els) { (this.children ||= []).push(...els); }
    getValue(a) { return Array.isArray(a) ? this.selected : this.value; }
    executeCommand(c) { this.commands.push(c); }
    focus() {}
  }
  require("./common/readonly_guard.cjs").guardReadonly(Element);
  const document = { createElement: (tag) => new Element(tag) };
  const window = {
    MathfieldElement: {},
    MathLive: {
      convertLatexToMarkup: (latex) => (conversions.push(latex), `<span>${latex}</span>`),
      convertLatexToMathMl: (latex) => (mathmlConversions.push(latex), realMathml ? mathlive.convertLatexToMathMl(latex) : "<mrow><mi>x</mi><mo>+</mo><mn>2</mn><mo>=</mo></mrow>"),
    },
    __TAURI__: { core: { invoke: async (cmd, args) => {
      assert.equal(cmd, "doc_latex_to_text"); assert.equal(args.latex, "x+2="); return source;
    } } },
  };
  class ClipboardItem {
    constructor(data) { this.data = data; }
    static supports(type) { return ["text/plain", "text/html"].includes(type); }
  }
  const navigator = { clipboard: { write: async (items) => {
    if (failCopy) throw new Error("권한 거절"); writes.push(items);
  } } };
  vm.runInNewContext(SRC, { window, document, navigator, ClipboardItem, Blob, isImeKeyEvent });
  const api = window.padMath;
  const state = {};
  const f = api.field(() => {}, { display: state, getSource: async () => source });
  // 실제 MathLive 는 매크로를 적용한 MathML 을 내준다.
  f.getValue = (a) => a === "latex-expanded" ? f.expanded || f.value : a === "math-ml" ? "<mrow><mi>x</mi><mo>+</mo><mn>2</mn><mo>=</mo></mrow>" : Array.isArray(a) ? f.selected : f.value;
  return { api, f, state, writes, conversions, mathmlConversions };
}
const plain = (v) => JSON.parse(JSON.stringify(v));
function key(f, init) {
  const e = { ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, isComposing: false,
    preventDefault() { this.prevented = true; }, stopImmediatePropagation() { this.stopped = true; }, ...init };
  for (const fn of f.listeners.keydown) fn(e);
  return e;
}

test("W6-6: 연산자 줄나눔은 괄호·분수·행렬·문자열·지수·단항 부호를 자르지 않는다", () => {
  const { api } = setup();
  for (const [tex, want] of [
    ["a+b-c", ["a", "+b", "-c"]],
    [String.raw`a+\frac{b+c}{d-e}-f`, ["a", String.raw`+\frac{b+c}{d-e}`, "-f"]],
    [String.raw`a+\left(b+c\right)-d`, ["a", String.raw`+\left(b+c\right)`, "-d"]],
    [String.raw`a+\left|b+c\right|-d`, ["a", String.raw`+\left|b+c\right|`, "-d"]],
    [String.raw`\begin{pmatrix}a+b&c\\d&e-f\end{pmatrix}+g`, [String.raw`\begin{pmatrix}a+b&c\\d&e-f\end{pmatrix}`, "+g"]],
    [String.raw`\text{a+b-c}+x`, [String.raw`\text{a+b-c}`, "+x"]],
    [String.raw`-x+\pnum{1e-3}-y^{-2}`, ["-x", String.raw`+\pnum{1e-3}`, "-y^{-2}"]],
    ["x=", ["x="]],
  ]) assert.deepEqual(plain(api.lineParts(tex)), want, tex);
});

test("W6-6: Ctrl+Shift+Enter·Ctrl+Q 는 표시만 바꾸며 원문·명령·확정 입력을 보존한다", () => {
  const { api, f, state } = setup();
  const before = f.value;
  let e = key(f, { key: "Enter", code: "Enter", ctrlKey: true, shiftKey: true });
  assert.ok(e.prevented && e.stopped);
  assert.equal(state.wrap, true);
  assert.match(f.sibling.innerHTML, /pad-math-line/);
  for (const label of api.labels.slice(1).concat(api.labels.slice(0, 1))) {
    e = key(f, { key: "q", code: "KeyQ", ctrlKey: true });
    assert.ok(e.stopped);
    assert.equal(state.labels.x, label.id);
    const html = api.markup(f.value, state);
    assert.match(html, /pad-label-/);
    assert.equal(f.value, before, label.id);
    assert.equal(f.getValue("latex"), before, label.id);
  }
  assert.equal(f.commands.length, 0);
  assert.equal(api.labels.length, 7);
  assert.equal(f.listeners.input.length, 1);
});

test("W6-6: IME·AltGr·다른 조합은 표시 단축키가 가로채지 않는다", () => {
  const { f, state } = setup();
  for (const init of [{ isComposing: true }, { altKey: true }, { metaKey: true }, { shiftKey: true }]) {
    assert.ok(!key(f, { key: "q", code: "KeyQ", ctrlKey: true, ...init }).stopped);
  }
  assert.deepEqual(plain(state), {});
});

test("W6-6: 라벨은 선택한 이름에만 표시하고 명령·문자열 안 글자는 꾸미지 않는다", () => {
  const { api } = setup();
  const html = api.markup(String.raw`x+xx+\text{x}+\mathrm{x}`, { labels: { x: "unit" } });
  assert.match(html, /pad-label-unit/);
  assert.match(html, /xx/);
  assert.match(html, /\\text\{x\}/);
  assert.throws(() => api.markup("x", { labels: { x: 'bad" onclick="x' } }), /라벨/);
});

test("W6-6: 한글·리터럴 첨자·그리스 첨자·함수 이름 전체를 라벨로 고를 수 있다", () => {
  const { api, f, state } = setup();
  for (const name of ["힘", "x_{max}", String.raw`\sigma _{허용}`, String.raw`\sin`]) {
    f.selected = name; f.value = name;
    key(f, { key: "q", code: "KeyQ", ctrlKey: true });
    assert.equal(state.labels[name.replace(/\s+/g, "")], "variable");
    assert.match(api.markup(name, state), /pad-label-variable/);
  }
});

test("W6-6: Word 복사는 원문 plain과 namespace 있는 Presentation MathML HTML을 한 항목에 쓴다", async () => {
  const { api, f, writes } = setup({ source: "x+2 =" });
  await api.copyWord(f);
  assert.equal(writes.length, 1);
  const items = writes[0];
  assert.equal(items.length, 1);
  assert.equal(await items[0].data["text/plain"].text(), "x+2 =");
  const html = await items[0].data["text/html"].text();
  assert.match(html, /<math xmlns="http:\/\/www.w3.org\/1998\/Math\/MathML"/);
  assert.match(html, /<mi>x<\/mi>/);
  assert.doesNotMatch(html, /pad-label|pad-math-line/);
  assert.equal(f.value, "x+2=");
});

test("W6-6: 클립보드 거절은 성공으로 숨기지 않고 메뉴 실행도 오류를 알린다", async () => {
  const { api, f, writes } = setup({ failCopy: true });
  await assert.rejects(api.copyWord(f), /권한 거절/);
  assert.equal(writes.length, 0);
  await f.menuItems.find((m) => m.id === "pad-copy-word").onMenuSelect();
  assert.match(f.sibling.textContent, /권한 거절/);
});

test("W6-6: 비동기 원문 변환 도중 값이 바뀌면 다른 식의 MathML과 섞어 복사하지 않는다", async () => {
  const { api, f, writes } = setup();
  const copying = api.copyWord(f);
  f.value = "y";
  await assert.rejects(copying, /식이 바뀌었습니다/);
  assert.equal(writes.length, 0);
});

test("W6-6: 사용자 매크로는 클립보드용 사본만 펼쳐서 MathML로 바꾼다", async () => {
  const { api, f, mathmlConversions } = setup();
  f.expanded = String.raw`{M}^{\mathsf{T}}`;
  await api.copyWord(f);
  assert.deepEqual(mathmlConversions, [f.expanded]);
  assert.equal(f.value, "x+2=");
});

test("W6-6: MathML 내보내기가 버리는 mathrel 분류 포장만 사본에서 풀어 관계 연산자를 보존한다", async () => {
  const { api, f, mathmlConversions } = setup();
  f.expanded = String.raw`a\mathrel{\boldsymbol{=}}b`;
  await api.copyWord(f);
  assert.deepEqual(mathmlConversions, [String.raw`a{\boldsymbol{=}}b`]);
  assert.equal(f.value, "x+2=");
});

test("W6-6: x \\coloneq 1의 Word MathML은 U+2254 mo를 포함하고 원문은 보존한다", async () => {
  const { api, f, writes } = setup({ source: "x := 1", realMathml: true });
  const latex = f.value = String.raw`x \coloneq 1`;
  await api.copyWord(f);
  const item = writes[0][0].data;
  assert.match(await item["text/html"].text(), /<mo>≔<\/mo>/);
  assert.equal(await item["text/plain"].text(), "x := 1");
  assert.equal(f.value, latex);
  assert.equal(f.commands.length, 0);
});

// grammar.md §8·§9, latex_out.rs: 패드 연산자 및 MACROS 5종을 전부 대조한다.
// expanded는 Mathfield의 latex-expanded 경계값이고, 실제 펼치기는 browser_smoke 43에서 확인한다.
const WORD_OPERATORS = [
  ["대입", String.raw`x\mathrel{\coloneq}1`, String.raw`x\mathrel{\coloneq}1`, [/<mi>x<\/mi>/, /<mo>≔<\/mo>/, /<mn>1<\/mn>/]],
  ["전역 정의", String.raw`x\equiv 1`, String.raw`x\equiv 1`, [/<mo>≡<\/mo>/]],
  ["평가", "x=", "x=", [/<mi>x<\/mi>/, /<mo>=<\/mo>/]],
  ["범위", String.raw`i\mathrel{\coloneq}1,3..9`, String.raw`i\mathrel{\coloneq}1,3..9`, [/<mo>≔<\/mo>/, /<mn>1<\/mn>/, /<mo[^>]*>,<\/mo>/, /<mn>3\.\.9<\/mn>/]],
  ["불 등호 pbeq", String.raw`a\pbeq b`, String.raw`a\mathrel{\boldsymbol{=}}b`, [/<mi>a<\/mi>/, /<mo[^>]*>=<\/mo>/, /<mi>b<\/mi>/]],
  ["환산 pto", String.raw`2\pto\mathrm{mm}`, String.raw`2\mathrel{\mathrm{\;to\;}}\mathrm{mm}`, [/<mn>2<\/mn>/, />to<\//, />mm<\//]],
  ["전치 ptr", String.raw`\ptr{M}`, String.raw`{M}^{\mathsf{T}}`, [/<msup>/, />M<\//, />𝖳<\//]],
  ["레거시 인덱스 pidx", String.raw`\pidx{v}{2}`, String.raw`{v}\lbrack 2\rbrack`, [/>v<\//, /<mo[^>]*>\[<\/mo>/, /<mn>2<\/mn>/, /<mo[^>]*>\]<\/mo>/]],
  ["숫자 철자 pnum", String.raw`\pnum{1e-3}`, "1e-3", [/<mn>1<\/mn>/, />e<\//, /<mo>−<\/mo>/, /<mn>3<\/mn>/]],
  ["단위 정의", String.raw`\operatorname{unit}\;\mathrm{u}\mathrel{\coloneq}2\mathrm{m}`, String.raw`\operatorname{unit}\;\mathrm{u}\mathrel{\coloneq}2\mathrm{m}`, [/>unit<\//, />u<\//, /<mo>≔<\/mo>/, />m<\//]],
  ["기호 평가", String.raw`x\to 1`, String.raw`x\to 1`, [/<mo>→<\/mo>/]],
  ["곱셈·벡터곱", String.raw`a\cdot b\times c`, String.raw`a\cdot b\times c`, [/<mo>⋅<\/mo>/, /<mo>(?:×|&#215;)<\/mo>/]],
  ["비교", String.raw`a\ne b\le c\ge d`, String.raw`a\ne b\le c\ge d`, [/<mo>(?:≠|&ne;)<\/mo>/, /<mo>≤<\/mo>/, /<mo>≥<\/mo>/]],
  ["논리", String.raw`\lnot a\land b\lor c\veebar d`, String.raw`\lnot a\land b\lor c\veebar d`, [/<mo>¬<\/mo>/, /<mo>∧<\/mo>/, /<mo>∨<\/mo>/, /<mo>⊻<\/mo>/]],
  ["분수·근", String.raw`\frac{1}{2}+\sqrt{4}`, String.raw`\frac{1}{2}+\sqrt{4}`, [/<mfrac>/, /<msqrt>/]],
  ["합·곱", String.raw`\sum_{i=1}^{3}i+\prod_{j=1}^{2}j`, String.raw`\sum_{i=1}^{3}i+\prod_{j=1}^{2}j`, [/<mo[^>]*>∑<\/mo>/, /<mo[^>]*>∏<\/mo>/]],
];
for (const [name, latex, expanded, expected] of WORD_OPERATORS) {
  test(`W6-6: Word 연산자 목록 — ${name}`, async () => {
    const source = `원문: ${name}`;
    const { api, f, writes, conversions } = setup({ source, realMathml: true });
    f.value = latex; f.expanded = expanded;
    const before = api.markup(f.value);
    await api.copyWord(f);
    const item = writes[0][0].data, html = await item["text/html"].text();
    assert.doesNotMatch(html, /merror|Unknown|\\(?:coloneq|pbeq|pto|ptr|pidx|pnum)/);
    for (const token of expected) assert.match(html, token, name);
    assert.equal(await item["text/plain"].text(), source);
    assert.equal(f.value, latex);
    assert.equal(api.markup(f.value), before);
    assert.equal(conversions[0], latex);
    assert.equal(f.commands.length, 0);
  });
}

test("W6-6: 클립보드 변환은 긴 명령 이름과 이스케이프한 역슬래시를 건드리지 않는다", async () => {
  const { api, f, mathmlConversions } = setup();
  f.expanded = String.raw`\coloneqq+\text{\\coloneq}+\mathrel {\coloneq}`;
  await api.copyWord(f);
  assert.deepEqual(mathmlConversions, [String.raw`\coloneqq+\text{\\coloneq}+ {≔}`]);
});

test("W6-6: 메뉴에 편집·줄바꿈·Word 복사·7종 라벨이 있고 기존 메뉴도 유지한다", () => {
  const { api, f } = setup();
  for (const id of ["pad-shortcuts", "pad-wrap", "pad-copy-word", "pad-labels"]) assert.ok(f.menuItems.some((m) => m.id === id));
  assert.equal(f.menuItems.find((m) => m.id === "pad-labels").submenu.length, 7);
  assert.ok(api.shortcuts.some((s) => s.keys === "Ctrl+Q" && !s.proposed));
  assert.ok(api.shortcuts.some((s) => s.keys === "Ctrl+Shift+Enter" && s.proposed));
});
