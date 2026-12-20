// 도면 영역이 앱(app.js)에 실제로 이어졌는지: 앱이 편집 문맥을 주고, 작도가 op 하나로 저장되고, 응답으로 다시 그려지는 길.
// app.js 와 drawing.js 를 같은 가짜 창(node:vm)에 올린다 — 도면 단위 시험(drawing.js --selftest)이 아니라 앱이 닿는 길이다.
// 실행: node --test crates/pad-app/tests/drawing_wire.test.js
const fs = require("node:fs");
const { isImeKeyEvent } = require("../web/ime.js"); // 전역 isImeKeyEvent(조합 중 Enter·Esc 가드) — index.html 의 ime.js 와 같다
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");

const web = (f) => fs.readFileSync(path.join(__dirname, "..", "web", f), "utf8");
const settle = () => new Promise((r) => setImmediate(r));
const NS = "http://www.w3.org/2000/svg";

// 가짜 DOM: 도면 화면이 쓰는 만큼만(속성·자식·style·getBoundingClientRect).
class El {
  constructor(tag = "div") {
    Object.assign(this, { tag, children: [], listeners: {}, hidden: false, className: "", textContent: "", value: "", dataset: {}, attrs: {}, style: {}, disabled: false });
  }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  getAttribute(k) { return this.attrs[k]; }
  append(...xs) { this.children.push(...xs); }
  replaceChildren(...xs) { this.children = xs.flatMap((x) => (x.isFragment ? x.children : [x])); }
  addEventListener(type, fn) { this.listeners[type] = fn; }
  focus() { this.focused = true; }
  after() {}
  remove() {}
  getBoundingClientRect() { return { left: 0, top: 0, width: 120, height: 80 }; }
  setPointerCapture() {}
  get options() { return this.children; }
}
require("./common/readonly_guard.cjs").guardReadonly(El);
const flat = (e) => [e, ...e.children.flatMap(flat)];

function boot({ rpc = {} } = {}) {
  const elements = {};
  const calls = [];
  const get = (id) => (elements[id] ??= new El());
  const document = {
    getElementById: get,
    createElement: (tag) => new El(tag),
    createElementNS: (ns, tag) => { assert.equal(ns, NS); return new El(tag); },
    createDocumentFragment: () => Object.assign(new El(), { isFragment: true }),
    body: new El(),
    addEventListener() {},
    removeEventListener() {},
    activeElement: null,
    title: "",
  };
  const window = {
    document,
    __TAURI__: {
      core: { invoke: async (cmd, args) => { calls.push({ cmd, args: JSON.parse(JSON.stringify(args ?? null)) }); if (cmd === "doc_take_pending") return []; return rpc[cmd] ? rpc[cmd](args) : null; } },
      event: { listen: async () => () => {} },
      window: { getCurrentWindow: () => ({ setTitle: async () => {}, destroy: async () => {}, hide: async () => {}, show: async () => {}, onCloseRequested: async () => () => {} }) },
    },
  };
  const context = vm.createContext({ document, window, isImeKeyEvent, Event: class { constructor(t) { this.type = t; } }, setTimeout: () => 0, clearTimeout() {} });
  for (const f of ["numshow.js", "selectorview.js", "numpad.js", "kinds.js", "regions/drawing.js", "board/session.js", "app.js"]) vm.runInContext(web(f), context, { filename: f });
  return {
    calls, get, window,
    show: (s) => context.show(s),
    fn: (name, ...args) => context[name](...args),
    row: (id) => vm.runInContext("current", context).rows.get(id),
  };
}

const view = (spec) => ({ section: "s", id: "d1", kind: "drawing", source: "", spec });
const summary = (spec) => ({ id: "doc", path: null, title: "", regions: [view(spec)], results: {}, warnings: [] });
const update = (spec, values = []) => ({ id: "doc", order: ["d1"], changed: [view(spec)], results: { d1: { text: "", drawing: { values } } }, can_undo: true, can_redo: false, dirty: true, focus: null });

