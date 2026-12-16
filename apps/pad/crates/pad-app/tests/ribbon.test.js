// 실제 frame.js 를 가짜 치수 DOM 에서 실행한다. 브라우저 배치·넘침은 browser_smoke.mjs 가 확인한다.
const fs = require("node:fs");
const { isImeKeyEvent } = require("../web/ime.js"); // 전역 isImeKeyEvent(조합 중 Enter·Esc 가드) — index.html 의 ime.js 와 같다
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");
const read = (p) => fs.readFileSync(path.join(__dirname, "../web", p), "utf8");

function boot(height = 800) {
  const ids = new Map(), observers = [], mutations = [], events = {}, windowEvents = {};
  // 위 44 + 아래 3×44 + 선·여백 9 = 185px 를 뺀 나머지가 위쪽 명령 자리다.
  let available = height - 185;
  const document = { activeElement: null, addEventListener(k, fn) { (events[k] ??= []).push(fn); } };
  class El {
    constructor(tag = "div", id = "") {
      this.tagName = tag.toUpperCase(); this.id = id; this.children = []; this.attrs = {};
      this.dataset = {}; this.style = {}; this.hidden = false; this.title = ""; this.disabled = false;
      this.events = {}; this.isConnected = true; this.className = "";
      if (id) ids.set(id, this);
    }
    append(...xs) { this.children.push(...xs); }
    prepend(...xs) { this.children.unshift(...xs); }
    replaceChildren(...xs) { this.children = xs; }
    setAttribute(k, v) { this.attrs[k] = v; }
    getAttribute(k) { return this.attrs[k] ?? null; }
    hasAttribute(k) { return k in this.attrs; }
    addEventListener(k, fn) { this.events[k] = fn; }
    focus() { if (!this.hidden && !this.disabled) document.activeElement = this; }
    click() { if (!this.disabled) this.onclick?.(); }
    cloneNode() { return new El(this.tagName); }
    contains(e) { return this === e || this.children.some((c) => c.contains(e)); }
    closest(s) { return s === ".ribbon" && box.children.includes(this) ? ribbon : null; }
    querySelector(s) {
      if (s === "svg") return new El("svg");
      if (s.startsWith(".mi")) return this.querySelectorAll(s)[0] ?? null;
      return null;
    }
    querySelectorAll() { return this.children.filter((c) => c.className === "mi" && !c.disabled && !c.hidden); }
    get clientHeight() { return available; }
    getBoundingClientRect() {
      const h = this.hidden ? 0 : this.className === "ribbon-sep" ? 1 : this.className === "menu" ? Math.min(available + 200, this.children.length * 32 + 8) : 44;
      return { top: height - 185, right: 44, height: h, width: this.className === "menu" ? 208 : 44 };
    }
  }
  require("./common/readonly_guard.cjs").guardReadonly(El);
  document.createElement = (tag) => new El(tag);
  document.createDocumentFragment = () => new El();
  document.getElementById = (id) => ids.get(id);
  const ribbon = new El(), box = new El(), topbar = new El();
  document.querySelector = (s) => ({ ".ribbon": ribbon, ".ribbon-scroll": box, ".topbar": topbar })[s];
  ribbon.querySelectorAll = () => box.children.filter((e) => e.tagName === "BUTTON");
  const markup = read("index.html").split('<div class="ribbon-scroll">')[1].split('<div class="ribbon-bottom">')[0];
  for (const m of markup.matchAll(/<button\b([^>]*)>|<div class="ribbon-sep"/g)) {
    const attrs = m[1];
    const e = new El(attrs ? "button" : "div", attrs?.match(/id="([^"]+)"/)[1]);
    e.className = attrs ? "ribbon-btn" : "ribbon-sep";
    if (attrs) {
      e.title = attrs.match(/title="([^"]+)"/)[1];
      e.hidden = /\bhidden\b/.test(attrs); e.disabled = /\bdisabled\b/.test(attrs);
      for (const a of attrs.matchAll(/(aria-[\w-]+)="([^"]+)"/g)) e.setAttribute(a[1], a[2]);
    }
    box.append(e);
  }
  for (const id of ["add-pop", "ribbon-more-pop", "ctx", "ask", "pick-tool", "tabs"]) {
    const e = new El("div", id); e.hidden = true;
    if (id.endsWith("pop") || id === "ctx") e.className = "menu";
  }
  document.documentElement = new El();
  const window = {
    document, matchMedia: () => ({ matches: false, addEventListener() {} }),
    addEventListener(k, fn) { windowEvents[k] = fn; },
  };
  const context = { window, document, isImeKeyEvent, innerWidth: 480, innerHeight: height, setTimeout,
    // app.css --section-space: .5rem = 8px(문서 루트 16px), 선 1px. 구분선 한 개는 17px이다.
    getComputedStyle: (e) => ({ marginTop: e.className === "ribbon-sep" ? "8" : "0", marginBottom: e.className === "ribbon-sep" ? "8" : "0" }),
    ResizeObserver: class { constructor(fn) { this.fn = fn; observers.push(this); } observe(target) { this.target = target; } },
    MutationObserver: class { constructor(fn) { mutations.push(fn); } observe() {} },
  };
  vm.runInNewContext(read("tabs.js"), context);
  vm.runInNewContext(read("frame.js"), context);
  window.padFrame.mount({ changed() {} });
  const get = (id) => ids.get(id);
  return { get, box, ribbon, document, windowEvents, frame: window.padFrame,
    mutate() { for (const fn of mutations) fn(); },
    resize(h) {
      height = h; available = Math.max(44, h - 185); context.innerHeight = h;
      observers.find((o) => o.target === ribbon).fn([{ contentRect: { height: h } }]);
    },
    key(key, target = document.activeElement) {
      const e = { key, target, preventDefault() {}, stopPropagation() {} };
      for (const fn of events.keydown ?? []) fn(e);
    },
    outside() { for (const fn of events.click) fn({ target: { closest: () => null } }); },
  };
}

