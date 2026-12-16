// web/regions/control.js 안에 있던 시험을 옮긴 것(슬롭 정리 1). 실행: node --test crates/pad-app/tests/region_control_self.test.js
const _path = require("node:path");
require("../web/ime.js"); // 전역 isImeKeyEvent(조합 중 Enter·Esc 가드) — index.html 의 ime.js 와 같다
const mod = require("../web/regions/control.js");
const test = require("node:test"), assert = require("node:assert/strict");
const { check, valueOp, def, states } = mod;
class Element {
  constructor(tag, document) {
    Object.assign(this, { tagName: tag, ownerDocument: document, children: [], attrs: {}, style: {}, events: {}, className: "", value: "", textContent: "", disabled: false });
    this.classList = { toggle: (name, on) => { const set = new Set(this.className.split(" ").filter(Boolean)); on ? set.add(name) : set.delete(name); this.className = [...set].join(" "); } };
  }
  append(...children) { this.children.push(...children); }
  replaceChildren(...children) { this.children = children; }
  setAttribute(key, value) { this.attrs[key] = value; }
  addEventListener(name, fn) { (this.events[name] ||= []).push(fn); }
  fire(name, extra = {}) { const e = { key: "", preventDefault() { this.prevented = true; }, ...extra }; for (const fn of this.events[name] || []) fn(e); return e; }
  focus() { this.ownerDocument.activeElement = this; }
}
require("./common/readonly_guard.cjs").guardReadonly(Element);
const slider = () => ({ kind: "slider", bind: "load", value: 2, min: 0, max: 10, step: 1 });
function setup(spec = slider(), edit) {
  const document = { createElement(tag) { return new Element(tag, this); } };
  const ops = [], pendings = [];
  const row = { view: { id: "c1", kind: "control", spec }, body: document.createElement("div"), el: document.createElement("div"), out: document.createElement("output"),
    edit: edit || (async (op) => { ops.push(op); return true; }), controlPending: (on) => pendings.push(on) };
  def.draw(row);
  return { row, state: states.get(row), ops, pendings, document };
}
test("slider: 드래그 중 op 0개·pending, change 한 번에 op 1개", async () => {
  const x = setup(), input = x.state.widgets[0];
  for (const value of [3, 5, 8]) { input.value = String(value); input.fire("input"); }
  assert.equal(x.ops.length, 0);
  assert.equal(x.row.out.attrs["aria-busy"], "true");
  input.fire("change");
  await x.state.chain;
  assert.equal(x.ops.length, 1);
  assert.equal(x.ops[0].spec.value, 8);
  assert.equal(x.ops[0].name, "set");
  assert.equal(x.row.out.attrs["aria-busy"], "false");
  assert.ok(x.pendings.includes(true));
});
test("slider: 원래 값·취소·범위 밖에서는 op 없음", async () => {
  const x = setup(), input = x.state.widgets[0];
  input.fire("change"); await x.state.chain;
  input.value = "8"; input.fire("input"); input.fire("pointercancel");
  assert.equal(input.value, "2");
  input.value = "7"; input.fire("input");
  assert.equal(input.fire("keydown", { key: "Escape" }).prevented, true);
  assert.equal(x.ops.length, 0);
  assert.throws(() => valueOp("c1", slider(), 11));
  assert.throws(() => check({ ...slider(), step: 0 }));
  assert.throws(() => check({ ...slider(), step: 3 }));
});
test("slider: 키보드 change 도 단일 op, label·range 네이티브 속성", async () => {
  const x = setup(), input = x.state.widgets[0];
  assert.equal(input.type, "range");
  assert.equal(input.min, "0"); assert.equal(input.max, "10"); assert.equal(input.step, "1");
  assert.equal(input.attrs["aria-label"], "load");
  input.value = "3"; input.fire("input"); input.fire("change");
  await x.state.chain;
  assert.equal(x.ops.length, 1);
  assert.equal(x.state.widgets[0], input, "확정 뒤에도 같은 입력칸(포커스 유지)");
});
test("combo·radio: 선택 인덱스를 원래 스칼라 형식으로 보냄, 중복/없는 항목 거절", async () => {
  for (const kind of ["combo", "radio"]) {
    const options = [{ label: "수", value: 2 }, { label: "글", value: "2", future: null }];
    const x = setup({ kind, bind: "choice", value: 2, options });
    const input = x.state.widgets[kind === "combo" ? 0 : 1];
    if (kind === "combo") input.value = "1"; else input.checked = true;
    input.fire("change"); await x.state.chain;
    assert.equal(x.ops[0].spec.value, "2");
    assert.deepEqual(x.ops[0].spec.options, options);
    assert.throws(() => check({ kind, bind: "x", value: 9, options }));
    assert.throws(() => check({ kind, bind: "x", value: 2, options: [options[0], options[0]] }));
  }
});
test("check: Space 가 만드는 네이티브 change 는 불리언만 보냄", async () => {
  const x = setup({ kind: "check", bind: "enabled", value: false });
  const input = x.state.widgets[0];
  assert.equal(input.type, "checkbox"); input.checked = true; input.fire("change");
  await x.state.chain;
  assert.equal(x.ops[0].spec.value, true);
  assert.throws(() => check({ kind: "check", bind: "x", value: 1 }));
});
test("textbox: IME Enter 는 보류, 확정 Enter·change·blur 중복 저장 없음", async () => {
  const x = setup({ kind: "textbox", bind: "text", value: "" }), input = x.state.widgets[0];
  input.fire("compositionstart"); input.value = "한글\"; x := 9"; input.fire("input");
  input.fire("keydown", { key: "Enter", isComposing: true });
  input.fire("change"); await x.state.chain; assert.equal(x.ops.length, 0);
  input.fire("compositionend"); input.fire("keydown", { key: "Enter" }); input.fire("change"); input.fire("blur");
  await x.state.chain;
  assert.equal(x.ops.length, 1);
  assert.equal(x.ops[0].spec.value, "한글\"; x := 9");
  assert.equal(x.state.draft, null);
  assert.throws(() => check({ kind: "textbox", bind: "x", value: false }));
});
test("button: 빠른 두 클릭은 횟수 1·2만, 넘침은 op 없음", async () => {
  const x = setup({ kind: "button", bind: "clicks", value: 0 }), button = x.state.widgets[0];
  assert.equal(button.type, "button");
  button.fire("click"); button.fire("click"); await x.state.chain;
  assert.deepEqual(x.ops.map((op) => op.spec.value), [1, 2]);
  const edge = setup({ kind: "button", bind: "clicks", value: Number.MAX_SAFE_INTEGER });
  edge.state.widgets[0].fire("click"); await edge.state.chain;
  assert.equal(edge.ops.length, 0);
  assert.match(edge.state.status.textContent, /상한/);
  assert.throws(() => check({ kind: "button", bind: "x", value: -1 }));
});
test("실패 입력은 보존·재시도, 뒤에 친 값은 앞 응답이 덮지 않음", async () => {
  let resolve;
  const x = setup(slider(), () => new Promise((r) => { resolve = r; })), input = x.state.widgets[0];
  input.value = "4"; input.fire("input"); input.fire("change");
  await Promise.resolve();
  input.value = "6"; input.fire("input"); resolve(true); await x.state.chain;
  assert.equal(input.value, "6"); assert.equal(x.state.draft.value, 6);
  x.row.edit = async () => false;
  input.fire("change"); await x.state.chain;
  assert.equal(x.state.draft.value, 6); assert.equal(x.state.status.attrs.role, "alert");
  assert.equal(await def.flush(x.row), false);
  x.row.edit = async () => true;
  x.state.retry.fire("click"); await x.state.chain;
  assert.equal(x.state.draft, null); assert.equal(await def.flush(x.row), true);
});
test("undo/redo update: 미확정 입력 보존, 확정된 값은 응답으로 갱신", async () => {
  const x = setup(), input = x.state.widgets[0];
  input.value = "4"; input.fire("input");
  x.row.view = { ...x.row.view, spec: { ...slider(), value: 1 } }; def.update(x.row);
  assert.equal(x.state.widgets[0].value, "4");
  input.fire("keydown", { key: "Escape" }); def.update(x.row);
  assert.equal(x.state.widgets[0].value, "1");
  x.row.view = { ...x.row.view, spec: { ...slider(), value: 2 } }; def.update(x.row);
  assert.equal(x.state.widgets[0].value, "2");
});
test("공용 edit 연결 없으면 값·설정 저장 비활성화, 미완성은 보존", () => {
  const x = setup(); delete x.row.edit; def.draw(x.row);
  const s = states.get(x.row);
  assert.equal(s.save.disabled, true); assert.equal(s.widgets[0].disabled, true);
  assert.match(s.status.textContent, /연결 전/);
  const blank = setup({}); assert.equal(blank.state.settings.open, true);
  assert.equal(blank.state.widgets.length, 0); assert.deepEqual(blank.row.view.spec, {});
});
test("설정 저장은 명시한 값만 한 op, dirty 설정은 flush 거절", async () => {
  const x = setup({}), s = x.state;
  s.config.kind.value = "button"; s.config.inputs.bind.value = "clicks"; s.config.inputs.value.value = "0";
  s.settings.fire("input"); assert.equal(await def.flush(x.row), false);
  s.save.fire("click"); await s.chain;
  assert.equal(x.ops.length, 1); assert.equal(s.widgets[0].type, "button");
  assert.equal(await def.flush(x.row), true);
});
test("인쇄는 저장값만 정적 글로 출력하고 미지원은 자리표시", () => {
  const x = setup();
  assert.equal(def.print(x.document, { spec: slider() }).textContent, "load: 2");
  assert.match(def.print(x.document, { spec: { kind: "future" } }).textContent, /보존/);
});