test("앱이 도면 영역에 편집 문맥(save·evaluate)을 준다 — '도면 편집 연결 대기' 가 아니다", async () => {
  const app = boot();
  app.show(summary({ shapes: [] }));
  const row = app.row("d1");
  assert.equal(typeof row.drawingContext.save, "function");
  assert.equal(typeof row.drawingContext.evaluate, "function");
  const ui = row.drawing;
  assert.ok(ui, "도면 화면이 그려졌다");
  const buttons = flat(ui.box).filter((e) => e.tag === "button");
  assert.deepEqual(buttons.slice(0, 4).map((b) => b.textContent), ["선", "원", "호", "치수"]);
  assert.ok(buttons.slice(0, 4).every((b) => !b.disabled), "작도 단추가 켜져 있다");
  assert.ok(!ui.command.disabled);
  assert.ok(!flat(ui.box).some((e) => /연결 대기/.test(e.textContent)));
});

test("명령줄 CIRCLE 0,0 5 → doc_apply 에 kind set op 가 정확히 하나 가고, 응답으로 다시 그려진다", async () => {
  const app = boot({ rpc: { doc_apply: (a) => update(a.op.spec) } });
  app.show(summary({ shapes: [] }));
  const ui = app.row("d1").drawing;
  await ui.feed("CIRCLE");
  await ui.feed("0,0");
  assert.equal(app.calls.filter((c) => c.cmd === "doc_apply").length, 0, "도형이 끝나기 전에는 저장하지 않는다");
  await ui.feed("5");
  await settle();
  const applies = app.calls.filter((c) => c.cmd === "doc_apply");
  assert.equal(applies.length, 1);
  assert.deepEqual(applies[0].args.op, { op: "kind", kind: "drawing", name: "set", region: "d1", spec: { shapes: [{ id: "S1", type: "circle", c: [0, 0], r: 5 }] } });
  assert.equal(applies[0].args.id, "doc");
  // 응답이 돌아와 화면 정본·SVG 가 바뀌었다
  assert.equal(ui.state.spec.shapes[0].id, "S1");
  const svg = flat(ui.surface).find((e) => e.tag === "svg");
  assert.equal(flat(svg).filter((e) => e.tag === "circle").length, 1);
});

test("선은 점마다 저장하되 명령은 이어지고(응답이 와도 세션이 안 끊긴다), 같은 응답은 다시 그리지 않는다", async () => {
  const app = boot({ rpc: { doc_apply: (a) => update(a.op.spec) } });
  app.show(summary({ shapes: [] }));
  const ui = app.row("d1").drawing;
  await ui.feed("LINE");
  await ui.feed("0,0");
  await ui.feed("10,0");
  await ui.feed("10,10");
  await settle();
  const applies = app.calls.filter((c) => c.cmd === "doc_apply");
  assert.equal(applies.length, 2, "선분마다 op 하나");
  assert.deepEqual(applies[1].args.op.spec.shapes.map((s) => s.id), ["S1", "S2"]);
  assert.deepEqual(applies[1].args.op.spec.shapes[1].p1, [10, 0], "둘째 선분은 앞 선분 끝에서 이어진다(세션 유지)");
});

test("동적 입력은 둘째 점부터 상대 좌표, 명령줄은 절대 좌표 — 같은 결과", async () => {
  const app = boot({ rpc: { doc_apply: (a) => update(a.op.spec) } });
  app.show(summary({ shapes: [] }));
  const ui = app.row("d1").drawing;
  await ui.feed("LINE");
  await ui.feed("10,20");
  ui.dyn.value = "20,30";
  const e = { key: "Enter", isComposing: false, keyCode: 13, preventDefault() {}, stopPropagation() {} };
  ui.dyn.onkeydown(e);
  await settle();
  const applies = app.calls.filter((c) => c.cmd === "doc_apply");
  assert.deepEqual(applies.at(-1).args.op.spec.shapes[0], { id: "S1", type: "line", p1: [10, 20], p2: [30, 50] }, "C-IN-05: (10,20)-(30,50)");
});

