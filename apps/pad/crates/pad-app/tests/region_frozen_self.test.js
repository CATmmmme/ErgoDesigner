// web/regions/frozen.js 안에 있던 시험을 옮긴 것(슬롭 정리 1). 실행: node --test crates/pad-app/tests/region_frozen_self.test.js
const { shortHash, resultText, band, def } = require("../web/regions/frozen.js");
const test = require("node:test");
const assert = require("node:assert/strict");
const document = { createElement: () => ({ children: [], attrs: {}, append(...nodes) { this.children.push(...nodes); }, setAttribute(k, v) { this.attrs[k] = v; } }) };
const spec = { kind: "math", sha256: "ab".repeat(32), result: { text: "5 m" }, values: { x: "5 m" } };
test("regression: 머리띠는 원래 종류와 해시 앞 12자만 말하고 식 글은 없다", () => {
  const box = band(document, { spec });
  assert.match(box.textContent, /수식 영역/);
  assert.ok(box.textContent.includes("ab".repeat(6)) && !box.textContent.includes("ab".repeat(7)));
  assert.equal(box.attrs.role, "note");
  assert.equal(band(document, { spec: {} }).textContent.includes("해시"), false);
});
test("edge: 결과 글 — 오류·글·빈 결과, 인쇄는 결과 맵이 우선", () => {
  assert.equal(resultText({ error: "보호된 영역" }), "보호된 영역");
  assert.equal(resultText(null), "");
  assert.equal(resultText({}), "");
  assert.equal(def.print(document, { id: "r", spec }, { results: { r: { text: "7 m" } } }).textContent, "7 m");
  assert.equal(def.print(document, { id: "r", spec }, {}).textContent, "5 m");
});
test("integration regression: 등록표·편집 단추 없음·읽기 전용 본문", () => {
  const kinds = require("../web/kinds.js");
  kinds.register("frozen", def);
  assert.deepEqual(kinds.get("frozen").tools({ spec }), []);
  const row = { body: document.createElement("div"), view: { spec } };
  row.body.ownerDocument = document;
  kinds.get("frozen").draw(row);
  assert.equal(row.mode, "keep");
  assert.equal(row.body.children.length, 1);
  assert.equal(kinds.menuItems().some((m) => m.of === "frozen"), false, "＋ 메뉴에는 없다(만드는 길은 배포용 저장뿐)");
});
