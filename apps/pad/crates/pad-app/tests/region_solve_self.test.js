// web/regions/solve.js 안에 있던 시험을 옮긴 것(슬롭 정리 1). 실행: node --test crates/pad-app/tests/region_solve_self.test.js
const _path = require("node:path");
require("../web/ime.js"); // 전역 isImeKeyEvent(조합 중 Enter·Esc 가드) — index.html 의 ime.js 와 같다
const mod = require("../web/regions/solve.js");
const test = require("node:test"), assert = require("node:assert/strict");
const { Element } = require("./common/fake_dom.cjs");
const { check, makeSpec, pretty, layout, typeset, def, states } = mod;
const document = { createElement(tag) { return new Element(tag, this); } };
const flat = (n) => n.textContent + n.children.map(flat).join("");
const lines = (box) => box.children.map(flat);
const setup = (spec = { source: "sol := find(x, y)", section: "s2" }, edit) => {
  const ops = [];
  const row = { view: { id: "v1", kind: "solve", spec }, body: document.createElement("div"), edit: edit === null ? undefined : edit || (async (op) => { ops.push(op); return true; }) };
  def.draw(row);
  return { row, s: states.get(row), ops };
};

test("조판: 풀이 함수 이름만 굵게, := <= >= != 는 기호로, 식별자 안의 find 는 그대로", () => {
  assert.deepEqual(layout("sol := find(x, y)"), [{ k: "text", t: "sol ≔ " }, { k: "kw", t: "find" }, { k: "text", t: "(x, y)" }]);
  assert.deepEqual(layout("F(a) := minimize(f, x) "), [{ k: "text", t: "F(a) ≔ " }, { k: "kw", t: "minimize" }, { k: "text", t: "(f, x)" }]);
  assert.deepEqual(layout("refind(x) + find_2 + odesolve(t, 5)").map((p) => p.k + ":" + p.t), ["text:refind(x) + find_2 + ", "kw:odesolve", "text:(t, 5)"]);
  assert.equal(pretty('a <= b and "x<=y" != c'), 'a ≤ b and "x<=y" ≠ c');
  assert.deepEqual(layout(""), []);
  assert.deepEqual(layout(undefined), []);
});
test("조판은 글을 마크업으로 읽지 않고 구역 안내를 붙인다", () => {
  const box = typeset(document, { source: "<img src=x onerror=alert(1)>", section: " s9 " });
  assert.deepEqual(lines(box), ["<img src=x onerror=alert(1)>", "솔브 구역: s9"]);
  assert.deepEqual(lines(typeset(document, { source: "find(x)" })), ["find(x)", "솔브 구역: 이 영역이 든 구역"]);
  assert.deepEqual(lines(typeset(document, {})), ["(빈 솔브 — 결과 식을 쓰세요)"]);
});
test("check: 형식·상한, makeSpec: 구역 id 가 비면 키를 뺀다", () => {
  assert.deepEqual(check(undefined), {});
  assert.throws(() => check({ source: 1 }));
  assert.throws(() => check({ section: [] }));
  assert.throws(() => check([]));
  assert.throws(() => check({ source: "x".repeat(4097) }));
  assert.throws(() => check({ section: "s".repeat(257) }));
  assert.doesNotThrow(() => check({ source: "x".repeat(4096), section: "s".repeat(256) }));
  assert.deepEqual(makeSpec(" find(x) ", "  "), { source: "find(x)" });
  assert.deepEqual(makeSpec("find(x)", " s1 "), { source: "find(x)", section: "s1" });
});
test("편집: 글을 고치면 조판이 바뀌고 change 한 번에 op 한 개", async () => {
  const x = setup();
  x.s.source.value = "find(x)";
  x.s.source.fire("input");
  assert.deepEqual(lines(x.s.preview.children[0]), ["find(x)", "솔브 구역: s2"]);
  assert.equal(x.ops.length, 0);
  x.s.source.fire("change");
  x.s.source.fire("blur"); // 같은 글이라 두 번째는 op 없음
  await x.s.chain;
  assert.equal(x.ops.length, 1);
  assert.deepEqual(x.ops[0], { op: "kind", kind: "solve", region: "v1", spec: { source: "find(x)", section: "s2" } });
  assert.equal(x.s.status.textContent, "저장됨");
  assert.equal(await def.flush(x.row), true);
});
test("편집: 고치지 않았으면 op 없음, 구역 id 를 비우면 키만 빠진 op, Enter 는 즉시 보냄", async () => {
  const x = setup();
  x.s.source.fire("change"); await x.s.chain;
  assert.equal(x.ops.length, 0);
  x.s.section.value = "";
  x.s.section.fire("input");
  x.s.source.fire("keydown", { key: "Enter" });
  await x.s.chain;
  assert.deepEqual(x.ops.map((o) => o.spec), [{ source: "sol := find(x, y)" }]);
});
test("편집: 한글 조합 중에는 보내지 않는다", async () => {
  const x = setup();
  x.s.source.fire("compositionstart");
  x.s.source.value = "가"; x.s.source.fire("input"); x.s.source.fire("change"); x.s.source.fire("keydown", { key: "Enter", isComposing: true });
  await x.s.chain;
  assert.equal(x.ops.length, 0);
  x.s.source.fire("compositionend"); x.s.source.fire("change"); await x.s.chain;
  assert.equal(x.ops.length, 1);
});
test("저장 실패는 글을 보존하고 알리며 flush 를 막고, 다시 저장하면 풀린다", async () => {
  let ok = false;
  const x = setup(undefined, async (op) => ok && (x.ops.push(op), true));
  x.s.source.value = "minerr(z)"; x.s.source.fire("input"); x.s.source.fire("change"); await x.s.chain;
  assert.equal(x.s.source.value, "minerr(z)");
  assert.equal(x.s.status.attrs.role, "alert");
  assert.equal(x.s.retry.hidden, false);
  assert.equal(await def.flush(x.row), false);
  ok = true;
  x.s.retry.fire("click"); await x.s.chain;
  assert.equal(x.ops.length, 1);
  assert.equal(await def.flush(x.row), true);
});
test("너무 긴 글·연결 전: op 없음, 글 보존", async () => {
  const long = setup();
  long.s.source.value = "x".repeat(4097); long.s.source.fire("input"); long.s.source.fire("change"); await long.s.chain;
  assert.equal(long.ops.length, 0);
  assert.equal(long.s.status.attrs.role, "alert");
  const offline = setup(undefined, null);
  assert.equal(offline.s.source.readOnly, true);
  assert.equal(offline.s.save.disabled, true);
  assert.match(offline.s.status.textContent, /연결 전/);
  assert.equal(offline.s.source.value, "sol := find(x, y)");
});
test("update: 미확정 글은 응답이 덮지 않고, 확정된 값은 따라간다", async () => {
  const x = setup();
  x.s.source.value = "mine"; x.s.source.fire("input");
  x.row.view = { ...x.row.view, spec: { source: "theirs" } }; def.update(x.row);
  assert.equal(x.s.source.value, "mine");
  x.s.source.fire("change"); await x.s.chain;
  x.row.view = { ...x.row.view, spec: { source: "maximize(f, x)", section: "s7" } }; def.update(x.row);
  assert.equal(x.s.source.value, "maximize(f, x)");
  assert.equal(x.s.section.value, "s7");
  assert.deepEqual(lines(x.s.preview.children[0]), ["maximize(f, x)", "솔브 구역: s7"]);
});
test("인쇄·등록: 정적 조판 상자와 ＋ 메뉴 항목", () => {
  const box = def.print(document, { spec: { source: "find(x)" } });
  assert.equal(box.className, "pregion solve");
  assert.deepEqual(lines(box.children[0]), ["find(x)", "솔브 구역: 이 영역이 든 구역"]);
  const kinds = require("../web/kinds.js");
  kinds.register("solve", def);
  const item = kinds.menuItems().find((m) => m.of === "solve");
  assert.deepEqual(item.insert(), { kind: "solve" });
  assert.equal(def.print(document, {}).children[0].children[0].textContent, "(빈 솔브 — 결과 식을 쓰세요)");
});
