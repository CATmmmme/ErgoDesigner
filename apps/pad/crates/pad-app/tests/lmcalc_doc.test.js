// LM 가이드 계산 요약 영역(web/regions/lmcalc.js)·입력 되돌림(web/lmcalc/from_input.js)·덩어리 여럿 인쇄의 쪽 나눔(web/print.js) 시험(R0762).
// 실행: node --test crates/pad-app/tests/lmcalc_doc.test.js  — 값은 모두 지어낸 것이다(카탈로그 값 아님). 실제 엔진 답과 화면·PDF 는 lmcalc_doc_screen.mjs 가 본다.
const test = require("node:test");
const assert = require("node:assert/strict");
const path = require("node:path");
const { Element } = require("./common/fake_dom.cjs");

globalThis.padKinds = require("../web/kinds.js");
const G = require("../web/lmcalc/logic.js");
const fromInput = require("../web/lmcalc/from_input.js");
const D = require("../web/regions/lmcalc.js");

const document = { createElement(tag) { return new Element(tag, this); }, createDocumentFragment() { return new Element("#frag", this); } };
const flat = (n) => (n.textContent || "") + (n.children || []).map(flat).join(" ");
const findAll = (n, pred, out = []) => { if (pred(n)) out.push(n); for (const c of n.children || []) findAll(c, pred, out); return out; };

const INPUT = {
  layout: { rails: 2, blocks_per_rail: 2, rail_span_mm: 300, block_span_mm: 200 },
  posture: { kind: "horizontal" },
  motion: { stroke_mm: 600, speed_m_s: 1, accel_time_s: 0.2 },
  usage: { cycles_per_day: 40 },
  masses: [{ name: "표본 판", mass_kg: 25, x_mm: 0, y_mm: 0, z_mm: 60, carried: "both" }, { name: "표본 덩이", size_mm: [100, 80, 40], density_kg_m3: 2700, x_mm: 60, y_mm: 40, z_mm: 150, carried: "go" }],
  forces: [{ name: "누름", fx_N: 80, fy_N: 30, fz_N: -100, x_mm: 10, y_mm: -20, z_mm: 90, phase: "steady", carried: "go" }],
  drive: { y_mm: 0, z_mm: 20 },
  series_priority: ["AAA"],
  machine: "표본 기계",
  criteria: { fS_min: 2, fS_reason: "표본 사유", life_h: 20000 },
  fW: 1.5,
  rail: { end_margin_mm: 20, tapped: true },
  selected: { model: "AAA 15", series: "AAA", preload: "C1", preload_reason: "표본", accuracy: "H" },
};
const RESULT = {
  ok: true, errors: [], missing: [], warnings: [],
  masses: [{ name: "표본 판", mass_kg: 25, source: "given" }, { name: "표본 덩이", mass_kg: 0.864, source: "computed" }],
  static_safety: { fS_min: 2, auto_fS_min: 5, source: "user_lowered", auto_selected: false, reason: "표본 사유", text: "하한 2", page: "A1-0" },
  candidates: [{ series: "AAA", model: "AAA 15", height_mm: 24, block_width_mm: 34, block_length_mm: 64.4, rail_width_mm: 15, C_N: 10000, C0_N: 20000 }],
  focus: { series: "AAA", model: "AAA 15", source: "selected", verdict: { ok: false, text: "불합격", reasons: ["표본 까닭"], fS: 138.9, fS_min: 2, life_h: 10000, life_over_100k: false, life_note: "", checks: [{ fS_ok: true }] } },
  preload: { recommended: "보통", chosen: "C1", chosen_source: "user", user_reason: "표본", reasons: ["까닭 1"], confirm: [], page: "A1-0" },
  accuracy: { recommended: "H", chosen: "H", chosen_source: "recommended", user_reason: "", reasons: ["까닭 2"], confirm: ["H"], page: "A1-0" },
  rail: { length_mm: 940, required_mm: 904.4, max_length_mm: 3000, kind_text: "표준 길이", short: false, page: "A1-0" },
  order: { text: "AAA15 2 +940L", sets: 2, complete: false, pending: ["정도 H는 추천값 — 확정 필요"], confirm: ["씰 기호 확인"], tokens: [{ slot: "model", page: "A1-1" }] },
  report: {
    summary: { required_life_h: 20000, conditions: [{ label: "배치", value: "표본 배치" }, { label: "자세", value: "수평" }, { label: "표본 판", value: "x" }, { label: "표본 덩이", value: "x" }, { label: "누름", value: "x" }, { label: "구동 위치", value: "x" }, { label: "운전", value: "표본 운전" }] },
    load_table: ["P1", "P2"].flatMap((block) => ["갈 때 가속", "갈 때 등속"].map((phase_label, i) => ({ block, phase_label, PE_radial_N: block === "P2" && i ? 174.2 : 80.875, PE_reverse_radial_N: 0 }))),
    premises: ["전제 하나", "전제 둘"],
    steps: [{ name: "하나", symbol: "α1", formula: "V / t", substituted: "1/0.2", result: "5", page: "A1-0", matches: true }, { name: "둘", symbol: "F_d", formula: "F_d = −ΣFx", substituted: "−0", result: "0", page: "힘의 균형", matches: false }],
  },
};
const PAYLOAD = { title: "  표본 이송축  ", calcId: "lm-1-0", input: INPUT, result: RESULT, packVersion: "PACK v0", savedAt: "2026-12-28 09:00" };
const spec = () => D.buildSpec(PAYLOAD).spec;

