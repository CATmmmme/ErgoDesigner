// 움직임·알림 시험(R0721): motion.js 의 나감·기다림 표시, notify.js 다리, 화면 쪽 연결(색인·CSS)을 본다.
// 실행: node --test crates/pad-app/tests/motion.test.js
const fs = require("node:fs");
const path = require("node:path");
const { test } = require("node:test");
const assert = require("node:assert/strict");
const M = require("../web/motion.js");

const WEB = path.join(__dirname, "..", "web");
const read = (f) => fs.readFileSync(path.join(WEB, f), "utf8");

// 가짜 요소: getAnimations 가 있으면 움직임을 돌릴 수 있는 곳으로 본다.
function node(animatable = true) {
  const n = { attrs: {}, listeners: {}, removed: 0, inert: false };
  n.setAttribute = (k, v) => { n.attrs[k] = v; };
  n.removeAttribute = (k) => { delete n.attrs[k]; };
  n.addEventListener = (t, f) => { n.listeners[t] = f; };
  n.removeEventListener = (t) => { delete n.listeners[t]; };
  n.remove = () => { n.removed += 1; };
  if (animatable) n.getAnimations = () => [];
  return n;
}

test("leave: 움직임을 못 돌리는 곳은 곧바로 치운다", () => {
  const n = node(false);
  let done = 0;
  M.leave(n, () => { done += 1; });
  assert.equal(done, 1);
  assert.equal(n.attrs["data-state"], undefined);
});

test("leave: data-state=leaving 을 달고 자기 animationend 에서 한 번만 치운다", () => {
  const n = node();
  let done = 0;
  M.leave(n, () => { done += 1; });
  assert.equal(n.attrs["data-state"], "leaving");
  assert.equal(done, 0, "아직 안 치웠다");
  n.listeners.animationend({ target: {} });
  assert.equal(done, 0, "자식의 animationend 는 무시한다");
  n.listeners.animationend({ target: n });
  assert.equal(done, 1);
  assert.equal(n.attrs["data-state"], undefined, "끝나면 표시를 뗀다");
});

test("remove: 나감 뒤 DOM 에서 뗀다 / settle 은 기다리지 않고 지금 끝낸다", () => {
  const n = node();
  M.remove(n);
  assert.equal(n.removed, 0);
  M.settle(n);
  assert.equal(n.removed, 1);
  M.settle(n);
  assert.equal(n.removed, 1, "두 번 끝내지 않는다");
});

test("hide: 나감 뒤 hidden, 이어서 다른 것이 같은 자리를 쓰기 전에 settle 로 끝낸다", () => {
  const n = node();
  n.hidden = false;
  M.hide(n);
  assert.equal(n.hidden, false);
  M.settle(n);
  assert.equal(n.hidden, true);
});

test("slow: 1초 넘게 바쁠 때만 켜지고 끝나면 곧바로 꺼진다(1초 미만은 표시 없음)", () => {
  const timers = [];
  let changed = 0;
  const w = M.slow(() => { changed += 1; }, 1000, (f, ms) => (timers.push({ f, ms }), timers.length), () => {});
  assert.equal(w.sync(true), false, "시작 직후는 표시 없음");
  assert.equal(timers.length, 1);
  assert.equal(timers[0].ms, 1000);
  assert.equal(w.sync(true), false, "다시 그려도 타이머를 겹치지 않는다");
  assert.equal(timers.length, 1);
  timers[0].f();
  assert.equal(changed, 1, "켜질 때 다시 그리게 한다");
  assert.equal(w.sync(true), true);
  assert.equal(w.sync(false), false, "끝나면 곧바로 꺼진다");
});

test("slow: 1초 안에 끝나면 한 번도 켜지지 않는다", () => {
  let fired = 0;
  const cleared = [];
  const w = M.slow(() => { fired += 1; }, 1000, () => 7, (id) => cleared.push(id));
  w.sync(true);
  assert.equal(w.sync(false), false);
  assert.deepEqual(cleared.at(-1), 7, "대기 중이던 타이머를 지웠다");
  assert.equal(fired, 0);
});

test("notify: 알림 다리는 빈 글을 내지 않고, 모듈이 뜨기 전에도 던지지 않는다", () => {
  delete globalThis.padNotify;
  require("../web/notify.js");
  assert.equal(typeof globalThis.padNotify, "function");
  assert.equal(globalThis.padNotify(""), null);
  assert.doesNotThrow(() => globalThis.padNotify("글", { level: "info" }));
});

test("정적: 색인은 motion·toast CSS 를 앱 CSS 앞에, motion·notify 스크립트를 ime.js 다음에 불러오고 알림 줄(#msg)이 없다", () => {
  const html = read("index.html");
  const css = [...html.matchAll(/<link[^>]*href="([^"]+\.css)"/g)].map((m) => m[1]);
  assert.ok(css.indexOf("motion.css") >= 0 && css.indexOf("motion.css") < css.indexOf("app.css") && css.indexOf("toast.css") < css.indexOf("app.css"), css.slice(0, 6).join());
  const srcs = [...html.matchAll(/<script[^>]*src="([^"]+)"/g)].map((m) => m[1]);
  const at = (f) => srcs.indexOf(f);
  assert.ok(at("ime.js") < at("motion.js") && at("motion.js") < at("notify.js") && at("notify.js") < at("app.js"), srcs.slice(0, 5).join());
  assert.doesNotMatch(html, /id="msg"/);
  for (const f of ["app.css", "loop.css", "deep.css"]) assert.doesNotMatch(read(f), /#msg\b/, f);
  for (const id of ["ask", "add-pop", "ribbon-more-pop", "ctx"]) assert.match(html, new RegExp(`id="${id}"[^>]*data-motion=`), id);
});

test("정적: 공용 사본은 머리에 원본 sha256 을 달고 있고 줄인 움직임 규칙이 있다", () => {
  for (const f of ["motion.css", "toast.css", "toast.js"]) assert.match(read(f), /^(\/\*|\/\/) 만든 것: orca-ui tools\/vendor_web\.py — 고치지 않는다\. 원본 web\/\S+ sha256 [0-9a-f]{16}/, f);
  assert.match(read("motion.css"), /prefers-reduced-motion: reduce/);
});

test("정적: 옛 알림 줄 코드가 없다(#msg·getElementById(\"msg\")·msel-status)", () => {
  const files = [];
  const walk = (d) => { for (const e of fs.readdirSync(d, { withFileTypes: true })) { if (e.name === "vendor") continue; const p = path.join(d, e.name); if (e.isDirectory()) walk(p); else if (/\.(js|css|html)$/.test(e.name)) files.push(p); } };
  walk(WEB);
  for (const f of files) {
    const s = fs.readFileSync(f, "utf8");
    assert.doesNotMatch(s, /getElementById\(["']msg["']\)|\$\(["']msg["']\)|msel-status/, f);
  }
});

test("정적: 눌림은 motion.css 가 단추 전체에 주고 앱 CSS 가 단추의 transform 을 덮지 않는다", () => {
  assert.match(read("motion.css"), /:active \{\s*transform: scale\(\.97\)/);
  for (const f of ["app.css", "workbench/workbench.css", "deep.css", "loop.css"]) assert.doesNotMatch(read(f), /(button|\.btn|\.wb-btn)[^{}]*:active[^{}]*\{[^}]*transform\s*:\s*none/, f);
});
