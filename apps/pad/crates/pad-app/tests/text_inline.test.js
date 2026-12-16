// 글 영역 인라인 수식 노드(math_inline, attrs { latex }) 시험. 노드뷰(DOM)는 browser_smoke.mjs 가 보고, 여기서는 동봉 ProseMirror 상태만 node 로 돌린다:
// canon 의 '같은 뜻' 판정, Ctrl+M 넣기, latex 바꾸기·빈 latex 지우기(setMathLatex)가 트랜잭션 하나·history 하나인지, undo/redo.
// 실행: node --test crates/pad-app/tests/text_inline.test.js
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");

const web = path.join(__dirname, "..", "web");
const esm = (...parts) => import(`file:///${path.join(web, ...parts).replaceAll("\\", "/")}`);
let model;
let history;
let state;
test.before(async () => {
  model = await esm("textmodel.js");
  history = await esm("vendor", "prosemirror", "prosemirror-history", "index.js");
  state = await esm("vendor", "prosemirror", "prosemirror-state", "index.js");
});

const text = (t) => ({ type: "text", text: t });
const math = (latex) => (latex === undefined ? { type: "math_inline" } : { type: "math_inline", attrs: { latex } });
const docOf = (...inline) => ({ type: "doc", content: [{ type: "paragraph", content: inline }] });
const withMath = docOf(text("넓이 "), math("x^2"), text(" 이다"));

// keymap 을 가짜 view 로 돌린다(web_text.test.js 의 press 와 같은 방식). 보낸 트랜잭션 수도 센다.
function press(t, init, view = {}) {
  const event = { key: "", code: "", keyCode: 0, ctrlKey: false, shiftKey: false, altKey: false, metaKey: false, ...init, preventDefault() {} };
  const dispatched = [];
  const fake = { ...view, get state() { return t.state; }, dispatch: (tr) => (dispatched.push(tr), t.apply(tr)) };
  const handled = t.state.plugins.some((p) => p.props.handleKeyDown && p.props.handleKeyDown(fake, event));
  return { handled, dispatched };
}
const selectNodeAt = (t, pos) => t.apply(t.state.tr.setSelection(state.NodeSelection.create(t.state.doc, pos)));
const depth = (t) => history.undoDepth(t.state);
const firstPara = (t) => JSON.parse(t.value).content[0].content;

test("canon: 인라인 수식 포함 body 왕복, 기본 latex 는 빈 글, 기존 body 의 정규형은 그대로", () => {
  const c = model.canon(withMath);
  assert.equal(c, JSON.stringify(withMath));
  assert.equal(model.canon(JSON.parse(c)), c, "다시 읽어도 같다");
  assert.equal(model.canon(docOf(math())), JSON.stringify(docOf(math(""))), "attrs 가 빠지면 기본 빈 latex 로 채운다(같은 뜻)");
  assert.equal(model.canon(docOf(math("a"), math("b"))), JSON.stringify(docOf(math("a"), math("b"))));
  // 수식 노드가 없는 body 는 이 변경 전과 같은 정규형이다.
  const plain = docOf(text("안녕"));
  assert.equal(model.canon(plain), JSON.stringify(plain));
  const list = { type: "doc", content: [{ type: "bullet_list", content: [{ type: "list_item", content: [{ type: "paragraph", content: [text("가")] }] }] }] };
  assert.equal(model.canon(list), JSON.stringify(list));
  assert.equal(model.canon(null), JSON.stringify({ type: "doc", content: [{ type: "paragraph" }] }));
});

test("canon: latex 가 문자열이 아니거나 모르는 키·내용이 있으면 null(그대로 보존)", () => {
  for (const bad of [
    docOf(math(5)),
    docOf(math(null)),
    docOf(math(["x"])),
    docOf({ type: "math_inline", attrs: { latex: "x", color: "red" } }), // 읽다 버려질 값
    docOf({ type: "math_inline", attrs: { latex: "x" }, content: [text("y")] }), // atom 은 내용이 없다
    { type: "doc", content: [{ type: "math_inline", attrs: { latex: "x" } }] }, // 블록 자리에는 못 온다
  ]) {
    assert.equal(model.canon(bad), null, JSON.stringify(bad));
  }
});

test("Ctrl+M: 커서에서 빈 수식 노드를 넣고(트랜잭션 하나·history 하나) 노드를 선택하며 열라는 메타를 단다", () => {
  const t = new model.TextDoc(model.canon(docOf(text("가나"))));
  t.apply(t.state.tr.setSelection(state.TextSelection.create(t.state.doc, 2)));
  const before = depth(t);
  const { handled, dispatched } = press(t, { key: "m", ctrlKey: true });
  assert.equal(handled, true);
  assert.equal(dispatched.length, 1, "트랜잭션 하나");
  assert.equal(dispatched[0].getMeta(model.OPEN_MATH), true);
  assert.deepEqual(firstPara(t), [text("가"), math(""), text("나")]);
  assert.ok(t.state.selection instanceof state.NodeSelection && t.state.selection.from === 2, "넣은 노드가 선택돼 있다");
  assert.equal(depth(t), before + 1, "history 하나");
  assert.equal(history.undo(t.state, (tr) => t.apply(tr)), true);
  assert.deepEqual(firstPara(t), [text("가나")], "undo 한 번에 넣기 전으로");
  assert.equal(history.redo(t.state, (tr) => t.apply(tr)), true);
  assert.deepEqual(firstPara(t), [text("가"), math(""), text("나")], "redo 로 다시");
});

