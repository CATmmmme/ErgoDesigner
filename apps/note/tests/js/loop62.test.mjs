// 학술팀 62회 지적 재현(loop62 A.md 1~5번). DOM 은 최소 가짜 객체.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
import { EditorState } from "../../web/vendor/codemirror/codemirror-6.bundle.js"; // 가짜 document 전에

class E {
  constructor() { this.children = []; this.dataset = {}; this.on = {}; this.value = ""; this.classList = { add() {} }; }
  append(...x) { this.children.push(...x); } setAttribute() {} focus() {}
  addEventListener(ev, fn) { this.on[ev] = fn; } querySelector() { return null; }
}
globalThis.Node ??= E;
globalThis.document ??= { addEventListener() {}, createElement: () => new E(), createElementNS: () => new E(), createTextNode: () => new E() };
globalThis.window ??= { addEventListener() {} };

const fakeView = (doc) => ({ state: EditorState.create({ doc }), posAtDOM: () => 0, dispatch(t) { this.state = this.state.update(t).state; } });
const Q3 = "`".repeat(3), Q4 = "`".repeat(4);

// ---------- 1. livepreview 값 손잡이: 끄는 사이 앞에 줄이 들어오면 다른 변수를 고치지 않는다 ----------
test("1: 손잡이는 잡은 뒤 밀린 줄의 다른 변수를 바꾸지 않는다", async () => {
  const { calcKnob } = await import(web("blocks/livepreview.js"));
  const v = fakeView([Q3 + "calc", "x = 1", Q3].join("\n"));
  const set = calcKnob(v, {}, false, "x = 1", 0);
  set("2"); set("3"); // 손잡이 자신의 연속 변경은 그대로 된다
  assert.equal(v.state.doc.line(2).text, "x = 3");
  v.dispatch({ changes: { from: 8, insert: "other = 100\n" } });
  set("9");
  assert.equal(v.state.doc.line(2).text, "other = 100", "새로 넣은 줄은 그대로");
});

// ---------- 2. livepreview 계산 도구막대: 닫는 펜스는 여는 펜스와 같은 문자·그 이상 길이 ----------
test("2: 네 백틱 calc 안의 ~~~ 를 닫는 펜스로 보지 않는다", async () => {
  const { calcInsertPos } = await import(web("blocks/livepreview.js"));
  const v = fakeView([Q4 + "calc", "a = 1", "~~~", "b = 2", Q4].join("\n"));
  assert.deepEqual(calcInsertPos(v, {}), { pos: v.state.doc.line(4).to, pre: "" });
  const w = fakeView([Q3 + "calc", "a = 1", Q3].join("\n"));
  assert.deepEqual(calcInsertPos(w, {}), { pos: w.state.doc.line(2).to, pre: "" }, "보통 펜스는 전과 같다");
});

// ---------- 3. graphview 보기 묶음: 저장·지우기는 그 순간의 묶음 위에 ----------
test("3: 두 패널에서 차례로 저장해도 앞 묶음이 남는다", async () => {
  const { GraphView } = await import(web("graphview.js"));
  let saved = {};
  const self = { opts: { presets: () => saved, savePresets: (p) => { saved = p; } }, s: { a: 1, panelOpen: true }, renderPanel() {} };
  const a = GraphView.prototype.presetBox.call(self), b = GraphView.prototype.presetBox.call(self);
  for (const [p, n] of [[a, "one"], [b, "two"]]) { const row = p.children[2]; row.children[0].value = n; row.children[1].on.click(); }
  assert.deepEqual(Object.keys(saved).sort(), ["one", "two"]);
  const row = a.children[1]; row.children[0].value = "one"; row.children[1].on.click(); // 옛 패널 a 에서 one 지우기
  assert.deepEqual(Object.keys(saved), ["two"], "지우기도 다른 패널이 저장한 것을 살린다");
});

// ---------- 4. notebutton: [[ ]] 를 벗긴 뒤에도 빈 경로면 거절 ----------
test("4: 빈 위키 링크 템플릿은 오류", async () => {
  const { parseButtonSpec } = await import(web("notebutton.js"));
  assert.throws(() => parseButtonSpec('template: "[[]]"'));
  assert.throws(() => parseButtonSpec('template: "[[|별칭]]"'));
  assert.equal(parseButtonSpec('template: "[[틀/회의]]"').template, "틀/회의", "보통 링크는 전과 같다");
});


await run();
