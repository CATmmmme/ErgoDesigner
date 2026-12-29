// LM 계산기 1차 검토 결함의 회귀 시험(R0762): 저장하는 요약·비교 줄·주의·넣은 값 그대로·긴 단계 나눔·자유 배치 인쇄. 값은 모두 지어낸 것이다.
// 화면 동작(문서 바뀜·되돌리기·끝내기·충돌)은 lmcalc_doc_screen.mjs 가 본다.
const test = require("node:test");
const assert = require("node:assert/strict");
const path = require("node:path");
const { Element } = require("./common/fake_dom.cjs");

globalThis.padKinds = require("../web/kinds.js");
const F = require("../web/lmcalc/files.js");
const D = require("../web/regions/lmcalc.js");

const document = { createElement(tag) { return new Element(tag, this); }, createDocumentFragment() { return new Element("#frag", this); } };
const flat = (n) => (n.textContent || "") + (n.children || []).map(flat).join(" ");
const findAll = (n, pred, out = []) => { if (pred(n)) out.push(n); for (const c of n.children || []) findAll(c, pred, out); return out; };
const tick = () => new Promise(setImmediate);
const clock = () => {
  let next = 1;
  const jobs = new Map();
  return { setTimeout: (fn) => { jobs.set(next, fn); return next++; }, clearTimeout: (id) => jobs.delete(id), fire: async () => { const run = [...jobs.values()]; jobs.clear(); run.forEach((f) => f()); await tick(); } };
};
const writer = () => {
  const calls = [];
  return { calls, write: (args) => { calls.push(structuredClone(args)); return Promise.resolve({ id: args.id ?? "lm-1", rev: `r${calls.length}` }); } };
};

const INPUT = {
  layout: { rails: 2, blocks_per_rail: 2 },
  posture: { kind: "horizontal" },
  masses: [{ name: "표본 판", mass_kg: 1.23456, x_mm: 12.345, y_mm: -0.04, z_mm: -0, carried: "both" }],
};
const RESULT = {
  errors: [],
  warnings: ["표본 주의 하나", "표본 주의 둘"],
  static_safety: { fS_min: 5, auto_fS_min: 5, source: "auto", auto_selected: true },
  focus: { series: "AAA", model: "AAA 15", verdict: { ok: true, text: "합격", reasons: [], fS: 9, fS_min: 5, life_h: 100, checks: [] } },
  rail: { length_mm: 940.25, required_mm: 900, max_length_mm: 3000, kind_text: "특수 길이", short: false },
  order: { text: "AAA15 2 +940.25L", complete: false, pending: [], confirm: [] },
  report: {
    summary: { conditions: [{ label: "배치", value: "표본" }, { label: "자세", value: "수평" }, { label: "표본 판", value: "x" }, { label: "구동 위치", value: "지정 안 함" }, { label: "수명 기준", value: "99 h 이상" }] },
    load_table: [{ block: "P1", phase_label: "등속", PE_radial_N: 1, PE_reverse_radial_N: 0 }],
    premises: ["전제 하나"],
    steps: [{ name: "합", symbol: "ΣM", formula: "Σx", substituted: Array.from({ length: 700 }, (_, i) => `${i}*12.5`).join(" + "), result: "1", matches: true }],
  },
};
const spec = () => D.buildSpec({ title: "t", calcId: "lm-1", input: INPUT, result: RESULT }).spec;
const sheet = () => D.print(document, { id: "l1", spec: spec() });

test("regression 4: 답을 못 받은 입력의 저장은 요약을 비운다(앞 입력의 요약을 쓰지 않는다)", async () => {
  const w = writer();
  const record = { id: "lm-1", rev: "a", name: "n", data: { summary: { model: "옛", verdict: "합격", order: "X", complete: true } } };
  const e = F.createEntry({ write: w.write, blankInput: {}, record, input: { fW: 1 }, timers: clock() });
  e.edit({ input: { fW: 2 } });
  await e.flush();
  assert.deepEqual(w.calls[0].data.summary, F.summaryOf(null));
  e.result({ fW: 2 }, { model: "새", verdict: "합격", order: "Y", complete: true });
  await e.flush();
  assert.equal(w.calls[1].data.summary.model, "새", "답이 오면 요약을 채워 다시 쓴다");
});

