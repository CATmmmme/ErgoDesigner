// 검증 블록 화면(web/regions/verify.js) 시험. 실행: node --test crates/pad-app/tests/verify_region.test.js
// 칸 편집 → kind op 한 개, 판정(통과·실패·미지원) 표시는 글자·기호를 함께, 재계산 결과(row.result)로 다시 그림, ＋ 메뉴·인쇄 조각.
const test = require("node:test");
const assert = require("node:assert/strict");

const kinds = require("../web/kinds.js");
globalThis.padKinds = kinds;
const { inputError, makeSpec, judgement, def, states } = require("../web/regions/verify.js");

class Element {
  constructor(tag, document) {
    Object.assign(this, { tagName: tag, ownerDocument: document, children: [], attrs: {}, style: {}, events: {}, className: "", value: "", textContent: "", hidden: false, readOnly: false });
  }
  append(...nodes) { this.children.push(...nodes); }
  replaceChildren(...nodes) { this.children = nodes; }
  setAttribute(k, v) { this.attrs[k] = v; }
  addEventListener(name, fn) { (this.events[name] ||= []).push(fn); }
  fire(name, extra = {}) { for (const fn of this.events[name] || []) fn({ key: "", preventDefault() {}, ...extra }); }
}
require("./common/readonly_guard.cjs").guardReadonly(Element);
const document = { createElement(tag) { return new Element(tag, this); } };
const flat = (n) => (n.textContent || "") + n.children.map(flat).join(" ");

const SPEC = { reference: "250 MPa", tol: "5 MPa", tol_source: "표 3", target: "sigma" };
const PASS = { text: "통과", verify: { verdict: "pass", label: "통과", actual: { v: 252000000, unit: "kg/(m*s^2)" }, reference: { v: 250000000, unit: "kg/(m*s^2)" }, diff: { v: 2000000, unit: "kg/(m*s^2)" }, tol: { v: 5000000, unit: "kg/(m*s^2)" }, tol_source: "표 3" } };
const setup = (spec = SPEC, edit, result = null) => {
  const ops = [];
  const row = { view: { id: "v1", kind: "verify", spec }, result, out: new Element("output", document), body: document.createElement("div"), edit: edit === null ? undefined : edit || (async (op) => { ops.push(op); return true; }) };
  def.draw(row);
  return { row, s: states.get(row), ops };
};
const type = (input, value) => { input.value = value; input.fire("input"); input.fire("change"); };

test("regression: 칸이 저장된 값을 보이고, 고친 칸만 바뀐 op 한 개(안 고친 수는 수로 보존)", async () => {
  const x = setup({ reference: 1, tol: 0.5, tol_source: "근거" });
  assert.equal(x.s.inputs.reference.value, "1");
  assert.equal(x.s.inputs.target.value, "");
  assert.equal(x.row.out.hidden, true);
  type(x.s.inputs.target, " x ");
  await x.s.chain;
  assert.deepEqual(x.ops, [{ op: "kind", kind: "verify", region: "v1", spec: { reference: 1, tol: 0.5, tol_source: "근거", target: "x" } }]);
  assert.equal(x.s.status.textContent, "저장됨");
  x.s.inputs.target.fire("blur"); await x.s.chain; // 같은 값은 다시 보내지 않는다
  assert.equal(x.ops.length, 1);
  assert.equal(await def.flush(x.row), true);
});

test("edge: target 을 비우면 키가 빠지고, 비어 있던 필수 칸은 안 건드리면 안 들어가며, 키 순서는 Rust 와 같다", () => {
  assert.deepEqual(Object.keys(makeSpec(SPEC, { ...SPEC, target: "" }, new Set(["target"]))), ["reference", "tol", "tol_source"]);
  assert.deepEqual(Object.keys(makeSpec({}, { target: "a", reference: "", tol: "1", tol_source: "" }, new Set(["target", "tol", "reference"]))), ["tol", "target"]);
  assert.deepEqual(Object.keys(makeSpec(SPEC, SPEC, new Set())), ["reference", "tol", "tol_source", "target"]);
});