test("F키는 도면 영역 안에서만 AutoCAD 뜻(F3 스냅 끔) — 밖이면 처리하지 않는다", async () => {
  const app = boot();
  app.show(summary({ shapes: [] }));
  const ui = app.row("d1").drawing;
  let prevented = false;
  ui.box.onkeydown({ key: "F3", target: ui.surface, isComposing: false, keyCode: 114, preventDefault() { prevented = true; }, stopPropagation() {} });
  assert.ok(prevented, "도면 안의 F3 는 도면이 받는다");
  assert.match(flat(ui.box).find((e) => e.tag === "output").textContent, /osnap: false/);
  // 패드 단축키 쪽: 같은 F9 가 도면 밖에서는 지금 계산, 도면 안에서는 계산하지 않는다. F5 는 어디서든 패드 몫.
  const { create } = require("../web/calc_ctl.js");
  let onKey, invoked = [];
  const ran = () => invoked.filter((c) => c === "calc_now"); // 끝난 뒤 상태를 다시 읽는 calc_state 는 세지 않는다
  create({ document: { createElement: () => new El(), addEventListener: (_, f) => { onKey = f; } }, invoke: async (c) => { invoked.push(c); return {}; }, getId: () => "doc", apply() {} });
  const fkey = (key, inside) => ({ key, target: { closest: (sel) => (inside && sel === ".drawing" ? {} : null) }, preventDefault() {}, stopPropagation() {} });
  await onKey(fkey("F9", true));
  await settle();
  assert.deepEqual(invoked, [], "도면 안 F9 는 지금 계산을 부르지 않는다");
  await onKey(fkey("F9", false));
  await settle();
  assert.deepEqual(ran(), ["calc_now"], "도면 밖 F9 는 지금 계산");
  invoked = [];
  await onKey(fkey("F5", true));
  await settle();
  assert.deepEqual(ran(), ["calc_now"], "도면 안이어도 F5(전체 다시 계산)는 패드 단축키");
});

test("한글 자판 명령(ㅣ=LINE)도 앱 경로로 저장된다", async () => {
  const app = boot({ rpc: { doc_apply: (a) => update(a.op.spec) } });
  app.show(summary({ shapes: [] }));
  const ui = app.row("d1").drawing;
  await ui.feed("ㅣ");
  await ui.feed("0,0");
  await ui.feed("3,4");
  await settle();
  assert.equal(app.calls.filter((c) => c.cmd === "doc_apply").length, 1);
});

test("끌기: 놓을 때 op 하나(이동 중에는 저장 없음), 다시 열면(view.spec) 그대로", async () => {
  const circle = { id: "S1", type: "circle", c: [10, 20], r: 5 };
  const app = boot({ rpc: { doc_apply: (a) => update(a.op.spec) } });
  app.show(summary({ shapes: [circle] }));
  const ui = app.row("d1").drawing;
  const target = { closest: () => ({ getAttribute: () => "S1" }) };
  const ev = (x, y) => ({ button: 0, pointerId: 1, clientX: x, clientY: y, target, preventDefault() {} });
  ui.surface.onpointerdown(ev(50, 40));
  ui.surface.onpointermove(ev(55, 40));
  ui.surface.onpointermove(ev(60, 40));
  assert.equal(app.calls.filter((c) => c.cmd === "doc_apply").length, 0);
  ui.surface.onpointerup();
  await settle();
  const applies = app.calls.filter((c) => c.cmd === "doc_apply");
  assert.equal(applies.length, 1);
  assert.notDeepEqual(applies[0].args.op.spec.shapes[0].c, [10, 20]);
  assert.equal(JSON.stringify(ui.state.spec.shapes[0].c), JSON.stringify(applies[0].args.op.spec.shapes[0].c));
});

test("패드 변수가 바뀌어 새 결과가 오면(재계산) 라벨 값이 화면에 들어간다", async () => {
  const dim = { id: "S1", type: "dim", p1: [0, 0], p2: [10, 0], at: [5, 3], label_expr: "L" };
  const app = boot();
  app.show(summary({ shapes: [dim] }));
  const row = app.row("d1");
  const svgText = () => flat(row.drawing.surface).filter((e) => e.tag === "text").map((e) => e.textContent).join("|");
  assert.match(svgText(), /\(미평가\)/);
  app.fn("setResult", row, { text: "", drawing: { values: [{ id: "S1", field: "label_expr", text: "7 mm" }] } }); // 결과가 오는 길: setResults → setResult → 종류 update
  await settle();
  assert.match(svgText(), /7 mm/);
  assert.doesNotMatch(svgText(), /미평가/);
});

