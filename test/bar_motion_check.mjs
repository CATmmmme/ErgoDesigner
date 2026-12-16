// 막대 웹(shell/web/bar.js) 움직임·반응 단위 시험(R0721) — 가짜 DOM·가짜 시계로 실행한다. 실행: node test/bar_motion_check.mjs
//  1) 탭을 누르면 선택 표시가 껍데기 답 전에 바뀐다  2) 늦은(뒤섞인) 답·껍데기 알림은 마지막 누름을 덮지 않는다
//  3) 마지막 누름이 실패하면 껍데기가 알린 탭으로 되돌리고 오류 알림을 띄운다 · 앞선 누름의 늦은 실패는 버린다
//  4) 불러오는 표시는 1초가 넘을 때만 달리고, 끝나면(준비 신호·실패) 걷힌다  5) 탭 바꿈에는 전이를 넣지 않는다(css)
import assert from "node:assert/strict";
import fs from "node:fs";
import vm from "node:vm";

const src = fs.readFileSync(new URL("../shell/web/bar.js", import.meta.url), "utf8").replace(/^import .*$/m, "");

class El {
  constructor() { this.children = []; this.dataset = {}; this.attrs = {}; this.listeners = {}; this.textContent = ""; this.className = ""; this.title = ""; }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  removeAttribute(k) { delete this.attrs[k]; }
  toggleAttribute() {}
  hasAttribute() { return false; }
  addEventListener(t, f) { this.listeners[t] = f; }
  append(...kids) { for (const k of kids) { if (typeof k === "string") this.textContent += k; else { k.parent = this; this.children.push(k); } } }
  remove() { if (this.parent) this.parent.children = this.parent.children.filter((c) => c !== this); }
  click() { this.listeners.click(); }
}

function setup() {
  const box = new El();
  const els = { tabs: box, tools: new El(), "tools-end": new El(), status: Object.assign(new El(), { querySelector: () => new El() }), "wc-min": new El(), "wc-max": new El(), "wc-close": new El() };
  const timers = [];
  let now = 0;
  const calls = [];
  const pending = []; // {id, resolve, reject}
  const toasts = [];
  const win = {
    __ergo: {
      max: false,
      invoke: (cmd, args) => {
        if (cmd === "shell_tabs") return Promise.resolve({ tabs: ["a", "b", "c"].map((id) => ({ id, title: id.toUpperCase() })), active: "a" });
        if (cmd !== "shell_switch_tab") return new Promise(() => {}); // 상태 읽기 등은 이 시험 밖
        calls.push(args.id);
        return new Promise((resolve, reject) => pending.push({ id: args.id, resolve, reject }));
      },
    },
  };
  const ctx = {
    window: win,
    document: { getElementById: (id) => els[id], addEventListener() {}, createElement: () => new El(), documentElement: new El() },
    Element: class {},
    toast: (text, o) => toasts.push({ text, ...o }),
    setTimeout: (f, ms) => { const t = { f, at: now + ms, on: true }; timers.push(t); return t; },
    clearTimeout: (t) => { if (t) t.on = false; },
  };
  vm.runInNewContext(src, ctx);
  const tick = (ms) => { now += ms; for (const t of timers) if (t.on && t.at <= now) { t.on = false; t.f(); } };
  const flush = () => new Promise((r) => setImmediate(r));
  const sel = () => box.children.filter((b) => b.attrs["aria-selected"] === "true").map((b) => b.dataset.tab);
  const btn = (id) => box.children.find((b) => b.dataset.tab === id);
  return { win, box, calls, pending, toasts, tick, flush, sel, btn };
}