test("Ctrl+M: 선택한 글을 latex 로 하여 그 글을 노드로 바꾼다(트랜잭션 하나)", () => {
  const t = new model.TextDoc(model.canon(docOf(text("a+b 이다"))));
  t.apply(t.state.tr.setSelection(state.TextSelection.create(t.state.doc, 1, 4)));
  const { dispatched } = press(t, { key: "m", ctrlKey: true });
  assert.equal(dispatched.length, 1);
  assert.deepEqual(firstPara(t), [math("a+b"), text(" 이다")]);
  assert.equal(model.canon(JSON.parse(t.value)), t.value, "넣은 글도 우리 스키마로 다시 읽힌다");
});

test("Ctrl+M: 기존 수식을 포함한 선택은 그 수식의 latex 까지 한 latex 로 합친다(잃지 않는다)", () => {
  const t = new model.TextDoc(model.canon(docOf(text("a"), math("x^2"), text("b"))));
  t.apply(t.state.tr.setSelection(state.TextSelection.create(t.state.doc, 1, 4)));
  const { dispatched } = press(t, { key: "m", ctrlKey: true });
  assert.equal(dispatched.length, 1);
  assert.deepEqual(firstPara(t), [math("ax^2b")]);
});

test("Ctrl+M·Enter: 선택된 수식 노드는 새로 넣지 않고 열라는 메타만 단다(문서 불변), 노드 선택이 아니면 Enter 는 그대로", () => {
  const t = new model.TextDoc(model.canon(withMath));
  selectNodeAt(t, 4); // 문단 시작 1 + "넓이 " 3칸 = 4
  assert.equal(t.state.selection.node.type.name, "math_inline");
  const doc = t.value;
  for (const key of [{ key: "m", ctrlKey: true }, { key: "Enter" }]) {
    const { handled, dispatched } = press(t, key);
    assert.equal(handled, true, JSON.stringify(key));
    assert.equal(dispatched.length, 1);
    assert.equal(dispatched[0].getMeta(model.OPEN_MATH), true);
    assert.equal(dispatched[0].docChanged, false);
    assert.equal(t.value, doc);
  }
  // 한글 조합 중에는 열지 않는다
  assert.equal(press(t, { key: "Enter" }, { composing: true }).dispatched.some((tr) => tr.getMeta(model.OPEN_MATH)), false);
  assert.equal(press(t, { key: "m", ctrlKey: true }, { composing: true }).dispatched.length, 0);
  // 글 커서에서 Enter 는 수식 열기가 아니다(문단 나누기)
  const c = new model.TextDoc(model.canon(docOf(text("가나"))));
  c.apply(c.state.tr.setSelection(state.TextSelection.create(c.state.doc, 2)));
  const enter = press(c, { key: "Enter" });
  assert.equal(enter.dispatched.every((tr) => !tr.getMeta(model.OPEN_MATH)), true);
  assert.equal(JSON.parse(c.value).content.length, 2, "문단이 나뉘었다");
});

test("setMathLatex: latex 바꾸기·빈 latex 지우기는 각각 트랜잭션 하나·history 하나이고 undo/redo 된다", () => {
  const t = new model.TextDoc(model.canon(withMath));
  const pos = 4;
  assert.equal(model.setMathLatex(t.state, pos, "x^2"), null, "같은 latex 는 트랜잭션이 없다");
  assert.equal(model.setMathLatex(t.state, 1, "q"), null, "수식 노드가 아닌 자리는 null");

  const change = model.setMathLatex(t.state, pos, "\\frac{a}{b}");
  assert.equal(change.steps.length, 1, "트랜잭션 하나, 단계 하나");
  t.apply(change);
  assert.deepEqual(firstPara(t), [text("넓이 "), math("\\frac{a}{b}"), text(" 이다")]);
  assert.equal(depth(t), 1);

  t.closeHistory();
  const gone = model.setMathLatex(t.state, pos, "  ");
  t.apply(gone);
  assert.deepEqual(firstPara(t), [text("넓이  이다")], "공백뿐인 latex 는 노드를 지운다");
  assert.equal(depth(t), 2, "history 하나 더");

  assert.equal(history.undo(t.state, (tr) => t.apply(tr)), true);
  assert.deepEqual(firstPara(t), [text("넓이 "), math("\\frac{a}{b}"), text(" 이다")], "지우기만 되돌린다");
  assert.equal(history.undo(t.state, (tr) => t.apply(tr)), true);
  assert.deepEqual(firstPara(t), [text("넓이 "), math("x^2"), text(" 이다")], "바꾸기만 되돌린다");
  assert.equal(history.redo(t.state, (tr) => t.apply(tr)), true);
  assert.deepEqual(firstPara(t), [text("넓이 "), math("\\frac{a}{b}"), text(" 이다")]);
  assert.equal(model.canon(JSON.parse(t.value)), t.value);

  const empty = new model.TextDoc(model.canon(docOf(text("가"), math(""), text("나"))));
  assert.ok(model.setMathLatex(empty.state, 2, ""), "빈 latex 노드는 빈 채 닫아도 지운다");
});

test("afterMath: 바꾼 뒤에는 노드 다음, 지운 뒤에는 그 자리에 커서를 둔다", () => {
  const t = new model.TextDoc(model.canon(withMath));
  const changed = model.setMathLatex(t.state, 4, "y");
  assert.equal(model.afterMath(changed, 4).from, 5);
  const gone = model.setMathLatex(t.state, 4, "");
  assert.equal(model.afterMath(gone, 4).from, 4);
});
