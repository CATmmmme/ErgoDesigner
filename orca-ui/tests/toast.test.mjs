// node --test tests/toast.test.mjs — jsdom 없이 작은 가짜 DOM + 가짜 시계로 toast.js 정책을 시험한다.
import test from "node:test";
import assert from "node:assert/strict";

class El {
  constructor(tag) { this.tag = tag; this.children = []; this.attrs = {}; this.ls = {}; this.className = ""; this._text = ""; this.hidden = false; this.parent = null; }
  set textContent(v) { this._text = String(v); this.children = []; }
  get textContent() { return this._text + this.children.map((c) => c.textContent).join(""); }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  getAttribute(k) { return this.attrs[k]; }
  addEventListener(t, f) { (this.ls[t] ||= []).push(f); }
  fire(t) { (this.ls[t] || []).forEach((f) => f({})); }
  append(...n) { for (const c of n) { c.parent = this; this.children.push(c); } }
  remove() { if (this.parent) this.parent.children = this.parent.children.filter((c) => c !== this); this.parent = null; }
  all(pred, out = []) { if (pred(this)) out.push(this); this.children.forEach((c) => c.all(pred, out)); return out; }
}
const body = new El("body");
globalThis.document = { createElement: (t) => new El(t), body };

// 가짜 시계
let now = 0, timers = [], tid = 0;
globalThis.Date = { now: () => now };
globalThis.setTimeout = (f, ms) => { const t = { id: ++tid, at: now + ms, f }; timers.push(t); return t.id; };
globalThis.clearTimeout = (id) => { timers = timers.filter((t) => t.id !== id); };
function tick(ms) {
  const end = now + ms;
  for (;;) {
    timers.sort((a, b) => a.at - b.at);
    const t = timers[0];
    if (!t || t.at > end) break;
    timers.shift(); now = t.at; t.f();
  }
  now = end;
}

const { toast, toastHistory, toastClear } = await import("../web/toast.js");
const shown = () => body.all((e) => e.className.split(" ").includes("otoast") && e.getAttribute("data-state") !== "leaving");
const byCls = (c) => body.all((e) => e.className.split(" ").includes(c));
const reset = () => { toastClear(); now = 0; timers = []; };

test("한 번에 하나만 뜨고 나머지는 줄 선다", () => {
  reset();
  toast("가"); toast("나"); toast("다");
  assert.equal(shown().length, 1);
  assert.match(shown()[0].textContent, /가/);
});

test("5초 뒤 사라지고 다음 것이 뜬다", () => {
  reset();
  toast("가"); toast("나");
  tick(4999); assert.match(shown()[0].textContent, /가/);
  tick(1); assert.equal(shown().length, 0); // 나감 중
  tick(200); assert.match(shown()[0].textContent, /나/);
});

test("오류는 닫을 때까지 남고 role=alert", () => {
  reset();
  toast("깨짐", { level: "error" });
  tick(60000);
  const el = shown()[0];
  assert.ok(el);
  assert.equal(el.getAttribute("role"), "alert");
  byCls("otoast-x")[0].fire("click");
  tick(200);
  assert.equal(shown().length, 0);
});

test("일반 알림은 role=status, 수준마다 기호와 글 단어가 있다", () => {
  reset();
  toast("ok", { level: "ok" });
  const el = shown()[0];
  assert.equal(el.getAttribute("role"), "status");
  assert.equal(byCls("otoast-sym")[0].textContent, "✓");
  assert.match(el.textContent, /완료: ok/);
});

test("마우스를 올리면 멈추고 내리면 남은 시간만 센다", () => {
  reset();
  toast("가");
  tick(3000);
  shown()[0].fire("mouseenter");
  tick(60000);
  assert.equal(shown().length, 1);
  shown()[0].fire("mouseleave");
  tick(1999); assert.equal(shown().length, 1);
  tick(1); assert.equal(shown().length, 0);
});

test("시간이 다 돼 사라진 것만 놓친 목록에 쌓이고 배지에 개수가 뜬다", () => {
  reset();
  toast("놓침"); toast("직접 닫음");
  tick(5000); tick(200);
  byCls("otoast-x")[0].fire("click"); tick(200);
  const h = toastHistory();
  assert.deepEqual(h.map((x) => [x.text, x.missed]), [["놓침", true], ["직접 닫음", false]]);
  const badge = byCls("otoast-badge")[0];
  assert.equal(badge.hidden, false);
  assert.equal(badge.textContent, "놓친 알림 1");
  badge.fire("click"); // 펼치면 읽은 것으로
  assert.equal(byCls("otoast-panel")[0].hidden, false);
  assert.equal(byCls("otoast-item").length, 1);
  assert.equal(badge.textContent, "알림 기록 1");
});

test("글은 textContent 로만 — 태그가 요소가 되지 않는다", () => {
  reset();
  toast('<img src=x onerror=alert(1)>');
  const el = shown()[0];
  assert.equal(el.all((e) => e.tag === "img").length, 0);
  assert.match(el.textContent, /<img src=x/);
});

test("동작 단추를 누르면 콜백이 돌고 닫힌다", () => {
  reset();
  let ran = 0;
  toast("되돌릴까", { action: { label: "실행 취소", onClick: () => ran++ } });
  byCls("otoast-action")[0].fire("click");
  tick(200);
  assert.equal(ran, 1);
  assert.equal(shown().length, 0);
});

test("모르는 수준은 info 로", () => {
  reset();
  toast("x", { level: "엉뚱" });
  assert.equal(shown()[0].className, "otoast otoast-info");
  assert.equal(toastHistory()[0].level, "info");
});