test("regression 4: 열었을 때 셈한 답이 파일의 요약과 다르면 요약만 고쳐 쓴다. 같으면 안 쓴다", async () => {
  const w = writer();
  const record = { id: "lm-1", rev: "a", name: "n", data: { summary: { model: "옛", verdict: "합격", order: "X", complete: true } } };
  const same = F.createEntry({ write: w.write, blankInput: {}, record, input: { fW: 1 }, timers: clock() });
  same.result({ fW: 1 }, { model: "옛", verdict: "합격", order: "X", complete: true });
  await same.flush();
  assert.equal(w.calls.length, 0);
  const e = F.createEntry({ write: w.write, blankInput: {}, record, input: { fW: 1 }, timers: clock() });
  e.result({ fW: 1 }, { model: "새", verdict: "불합격", order: "Y", complete: false });
  await e.flush();
  assert.deepEqual([w.calls[0].data.summary.model, w.calls[0].data.input], ["새", { fW: 1 }]);
  const fresh = F.createEntry({ write: w.write, blankInput: {}, input: { fW: 1 }, timers: clock() });
  fresh.result({ fW: 1 }, { model: "새", verdict: "", order: "", complete: false });
  await fresh.flush();
  assert.equal(w.calls.length, 1, "손대지 않은 새 계산은 답이 와도 파일을 만들지 않는다");
});

test("regression 5: 비교 줄에 판정·까닭·수명 기준", () => {
  const bad = { ...RESULT, focus: { ...RESULT.focus, verdict: { ...RESULT.focus.verdict, ok: false, reasons: ["수명 모자람"] } } };
  const rows = Object.fromEntries(F.resultRows(RESULT, bad).map((r) => [r.label, [r.a, r.b]]));
  assert.deepEqual(rows["판정"], ["합격", "불합격"]);
  assert.deepEqual(rows["까닭"], ["–", "수명 모자람"]);
  assert.deepEqual(rows["수명 기준"], ["99 h 이상", "99 h 이상"]);
});

test("regression 6: 요약에 완성 여부", () => {
  assert.equal(F.summaryOf(RESULT).complete, false);
  assert.equal(F.summaryOf({ ...RESULT, order: { text: "x", complete: true } }).complete, true);
  assert.equal(F.summaryOf(RESULT).order, "AAA15 2 +940.25L", "글에는 표시를 붙이지 않는다");
});

test("regression 8: 창구 warnings 를 영역에 담아 카드(주의 N)와 계산서(전제 앞)에 보인다. 비운 구동 위치는 '비움'", () => {
  assert.deepEqual(spec().summary.warnings, RESULT.warnings);
  const row = { view: { id: "l1", spec: spec() }, out: new Element("output", document), body: document.createElement("div") };
  D.def.draw(row);
  const card = flat(row.body);
  assert.ok(card.includes("주의 2") && card.includes("표본 주의 둘"), card);
  const text = sheet().map(flat).join(" ");
  assert.ok(text.indexOf("표본 주의 하나") > 0 && text.indexOf("표본 주의 하나") < text.indexOf("이 계산이 전제하는 것"));
  assert.ok(text.includes("비움(가운데·레일 바닥)"));
});

test("regression 9: 넣은 값은 그대로(반올림·-0 없음), 레일 길이는 주문 형번과 같은 값", () => {
  const { items } = D.conditionParts(spec());
  assert.deepEqual(items[0].slice(0, 5), ["표본 판", "1.23456 kg", "12.345", "-0.04", "0"]);
  const row = { view: { id: "l1", spec: spec() }, out: new Element("output", document), body: document.createElement("div") };
  D.def.draw(row);
  assert.ok(flat(row.body).includes("940.25 mm"));
  assert.ok(sheet().map(flat).join(" ").includes("940.25 mm (특수 길이)"));
});

test("regression 11: 한 쪽을 넘는 계산 단계는 덩어리 여럿으로 — 글은 빠지지 않는다", () => {
  const parts = sheet();
  const steps = parts.flatMap((p) => findAll(p, (n) => n.className === "lmsheet-step"));
  assert.ok(steps.length > 3, String(steps.length));
  assert.ok(steps.every((s) => flat(s).length < 2000), "덩어리 하나가 한 쪽보다 작다");
  const joined = steps.map(flat).join(" ").replace(/\s+/g, "");
  for (const i of [0, 350, 699]) assert.ok(joined.includes(`${i}×12.5`), String(i));
});