const same = (a, b, msg) => assert.equal(JSON.stringify(a), JSON.stringify(b), msg);
// ---- P2 도면 연결 4: 구속 UI·풀이 표시·끌기 (모두 앱 경로: app.js → doc_apply·doc_kind → 결과가 setResult 로 되돌아옴)
const lineSpec = (extra = {}) => ({ shapes: [{ id: "S1", type: "line", p1: [0, 0], p2: [30, 5] }, { id: "S2", type: "line", p1: [30, 5], p2: [40, 40] }], ...extra });
const press = (ui, x, y, shape) => {
  const target = { closest: () => (shape ? { getAttribute: () => shape } : null) };
  ui.surface.onpointerdown({ button: 0, pointerId: 1, clientX: x, clientY: y, target, preventDefault() {} });
};
const click = (ui, x, y, shape) => { press(ui, x, y, shape); ui.surface.onpointerup(); };
const buttonsOf = (ui, text) => flat(ui.box).filter((e) => e.tag === "button" && e.textContent.startsWith(text));
const outputs = (ui) => flat(ui.box).filter((e) => e.tag === "output").map((e) => e.textContent).join("|");
// 도면 좌표 → 화면 좌표(화면 120x80, 보이는 범위는 도형에 맞춰져 있다)
const screenOf = (ui) => {
  const [x, y, w, h] = ui.surface.children[0].getAttribute("viewBox").split(" ").map(Number);
  const k = Math.min(120 / w, 80 / h);
  return (p) => [(p[0] - x) * k + (120 - w * k) / 2, (-p[1] - y) * k + (80 - h * k) / 2];
};

test("도형을 눌러 고르면 걸 수 있는 구속 단추만 켜지고, 누르면 op 하나로 저장된다(걸린 구속은 목록에서 지운다)", async () => {
  const app = boot({ rpc: { doc_apply: (a) => update(a.op.spec) } });
  app.show(summary(lineSpec()));
  const ui = app.row("d1").drawing;
  assert.ok(buttonsOf(ui, "수평")[0].disabled, "고른 것이 없으면 꺼져 있다");
  click(ui, 15, 30, "S1");
  same(ui.selection, ["S1"]);
  assert.ok(!buttonsOf(ui, "수평")[0].disabled && buttonsOf(ui, "평행")[0].disabled, "선 하나에는 수평은 되고 평행은 안 된다");
  buttonsOf(ui, "수평")[0].onclick();
  await settle();
  const applies = app.calls.filter((c) => c.cmd === "doc_apply");
  assert.equal(applies.length, 1);
  same(applies[0].args.op.spec.constraints, [{ id: "K1", kind: "horizontal", of: ["S1"] }]);
  same(ui.selection, [], "걸고 나면 선택이 풀린다");
  const del = buttonsOf(ui, "K1");
  assert.equal(del.length, 1, "구속 목록에 올라온다");
  del[0].onclick();
  await settle();
  same(app.calls.filter((c) => c.cmd === "doc_apply").at(-1).args.op.spec.constraints, []);
});

test("점 두 개를 골라 일치, 원 하나를 골라 반지름(값 칸이 비면 지금 반지름) — 같은 점을 다시 누르면 선택이 풀린다", async () => {
  const app = boot({ rpc: { doc_apply: (a) => update(a.op.spec) } });
  app.show(summary({ shapes: [{ id: "S1", type: "line", p1: [0, 0], p2: [10, 0] }, { id: "S2", type: "line", p1: [10, 0], p2: [10, 10] }, { id: "S3", type: "circle", c: [60, 20], r: 7 }] }));
  const ui = app.row("d1").drawing;
  const at = screenOf(ui);
  click(ui, ...at([0, 0]));
  same(ui.selection, ["S1.p1"]);
  click(ui, ...at([0, 0]));
  same(ui.selection, [], "다시 누르면 풀린다");
  click(ui, ...at([0, 0]));
  click(ui, ...at([60, 20]));
  same(ui.selection, ["S1.p1", "S3.c"]);
  assert.ok(!buttonsOf(ui, "일치")[0].disabled && buttonsOf(ui, "반지름")[0].disabled);
  buttonsOf(ui, "일치")[0].onclick();
  await settle();
  same(app.calls.filter((c) => c.cmd === "doc_apply").at(-1).args.op.spec.constraints, [{ id: "K1", kind: "coincident", of: ["S1.p1", "S3.c"] }]);
  click(ui, 5, 5, "S3");
  same(ui.selection, ["S3"]);
  buttonsOf(ui, "반지름")[0].onclick();
  await settle();
  same(app.calls.filter((c) => c.cmd === "doc_apply").at(-1).args.op.spec.constraints.at(-1), { id: "K2", kind: "radius", of: ["S3"], value: 7 });
});

