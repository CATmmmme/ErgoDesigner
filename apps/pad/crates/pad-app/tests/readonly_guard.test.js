// 가짜 DOM 읽기 전용 속성 가드(common/readonly_guard.cjs) 자체 시험 — 진짜 브라우저가 던지는 자리에서 던지고, 쓸 수 있는 자리는 막지 않는다.
const test = require("node:test"), assert = require("node:assert/strict");
const { guardReadonly } = require("./common/readonly_guard.cjs");
const { El, Element, PlotEl } = require("./common/fake_dom.cjs");

class Fake { constructor(tag) { this.tagName = tag; } }
guardReadonly(Fake);

test("textarea·select 의 type 대입은 진짜 DOM 과 같은 TypeError", () => {
  assert.throws(() => { new Fake("textarea").type = "text"; }, { name: "TypeError", message: /Cannot set property type of #<HTMLTextAreaElement> which has only a getter/ });
  assert.throws(() => { new Fake("SELECT").type = "x"; }, /HTMLSelectElement/);
});

test("input·button 의 type 은 쓸 수 있고 읽으면 그 값", () => {
  const i = new Fake("input"), b = new Fake("button");
  i.type = "range"; b.type = "button";
  assert.equal(i.type, "range");
  assert.equal(b.type, "button");
});

test("form·list·labels·validity 등도 폼 컨트롤에서 던지고, div 에는 일반 속성처럼 쓴다", () => {
  for (const [tag, prop] of [["input", "form"], ["input", "list"], ["textarea", "labels"], ["select", "validity"], ["select", "selectedOptions"], ["label", "control"], ["button", "willValidate"]]) {
    assert.throws(() => { new Fake(tag)[prop] = 1; }, TypeError, `${tag}.${prop}`);
  }
  const d = new Fake("div");
  d.type = "x"; d.form = 2;
  assert.deepEqual([d.type, d.form], ["x", 2]);
});

test("공용 가짜 요소(El·Element·PlotEl)에 가드가 걸려 있다", () => {
  assert.throws(() => { new El("textarea").type = "text"; }, TypeError);
  assert.throws(() => { new Element("select", {}).type = "text"; }, TypeError);
  assert.throws(() => { new PlotEl("textarea", {}).type = "text"; }, TypeError);
});
