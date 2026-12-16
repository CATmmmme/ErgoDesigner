// web/regions/program.js 안에 있던 시험을 옮긴 것(슬롭 정리 1). 실행: node --test crates/pad-app/tests/region_program_self.test.js
const _path = require("node:path");
require("../web/ime.js"); // 전역 isImeKeyEvent(조합 중 Enter·Esc 가드) — index.html 의 ime.js 와 같다
const mod = require("../web/regions/program.js");
const test = require("node:test"), assert = require("node:assert/strict");
const { Element } = require("./common/fake_dom.cjs");
const { check, makeSpec, layout, typeset, arrowAt, pretty, def, states } = mod;
const document = { createElement(tag) { return new Element(tag, this); } };
const flat = (n) => n.textContent + n.children.map(flat).join("");
const lines = (box) => box.children.map(flat);
const setup = (spec = { source: "x <- 1", name: "y" }, edit) => {
  const ops = [];
  const row = { view: { id: "p1", kind: "program", spec }, body: document.createElement("div"), edit: edit === null ? undefined : edit || (async (op) => { ops.push(op); return true; }) };
  def.draw(row);
  return { row, s: states.get(row), ops };
};
const SRC = "s <- 0\nfor i in 1..3\n  if i == 2\n    continue\n  else if i >= 5\n    break\n  otherwise\n    s <- s + i\n  end\nend\ntry\n  r <- 1 / 0\non error\n  return -1\nend";

