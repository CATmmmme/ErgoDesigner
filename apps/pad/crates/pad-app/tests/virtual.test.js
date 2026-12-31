// 창 없는 가상화 통합 시험: 실제 app·kinds와 측정/관찰 DOM 대역.
const test = require("node:test");
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const { LIMITS } = require("../web/virtual.js");

function boot(count = 100, { rich = false, limits = null } = {}) {
  const ids = new Map(), frames = new Map(), observers = [], resizers = [], draws = [];
  let frameId = 0, active = null;
  class El {
    constructor(tag = "div") {
      this.tagName = tag.toUpperCase(); this.nodeType = 1; this.childNodes = []; this.parentElement = null;
      this.style = { setProperty(k, v) { this[k] = v; } }; this.dataset = {}; this.attrs = {};
      this.listeners = {}; this.className = ""; this.hidden = false; this.tabIndex = -1;
      this.value = ""; this.scrollTop = 0; this.clientTop = 0; this.clientWidth = 900;
    }
    get children() { return this.childNodes.filter((el) => el.nodeType === 1); }
    get firstChild() { return this.childNodes[0]; }
    get textContent() { return this.childNodes.map((el) => el.textContent).join(""); }
    set textContent(text) {
      this.replaceChildren();
      if (text !== "") this.childNodes.push({ nodeType: 3, textContent: String(text), parentElement: this });
    }
    set innerHTML(text) { this.textContent = text; }
    get classList() {
      return { contains: (c) => this.className.split(" ").includes(c), add: (c) => this.classList.toggle(c, true),
        toggle: (c, on) => { const s = new Set(this.className.split(" ").filter(Boolean)); if (on) s.add(c); else s.delete(c); this.className = [...s].join(" "); } };
    }
    append(...els) { for (const el of els) { if (el.fragment) { this.append(...el.childNodes); continue; } el.remove(); this.childNodes.push(el); el.parentElement = this; } }
    insertBefore(el, before) { el.remove(); const i = this.childNodes.indexOf(before); this.childNodes.splice(i < 0 ? this.childNodes.length : i, 0, el); el.parentElement = this; }
    after(...els) { const p = this.parentElement, next = p.childNodes[p.childNodes.indexOf(this) + 1]; for (const el of els) p.insertBefore(el, next); }
    remove() { if (this.parentElement) { const a = this.parentElement.childNodes; a.splice(a.indexOf(this), 1); } this.parentElement = null; }
    replaceChildren(...els) { for (const el of this.childNodes) el.parentElement = null; this.childNodes = []; this.append(...els); }
    setAttribute(k, v) { this.attrs[k] = String(v); }
    removeAttribute(k) { delete this.attrs[k]; }
    addEventListener(k, fn) { (this.listeners[k] ||= []).push(fn); }
    dispatch(k, event = {}) { for (const fn of this.listeners[k] || []) fn({ target: this, ...event }); }
    contains(el) { return el === this || this.children.some((c) => c.contains(el)); }
    matches(s) { if (s === "[hidden]") return this.hidden; if (s === '[tabindex="0"]') return this.tabIndex === 0; return s === `[role="${this.attrs.role}"]`; }
    closest(s) { return this.matches(s) ? this : this.parentElement?.closest(s); }
    querySelectorAll(s) { return this.children.flatMap((el) => [...(el.matches(s) ? [el] : []), ...el.querySelectorAll(s)]); }
    querySelector(s) { return this.querySelectorAll(s)[0] || null; }
    get clientHeight() { return this.id === "regions" ? 600 : this.height(); }
    get offsetHeight() { return this.height(); }
    height() {
      if (this.style.blockSize) return this.style.blockSize.startsWith("var") ? 96 : parseFloat(this.style.blockSize);
      if (this.classList.contains("region")) return Math.max(this.naturalHeight || 80, (parseFloat(this.style.minHeight) || 0) * 2);
      if (this.classList.contains("section-page")) return Math.max(this.children.filter((el) => !el.classList.contains("section-placed")).reduce((n, el) => n + el.height(), 0), (parseFloat(this.style.minHeight) || 0) * 2);
      return 0;
    }
    top() {
      const p = this.parentElement;
      if (!p) return 0;
      if (this.classList.contains("section-placed")) return p.top() + parseFloat(this.style.top) * 2;
      return p.top() - (p.id === "regions" ? p.scrollTop : 0) + p.children.slice(0, p.children.indexOf(this)).reduce((n, el) => n + el.height(), 0);
    }
    getBoundingClientRect() { const top = this.id === "regions" ? 0 : this.top(); const height = this.id === "regions" ? 600 : this.height(); return { top, bottom: top + height, height, width: this.classList.contains("section-mm") ? 2 : 900 }; }
    checkVisibility() { return !this.skipped; }
    focus() { active = this; get("regions").dispatch("focusin", { target: this }); }
    blur() { active = null; get("regions").dispatch("focusout", { target: this }); }
    click() { this.onclick?.({ target: this }); }
    scrollIntoView() { this.scrolledWhenLive = this.dataset.virtual === "live"; const b = this.getBoundingClientRect(); get("regions").scrollTop += b.top; }
    setPointerCapture(id) { this.captured = id; }
    hasPointerCapture(id) { return this.captured === id; }
    releasePointerCapture() { this.captured = null; }
  }
  require("./common/readonly_guard.cjs").guardReadonly(El);
  const body = new El("body");
  const get = (id) => { if (!ids.has(id)) { const el = new El(); el.id = id; ids.set(id, el); body.append(el); } return ids.get(id); };
  const document = { body, createElement: (tag) => new El(tag), createDocumentFragment: () => Object.assign(new El(), { fragment: true }),
    getElementById: get, addEventListener() {}, get activeElement() { return active; } };
  class IO {
    constructor(callback, options) { this.callback = callback; this.options = options; this.elements = new Set(); observers.push(this); }
    observe(el) { this.elements.add(el); }
    unobserve(el) { this.elements.delete(el); }
    disconnect() { this.elements.clear(); }
    deliver() {
      const margin = parseFloat(this.options.rootMargin);
      this.callback([...this.elements].map((el) => { const r = el.getBoundingClientRect(); return { target: el, isIntersecting: r.bottom >= -margin && r.top <= 600 + margin }; }));
    }
  }
  class RO {
    constructor(callback) { this.callback = callback; this.elements = new Set(); resizers.push(this); }
    observe(el) { this.elements.add(el); }
    unobserve(el) { this.elements.delete(el); }
    disconnect() { this.elements.clear(); }
  }
  const window = { IntersectionObserver: IO, ResizeObserver: RO, requestAnimationFrame: (fn) => { frames.set(++frameId, fn); return frameId; },
    __TAURI__: { core: { invoke: async (cmd) => cmd === "selector_tools" || cmd === "doc_take_pending" ? [] : null }, event: { listen: async () => () => {} },
      window: { getCurrentWindow: () => ({ setTitle: async () => {}, onCloseRequested: async () => {} }) } } };
  const context = vm.createContext({ window, document, setTimeout, clearTimeout });
  const load = (name) => vm.runInContext(fs.readFileSync(path.join(__dirname, "../web", name), "utf8"), context);
  load("kinds.js");
  load("virtual.js");
  if (limits) { const create = window.padVirtual.create; window.padVirtual.create = (args) => create({ ...args, limits }); }
  load("board/session.js");
  load("app.js");
  // 실제 등록표를 거친 그리기 호출 순서와 큰 영역 노드 예산을 관찰한다.
  window.padKinds.register("demo", { label: "시험", draw(row) {
    row.mode = "keep"; draws.push(row.view.id);
    for (let i = 0; i < (rich ? 100 : 1); i++) row.body.append(new El());
  } });
  const views = Array.from({ length: count }, (_, i) => ({ id: `r${i}`, section: "s", kind: "math", source: String(i) }));
  const summary = { id: "d", regions: views, results: Object.fromEntries(views.map((v) => [v.id, { text: v.source }])), warnings: [] };
  const runFrames = () => { for (let i = 0; frames.size && i < 10; i++) { const jobs = [...frames.values()]; frames.clear(); for (const fn of jobs) fn(); } };
  const show = (s = summary) => context.show(s);
  const row = (id) => vm.runInContext("current", context).rows.get(typeof id === "number" ? `r${id}` : id);
  const api = () => vm.runInContext("virtual", context);
  const scroll = (offset) => { get("regions").scrollTop = offset; get("regions").dispatch("scroll"); for (const o of observers) o.deliver(); runFrames(); };
  return { window, document, context, get, row, api, views, summary, show, scroll, draws, resizers, observers, runFrames, El };
}

