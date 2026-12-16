// web/regions/block.js 안에 있던 시험을 옮긴 것(슬롭 정리 1). 실행: node --test crates/pad-app/tests/region_block_self.test.js
const _path = require("node:path");
require("../web/ime.js"); // 전역 isImeKeyEvent(조합 중 Enter·Esc 가드) — index.html 의 ime.js 와 같다
const mod = require("../web/regions/block.js");
const test = require("node:test"), assert = require("node:assert/strict");
const { check, makeSpec, rowsOf, resultBox, def, states } = mod;
class Element {
  constructor(tag, document) {
    Object.assign(this, { tagName: tag, ownerDocument: document, children: [], attrs: {}, style: {}, events: {}, className: "", value: "", textContent: "", hidden: false, disabled: false, readOnly: false });
  }
  append(...nodes) { this.children.push(...nodes); }
  replaceChildren(...nodes) { this.children = nodes; }
  remove() { this.removed = true; }
  setAttribute(k, v) { this.attrs[k] = v; }
  addEventListener(name, fn) { (this.events[name] ||= []).push(fn); }
  fire(name, extra = {}) { const e = { key: "", preventDefault() { this.prevented = true; }, ...extra }; for (const fn of this.events[name] || []) fn(e); return e; }
}
require("./common/readonly_guard.cjs").guardReadonly(Element);
const document = { createElement(tag) { return new Element(tag, this); } };
const flat = (n) => n.textContent + n.children.map(flat).join("");
const report = { ok: true, fields: [{ name: "a", text: "4" }, { name: "area", text: "12" }] };
const setup = (spec = { def: "bd", inputs: { a: "4 m" } }, result = report, edit) => {
  const ops = [];
  const row = { view: { id: "b1", kind: "block", spec }, result: result && { block: result }, body: document.createElement("div"), edit: edit === null ? undefined : edit || (async (op) => { ops.push(op); return true; }) };
  def.draw(row);
  return { row, s: states.get(row), ops };
};