test("조판: 들여쓰기·키워드·← 는 보이고 end 줄은 안 그린다", () => {
  const rows = layout(SRC);
  assert.deepEqual(rows.map((r) => [r.depth, r.parts.map((p) => p.t).join("")]), [
    [0, "s ← 0"], [0, "for i in 1..3"], [1, "if i == 2"], [2, "continue"], [1, "else if i ≥ 5"], [2, "break"],
    [1, "otherwise"], [2, "s ← s + i"], [0, "try"], [1, "r ← 1 / 0"], [0, "on error"], [1, "return -1"],
  ]);
  assert.equal(rows[1].parts[0].k, "kw");
  assert.equal(rows[0].parts[1].k, "arrow");
});
test("조판 경계: 띄운 a < -1 은 비교, 괄호·문자열 안 <- 와 end + 1 은 그대로", () => {
  assert.equal(arrowAt("a < -1"), null);
  assert.deepEqual(arrowAt("a<-1"), [1, 2]);
  assert.equal(arrowAt("f(a<-1)"), null);
  assert.equal(arrowAt('"a<-1"'), null);
  assert.equal(pretty('a <= b and "x<=y"'), 'a ≤ b and "x<=y"');
  const rows = layout("end + 1\ntry ← 3\nreturn");
  assert.deepEqual(rows.map((r) => r.parts.map((p) => p.t).join("")), ["end + 1", "try ← 3", "return"]);
  assert.deepEqual(layout(""), []);
  assert.deepEqual(layout("end\nend\nx"), [{ depth: 0, parts: [{ k: "text", t: "x" }] }]);
});
test("조판은 글을 마크업으로 읽지 않고 이름 머리를 앞에 붙인다", () => {
  const box = typeset(document, { source: "<img src=x onerror=alert(1)>", name: "f(x)" });
  assert.deepEqual(lines(box), ["f(x) ≔", "<img src=x onerror=alert(1)>"]);
  assert.deepEqual(lines(typeset(document, {})), ["(빈 프로그램)"]);
});
test("check: 형식·상한", () => {
  assert.deepEqual(check(undefined), {});
  assert.throws(() => check({ source: 1 }));
  assert.throws(() => check({ name: [] }));
  assert.throws(() => check({ source: "x".repeat(65537) }));
  assert.doesNotThrow(() => check({ source: "x".repeat(65536) }));
  assert.deepEqual(makeSpec("a", "  "), { source: "a" });
  assert.deepEqual(makeSpec("a", " f(x) "), { source: "a", name: "f(x)" });
});
test("편집: 글을 고치면 조판이 바뀌고 change 한 번에 op 한 개", async () => {
  const x = setup();
  x.s.ta.value = "x <- 2\nreturn x";
  x.s.ta.fire("input");
  assert.deepEqual(lines(x.s.preview.children[0]), ["y ≔", "x ← 2", "return x"]);
  assert.equal(x.ops.length, 0);
  x.s.ta.fire("change");
  x.s.ta.fire("blur"); // 같은 글이라 두 번째는 op 없음
  await x.s.chain;
  assert.equal(x.ops.length, 1);
  assert.deepEqual(x.ops[0], { op: "kind", kind: "program", region: "p1", spec: { source: "x <- 2\nreturn x", name: "y" } });
  assert.equal(x.s.status.textContent, "저장됨");
  assert.equal(await def.flush(x.row), true);
});
test("편집: 고치지 않았거나 이름을 비우면 키만 빠진 op, Ctrl+Enter 는 즉시 보냄", async () => {
  const x = setup();
  x.s.ta.fire("change"); await x.s.chain;
  assert.equal(x.ops.length, 0);
  x.s.name.value = "";
  x.s.name.fire("input");
  x.s.ta.fire("keydown", { key: "Enter", ctrlKey: true });
  await x.s.chain;
  assert.deepEqual(x.ops.map((o) => o.spec), [{ source: "x <- 1" }]);
});
test("편집: 한글 조합 중에는 보내지 않는다", async () => {
  const x = setup();
  x.s.ta.fire("compositionstart");
  x.s.ta.value = "가"; x.s.ta.fire("input"); x.s.ta.fire("change"); x.s.ta.fire("keydown", { key: "Enter", ctrlKey: true, isComposing: true });
  await x.s.chain;
  assert.equal(x.ops.length, 0);
  x.s.ta.fire("compositionend"); x.s.ta.fire("change"); await x.s.chain;
  assert.equal(x.ops.length, 1);
});
test("저장 실패는 글을 보존하고 알리며 flush 를 막고, 다시 저장하면 풀린다", async () => {
  let ok = false;
  const x = setup(undefined, async (op) => ok && (x.ops.push(op), true));
  x.s.ta.value = "z <- 9"; x.s.ta.fire("input"); x.s.ta.fire("change"); await x.s.chain;
  assert.equal(x.s.ta.value, "z <- 9");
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
  long.s.ta.value = "x".repeat(65537); long.s.ta.fire("input"); long.s.ta.fire("change"); await long.s.chain;
  assert.equal(long.ops.length, 0);
  assert.equal(long.s.status.attrs.role, "alert");
  const offline = setup(undefined, null);
  assert.equal(offline.s.ta.readOnly, true);
  assert.equal(offline.s.save.disabled, true);
  assert.match(offline.s.status.textContent, /연결 전/);
  assert.equal(offline.s.ta.value, "x <- 1");
});
test("update: 미확정 글은 응답이 덮지 않고, 확정된 값은 따라간다", async () => {
  const x = setup();
  x.s.ta.value = "mine"; x.s.ta.fire("input");
  x.row.view = { ...x.row.view, spec: { source: "theirs" } }; def.update(x.row);
  assert.equal(x.s.ta.value, "mine");
  x.s.ta.fire("change"); await x.s.chain;
  x.row.view = { ...x.row.view, spec: { source: "undone", name: "g(a)" } }; def.update(x.row);
  assert.equal(x.s.ta.value, "undone");
  assert.equal(x.s.name.value, "g(a)");
  assert.deepEqual(lines(x.s.preview.children[0]), ["g(a) ≔", "undone"]);
});
test("인쇄·등록: 정적 조판 상자와 ＋ 메뉴 항목", () => {
  const box = def.print(document, { spec: { source: "a <- 1" } });
  assert.equal(box.className, "pregion program");
  assert.deepEqual(lines(box.children[0]), ["a ← 1"]);
  const kinds = require("../web/kinds.js");
  kinds.register("program", def);
  const item = kinds.menuItems().find((m) => m.of === "program");
  assert.deepEqual(item.insert(), { kind: "program" });
  assert.equal(def.print(document, {}).children[0].children[0].textContent, "(빈 프로그램)");
});