test("golden: buildSpec 은 영역 키 여덟 개를 만들고 값은 창구 답 그대로다", () => {
  const s = spec();
  assert.deepEqual(Object.keys(s), ["v", "title", "calc_id", "input", "summary", "report", "pack_version", "saved_at"]);
  assert.equal(s.title, "표본 이송축");
  assert.deepEqual(s.input, INPUT);
  assert.deepEqual(s.report, RESULT.report);
  assert.equal(s.summary.model, "AAA 15");
  assert.deepEqual([s.summary.fs.value, s.summary.fs.min, s.summary.fs.ok, s.summary.fs.source], [138.9, 2, true, "user_lowered"]);
  assert.deepEqual([s.summary.life.h, s.summary.life.required_h, s.summary.life.ok], [10000, 20000, false]);
  assert.deepEqual([s.summary.preload.grade, s.summary.preload.confirmed, s.summary.accuracy.grade, s.summary.accuracy.confirmed], ["C1", true, "H", false]);
  assert.deepEqual([s.summary.spec.C_N, s.summary.spec.page], [10000, "A1-1"]);
  assert.equal(s.summary.order.complete, false);
});

test("golden: 형번이 없거나 입력 오류가 남으면 넣지 않는다", () => {
  for (const result of [{ ...RESULT, focus: null }, { ...RESULT, report: null }, { ...RESULT, errors: [{ message: "오류" }] }, null]) {
    const made = D.buildSpec({ ...PAYLOAD, result });
    assert.ok(made.error && !made.spec);
  }
});

test("property: toInput(fromInput(입력)) 는 입력과 같다 — 크기+재질·직접 밀도·외력·하루 왕복·사유까지", () => {
  assert.deepEqual(G.toInput(fromInput(INPUT)), INPUT);
  const named = { ...INPUT, masses: [{ size_mm: [1, 2, 3], material: "강", x_mm: 0, carried: "back" }] };
  assert.deepEqual(G.toInput(fromInput(named)), named);
});

test("property: 화면 상태에서 만든 입력도 되돌아온다(빈 칸은 빈 채로)", () => {
  const state = G.newState();
  state.layout.rail_span_mm = "300";
  state.masses.push({ ...G.newMass(), mass_kg: "1,200" });
  state.forces.push(G.newForce());
  state.usage.count = "600";
  state.drive.z_mm = "20";
  const input = G.toInput(state);
  assert.deepEqual(G.toInput(fromInput(input)), input);
  assert.deepEqual(G.toInput(fromInput(undefined)), G.toInput(G.newState()));
});