test("풀이 보고: 진단이 한 줄로 보이고, 풀린 좌표가 화면에 오며(저장 본문은 그대로), 내보낸 값이 줄에 뜬다", async () => {
  const app = boot();
  app.show(summary(lineSpec({ constraints: [{ id: "K1", kind: "horizontal", of: ["S1"] }] })));
  const row = app.row("d1");
  const solved = [{ id: "S1", type: "line", p1: [0, 0], p2: [30, 0] }, { id: "S2", type: "line", p1: [30, 0], p2: [40, 40] }];
  const solve = (extra) => ({ status: "under", dof: 3, involved: [], exports: [{ name: "w", partial: true }], issues: [], constrained: true, shapes: solved, driving: {}, ...extra });
  app.fn("setResult", row, { text: "", drawing: { values: [], names: [{ name: "w", text: "0.03 (SI 단위)", partial: true, stale: false }], solve: solve() } });
  await settle();
  const out = outputs(row.drawing);
  assert.match(out, /구속 부족: 자유도 3/);
  assert.match(out, /부족 구속 값: w/);
  assert.match(out, /w = 0\.03.*\(부족 구속\)/);
  const lines = flat(row.drawing.surface).filter((e) => e.tag === "line");
  assert.ok(lines.some((l) => l.attrs.x2 === "30" && l.attrs.y2 === "0"), "화면은 풀린 좌표");
  same(row.drawing.state.spec.shapes[0].p2, [30, 5], "저장 본문은 풀리기 전 좌표 그대로");
  app.fn("setResult", row, { text: "", drawing: { values: [], names: [], solve: solve({ status: "conflict", dof: 0, involved: ["K1", "K2"] }) } });
  await settle();
  assert.match(outputs(row.drawing), /구속 충돌: K1, K2 — 마지막 해를 유지합니다/);
  app.fn("setResult", row, { text: "", drawing: { values: [], names: [], solve: solve({ status: "solved", dof: 0, constrained: false }) } });
  await settle();
  assert.doesNotMatch(outputs(row.drawing), /구속/, "구속이 없는 도면은 진단 줄이 비어 있다");
});

test("구속이 걸린 도면에서 점을 끌면 이동마다 풀이 명령(doc_kind drawing drag)을 직전 해로 이어 부르고, 놓을 때 op 하나", async () => {
  const spec = lineSpec({ constraints: [{ id: "K1", kind: "fix", of: ["S1.p1"], at: [0, 0] }] });
  const kind = [];
  const app = boot({
    rpc: {
      doc_apply: (a) => update(a.op.spec),
      doc_kind: (a) => {
        kind.push(a.args);
        const shapes = JSON.parse(JSON.stringify(a.args.spec.shapes));
        shapes[0].p2 = a.args.target;
        return { status: "under", dof: 2, involved: [], exports: [], issues: [], constrained: true, shapes, driving: {} };
      },
    },
  });
  app.show(summary(spec));
  const ui = app.row("d1").drawing;
  const at = screenOf(ui), start = at([30, 5]);
  const ev = (x, y) => ({ button: 0, pointerId: 1, clientX: x, clientY: y, target: { closest: () => null }, preventDefault() {} });
  ui.surface.onpointerdown(ev(...start));
  ui.surface.onpointermove(ev(start[0] + 10, start[1]));
  await settle();
  ui.surface.onpointermove(ev(start[0] + 20, start[1]));
  await settle();
  assert.equal(kind.length, 2, "이동마다 풀이");
  assert.ok(kind.every((c) => c.ref === "S1.p2" && c.region === "d1"));
  same(kind[1].spec.shapes[0].p2, kind[0].target, "둘째 호출은 첫 호출의 풀린 좌표에서 이어진다(warm start)");
  assert.equal(app.calls.filter((c) => c.cmd === "doc_apply").length, 0, "끄는 동안에는 저장하지 않는다");
  ui.surface.onpointerup();
  await settle();
  await settle();
  const applies = app.calls.filter((c) => c.cmd === "doc_apply");
  assert.equal(applies.length, 1, "놓을 때 op 하나");
  same(applies[0].args.op.spec.shapes[0].p2, kind[1].target);
  same(applies[0].args.op.spec.constraints, spec.constraints, "구속은 그대로");
});