test("큰 창은 모든 명령을 보이고 낮은 창은 순서대로 숨겨 더 보기 한 칸과 아래 묶음 자리를 남긴다", () => {
  const a = boot(1100);
  assert.equal(a.get("ribbon-more").hidden, true);
  assert.ok(a.box.children.filter((e) => e.id !== "ribbon-more").every((e) => !e.hidden));
  a.resize(842);
  assert.equal(a.get("ribbon-more").hidden, true, "모든 명령이 정확히 들어가는 경계");
  a.resize(841);
  assert.equal(a.get("ribbon-more").hidden, false, "한 픽셀 부족하면 더 보기 자리를 확보한다");
  a.resize(288);
  assert.equal(a.get("ribbon-more").hidden, false);
  assert.deepEqual(a.box.children.filter((e) => e.id !== "ribbon-more" && !e.hidden).map((e) => e.id), ["new"]);
  a.resize(460);
  const shown = a.box.children.filter((e) => !e.hidden && e.id !== "ribbon-more");
  assert.deepEqual(shown.filter((e) => e.id).map((e) => e.id), ["new", "open", "save", "undo"]);
  assert.notEqual(shown.at(-1).className, "ribbon-sep");
  a.resize(1100);
  assert.equal(a.get("ribbon-more").hidden, true);
  assert.equal(a.get("pdf").hidden, false);
});

test("메뉴는 숨긴 명령의 이름·아이콘·비활성·펼침 상태를 복사하고 닫은 뒤 원래 click 을 부른다", () => {
  const a = boot(288), more = a.get("ribbon-more"), menu = a.get("ribbon-more-pop");
  a.get("find-open").setAttribute("aria-expanded", "true");
  more.click();
  assert.equal(more.getAttribute("aria-expanded"), "true");
  assert.equal(menu.children.length, 12);
  assert.deepEqual(menu.children.map((e) => e.dataset.command), a.box.children.filter((e) => e.id && e !== more && e.hidden).map((e) => e.id));
  const find = (id) => menu.children.find((e) => e.dataset.command === id);
  assert.equal(find("find-open").textContent, "찾기·바꾸기 (Ctrl+K)");
  assert.equal(find("find-open").getAttribute("aria-expanded"), "true");
  assert.equal(find("save").disabled, true);
  assert.equal(find("pdf").children[0].tagName, "SVG");
  let clicks = 0;
  a.get("pdf").disabled = false;
  a.get("find-open").setAttribute("aria-expanded", "false");
  a.get("pdf").onclick = () => { assert.equal(menu.hidden, true); clicks++; };
  more.click(); more.click();
  assert.equal(find("pdf").disabled, false);
  assert.equal(find("find-open").getAttribute("aria-expanded"), "false");
  find("pdf").click();
  assert.equal(clicks, 1);
  assert.equal(more.getAttribute("aria-expanded"), "false");
});

test("더 보기 메뉴는 기존 메뉴의 키 이동·Esc 초점 복귀·바깥 클릭·크기 변경 닫기를 쓴다", () => {
  const a = boot(288), more = a.get("ribbon-more"), menu = a.get("ribbon-more-pop");
  more.events.keydown({ key: "ArrowDown", preventDefault() {} });
  assert.equal(a.document.activeElement.dataset.command, "open");
  a.key("ArrowDown");
  assert.equal(a.document.activeElement.dataset.command, "add-open");
  a.key("Escape");
  assert.equal(menu.hidden, true);
  assert.equal(a.document.activeElement, more);
  more.click(); a.outside();
  assert.equal(menu.hidden, true);
  more.click(); a.resize(1100);
  assert.equal(menu.hidden, true);
  assert.equal(more.hidden, true);
  assert.equal(a.document.activeElement, a.get("new"));
});

