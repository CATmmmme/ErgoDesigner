// web/regions/analysis.js 안에 있던 시험을 옮긴 것(슬롭 정리 1). 실행: node --test crates/pad-app/tests/region_analysis_self.test.js
const _path = require("node:path");
const mod = require("../web/regions/analysis.js");
const test = require("node:test"), assert = require("node:assert/strict");
const { summarize, def } = mod;
class Element {
  constructor(tag, document) {
    Object.assign(this, { tagName: tag, ownerDocument: document, children: [], attrs: {}, className: "", textContent: "" });
  }
  append(...nodes) { this.children.push(...nodes); }
  setAttribute(k, v) { this.attrs[k] = v; }
}
require("./common/readonly_guard.cjs").guardReadonly(Element);
const document = { createElement(tag) { return new Element(tag, this); } };
const flat = (n) => n.textContent + n.children.map(flat).join("|");
const DATA = { summary: { max_displacement_mm: 1.52123, max_von_mises_MPa: 120.4 }, observables: { uz_mean_mm: -1.5153 }, mesh: { element: "C3D10", nodes: 100, elements: 40 }, notes: ["선형 등방 소변형 모델"] };
const drawn = (spec) => {
  const row = { view: { id: "a1", kind: "analysis", spec }, body: document.createElement("div") };
  def.draw(row);
  return row;
};

test("옛 문서의 해석 영역: 걷었다는 한 줄과 저장된 결과가 읽기 전용으로 보이고 고치는 단추·편집 길이 없다", () => {
  const row = drawn({ kind: "beam", engine: "orca-solver", model: { length_mm: "200 mm" }, result: { data: DATA } });
  assert.equal(row.mode, "keep");
  const text = flat(row.body);
  assert.match(text, /해석 기능은 뺐습니다\(2026-11-25\).*보 해석 결과/);
  assert.match(text, /최대 변위: 1\.5212 mm/);
  assert.match(text, /최대 von Mises 응력: 120\.4 MPa/);
  assert.match(text, /메시: C3D10 · 절점 100 · 요소 40/);
  assert.deepEqual(def.tools({}), []);
  assert.equal(def.menu, undefined, "＋ 메뉴에 해석 영역 넣기가 없다");
  assert.equal(row.edit, undefined);
});
test("edge: 결과가 없거나 모르는 종류여도 그린다", () => {
  assert.match(flat(drawn({ kind: "beam" }).body), /저장된 해석 결과 없음/);
  assert.match(flat(drawn({}).body), /저장된 해석 결과 없음/);
  assert.match(flat(drawn({ kind: "future" }).body), /future 해석 결과/);
});
test("요약 이름표: 걷기 전 보조의 결과 키(원관·닫힌 식·유동·회로)", () => {
  assert.deepEqual(summarize({ data: { summary: { tip_deflection_mm: 0.07 } } }), [["끝 처짐", "0.07 mm"]]);
  assert.deepEqual(summarize({ data: { summary: {} } }), []);
  assert.deepEqual(summarize({ data: { variables: [{ name: "Pump.p", final: 3, unit: "Pa" }] } }), [["Pump.p", "3 Pa"]]);
});
test("인쇄: 종류와 저장된 결과 요약만", () => {
  const printed = def.print(document, { spec: { kind: "plate", result: { data: DATA } } });
  assert.match(flat(printed), /해석: 판/);
  assert.match(flat(printed), /최대 변위: 1\.5212 mm/);
  assert.equal(printed.className, "pregion analysis");
});