test("구동 치수 식을 달면 끝점이 닿은 도형의 점에 일치 구속이 자동으로 붙는다", async () => {
  const dim = { id: "S2", type: "dim", p1: [0, 0], p2: [30, 5], at: [0, 10] };
  const app = boot({ rpc: { doc_apply: (a) => update(a.op.spec) } });
  app.show(summary({ shapes: [{ id: "S1", type: "line", p1: [0, 0], p2: [30, 5] }, dim] }));
  const ui = app.row("d1").drawing;
  const inputs = flat(ui.box).filter((e) => e.tag === "input" || e.tag === "select");
  const pick = inputs.find((e) => e.attrs["aria-label"] === "식 붙일 도형");
  const driving = inputs.find((e) => e.attrs["aria-label"] === "구동 치수 식");
  pick.value = "S2";
  pick.onchange();
  driving.value = "a";
  flat(ui.box).find((e) => e.tag === "button" && e.textContent === "식 적용").onclick();
  await settle();
  const spec = app.calls.filter((c) => c.cmd === "doc_apply").at(-1).args.op.spec;
  assert.equal(spec.shapes[1].driving, "a");
  same(spec.constraints.map((c) => [c.kind, c.of]), [["coincident", ["S2.p1", "S1.p1"]], ["coincident", ["S2.p2", "S1.p2"]]]);
});

// ---- 결함 수정 시험(Codex 찾기 1회차 결함 1·2·5·8): 고치기 전에는 실패하던 것들
const fieldOf = (ui, label) => flat(ui.box).find((e) => e.attrs["aria-label"] === label);
const applyExpr = (ui, id, { label, driving }) => {
  const pick = fieldOf(ui, "식 붙일 도형");
  pick.value = id;
  pick.onchange();
  if (label !== undefined) fieldOf(ui, "라벨 식").value = label;
  if (driving !== undefined) fieldOf(ui, "구동 치수 식").value = driving;
  flat(ui.box).find((e) => e.tag === "button" && e.textContent === "식 적용").onclick();
};
// 응답에 새 계산 결과가 없는 편집 응답(수동 계산 모드: 재계산이 안 돌아 화면의 풀이 결과가 그대로 남는다)
const staleUpdate = (spec) => ({ id: "doc", order: ["d1"], changed: [view(spec)], results: {}, can_undo: true, can_redo: false, dirty: true, focus: null });
const solvedResult = (saved, x) => ({ text: "", drawing: { values: [], names: [], solve: { status: "under", dof: 1, involved: [], exports: [], issues: [], constrained: true, from: saved.shapes, driving: {}, shapes: saved.shapes.map((s) => (s.id === "S1" ? { ...s, p2: [x, 0] } : s)) } } });

test("결함1: 수동 계산 모드(낡은 풀이 결과가 남음)에서 식을 적용하고 도형을 더해도 저장한 식이 사라지지 않는다", async () => {
  const saved = { shapes: [{ id: "S1", type: "line", p1: [0, 0], p2: [30, 0] }], constraints: [{ id: "K1", kind: "horizontal", of: ["S1"] }] };
  const app = boot({ rpc: { doc_apply: (a) => staleUpdate(a.op.spec) } });
  app.show(summary(saved));
  const row = app.row("d1");
  app.fn("setResult", row, solvedResult(saved, 40));
  await settle();
  applyExpr(row.drawing, "S1", { label: "123" });
  await settle();
  await row.drawing.feed("CIRCLE");
  await row.drawing.feed("50,0");
  await row.drawing.feed("5");
  await settle();
  const ops = app.calls.filter((c) => c.cmd === "doc_apply").map((c) => c.args.op.spec);
  assert.equal(ops.length, 2);
  assert.equal(ops[1].shapes.length, 2);
  assert.equal(ops[1].shapes[0].label_expr, "123", "다음 작도 op 에도 저장한 식이 그대로다");
});