test("edge: 저장 실패는 글을 보존하고 알리며 flush 를 막고, 다시 저장하면 풀린다", async () => {
  let ok = false;
  const ops = [];
  const x = setup(SPEC, async (op) => ok && (ops.push(op), true));
  type(x.s.inputs.tol, "9 MPa"); await x.s.chain;
  assert.equal(x.s.inputs.tol.value, "9 MPa");
  assert.equal(x.s.status.attrs.role, "alert");
  assert.equal(x.s.retry.hidden, false);
  assert.equal(await def.flush(x.row), false);
  ok = true;
  x.s.retry.fire("click"); await x.s.chain;
  assert.equal(ops.length, 1);
  assert.equal(await def.flush(x.row), true);
});

test("edge: 한글 조합 중에는 보내지 않고, 연결 전에는 읽기 전용", async () => {
  const x = setup();
  x.s.inputs.target.fire("compositionstart");
  x.s.inputs.target.value = "가"; x.s.inputs.target.fire("input"); x.s.inputs.target.fire("change"); await x.s.chain;
  assert.equal(x.ops.length, 0);
  x.s.inputs.target.fire("compositionend"); x.s.inputs.target.fire("change"); await x.s.chain;
  assert.equal(x.ops.length, 1);
  const offline = setup(SPEC, null);
  assert.equal(offline.s.inputs.target.readOnly, true);
  assert.match(offline.s.status.textContent, /연결 전/);
});

test("regression: 판정은 글자·기호·class 로 구분하고 미지원 이유·오류도 보인다", () => {
  const pass = judgement(document, SPEC, PASS);
  assert.match(flat(pass), /✓ 통과/);
  assert.match(flat(pass), /실제값[\s\S]*252000000 kg\/\(m\*s\^2\)[\s\S]*차이[\s\S]*2000000/);
  assert.equal(pass.children[0].children[0].className, "chip s-pass");
  const fail = judgement(document, SPEC, { verify: { verdict: "fail", label: "실패", actual: PASS.verify.actual } });
  assert.match(flat(fail), /✗ 실패/);
  assert.equal(fail.children[0].children[0].className, "chip s-fail");
  const unsupported = judgement(document, SPEC, { verify: { verdict: "unsupported", label: "미지원", reason: "비교 대상 'q' 을(를) 계산하지 못했습니다" } });
  assert.match(flat(unsupported), /– 미지원[\s\S]*계산하지 못했습니다/);
  const err = judgement(document, SPEC, { error: "단위가 맞지 않습니다", code: "unit_mismatch" });
  assert.match(flat(err), /판정 오류: 단위가 맞지 않습니다/);
  assert.equal(err.children[0].attrs.role, "alert");
  assert.match(flat(judgement(document, {}, null)), /입력 오류: 기준값\(reference\)이 필요합니다/);
  assert.match(flat(judgement(document, SPEC, null)), /아직 계산하지 않았습니다/);
});

test("regression: 재계산 결과가 오면 판정이 다시 그려지고, 미확정 글은 안 덮는다", async () => {
  const x = setup(SPEC, undefined, PASS);
  assert.match(flat(x.s.judge), /✓ 통과/);
  x.row.result = { verify: { verdict: "fail", label: "실패", actual: PASS.verify.actual } };
  def.update(x.row);
  assert.match(flat(x.s.judge), /✗ 실패/, "대상이 바뀐 재계산이 판정을 새로 보인다");
  x.s.inputs.target.value = "mine"; x.s.inputs.target.fire("input");
  x.row.view = { ...x.row.view, spec: { ...SPEC, target: "theirs" } }; def.update(x.row);
  assert.equal(x.s.inputs.target.value, "mine");
  x.s.inputs.target.fire("change"); await x.s.chain;
  x.row.view = { ...x.row.view, spec: { ...SPEC, target: "undone" } }; def.update(x.row);
  assert.equal(x.s.inputs.target.value, "undone");
});

test("edge: 필수값 누락·빈 근거·음수 허용치·글이 아닌 대상은 입력 오류", () => {
  for (const key of ["reference", "tol", "tol_source"]) {
    const draft = { ...SPEC };
    delete draft[key];
    assert.match(inputError(draft), new RegExp(key));
    for (const value of [null, " "]) assert.notEqual(inputError({ ...SPEC, [key]: value }), "");
  }
  for (const tol of [-1, Infinity, NaN]) assert.notEqual(inputError({ ...SPEC, tol }), "");
  assert.equal(inputError({ ...SPEC, tol: 0 }), "");
  assert.notEqual(inputError({ ...SPEC, tol_source: 1 }), "");
  assert.notEqual(inputError({ ...SPEC, target: 3 }), "");
  assert.equal(inputError({ reference: "1 m", tol: "1 mm", tol_source: "표 3" }), "", "target 이 없는 옛 블록은 입력 오류가 아니라 미지원이다");
});