test("창 밖 영역은 빈 자리 상자이고 스크롤 진입 때 최신 결과를 그린다", () => {
  const b = boot(); b.show();
  assert.equal(b.observers.at(-1).options.root, b.get("regions"));
  assert.equal(b.observers.at(-1).options.rootMargin, "1200px 0px 1200px 0px");
  const row = b.row(70), shell = row.el;
  assert.equal(row.materialized, false); assert.equal(shell.children.length, 0);
  b.context.patch({ changed: [], order: b.views.map((v) => v.id), results: { r70: { text: "새 결과" } } });
  b.scroll(shell.getBoundingClientRect().top + b.get("regions").scrollTop);
  assert.equal(row.el, shell); assert.equal(row.materialized, true); assert.equal(row.out.textContent, "새 결과");
});

test("실측 높이는 본문 제거·재진입에도 유지하며 건너뛴 추정치로 덮어쓰지 않는다", () => {
  const b = boot(); b.show(); const row = b.row(0);
  row.el.naturalHeight = 173;
  b.resizers[0].callback([{ target: row.el }]); b.runFrames();
  row.el.skipped = true; row.el.naturalHeight = 99;
  b.scroll(6000);
  assert.equal(row.materialized, false); assert.equal(row.el.style.blockSize, "173px");
  assert.equal(b.api().height(row), 173);
  row.el.skipped = false; b.scroll(0);
  assert.equal(row.materialized, true);
});