test("결함5: 식 적용은 화면의 마지막 풀이 좌표(40)를 저장하고, 저장 좌표(30)로 되돌리지 않는다", async () => {
  const saved = { shapes: [{ id: "S1", type: "line", p1: [0, 0], p2: [30, 0] }], constraints: [{ id: "K1", kind: "horizontal", of: ["S1"] }] };
  const app = boot({ rpc: { doc_apply: (a) => staleUpdate(a.op.spec) } });
  app.show(summary(saved));
  const row = app.row("d1");
  app.fn("setResult", row, solvedResult(saved, 40));
  await settle();
  applyExpr(row.drawing, "S1", { label: "x" });
  await settle();
  const op = app.calls.filter((c) => c.cmd === "doc_apply").at(-1).args.op.spec;
  assert.deepEqual(op.shapes[0].p2, [40, 0]);
  assert.equal(op.shapes[0].label_expr, "x");
  assert.deepEqual(op.constraints, saved.constraints, "구속은 그대로");
});

test("결함1·5: 충돌한 풀이의 좌표는 저장하지 않는다(저장 좌표 그대로)", async () => {
  const saved = { shapes: [{ id: "S1", type: "line", p1: [0, 0], p2: [30, 0] }], constraints: [{ id: "K1", kind: "horizontal", of: ["S1"] }] };
  const app = boot({ rpc: { doc_apply: (a) => staleUpdate(a.op.spec) } });
  app.show(summary(saved));
  const row = app.row("d1");
  const failed = solvedResult(saved, 40);
  failed.drawing.solve.status = "conflict";
  app.fn("setResult", row, failed);
  await settle();
  applyExpr(row.drawing, "S1", { label: "x" });
  await settle();
  assert.deepEqual(app.calls.filter((c) => c.cmd === "doc_apply").at(-1).args.op.spec.shapes[0].p2, [30, 0]);
});

test("결함2: 끌기를 놓은 뒤 늦게 온 풀이 응답이 그 사이의 되돌리기를 덮지 않는다(op 가 가지 않는다)", async () => {
  const spec = lineSpec({ constraints: [{ id: "K1", kind: "fix", of: ["S1.p1"], at: [0, 0] }] });
  let release;
  const gate = new Promise((r) => { release = r; });
  const app = boot({
    rpc: {
      doc_apply: (a) => update(a.op.spec),
      doc_kind: async (a) => {
        await gate;
        const shapes = JSON.parse(JSON.stringify(a.args.spec.shapes));
        shapes[0].p2 = a.args.target;
        return { status: "under", dof: 2, involved: [], exports: [], issues: [], constrained: true, shapes, driving: {} };
      },
    },
  });
  app.show(summary(spec));
  const ui = app.row("d1").drawing;
  const start = screenOf(ui)([30, 5]);
  const ev = (x, y) => ({ button: 0, pointerId: 1, clientX: x, clientY: y, target: { closest: () => null }, preventDefault() {} });
  ui.surface.onpointerdown(ev(...start));
  ui.surface.onpointermove(ev(start[0] + 10, start[1]));
  ui.surface.onpointerup(); // 풀이 응답이 아직 안 왔다
  const undone = lineSpec(); // 그 사이 되돌리기: 구속이 없는 본문으로 돌아감
  app.fn("patch", update(undone));
  release();
  await settle();
  await settle();
  assert.equal(app.calls.filter((c) => c.cmd === "doc_apply").length, 0, "되돌린 뒤 낡은 끌기가 저장되면 안 된다");
  same(ui.state.spec, undone, "정본은 되돌린 본문 그대로");
});

test("결함8: F9(격자 스냅)를 켜면 작도 점이 격자(기본 5 mm)에 붙는다", async () => {
  const app = boot({ rpc: { doc_apply: (a) => update(a.op.spec) } });
  app.show(summary({ shapes: [] }));
  const ui = app.row("d1").drawing;
  ui.box.onkeydown({ key: "F9", target: ui.surface, isComposing: false, keyCode: 120, preventDefault() {}, stopPropagation() {} });
  await ui.feed("CIRCLE");
  const ev = (x, y) => ({ button: 0, pointerId: 1, clientX: x, clientY: y, target: { closest: () => null }, preventDefault() {} });
  ui.surface.onpointerdown(ev(23.3, 40.7)); // 도면 좌표 (13.3, 29.3)
  await settle();
  ui.surface.onpointerdown(ev(38.5, 40.7));
  await settle();
  const op = app.calls.filter((c) => c.cmd === "doc_apply").at(-1).args.op.spec;
  assert.deepEqual(op.shapes[0].c, [15, 30], "격자점 (15, 30)");
});