test("golden: 카드는 형번·판정·낮춘 사유·확정 전·미완성·남은 일을 보이고, 눌러 계산기를 연다", () => {
  const opened = [];
  D.connect({ open: (id) => opened.push(id) });
  const row = { view: { id: "l1", kind: "lmcalc", spec: spec() }, out: new Element("output", document), body: document.createElement("div") };
  D.def.draw(row);
  const text = flat(row.body);
  for (const want of ["AAA 15", "불합격", "표본 까닭", "5에서 낮춤, 사유: 표본 사유", "20,000시간 이상 · 불합격", "확정", "추천값 · 확정 전", "삼익THK에 확인", "AAA15 2 +940L", "미완성", "정도 H는 추천값", "확인: 씰 기호 확인", "팩 PACK v0"]) assert.ok(text.includes(want), want);
  assert.equal(row.mode, "keep");
  const box = findAll(row.body, (n) => n.className === "lmdoc-box")[0];
  box.fire("click");
  findAll(row.body, (n) => n.className === "lmdoc-open")[0].fire("click", { stopPropagation() {} });
  assert.deepEqual(opened, ["l1", "l1"]);
  const auto = spec();
  auto.summary.fs = { value: 9, min: 5, auto: true, auto_min: 5, source: "auto" };
  row.view.spec = auto;
  D.def.update(row);
  assert.ok(flat(row.body).includes("자동으로 5 선택"));
  D.connect(null);
});

test("regression: 손으로 고친 파일(요약 없음·모양 어긋남)도 그리기·인쇄가 던지지 않는다", () => {
  for (const bad of [{}, { summary: "x", report: 1, input: [] }, { summary: { model: "m", order: 3, reasons: "x" }, report: { load_table: [null, 1], steps: "x" } }]) {
    const row = { view: { id: "l1", kind: "lmcalc", spec: bad }, out: new Element("output", document), body: document.createElement("div") };
    D.def.draw(row);
    assert.ok(D.print(document, { id: "l1", spec: bad }).length >= 1);
  }
});

test("golden: 계산서 덩어리 — 첫 덩어리만 .pregion, 새 쪽 셋(요약·하중 표·계산 과정), 단계·전제는 하나씩", () => {
  const parts = D.print(document, { id: "l1", spec: spec() });
  assert.equal(parts[0].className, "pregion lmcalc");
  assert.ok(parts.slice(1).every((p) => p.className === "pcont lmcalc"));
  assert.equal(parts.filter((p) => p.printBreak).length, 3);
  const text = parts.map(flat).join(" ");
  for (const want of ["LM 가이드 선정 계산서", "THK AAA 15 · 레일 2개, 블록 4개 · 수평", "AAA15 2 +940L (미완성)", "남은 일: 정도 H는", "주문 전 확인: 씰 기호 확인", "5에서 낮춤", "추천(보통)과 다름, 사유: 표본", "추천값 · 확정 전", "H: 삼익THK에 확인", "(A1-1)", "174.2", "P1·P4는", "전제 둘", "F_d = −ΣFx = −0", "검산값과 다름", "515-1K"]) assert.ok(text.includes(want), want);
  assert.equal(findAll(parts.at(-1), (n) => n.className === "lmsheet-step").length, 1);
  assert.ok(!text.includes("역레이디얼 등가하중"), "들어 올리는 하중이 없으면 그 표는 없다");
  // 놓인 것 줄은 조건 글 표에서 빼고 표로 — 개수가 안 맞으면 전부 글 표
  const { kv, items } = D.conditionParts(spec());
  assert.deepEqual(kv.map((r) => r[0]), ["배치", "자세", "운전"]);
  assert.deepEqual(items.map((r) => r[0]), ["표본 판", "표본 덩이 (100×80×40 mm, 밀도 2700 kg/m³)", "누름", "구동 위치"]);
  assert.equal(items[1][1], "0.864 kg", "크기로 넣은 질량은 엔진이 셈한 무게");
  const odd = spec();
  odd.input.masses.pop();
  assert.equal(D.conditionParts(odd).items.length, 0);
  assert.equal(D.conditionParts(odd).kv.length, 7);
});

