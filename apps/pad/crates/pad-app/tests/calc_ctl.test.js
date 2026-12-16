// 계산 제어 화면(W4-8 X8) 창 없는 시험: 키(F5·F9·Esc), 자동 계산 확인란, 중지의 대기열 우회, 시스템 변수 표.
const test = require("node:test");
require("../web/ime.js"); // 전역 isImeKeyEvent(조합 중 Enter·Esc 가드) — index.html 의 ime.js 와 같다
const assert = require("node:assert/strict");
const { create } = require("../web/calc_ctl.js");

class El {
  constructor(tag) { this.tag = tag; this.children = []; this.attrs = {}; this.textContent = ""; this.checked = false; this.disabled = false; }
  append(...xs) { this.children.push(...xs); }
  replaceChildren(...xs) { this.children = xs; }
  setAttribute(k, v) { this.attrs[k] = v; }
  find(tag) { return this.children.flatMap((c) => (c instanceof El ? (c.tag === tag ? [c] : c.find(tag)) : [])); }
}
require("./common/readonly_guard.cjs").guardReadonly(El);

function boot({ state = { auto: true, stale: false, volatile: [], vars: [] }, id = "d1" } = {}) {
  const keys = [];
  const calls = [];
  const applied = [];
  const said = [];
  let hold = null;
  const document = { createElement: (tag) => new El(tag), addEventListener: (_, f) => keys.push(f) };
  const invoke = async (cmd, args) => {
    calls.push([cmd, args]);
    if (cmd === "calc_state") return state;
    if (cmd === "calc_cancel") return undefined;
    if (hold) await hold.promise;
    return { results: {}, calc: { auto: cmd === "calc_set_auto" ? args.auto : true, stale: false } };
  };
  const ctl = create({ document, invoke, getId: () => id, apply: (u) => applied.push(u), say: (m) => said.push(m) });
  const press = (key, extra = {}) => {
    const e = { key, prevented: false, preventDefault() { this.prevented = true; }, stopPropagation() {}, ...extra };
    keys.forEach((f) => f(e));
    return e;
  };
  const hold_ = () => { let release; hold = { promise: new Promise((r) => { release = r; }) }; return () => { hold = null; release(); }; };
  return { ctl, press, calls, applied, said, hold: hold_ };
}

const tick = () => new Promise((r) => setImmediate(r));

test("regression: F5 는 전체 다시 계산, F9 는 지금 계산을 보내고 웹뷰 새로고침을 막는다", async () => {
  const { press, calls, applied } = boot();
  assert.equal(press("F5").prevented, true);
  await tick();
  assert.equal(press("F9").prevented, true);
  await tick();
  assert.deepEqual(calls.filter(([c]) => c === "calc_now"), [["calc_now", { id: "d1", full: true }], ["calc_now", { id: "d1", full: false }]]);
  assert.equal(applied.length, 2);
});

test("edge: Ctrl·Alt 조합과 다른 키는 가로채지 않는다, 문서가 없으면 아무것도 안 한다", async () => {
  const { press, calls } = boot();
  assert.equal(press("F5", { ctrlKey: true }).prevented, false);
  assert.equal(press("a").prevented, false);
  assert.equal(calls.length, 0);
  const none = boot({ id: null });
  none.press("F5");
  await tick();
  assert.equal(none.calls.length, 0);
});

test("regression: 중지는 계산 중에만 곧장 calc_cancel 을 보낸다", async () => {
  const { ctl, press, calls, hold } = boot();
  press("Escape");
  await tick();
  assert.equal(calls.some(([c]) => c === "calc_cancel"), false, "계산 중이 아니면 보내지 않는다");
  const release = hold();
  press("F5");
  await tick();
  assert.equal(ctl.running, true);
  press("Escape");
  await tick();
  assert.equal(calls.filter(([c]) => c === "calc_cancel").length, 1);
  release();
  await tick();
  assert.equal(ctl.running, false);
});

test("regression: 계산 중 다시 F5 를 눌러도 겹쳐 보내지 않는다", async () => {
  const { press, calls, hold } = boot();
  const release = hold();
  press("F5");
  await tick();
  press("F5");
  await tick();
  assert.equal(calls.filter(([c]) => c === "calc_now").length, 1);
  release();
  await tick();
});

test("regression: 자동 계산 확인란은 calc_set_auto 를 보내고, 낡은 편집이면 상태 줄이 알린다", async () => {
  const { ctl, calls } = boot({ state: { auto: false, stale: true, volatile: [], vars: [] } });
  const panel = ctl.panel();
  await ctl.load();
  const [auto] = panel.find("input");
  assert.equal(auto.checked, false);
  assert.equal(panel.find("p")[0].textContent, "계산하지 않은 편집이 있습니다");
  auto.checked = true;
  auto.onchange();
  await tick();
  await tick();
  assert.deepEqual(calls.find(([c]) => c === "calc_set_auto"), ["calc_set_auto", { id: "d1", auto: true }]);
});

test("golden: 시스템 변수 표는 문서 정의가 있으면 그 결과, 없으면 기본값(Mathcad Prime 12 TOL=CTOL=0.001, ORIGIN=0)", async () => {
  const vars = [
    { name: "TOL", default: 0.001, region: null, result: null },
    { name: "ORIGIN", default: 0, region: "r4", result: { text: "1" } },
    { name: "PRNCOLWIDTH", default: null, region: null, result: null },
  ];
  const { ctl } = boot({ state: { auto: true, stale: false, volatile: [], vars } });
  const panel = ctl.panel();
  await ctl.load();
  const rows = panel.find("tr").map((r) => r.children.map((c) => c.textContent));
  assert.deepEqual(rows, [["TOL", "0.001 (기본값)"], ["ORIGIN", "1"], ["PRNCOLWIDTH", "정의 없음"]]);
});

