// 영역 종류 등록표(web/kinds.js, P2-C2) 시험. 실행: node --test crates/pad-app/tests/kinds.test.js
// 편집 화면의 boot(DOM·IPC 흉내)는 web_contract.test.js 와 같이 web_app.test.js 앞 도구 부분을 잘라 쓴다.
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");

const kinds = require("../web/kinds.js");

const text = fs.readFileSync(path.join(__dirname, "web_app.test.js"), "utf8");
const cut = (from, to) => {
  const a = text.indexOf(from);
  const b = text.indexOf(to, a);
  assert.ok(a >= 0 && b > a, `web_app.test.js 에서 ${from} 구간을 못 찾음`);
  return text.slice(a, b);
};
const tools = `${cut("const SRC =", 'test("저장 대화상자')}`;
const { boot, summary, settle } = new Function("fs", "path", "vm", "__dirname", `${tools}\nreturn { boot, summary, settle };`)(fs, path, vm, __dirname);

test("등록: 같은 종류를 두 번 등록하면 칸이 합쳐지고, 종류 이름 없이는 던진다", () => {
  const k = vm.runInNewContext(`${fs.readFileSync(path.join(__dirname, "../web/kinds.js"), "utf8")}; window.padKinds`, { window: {} });
  k.register("x", { label: "엑스" });
  k.register("x", { print: () => 1 });
  assert.equal(k.get("x").label, "엑스");
  assert.equal(typeof k.get("x").print, "function");
  assert.equal(k.get("nope"), null);
  assert.throws(() => k.register("", {}));
});

test("종류 키는 kind 를 먼저, 없으면 type 을 읽는다", () => {
  assert.equal(kinds.kindOf({ kind: "math", type: "x" }), "math");
  assert.equal(kinds.kindOf({ type: "plot" }), "plot");
  assert.equal(kinds.kindOf({}), "");
  assert.equal(kinds.kindOf(null), "");
});

test("＋ 메뉴 항목은 order 순이고 menu 가 없는 종류는 빠진다", () => {
  const k = vm.runInNewContext(`${fs.readFileSync(path.join(__dirname, "../web/kinds.js"), "utf8")}; window.padKinds`, { window: {} });
  k.register("late", { order: 50, menu: { id: "add-late", icon: "plus", label: "나중", insert: () => ({ kind: "late" }) } });
  k.register("none", { order: 1 });
  k.register("early", { order: 5, menu: { id: "add-early", icon: "plus", label: "먼저", kind: "select" } });
  assert.equal(JSON.stringify(k.menuItems().map((m) => [m.id, m.kind, m.of])), JSON.stringify([["add-early", "select", "early"], ["add-late", "button", "late"]])); // 다른 realm 객체라 문자열로 견준다
});

test("편집 화면: math·text·selector 가 등록표에 올라 있고 ＋ 메뉴 항목 id 가 그대로다", async () => {
  const app = boot();
  await settle();
  app.show(summary("d1", null, [{ section: "s", id: "r1", kind: "math", source: "x" }]));
  assert.equal(app.get("add").disabled, false);
  assert.equal(app.get("add-text").disabled, false);
});

test("편집 화면: 등록표에 없는 종류는 '지원 전' 상자, 편집기 없음, 영역 이름도 지원 전", async () => {
  const app = boot();
  await settle();
  app.show(summary("d1", null, [{ section: "s", id: "p1", type: "plot", spec: { a: 1 } }]));
  const row = app.row("p1");
  assert.equal(row.mode, "keep");
  assert.match(row.body.children[0].textContent, /지원 전 영역/);
  assert.match(row.body.children[0].textContent, /그대로 보존/);
  assert.equal(row.name, "지원 전 영역 1");
  assert.equal(row.el.attrs["aria-label"], "지원 전 영역 1");
  assert.equal(row.view.spec.a, 1, "내용은 그대로");
});

test("인쇄 화면: 등록표의 print 를 부르고, 없는 종류는 '지원 전' 한 줄", async () => {
  globalThis.padKinds = kinds;
  const { render } = await import(`file:///${path.join(__dirname, "..", "web", "print.js").replaceAll("\\", "/")}`);
  kinds.register("demo", { print: (document) => Object.assign(document.createElement("div"), { className: "pregion demo" }) });
  const doc = {
    createElement: () => ({ children: [], className: "", textContent: "", attrs: {}, append(...x) { this.children.push(...x); }, setAttribute(k, v) { this.attrs[k] = v; } }),
    createDocumentFragment: () => ({ children: [], append(...x) { this.children.push(...x); } }),
  };
  const root = { children: [], append(f) { this.children.push(...f.children); } };
  const n = render({ regions: [{ id: "d", kind: "demo" }, { id: "u", type: "plot" }], results: {} }, root, { document: doc });
  assert.equal(n, 2);
  assert.equal(root.children[0].className, "pregion demo");
  assert.equal(root.children[1].className, "pregion unknown");
  assert.match(root.children[1].children[0].textContent, /지원 전 영역.*인쇄하지 않음/);
});