test("golden: 계산서의 식·어림수 — × ÷ 위 첨자, 결과는 6자리·자리표, 대입 숫자는 그대로, 자료는 안 바뀐다", () => {
  const s = spec();
  s.report.steps = [
    { name: "수명", symbol: "L10", formula: "(C/Pm)^3*50", substituted: "(14200/111.1912329)^3*50", result: "104141397.2744 km", page: "A1-0" },
    { name: "평균", symbol: "Pm", formula: "(Σ Pn^3·Ln / ΣLn)^(1/3)", substituted: "x", result: "111.1912329 N", page: "A1-0" },
    { name: "시간", symbol: "Lh", formula: "a*10^6", substituted: "1234567*10^6", result: "42,856,542 h (10만 시간 넘음)", page: "A1-0" },
    { name: "계수", symbol: "α", formula: "1/1.5", substituted: "1/1.5", result: "0.6666666667", page: "A1-0" },
  ];
  const before = JSON.stringify(s);
  const parts = D.print(document, { id: "l1", spec: s });
  const all = (cls) => parts.flatMap((p) => findAll(p, (n) => n.className === cls));
  assert.deepEqual(all("lmsheet-result").map((n) => n.textContent), ["104,141,397 km", "111.191 N", "42,856,542 h (10만 시간 넘음)", "0.666667"]);
  const exprs = all("lmsheet-expr").map((n) => n.children.map((c) => (c.tagName ?? c.tag).toLowerCase() === "sup" ? `^{${c.textContent}}` : c.textContent).join(""));
  assert.equal(exprs[0], "L10 = (C÷Pm)^{3}×50 = (14200÷111.1912329)^{3}×50");
  assert.equal(exprs[1], "Pm = (Σ Pn^{3}·Ln ÷ ΣLn)^{1/3} = x");
  assert.equal(exprs[2], "Lh = a×10^{6} = 1234567×10^{6}");
  assert.equal(JSON.stringify(s), before);
});

test("golden: 하중 표의 '평균' 열 — 방향이 같은 mean_N, 가장 큰 평균은 굵게, block_means 가 없는 옛 자료는 열이 없다", () => {
  const s = spec();
  const loads = (p) => findAll(p, (n) => (n.className || "").split(" ").includes("lmsheet-loads"));
  const rowsOf = (t) => findAll(t, (n) => (n.tagName ?? n.tag).toLowerCase() === "tr").map((tr) => tr.children.map((c) => c.textContent));
  const tables = () => D.print(document, { id: "l1", spec: s }).flatMap(loads);
  assert.deepEqual(rowsOf(tables()[0])[0], ["블록", "갈 때 가속", "갈 때 등속"]);
  s.report.block_means = [{ block: "P1", direction: "radial", mean_N: 97.207, max_N: 154.6 }, { block: "P2", direction: "radial", mean_N: 111.19, max_N: 174.2 }, { block: "P1", direction: "transverse", mean_N: 999, max_N: 999 }];
  const [t] = tables();
  assert.deepEqual(rowsOf(t).map((r) => r.at(-1)), ["평균", "97.2", "111.2"]);
  assert.deepEqual(findAll(t, (n) => n.className === "lmsheet-peak").map((n) => n.textContent), ["174.2", "111.2"]);
});

// ---- 쪽 나눔(print.js) ----
class Dom {
  constructor(tag) { Object.assign(this, { tag, children: [], attrs: {}, className: "", own: "", style: {} }); }
  append(...xs) { for (const x of xs) this.children.push(...(x.tag === "#frag" ? x.children : [x])); }
  setAttribute(k, v) { this.attrs[k] = v; }
  getAttribute(k) { return this.attrs[k] ?? null; }
  set textContent(v) { this.own = v; this.children = []; }
  get textContent() { return this.own + this.children.map((c) => c.textContent).join(""); }
  all(cls, out = []) { for (const c of this.children) { if (c.className.split(" ").includes(cls)) out.push(c); c.all(cls, out); } return out; }
}
const dom = { createElement: (t) => new Dom(t), createDocumentFragment: () => new Dom("#frag") };