test("regression 11: 자유 배치 구역의 계산서는 자리에 욱여넣지 않고 구역 뒤에 덩어리대로 흐른다", async () => {
  const url = (f) => `file:///${path.join(__dirname, "..", "web", f).replaceAll("\\", "/")}`;
  const toc = await import(url("toc.js"));
  const print = await import(url("print.js"));
  class Dom {
    constructor(tag) { Object.assign(this, { tag, children: [], attrs: {}, className: "", own: "", style: {} }); }
    append(...xs) { for (const x of xs) { const list = x.tag === "#frag" ? [...x.children] : [x]; for (const y of list) { if (y.parent) y.parent.children.splice(y.parent.children.indexOf(y), 1); y.parent = this; this.children.push(y); } } }
    setAttribute(k, v) { this.attrs[k] = v; }
    getAttribute(k) { return this.attrs[k] ?? null; }
    set textContent(v) { this.own = v; for (const c of this.children) c.parent = null; this.children = []; }
    get textContent() { return this.own; }
    all(cls, out = []) { for (const c of this.children) { if (c.className.split(" ").includes(cls)) out.push(c); c.all(cls, out); } return out; }
  }
  const dom = { createElement: (t) => new Dom(t), createDocumentFragment: () => new Dom("#frag") };
  const a = toc.bodyHeightPx(297);
  const row = (id, height, cont = false, brk = false) => {
    const e = new Dom("div");
    Object.assign(e, { className: cont ? "pcont lmcalc" : "pregion", height, printCont: cont, printBreak: brk });
    e.setAttribute("data-region", id);
    return e;
  };
  const canvas = (id, y) => ({ id, kind: "text", section: "c", tags: [], canvas: { x: 0, y, w: 80, h: 10 } });
  const regions = [canvas("앞", 0), { ...canvas("lm", 20), kind: "lmcalc" }, canvas("뒤", 40)];
  const root = new Dom("main");
  root.append(row("앞", a * 0.1), row("lm", a * 0.5, false, true), row("lm", a * 0.6, true), row("lm", a * 0.6, true), row("뒤", a * 0.1));
  const out = print.paginateDoc({ title: "t", page: { height_mm: 297 }, sections: [{ id: "c", kind: "canvas" }], regions }, root, { document: dom, measure: (r) => r.height });
  const pages = root.all("ppage").map((p) => p.all("pbody")[0].children.map((r) => r.attrs["data-region"]));
  assert.deepEqual(pages, [["앞", "뒤"], ["lm"], ["lm"], ["lm"]]);
  assert.equal(out.pages, 4);
});

test('3 계산기의 되돌리기: 같은 칸에 잇달아 친 것은 한 단계, 100단계까지, 도구 id 는 한 곳', () => {
  const G = require('../web/lmcalc/logic.js');
  const state = { a: '', n: 0 };
  const h = G.createHistory(state);
  for (const v of ['6', '60', '600']) { state.a = v; h.record(state, 'a'); }
  assert.equal(h.step(state, true), true);
  assert.equal(state.a, '');
  assert.equal(h.step(state, true), false);
  assert.equal(h.step(state, false), true);
  assert.equal(state.a, '600');
  h.end();
  for (const v of ['60', '600']) { state.a = v; h.record(state, 'a'); } // 치다가 제자리: 단계 없음
  h.step(state, true);
  assert.equal(state.a, '');
  h.step(state, false);
  for (let i = 1; i <= 105; i += 1) { state.n = i; h.record(state); }
  let steps = 0;
  while (h.step(state, true)) steps += 1;
  assert.deepEqual([steps, state.n], [100, 5]);
  assert.equal(G.isTool('lm_calc'), true);
  assert.equal(G.isTool('bolt'), false);
});

test('계산 실패 답과 입력 오류 답은 넣지 않는 까닭이 다르다', () => {
  const input = {};
  assert.match(D.buildSpec({ input, result: { ok: false, errors: [{ field: 'motion.stroke_mm', message: '숫자여야 합니다' }] } }).error, /입력 오류/);
  assert.match(D.buildSpec({ input, result: { ok: false, error: { code: 'pack_fuel_limit', message: '연료 상한을 넘었습니다' }, tool: 'lm_calc' } }).error, /연료 상한/);
});