test("더 보기에서 영역 넣기를 고르면 새 메뉴가 더 보기 오른쪽에서 유지된다", () => {
  const a = boot(288), more = a.get("ribbon-more");
  more.click();
  a.get("ribbon-more-pop").children.find((e) => e.dataset.command === "add-open").click();
  assert.equal(a.get("ribbon-more-pop").hidden, true);
  assert.equal(a.get("add-pop").hidden, false);
  assert.equal(a.get("add-pop").style.left, "46px");
  a.key("Escape", more);
  assert.equal(a.document.activeElement, more);
});

test("일반 smoke 높이에서 빠지는 명령을 정확히 유지한다", () => {
  const a = boot(800);
  const hidden = () => a.box.children.filter((e) => e.id && e.hidden).map((e) => e.id);
  assert.deepEqual(hidden(), ["page", "pdf"]);
  // Edge --window-size 는 바깥 치수다. 실제 CSS 높이는 브라우저 판에 따라 달라지므로 두 경계를 검사한다.
  a.resize(797); // 판 5단계: 탐색·섹션·속성 단추 셋(132px)이 빠져 경계가 그만큼 낮아졌다
  assert.deepEqual(hidden(), ["docopts-open", "page", "pdf"]);
});

test("같은 치수의 Observer 알림은 열린 메뉴·항목·초점·숨김 DOM 을 건드리지 않는다", () => {
  const a = boot(288), more = a.get("ribbon-more"), menu = a.get("ribbon-more-pop");
  more.click();
  a.key("ArrowDown");
  const active = a.document.activeElement, children = menu.children, style = { ...menu.style };
  let writes = 0;
  for (const e of a.box.children) {
    let hidden = e.hidden;
    Object.defineProperty(e, "hidden", { get: () => hidden, set: (value) => { writes++; hidden = value; } });
  }
  a.resize(288); // mount 뒤 첫 알림도 동일한 경로다.
  a.resize(288);
  assert.equal(writes, 0);
  assert.equal(menu.hidden, false);
  assert.equal(menu.children, children);
  assert.equal(a.document.activeElement, active);
  assert.deepEqual(menu.style, style);
});

test("더 보기 메뉴는 띠 오른쪽 여유 폭으로 먼저 측정하고 창 안으로 올린다", () => {
  const a = boot(288), menu = a.get("ribbon-more-pop");
  let measured = false;
  menu.getBoundingClientRect = () => {
    measured = true;
    assert.equal(menu.style.left, "46px");
    assert.equal(menu.style.top, "8px");
    assert.equal(menu.style.maxWidth, "426px");
    return { width: 426, height: 272 };
  };
  a.get("ribbon-more").click();
  assert.equal(measured, true);
  assert.equal(menu.style.left, "46px");
  assert.equal(menu.style.top, "8px");
});

test("초점 복귀는 보이는 원래 단추·더 보기·원래 단추 다음의 보이는 활성 단추 순서다", () => {
  const a = boot(600), more = a.get("ribbon-more"), target = a.get("pack-list");
  a.frame.restoreRibbonFocus(target);
  assert.equal(a.document.activeElement, more);
  a.resize(1100);
  a.frame.restoreRibbonFocus(target);
  assert.equal(a.document.activeElement, target);
  more.hidden = true; target.hidden = true;
  a.get("pack-import").disabled = true;
  a.frame.restoreRibbonFocus(target);
  assert.equal(a.document.activeElement, a.get("styles-open"));
  a.frame.restoreRibbonFocus(more);
  assert.equal(a.document.activeElement, a.get("new"), "끝에서는 처음으로 순환한다");
});

test("더 보기 항목 이름은 단축키와 괄호를 자르지 않고 aria-label 그대로 쓴다", () => {
  const a = boot(288);
  a.get("ribbon-more").click();
  for (const b of a.get("ribbon-more-pop").children) {
    assert.equal(b.textContent, a.get(b.dataset.command).getAttribute("aria-label"));
  }
});

test("더 보기 눌림 표시는 숨은 원래 단추의 펼침을 따르고 자기 메뉴 펼침과 구별된다", () => {
  const a = boot(600), more = a.get("ribbon-more"), sections = a.get("pack-list"); // 600 높이에서 숨는 펼침 단추
  assert.equal(more.dataset.active, "false");
  sections.setAttribute("aria-expanded", "true"); a.mutate();
  assert.equal(more.dataset.active, "true");
  assert.equal(more.getAttribute("aria-expanded"), "false");
  a.resize(1100);
  assert.equal(more.dataset.active, "false", "보이는 원래 단추는 더 보기를 누르지 않는다");
  a.resize(600);
  assert.equal(more.dataset.active, "true");
  sections.setAttribute("aria-expanded", "false"); a.mutate();
  assert.equal(more.dataset.active, "false");
});