test("makeSpec: 빈 줄은 버리고 def 가 비면 키를 뺀다, 한쪽만 빈 줄·겹친 이름은 오류", () => {
  assert.deepEqual(makeSpec(" bd ", [{ name: " a ", expr: " 4 m " }, { name: "", expr: " " }]), { def: "bd", inputs: { a: "4 m" } });
  assert.deepEqual(makeSpec("  ", []), { inputs: {} });
  assert.throws(() => makeSpec("bd", [{ name: "a", expr: "" }]), /식이 비었습니다/);
  assert.throws(() => makeSpec("bd", [{ name: "", expr: "1" }]), /이름이 비었습니다/);
  assert.throws(() => makeSpec("bd", [{ name: "a", expr: "1" }, { name: "a", expr: "2" }]), /두 번/);
});
test("check: 형식·상한", () => {
  assert.deepEqual(check(undefined), {});
  assert.throws(() => check({ def: 1 }));
  assert.throws(() => check({ inputs: [] }));
  assert.throws(() => check({ inputs: { a: 1 } }));
  assert.throws(() => check({ def: "s".repeat(257) }));
  assert.throws(() => check({ inputs: { a: "x".repeat(4097) } }));
  assert.throws(() => check({ inputs: Object.fromEntries(Array.from({ length: 65 }, (_, i) => [`n${i}`, "1"])) }));
  assert.doesNotThrow(() => check({ def: "s".repeat(256), inputs: { a: "x".repeat(4096) } }));
  assert.deepEqual(rowsOf({ inputs: { a: "1", b: "2" } }), [{ name: "a", expr: "1" }, { name: "b", expr: "2" }]);
  assert.deepEqual(rowsOf({ inputs: [1] }), []);
});
test("결과 조판: 목록·세로 표·가로 표, 오류·빈 결과·글은 마크업으로 읽지 않음", () => {
  const list = resultBox(document, report, "list");
  assert.deepEqual(list.children[0].children.map((n) => n.textContent), ["a", "4", "area", "12"]);
  const vertical = resultBox(document, report, "vertical").children[0];
  assert.deepEqual(vertical.children.map((tr) => tr.children.map((c) => c.textContent)), [["이름", "값"], ["a", "4"], ["area", "12"]]);
  const horizontal = resultBox(document, report, "horizontal").children[0];
  assert.deepEqual(horizontal.children.map((tr) => tr.children.map((c) => c.textContent)), [["a", "area"], ["4", "12"]]);
  assert.equal(horizontal.children[1].children[0].tagName, "td");
  const bad = resultBox(document, { ok: false, code: "block_unit", message: "<b>단위</b>" }, "list").children[0];
  assert.equal(bad.textContent, "block_unit: <b>단위</b>");
  assert.equal(bad.attrs.role, "alert");
  assert.match(flat(resultBox(document, undefined, "list")), /결과 없음/);
  assert.match(flat(resultBox(document, { ok: true, fields: [] }, "list")), /값 정의가 없습니다/);
});
test("편집: 입력을 고치면 change 한 번에 op 한 개(키는 def·inputs 뿐)", async () => {
  const x = setup();
  x.s.inputs[0].expr.value = "5 m";
  x.s.inputs[0].expr.fire("input");
  assert.equal(x.ops.length, 0);
  x.s.inputs[0].expr.fire("change");
  x.s.inputs[0].expr.fire("blur"); // 같은 글이라 두 번째는 op 없음
  await x.s.chain;
  assert.deepEqual(x.ops, [{ op: "kind", kind: "block", region: "b1", spec: { def: "bd", inputs: { a: "5 m" } } }]);
  assert.equal(x.s.status.textContent, "저장됨");
  assert.equal(await def.flush(x.row), true);
});
test("편집: 입력 더하기·지우기·정의 구역 바꾸기, Enter 는 즉시 보냄, 고치지 않으면 op 없음", async () => {
  const x = setup();
  x.s.def.fire("change"); await x.s.chain;
  assert.equal(x.ops.length, 0);
  x.s.add.fire("click");
  assert.equal(x.s.inputs.length, 2);
  x.s.inputs[1].name.value = "b"; x.s.inputs[1].expr.value = "2 m"; x.s.inputs[1].name.fire("input");
  x.s.inputs[1].expr.fire("keydown", { key: "Enter" });
  await x.s.chain;
  x.s.inputs[0].del.fire("click"); await x.s.chain;
  x.s.def.value = "other"; x.s.def.fire("input"); x.s.def.fire("change"); await x.s.chain;
  assert.deepEqual(x.ops.map((o) => o.spec), [{ def: "bd", inputs: { a: "4 m", b: "2 m" } }, { def: "bd", inputs: { b: "2 m" } }, { def: "other", inputs: { b: "2 m" } }]);
});
test("편집: 한쪽만 빈 줄은 op 없이 알림, 한글 조합 중에는 보내지 않음", async () => {
  const x = setup();
  x.s.add.fire("click");
  x.s.inputs[1].name.value = "b"; x.s.inputs[1].name.fire("input"); x.s.inputs[1].name.fire("change"); await x.s.chain;
  assert.equal(x.ops.length, 0);
  assert.match(x.s.status.textContent, /식이 비었습니다/);
  assert.equal(x.s.status.attrs.role, "alert");
  const y = setup();
  y.s.def.fire("compositionstart");
  y.s.def.value = "가"; y.s.def.fire("input"); y.s.def.fire("change"); y.s.def.fire("keydown", { key: "Enter", isComposing: true });
  await y.s.chain;
  assert.equal(y.ops.length, 0);
  y.s.def.fire("compositionend"); y.s.def.fire("change"); await y.s.chain;
  assert.equal(y.ops.length, 1);
});
test("저장 실패는 글을 보존하고 알리며 flush 를 막고, 다시 저장하면 풀린다 · 연결 전이면 막는다", async () => {
  let ok = false;
  const x = setup(undefined, report, async (op) => ok && (x.ops.push(op), true));
  x.s.def.value = "zz"; x.s.def.fire("input"); x.s.def.fire("change"); await x.s.chain;
  assert.equal(x.s.def.value, "zz");
  assert.equal(x.s.status.attrs.role, "alert");
  assert.equal(x.s.retry.hidden, false);
  assert.equal(await def.flush(x.row), false);
  ok = true;
  x.s.retry.fire("click"); await x.s.chain;
  assert.equal(x.ops.length, 1);
  assert.equal(await def.flush(x.row), true);
  const offline = setup(undefined, report, null);
  assert.equal(offline.s.def.readOnly, true);
  assert.equal(offline.s.inputs[0].expr.readOnly, true);
  assert.match(offline.s.status.textContent, /연결 전/);
});
test("update: 결과는 늘 다시 그리고, 미확정 글은 응답이 덮지 않으며, 확정된 값은 따라감", async () => {
  const x = setup();
  x.s.def.value = "mine"; x.s.def.fire("input");
  x.row.result = { block: { ok: true, fields: [{ name: "q", text: "9" }] } };
  x.row.view = { ...x.row.view, spec: { def: "theirs", inputs: {} } };
  def.update(x.row);
  assert.equal(x.s.def.value, "mine");
  assert.match(flat(x.s.result), /q9/);
  x.s.def.fire("change"); await x.s.chain;
  x.row.view = { ...x.row.view, spec: { def: "bd2", inputs: { w: "3" } } }; def.update(x.row);
  assert.equal(x.s.def.value, "bd2");
  assert.equal(x.s.inputs.length, 1);
  assert.equal(x.s.inputs[0].name.value, "w");
});
test("표 보기 선택은 화면 상태: 고르면 다시 그리지만 op 는 없음", () => {
  const x = setup();
  x.s.mode.value = "horizontal"; x.s.mode.fire("change");
  assert.equal(x.s.result.children[0].children[0].className, "block-table horizontal");
  x.s.mode.value = "vertical"; x.s.mode.fire("change");
  assert.equal(x.s.result.children[0].children[0].className, "block-table vertical");
  assert.equal(x.ops.length, 0);
});
test("인쇄·등록: 정의·입력·결과 표와 ＋ 메뉴 항목", () => {
  const box = def.print(document, { id: "b1", spec: { def: "bd", inputs: { a: "4 m" } } }, { results: { b1: { block: report } } });
  assert.equal(box.className, "pregion block");
  assert.equal(box.children[0].textContent, "블록 정의: bd");
  assert.equal(box.children[1].textContent, "a ≔ 4 m");
  assert.equal(box.children[2].children[0].className, "block-table vertical");
  assert.match(flat(def.print(document, {})), /정의 구역을 고르세요/);
  const kinds = require("../web/kinds.js");
  kinds.register("block", def);
  const item = kinds.menuItems().find((m) => m.of === "block");
  assert.deepEqual(item.insert(), { kind: "block" });
});