test("integration: ＋ 메뉴 항목·등록·인쇄(판정 글자와 HTML 문자 보존)", () => {
  const item = kinds.menuItems().find((m) => m.id === "add-verify");
  assert.equal(item.of, "verify");
  assert.equal(item.label, "검증 영역 넣기");
  assert.deepEqual(item.insert(), { kind: "verify" });
  assert.equal(kinds.get("verify").label, "검증 블록");
  const box = def.print(document, { id: "v1", spec: { ...SPEC, tol_source: "<img src=x onerror=alert(1)>" } }, { results: { v1: PASS } });
  assert.equal(box.className, "pregion verify");
  const text = flat(box);
  assert.match(text, /✓ 통과/);
  assert.match(text, /비교 대상[\s\S]*sigma[\s\S]*기준값[\s\S]*250 MPa[\s\S]*허용치 근거[\s\S]*<img src=x onerror=alert\(1\)>[\s\S]*실제값[\s\S]*차이/);
  assert.match(flat(def.print(document, { id: "v1", spec: { reference: "1 m" } }, { results: {} })), /미입력/);
});

test("regression: 칸을 잇달아 고쳐도 응답이 늦은 사이 앞 칸 수정이 되돌려지지 않는다(change·blur 중복 포함)", async () => {
  const ops = [], gates = [];
  const x = setup(SPEC, (op) => new Promise((resolve) => { ops.push(op); gates.push(() => resolve(true)); }));
  const { inputs } = x.s;
  inputs.target.value = "y"; inputs.target.fire("input"); inputs.target.fire("change"); inputs.target.fire("blur"); // Tab: change 뒤 blur 가 한 번 더
  inputs.tol.value = "1 MPa"; inputs.tol.fire("input"); inputs.tol.fire("change"); // 첫 응답은 아직 안 옴
  await Promise.resolve();
  gates[0]();
  await new Promise((r) => setTimeout(r, 0));
  gates[1]();
  const flushed = def.flush(x.row);
  await new Promise((r) => setTimeout(r, 0));
  assert.equal(await flushed, true);
  assert.equal(ops.length, 2, "중복 확정은 보내지 않는다");
  assert.deepEqual(ops[1].spec, { reference: "250 MPa", tol: "1 MPa", tol_source: "표 3", target: "y" }, "두 번째 op 는 앞 칸 수정(target y)을 그대로 싣는다");
  assert.equal(x.s.status.textContent, "저장됨");
});

test("regression: flush 는 응답 전 수정이 다 저장된 뒤에야 성공한다", async () => {
  let release;
  const x = setup(SPEC, () => new Promise((resolve) => { release = () => resolve(true); }));
  x.s.inputs.target.value = "y"; x.s.inputs.target.fire("input"); x.s.inputs.target.fire("change");
  let done = false;
  const flushed = def.flush(x.row).then((ok) => { done = true; return ok; });
  await new Promise((r) => setTimeout(r, 0));
  assert.equal(done, false);
  release();
  assert.equal(await flushed, true);
});

test("edge: 수치가 null(넘침 등)이면 그 칸을 비워 그리고 예외가 없으며, 표시 단위가 있으면 그 단위를 알린다", () => {
  const nulls = { verify: { verdict: "fail", label: "실패", actual: { v: 1, unit: "m" }, reference: { v: 2, unit: "m" }, diff: { v: null, unit: "m" }, tol: { v: 1, unit: "m" } } };
  const view = judgement(document, SPEC, nulls);
  assert.match(flat(view), /차이\s+허용치/, "차이 칸은 비어 있다");
  assert.match(flat(view), /SI 단위로 표시/);
  const box = def.print(document, { id: "v1", spec: SPEC }, { results: { v1: nulls } });
  assert.match(flat(box), /실제값[\s\S]*1 m/);
  const shownUnit = judgement(document, SPEC, { verify: { ...nulls.verify, display: "MPa", diff: { v: 2, unit: "MPa" } } });
  assert.match(flat(shownUnit), /수치는 MPa 단위로 표시/);
});
