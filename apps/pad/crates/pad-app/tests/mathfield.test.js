// mathfield.js(MathLive 패드 프로필)를 가짜 MathLive 위에서 시험한다. 진짜 MathLive 는 창이 있어야 돌므로 여기서는 설정 순서와 키 처리만 본다.
const test = require("node:test");
const { isImeKeyEvent } = require("../web/ime.js"); // 전역 isImeKeyEvent(조합 중 Enter·Esc 가드) — index.html 의 ime.js 와 같다
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");

const SRC = fs.readFileSync(path.join(__dirname, "..", "web", "mathfield.js"), "utf8");

// 붙기 전에 macros·keybindings·inlineShortcuts 를 읽거나 쓰면 진짜 MathLive 처럼 던진다.
class FakeField {
  constructor() {
    this.mounted = false;
    this.listeners = {};
    this.commands = [];
    this.position = 0;
    this.text = "";
    this._mathfield = { model: { at: () => ({ parentBranch: this.branch }) } };
    this.store = { macros: { keep: "k" }, keybindings: [{ key: "old", command: "x" }], inlineShortcuts: { xx: 1, kg: 1, pi: 1, max: 1 } };
  }
  addEventListener(type, fn) {
    (this.listeners[type] ||= []).push(fn);
  }
  executeCommand(c) {
    this.commands.push(c);
  }
  getValue() {
    return this.text;
  }
}
for (const k of ["macros", "keybindings", "inlineShortcuts"]) {
  Object.defineProperty(FakeField.prototype, k, {
    get() {
      if (!this.mounted) throw new Error("Mathfield not mounted");
      return this.store[k];
    },
    set(v) {
      if (!this.mounted) throw new Error("Mathfield not mounted");
      this.store[k] = v;
    },
  });
}

function load({ withLib = true } = {}) {
  const made = [];
  const converted = [];
  const Mathfield = {};
  const window = {
    MathLive: withLib ? { convertLatexToMarkup: (latex, opt) => (converted.push({ latex, opt }), `<m>${latex}</m>`) } : undefined,
    MathfieldElement: withLib ? Mathfield : undefined,
  };
  const document = { createElement: () => (made.push(new FakeField()), made.at(-1)) };
  vm.runInContext(SRC, vm.createContext({ window, document, isImeKeyEvent }));
  return { window, made, converted, Mathfield };
}

const key = (f, init) => {
  const ev = { key: "", code: "", ctrlKey: false, altKey: false, isComposing: false, prevented: false, stopped: false, ...init };
  ev.preventDefault = () => (ev.prevented = true);
  ev.stopImmediatePropagation = () => (ev.stopped = true);
  for (const fn of f.listeners.keydown) {
    fn(ev);
    if (ev.stopped) break;
  }
  return ev;
};
const eq = (a, b) => assert.equal(JSON.stringify(a), JSON.stringify(b)); // 다른 realm 배열이라 deepEqual 이 안 된다
const mounted = (w) => w.window.padMath.field((f) => (f.mounted = true));

test("MathLive 가 없으면 padMath 를 만들지 않는다(원문 입력칸만 쓴다)", () => {
  assert.equal(load({ withLib: false }).window.padMath, undefined);
});

test("전역 설정: 글꼴 폴더·소리 없음·과학 표기 템플릿", () => {
  const { Mathfield } = load();
  assert.equal(Mathfield.fontsDirectory, "vendor/mathlive/fonts");
  assert.equal(Mathfield.soundsDirectory, null);
  assert.equal(Mathfield.scientificNotationTemplate, "\\pnum{#1e#2}");
});

test("정적 렌더는 패드 매크로만 넘긴다", () => {
  const w = load();
  assert.equal(w.window.padMath.markup("x"), "<m>x</m>");
  eq(Object.keys(w.converted[0].opt.macros).sort(), ["pbeq", "pidx", "pnum", "pto", "ptr"]);
});

test("칸은 화면에 붙은 뒤에 설정한다(붙기 전에는 MathLive 가 던진다)", () => {
  const w = load();
  const f = mounted(w);
  assert.equal(f.mounted, true);
  assert.throws(() => load().window.padMath.field(() => {}), /not mounted/);
});

test("프로필: smartSuperscript 끔, 매크로·키 묶음 더함, 이름 깨는 단축 뺌, unit 더함, Space 는 낱말을 끊음", () => {
  const f = mounted(load());
  assert.equal(f.smartSuperscript, false);
  assert.equal(f.mathVirtualKeyboardPolicy, "manual");
  assert.equal(f.mathModeSpace, "\\:");
  assert.equal(f.store.macros.keep, "k");
  assert.equal(f.store.macros.pidx.args, 2);
  assert.equal(f.store.keybindings[0].key, "old");
  eq(f.store.keybindings.map((k) => k.key).slice(1), ["shift+[Semicolon]", "ctrl+[Equal]", "ctrl+shift+[Backquote]", "ctrl+[Minus]", "ctrl+shift+[KeyT]", "alt+[KeyT]"]);
  const s = f.store.inlineShortcuts;
  eq(Object.keys(s).sort(), ["pi", "unit"]);
  assert.equal(s.unit.value, "\\operatorname{unit}");
});

test("[ : 피연산자 뒤면 첨자 괄호, 아니면 행렬, ] 는 괄호 밖으로", () => {
  const f = mounted(load());
  f.text = "a";
  let ev = key(f, { key: "[" });
  eq(f.commands.pop(), ["insert", "\\left\\lbrack #0\\right\\rbrack"]);
  assert.ok(ev.prevented && ev.stopped);
  f.text = "a+";
  key(f, { key: "[" });
  eq(f.commands.pop(), ["insert", "\\begin{pmatrix}#0\\end{pmatrix}"]);
  f.text = "";
  key(f, { key: "[" });
  eq(f.commands.pop(), ["insert", "\\begin{pmatrix}#0\\end{pmatrix}"]);
  ev = key(f, { key: "]" });
  assert.equal(f.commands.pop(), "moveAfterParent");
  assert.ok(ev.stopped);
});

test("첨자 안의 _ 는 글자 \\_ 로 넣는다(계약 ⑥), 밖에서는 MathLive 에 맡긴다", () => {
  const f = mounted(load());
  f.branch = "subscript";
  const ev = key(f, { key: "_" });
  eq(f.commands.pop(), ["insert", "\\_"]);
  assert.ok(ev.prevented && ev.stopped);
  key(f, { key: "-", code: "Minus", ctrlKey: true });
  eq(f.commands.pop(), ["insert", "\\_"]);
  f.branch = undefined;
  const out = key(f, { key: "_" });
  assert.equal(f.commands.length, 0);
  assert.ok(!out.stopped);
});

test("한글 조합 중이거나 Ctrl·Alt 가 눌린 [ 는 건드리지 않는다", () => {
  const f = mounted(load());
  key(f, { key: "[", isComposing: true });
  key(f, { key: "[", ctrlKey: true });
  key(f, { key: "[", altKey: true });
  assert.equal(f.commands.length, 0);
});