// 1·2) 누르는 순간 바뀐다 · 뒤섞인 알림이 마지막 누름을 덮지 않는다
{
  const t = setup();
  await t.flush();
  assert.deepEqual(t.sel(), ["a"]);
  t.btn("b").click();
  assert.deepEqual(t.sel(), ["b"], "누른 순간(답 전) 선택이 바뀌어야 한다");
  t.btn("c").click();
  assert.deepEqual(t.sel(), ["c"]);
  t.win.__barActive("b"); // 껍데기가 앞 누름(b)의 결과를 늦게 알린다 — 칠하지 않는다
  assert.deepEqual(t.sel(), ["c"], "늦은 알림이 마지막 누름을 덮었다");
  t.pending[0].resolve(); t.pending[1].resolve();
  await t.flush();
  t.win.__barActive("c");
  assert.deepEqual(t.sel(), ["c"]);
  // 누름 없이 껍데기가 탭을 바꾸면(두 번째 실행 `--tab` 등) 그대로 따라간다
  t.win.__barActive("a");
  assert.deepEqual(t.sel(), ["a"]);
}
// 3) 마지막 누름 실패 → 되돌림 + 오류 알림 · 앞선 누름의 늦은 실패는 버림
{
  const t = setup();
  await t.flush();
  t.btn("b").click();
  t.pending[0].reject("없는 탭");
  await t.flush();
  assert.deepEqual(t.sel(), ["a"], "실패하면 껍데기가 마지막으로 알린 탭(a)으로 돌아가야 한다");
  assert.equal(t.toasts.length, 1);
  assert.equal(t.toasts[0].level, "error");
  assert.match(t.toasts[0].text, /B 탭을 열지 못했습니다/);
  t.btn("b").click(); // 이번엔 다른 탭을 이어 누른다 — 앞 누름의 늦은 실패는 버린다
  t.btn("c").click();
  t.pending[1].reject("늦은 실패");
  await t.flush();
  assert.deepEqual(t.sel(), ["c"]);
  assert.equal(t.toasts.length, 1, "뒤늦은 실패에 알림이 또 떴다");
}
// 4) 불러오는 표시: 1초 미만은 없음, 넘으면 달림, 끝나면 걷힘
{
  const t = setup();
  await t.flush();
  t.win.__barLoading("b", true);
  t.tick(900);
  assert.equal(t.btn("b").attrs["aria-busy"], undefined, "1초 미만인데 표시가 떴다");
  t.win.__barLoading("b", false); // 준비 신호가 1초 안에 옴
  t.tick(2000);
  assert.equal(t.btn("b").attrs["aria-busy"], undefined);
  assert.equal(t.btn("b").children.filter((k) => k.className.includes("busy")).length, 0);
  t.win.__barLoading("c", true);
  t.tick(1100);
  assert.equal(t.btn("c").attrs["aria-busy"], "true", "1초가 넘었는데 표시가 없다");
  assert.equal(t.btn("c").children.filter((k) => k.className.includes("busy")).length, 1);
  t.win.__barLoading("c", false);
  assert.equal(t.btn("c").attrs["aria-busy"], undefined);
  assert.equal(t.btn("c").children.filter((k) => k.className.includes("busy")).length, 0, "끝났는데 고리가 남았다");
  // 준비 신호가 영영 안 오면 20초에 스스로 걷는다
  t.win.__barLoading("a", true);
  t.tick(1100);
  assert.equal(t.btn("a").children.filter((k) => k.className.includes("busy")).length, 1);
  t.tick(20000);
  assert.equal(t.btn("a").children.filter((k) => k.className.includes("busy")).length, 0);
  // 열기가 실패하면 표시도 걷는다
  t.win.__barLoading("b", true);
  t.tick(1100);
  t.btn("b").click();
  t.pending[0].reject("x");
  await t.flush();
  assert.equal(t.btn("b").children.filter((k) => k.className.includes("busy")).length, 0, "실패했는데 고리가 남았다");
}
// 5) 탭 바꿈에 전이 없음 — 막대 css 의 선택 규칙에 transition·animation 이 없다
{
  const css = fs.readFileSync(new URL("../shell/web/bar.css", import.meta.url), "utf8");
  for (const line of css.split("\n").filter((l) => l.includes("aria-selected"))) assert.ok(!/transition|animation/.test(line), `선택 표시에 전이: ${line}`);
}
// 6) 줄인 움직임: 막대의 도는 고리는 이동 없이 깜빡임으로 바뀐다
{
  const bar = fs.readFileSync(new URL("../shell/web/bar.css", import.meta.url), "utf8");
  assert.match(bar, /@media \(prefers-reduced-motion: reduce\)[^\n]*\.busy[^\n]*bar-pulse/, "줄인 움직임에서 고리가 그대로 돈다");
  // 껍데기 화면(막대·설정)이 공용 움직임·알림 조각을 읽는다 — 옛 알림 줄(#msg·say)이 남지 않았다
  for (const [file, links] of [["bar.html", ["ui/motion.css", "ui/toast.css"]], ["tabs/settings.html", ["../ui/motion.css", "../ui/toast.css"]]]) {
    const html = fs.readFileSync(new URL(`../shell/web/${file}`, import.meta.url), "utf8");
    for (const l of links) assert.ok(html.includes(`href="${l}"`), `${file} 이 ${l} 를 안 읽는다`);
    assert.match(html, /<script type="module"/, `${file} 의 화면 스크립트가 모듈이 아니다(토스트 import)`);
  }
}
console.log("bar_motion_check: 통과");