test("golden: 덩어리 여럿은 쪽을 넘겨 늘어나고, 다른 영역의 쪽·순서·목차 번호는 그대로다", async () => {
  const url = (f) => `file:///${path.join(__dirname, "..", "web", f).replaceAll("\\", "/")}`;
  const toc = await import(url("toc.js"));
  const print = await import(url("print.js"));
  const a = toc.bodyHeightPx(297);
  const row = (id, height, cont = false, brk = false) => {
    const e = new Dom("div");
    Object.assign(e, { className: cont ? "pcont lmcalc" : "pregion", height, printCont: cont, printBreak: brk });
    e.setAttribute("data-region", id);
    return e;
  };
  const region = (id, tags = []) => ({ id, kind: "text", section: "s", tags, body: { type: "doc", content: [{ type: "heading", attrs: { level: 1 }, content: [{ type: "text", text: id }] }] } });
  const regions = [region("목차", ["목차"]), region("앞"), { id: "lm", kind: "lmcalc", section: "s", tags: [] }, region("뒤")];
  const root = new Dom("main");
  // lm: 요약(새 쪽) · 조건 / 하중(새 쪽) / 단계 셋(새 쪽, 둘째부터 넘침)
  const lm = [row("lm", a * 0.5, false, true), row("lm", a * 0.3, true), row("lm", a * 0.4, true, true), row("lm", a * 0.5, true, true), row("lm", a * 0.4, true), row("lm", a * 0.3, true)];
  root.append(row("목차", a * 0.1), row("앞", a * 0.1), ...lm, row("뒤", a * 0.2));
  const out = print.paginateDoc({ title: "t", page: { height_mm: 297 }, regions }, root, { document: dom, measure: (r) => r.height });
  assert.equal(out.pages, 5);
  const pages = root.all("ppage").map((p) => p.all("pbody")[0].children.map((r) => `${r.attrs["data-region"]}:${r.height / a}`));
  assert.deepEqual(pages, [["목차:0.1", "앞:0.1"], ["lm:0.5", "lm:0.3"], ["lm:0.4"], ["lm:0.5", "lm:0.4"], ["lm:0.3", "뒤:0.2"]]);
  assert.deepEqual(out.start, [1, 1, 2, 5]);
  assert.deepEqual(root.all("toc-row").map((r) => r.children.map((c) => c.textContent)), [["앞", "1"], ["뒤", "5"]]);
});

test("golden: 문서 맨 앞의 계산서는 빈 첫 쪽을 만들지 않고, 연속 보기·자유 배치 구역에서도 덩어리가 사라지지 않는다", async () => {
  const url = (f) => `file:///${path.join(__dirname, "..", "web", f).replaceAll("\\", "/")}`;
  const print = await import(url("print.js"));
  const make = () => {
    const root = new Dom("main");
    const parts = [0, 1, 2].map((i) => Object.assign(new Dom("div"), { className: i ? "pcont" : "pregion", printCont: i > 0, printBreak: i === 0, height: 10, id: i }));
    root.append(...parts);
    return { root, parts };
  };
  const summary = { title: "t", page: { height_mm: 297 }, regions: [{ id: "lm", kind: "lmcalc", section: "s", tags: [] }] };
  let { root } = make();
  assert.equal(print.paginateDoc(summary, root, { document: dom, measure: (r) => r.height }).pages, 1);
  ({ root } = make());
  print.paginateDoc({ ...summary, header_footer: JSON.stringify({ continuous: true }) }, root, { document: dom, measure: (r) => r.height });
  assert.equal(root.children.length, 3);
  const free = make();
  print.paginateDoc({ ...summary, sections: [{ id: "s", kind: "canvas" }] }, free.root, { document: dom, measure: (r) => r.height * 4 });
  assert.deepEqual(free.root.all("pbody").flatMap((b) => b.children.map((r) => r.id)), [0, 1, 2], "자유 배치 구역에서도 덩어리가 사라지지 않고 흐름으로 남는다");
});