test("edge: 명령이 실패하면 메시지를 내고 계산 중 표시를 푼다", async () => {
  const said = [];
  const document = { createElement: (t) => new El(t), addEventListener() {} };
  const ctl = create({ document, invoke: async () => { throw new Error("실패"); }, getId: () => "d1", apply() {}, say: (m, bad) => said.push([m, bad]) });
  assert.equal(await ctl.run("calc_now", { full: true }), false);
  assert.equal(ctl.running, false);
  assert.deepEqual(said, [["Error: 실패", true]]);
});

// Codex w6-int 1차 3번: 전체 다시 계산(F5) 응답을 적용한 뒤에 onFull(화면 밖 include 까지 모두 다시 읽기)을 부른다. 지금 계산(F9)은 부르지 않는다.
test("regression: onFull 은 F5 응답을 적용한 뒤에만 불린다", async () => {
  const order = [];
  const document = { createElement: (tag) => new El(tag), addEventListener() {} };
  const ctl = create({ document, invoke: async () => ({ results: {} }), getId: () => "d1", apply: () => order.push("apply"), onFull: async () => { order.push("onFull"); } });
  await ctl.run("calc_now", { full: false });
  await ctl.run("calc_now", { full: true });
  assert.deepEqual(order, ["apply", "apply", "onFull"]);
});

// Codex p6a-rv1: 결함 2·3·4 — 미확정 입력 확정(before), 계산 중 Esc 는 전파를 끝낸다, onFull 은 계산을 시작한 문서 id 를 받는다.
function bootWith(opts) {
  const keys = [];
  const calls = [];
  const document = { createElement: (t) => new El(t), addEventListener: (_, f, capture) => keys.push({ f, capture }) };
  let release = null;
  const invoke = async (cmd, args) => {
    calls.push([cmd, args]);
    if (release) await release.promise;
    return { results: {}, calc: { auto: true, stale: false } };
  };
  const ctl = create({ document, invoke, getId: () => "d1", apply() {}, ...opts });
  const press = (key) => {
    const e = { key, prevented: false, stopped: false, preventDefault() { this.prevented = true; }, stopPropagation() { this.stopped = true; } };
    keys.forEach(({ f }) => f(e));
    return e;
  };
  const hold = () => { let r; release = { promise: new Promise((x) => { r = x; }) }; return () => { release = null; r(); }; };
  return { ctl, press, calls, hold, keys };
}

test("regression: F5·F9 는 키를 캡처 단계에서 받고, before 가 false 면 계산하지 않되 새로고침은 막는다", async () => {
  let ok = false;
  const { press, calls, keys } = bootWith({ before: async () => ok });
  assert.equal(keys.every((k) => k.capture === true), true, "대화상자 처리기가 전파를 끊기 전에 받는다");
  assert.equal(press("F5").prevented, true);
  await tick();
  assert.equal(calls.length, 0, "확정 실패면 계산을 시작하지 않는다");
  ok = true;
  press("F9");
  await tick();
  assert.deepEqual(calls.map(([c]) => c).filter((c) => c === "calc_now"), ["calc_now"]);
});

test("regression: 확정을 기다리는 동안 또 눌러도 계산은 한 번", async () => {
  let release;
  const { press, calls } = bootWith({ before: () => new Promise((r) => { release = () => r(true); }) });
  press("F9");
  press("F9");
  release();
  await tick();
  assert.equal(calls.filter(([c]) => c === "calc_now").length, 1);
});

test("regression: 계산 중 Esc 는 중지를 보내고 전파를 끝낸다(수식칸 편집 취소로 넘기지 않음), 계산 중이 아니면 건드리지 않는다", async () => {
  const { press, hold } = bootWith({});
  const idle = press("Escape");
  assert.equal(idle.stopped || idle.prevented, false);
  const release = hold();
  press("F5");
  await tick();
  const e = press("Escape");
  assert.equal(e.stopped, true);
  assert.equal(e.prevented, true);
  release();
  await tick();
});

test("regression: onFull 은 계산을 시작한 문서 id 로 불린다", async () => {
  let id = "d1";
  const seen = [];
  const document = { createElement: (t) => new El(t), addEventListener() {} };
  const ctl = create({ document, invoke: async () => { id = "d2"; return { results: {} }; }, getId: () => id, apply() {}, onFull: async (x) => { seen.push(x); } });
  await ctl.run("calc_now", { full: true });
  assert.deepEqual(seen, ["d1"]);
});

// Codex p6a-rv2: 회귀 1·2 — 확정을 기다리는 사이 문서가 바뀌면 계산하지 않는다, 확정 중 Esc 는 중지를 보내되 전파는 두다.
test("regression: 확정을 기다리는 사이 문서가 바뀌면 그 키로는 계산하지 않는다", async () => {
  let id = "d1";
  let release;
  const { press, calls } = bootWith({ getId: () => id, before: () => new Promise((r) => { release = () => r(true); }) });
  assert.equal(press("F5").prevented, true);
  id = "d2";
  release();
  await tick();
  assert.equal(calls.filter(([c]) => c === "calc_now").length, 0);
});

test("regression: 확정 중 Esc 는 calc_cancel 을 보내고 전파는 끊지 않는다", async () => {
  let release;
  const { press, calls } = bootWith({ before: () => new Promise((r) => { release = () => r(true); }) });
  press("F9");
  const e = press("Escape");
  assert.deepEqual(calls.map(([c]) => c), ["calc_cancel"]);
  assert.equal(e.stopped || e.prevented, false, "확정 중 뜬 질문을 Esc 로 닫을 수 있다");
  release();
  await tick();
});