test("미확정 입력·초점·응답 대기 영역은 창 밖에도 남고 확정 뒤 제거된다", () => {
  const b = boot(); b.show();
  const a = b.row(0), c = b.row(1), d = b.row(2);
  a.input.value = "미확정"; c.input.focus(); d.inflight = 1;
  b.scroll(6000);
  for (const row of [a, c, d]) assert.equal(row.materialized, true);
  assert.equal(a.input.value, "미확정");
  a.input.value = a.view.source; c.input.blur(); d.inflight = 0;
  b.api().refresh();
  for (const row of [a, c, d]) assert.equal(row.materialized, false);
});

test("Rust 초점·찾기 공용 API·Tab은 먼 영역을 먼저 실체화한다", () => {
  const b = boot(); b.show();
  b.context.patch({ changed: [], order: b.views.map((v) => v.id), results: {}, focus: "r80" });
  assert.equal(b.row(80).materialized, true); assert.equal(b.document.activeElement, b.row(80).input);
  b.window.padRevealRegion("r60", { focus: true });
  assert.equal(b.row(60).el.scrolledWhenLive, true); assert.equal(b.document.activeElement, b.row(60).input);
  b.row(40).el.focus();
  assert.equal(b.row(40).materialized, true); assert.equal(b.document.activeElement, b.row(40).input);
  assert.equal(b.window.padRevealRegion("missing"), null);
});

test("4,000영역에서 본문 수·연결 DOM 예산을 지킨다", () => {
  const b = boot(4000); b.show();
  for (const offset of [0, 20000, 90000, 190000, 300000]) {
    b.scroll(offset);
    assert.ok(b.api().liveCount() <= LIMITS.rows);
    assert.ok(b.api().nodeCount() <= LIMITS.nodes);
  }
  assert.equal(vm.runInContext("current.rows.size", b.context), 4000);
});

test("노드가 큰 영역도 예산을 넘으면 자리로 돌리고 실제 화면 결과를 먼저 그린다", () => {
  const b = boot(100, { rich: true, limits: { screens: 2, rows: 120, nodes: 650 } });
  for (const view of b.views) view.kind = "demo";
  b.get("regions").scrollTop = 5000; b.show();
  assert.ok(Number(b.draws[0].slice(1)) >= 50, "스크롤 앞쪽의 미리 그리기보다 실제 보이는 결과 먼저");
  assert.ok(b.api().nodeCount() <= 650);
  assert.ok(b.api().liveCount() < 20);
});

test("예산을 넘겨 되돌린 줄은 그 차례를 멈추고 다음 프레임에 이어 그리며, 같은 줄을 매 프레임 다시 그려 보지 않는다", () => {
  // 보드 3단계 결함 찾기 1회차 4: 노드 상한 근처에서 후보 줄마다 그렸다 되돌리기를 되풀이하던 것(휠 p95 83.3 → 33.4ms)
  const b = boot(60, { limits: { screens: 2, rows: 120, nodes: 650 } });
  const heavy = (i) => i % 7 === 3, tries = new Map();
  b.window.padKinds.register("demo2", { label: "시험2", draw(row) {
    row.mode = "keep"; tries.set(row.view.id, (tries.get(row.view.id) ?? 0) + 1);
    const n = heavy(Number(row.view.id.slice(1))) ? 800 : 30;
    for (let i = 0; i < n; i++) row.body.append(new b.El());
  } });
  for (const view of b.views) view.kind = "demo2";
  b.show();
  const first = [...tries].length;
  b.runFrames();
  for (let k = 0; k < 12; k++) b.scroll(k % 2 ? 0 : 300 + k * 10);
  const liveLight = b.views.filter((v, i) => !heavy(i) && b.row(i)?.materialized !== false && tries.has(v.id)).length;
  assert.ok(b.api().nodeCount() <= 650, `노드 상한 ${b.api().nodeCount()}`);
  assert.ok(tries.size > first || first > 1, "멈춘 차례 뒤에도 가벼운 줄을 이어 그린다");
  assert.ok(liveLight >= 2, `가벼운 줄이 그려진다 ${liveLight}`);
  // 같은 무거운 줄을 프레임마다 다시 그려 보지 않는다: 줄마다 시도 횟수는 예산 상태가 바뀐 횟수만큼만(여기선 몇 번 안 된다)
  for (const [id, n] of tries) if (heavy(Number(id.slice(1)))) assert.ok(n <= 4, `${id} 시도 ${n}`);
});

