// 옛 셀렉터 작업 가져오기 메뉴 시험(W5-12 P2-L4): 영역 넣기 메뉴 항목, 열기 대화상자 → odsel_import → doc-pending, 취소·오류. 가짜 DOM 은 이 파일 안의 것.
// 실행: node --test crates/pad-app/tests/odsel_menu.test.js
const { test, beforeEach } = require("node:test");
const assert = require("node:assert/strict");
const view = require("../web/selectorview.js");

class El {
  constructor(tag) {
    Object.assign(this, { tag, className: "", textContent: "", children: [], attrs: {}, id: "", title: "" });
  }
  append(...x) { this.children.push(...x); }
  setAttribute(k, v) { this.attrs[k] = v; }
  click() { return this.onclick?.(); }
}
require("./common/readonly_guard.cjs").guardReadonly(El);
function makeDoc(ids) {
  const byId = Object.fromEntries(ids.map((id) => [id, new El("div")]));
  return { byId, createElement: (tag) => new El(tag), getElementById: (id) => byId[id] || null };
}
function fakes(replies = {}) {
  const calls = [];
  const invoke = async (cmd, args) => {
    calls.push([cmd, args]);
    const r = replies[cmd];
    if (r instanceof Error) throw r;
    return r === undefined ? null : r;
  };
  const events = [];
  return { calls, invoke, events, emit: async (name) => void events.push(name) };
}

// 알림은 공용 토스트(notify.js) — 대역이 낸 것을 모은다(R0721).
const toasts = [];
globalThis.padNotify = (text, opts) => toasts.push({ text, level: opts.level });
beforeEach(() => { toasts.length = 0; });

test("golden: 영역 넣기 메뉴에 항목이 하나 생기고, 누르면 대화상자(json) → odsel_import → doc-pending", async () => {
  const doc = makeDoc(["add-pop"]);
  const f = fakes({ dialog_pick: "C:/작업/예시.odsel.json", odsel_import: { id: "d2", notes: ["옛 선정기 작업 '예시' 을(를) 가져왔습니다."] } });
  view.installOdsel(doc, f.invoke, f.emit);
  const [item] = doc.byId["add-pop"].children;
  assert.equal(item.id, "odsel-import");
  assert.equal(item.attrs.role, "menuitem");
  assert.equal(item.children[0].textContent, "옛 선정기 작업 가져오기…");
  const done = await item.click();
  assert.deepEqual(f.calls, [["dialog_pick", { filter: "옛 선정기 작업(.odsel.json)", exts: ["json"], saving: false }], ["odsel_import", { path: "C:/작업/예시.odsel.json" }]]);
  assert.deepEqual(f.events, ["doc-pending"]);
  assert.equal(done.id, "d2");
  assert.deepEqual(toasts, [], "성공은 오류 알림을 남기지 않는다");
});

test("edge: 대화상자를 취소하면 아무것도 읽지 않고 알리지도 않는다", async () => {
  const doc = makeDoc(["add-pop"]);
  const f = fakes({ dialog_pick: null });
  assert.equal(await view.importOdsel(doc, f.invoke, f.emit), null);
  assert.deepEqual(f.calls.map((c) => c[0]), ["dialog_pick"]);
  assert.deepEqual(f.events, []);
});

test("edge: 가져오기 오류(깨진 파일 등)는 오류 알림으로 보이고 새 문서 알림은 없다", async () => {
  const doc = makeDoc(["add-pop"]);
  const f = fakes();
  f.invoke = async (cmd) => { if (cmd === "odsel_import") throw "JSON 형식이 아닙니다: expected value"; return "C:/x.json"; };
  assert.equal(await view.importOdsel(doc, f.invoke, f.emit), null);
  assert.deepEqual(toasts, [{ text: "JSON 형식이 아닙니다: expected value", level: "error" }]);
  assert.deepEqual(f.events, []);
});

test("regression: 메뉴(#add-pop)가 없거나 invoke 가 없는 화면(인쇄 창 등)에서는 아무것도 하지 않는다", () => {
  const f = fakes();
  view.installOdsel(makeDoc([]), f.invoke, f.emit);
  const doc = makeDoc(["add-pop"]);
  view.installOdsel(doc, null, f.emit);
  assert.equal(doc.byId["add-pop"].children.length, 0);
  assert.equal(typeof view.installOdsel, "function");
});