test("크게 됐다 줄어든 줄은 invalidate 뒤 다시 그려진다(예전 노드 수로 자리를 잡아 두지 않는다)", () => {
  // 보드 3단계 결함 찾기 2회차 4: `fat` 이 invalidate 에서 안 지워져 줄어든 줄이 계속 되돌려졌다
  const b = boot(60, { limits: { screens: 2, rows: 120, nodes: 1000 } });
  let big = true;
  b.window.padKinds.register("demo3", { label: "시험3", draw(row) {
    row.mode = "keep";
    const n = row.view.id === "r3" && big ? 1200 : 30;
    for (let i = 0; i < n; i++) row.body.append(new b.El());
  } });
  for (const view of b.views) view.kind = "demo3";
  b.show(); b.runFrames();
  const row = b.row(3);
  assert.equal(row.materialized, false, "크면 예산을 넘겨 되돌려진다");
  big = false;
  b.api().invalidate(row); b.api().refresh(); b.runFrames();
  assert.equal(b.row(3).materialized, true, "줄어든 뒤에는 다시 그려진다");
});

test("삭제·정렬·문서 전환 뒤 관찰/높이 캐시에 옛 영역이 남지 않는다", () => {
  const b = boot(); b.show(); const old = b.row(0);
  const order = b.views.slice(1).map((v) => v.id).reverse();
  b.context.patch({ changed: [], order, results: {} });
  assert.equal(b.observers.at(-1).elements.has(old.el), false);
  b.show({ id: "other", regions: [{ id: "r0", section: "s", kind: "math", source: "다른 문서" }], results: {}, warnings: [] });
  assert.notEqual(b.row(0), old); assert.equal(b.row(0).input.value, "다른 문서");
  b.context.clear();
  assert.equal(b.api().liveCount(), 0); assert.equal(b.observers.at(-1).elements.size, 0);
});

test("인쇄 경로에는 가상화 스크립트를 추가하지 않는다", () => {
  const index = fs.readFileSync(path.join(__dirname, "../web/index.html"), "utf8");
  assert.equal((index.match(/src="virtual.js"/g) || []).length, 1);
  const print = fs.readFileSync(path.join(__dirname, "../web/print.html"), "utf8");
  assert.doesNotMatch(print, /virtual.js/);
});

test("재계산은 화면 안 결과부터 갱신하고 창 밖에는 결과 데이터만 남긴다", () => {
  const b = boot(); b.show(); b.scroll(800);
  const painted = [], paint = b.context.setResult;
  b.context.setResult = (row, result) => { painted.push({ id: row.view.id, visible: b.api().visible(row) }); paint(row, result); };
  b.context.patch({ changed: [], order: b.views.map((v) => v.id), results: Object.fromEntries(b.views.map((v) => [v.id, { text: "갱신" }])) });
  const outside = painted.findIndex((entry) => !entry.visible);
  assert.ok(painted[0].visible);
  assert.ok(painted.slice(outside).every((entry) => !entry.visible));
  assert.equal(b.row(90).materialized, false); assert.equal(b.row(90).result.text, "갱신");
});

test("폭·용지 방향이 바뀌면 창 밖의 옛 높이를 무효화한다", () => {
  const b = boot(); b.show(); const row = b.row(0);
  row.el.naturalHeight = 173; b.resizers[0].callback([{ target: row.el }]); b.scroll(6000);
  assert.equal(b.api().height(row), 173);
  b.get("regions").clientWidth = 700; b.resizers[0].callback([{ target: b.get("regions") }]); b.runFrames();
  assert.equal(b.api().height(row), 96);
  b.scroll(0); row.el.naturalHeight = 190; b.resizers[0].callback([{ target: row.el }]); b.scroll(6000);
  b.get("regions").dataset.orient = "landscape"; b.api().sync();
  assert.equal(b.api().height(row), 96);
});

test("관찰 API가 없는 환경은 기존 전체 렌더 경로를 쓴다", () => {
  const { create } = require("../web/virtual.js");
  assert.equal(create({ env: {} }), null);
});
