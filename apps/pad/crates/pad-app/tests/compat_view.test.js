// 셀렉터 영역 호환 형번 절·후보 목록 화면 시험(R0741): 재계산은 호환 절을 싣지 않고(접힌 동안 DOM 없음) 펼칠 때만 selector_compat 로 받는다(결함 찾기 7), 인쇄는 Rust 가 실은 절·후보 목록을 전부 펼침(8),
// '후보 목록' 단추 → selector_partial → drawCandidateList(가정 줄·계열 줄·한글 입력 이름 — 10), 낡음 글.
// boot(DOM·IPC·가짜 타이머)는 utilgraph.test.js 와 같이 web_app.test.js 의 것을 쓴다. 형번·숫자는 지어낸 값이다(카탈로그 값 아님). Rust 쪽은 compat.rs·docexport_compat.rs.
// 실행: node --test crates/pad-app/tests/compat_view.test.js
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");

const source = fs.readFileSync(path.join(__dirname, "web_app.test.js"), "utf8");
const a = source.indexOf("const SRC =");
const b = source.indexOf('test("저장 대화상자', a);
assert.ok(a >= 0 && b > a, "web_app.test.js 에서 도구 구간을 못 찾음");
const { boot, summary, update, settle } = new Function("fs", "path", "vm", "__dirname", `${source.slice(a, b)}\nreturn { boot, summary, update, settle };`)(fs, path, vm, __dirname);

const TOOL = { id: "lm", title: "가짜 LM 선정기", maker: "THK", status: "검증 완료", partial: true, compat: true, inputs: [{ key: "load", kind: "number", label: "하중", unit: "N", value: 1000 }, { key: "stroke_mm", kind: "number", label: "스트로크", unit: "mm", value: 100 }, { key: "speed_m_s", kind: "number", label: "속도", unit: "m/s", value: 1 }, { key: "MA_N_mm", kind: "number", label: "모멘트 MA", unit: "N·mm", value: 0 }] };
const PLAIN = { ...TOOL, id: "plain", title: "목록 없는 도구", partial: undefined, compat: undefined };
const ITEM = { key: "fs", name: "정적안전계수", status: "pass", status_label: "통과", unit: "", value_state: "finite", value_text: "3.1", comparison: "ge", allowed_text: "1.5" };
const SENT = { load: 2000 };
const AI = "해석[AI 제안]: 모멘트 이름 짝짓기를 가정했다.";
const COMPAT = {
  v: 1, from: "THK", to: "IKO", count: 2,
  notes: ["호환 = 레일 치수가 같음(허용차 0).", AI],
  items: [
    { maker: "IKO", series: "XX", model: "XX 11", aliases: ["XX 11 S"], compared: [{ id: "rail_width", label: "레일 폭", thk_symbol: "W1", iko_symbol: "W", value: 11 }],
      others: [{ name: "조립 높이", thk: { symbol: "M", value: 9.5 }, iko: { symbols: ["H"], values: { H: 9.5 } }, same: true },
               { name: "블록 폭", thk: { symbol: "W", value: 24 }, iko: { symbols: ["W2"], values: { W2: 25 } }, same: false },
               { name: "블록 길이", thk: { symbol: "L", value: 20 }, iko: { symbols: ["L1", "L4"], values: { L1: 22, L4: null } }, same: null }],
      result: { verdict: "ng", verdict_label: "부적합", verdict_color: "error", headline: "XX 11: 가짜 계산 결과", items: [ITEM] }, error: null },
    { maker: "IKO", series: "XX", model: "XX 12", aliases: [], compared: [], others: [], result: null, error: "가짜 까닭으로 옮기지 못함" },
  ],
};
const result = (inputs = SENT, extra = {}) => ({ text: "적합", selector: { validity: "complete", verdict: "pass", complete: true, verdict_label: "적합", verdict_color: "ok", report: { items: [ITEM], ...extra }, inputs } });
const selRegion = (tool = "lm", text = "2000 N") => ({ section: "s", id: "r1", kind: "selector", selector: { tool_id: tool, inputs: [{ pin: "load", text }], options: {}, selection: null, pins: null, used: [], reason: "" } });

const all = (el, out = []) => (out.push(el), (el.children || []).forEach((c) => all(c, out)), out);
const byClass = (el, cls) => all(el).filter((e) => cls.split(" ").every((c) => String(e.className).split(" ").includes(c)));
const texts = (el, cls) => byClass(el, cls).map((e) => e.textContent);
const inside = (root, node) => all(root).includes(node);

async function open({ tool = TOOL, region = selRegion(tool.id), res = result(), rpc = {} } = {}) {
  const app = boot({ rpc: { selector_tools: () => [tool], ...rpc } });
  await settle();
  app.show(summary("d1", null, [region], { results: { r1: res } }));
  return app;
}

const FOLDED = "다른 제조사 호환 형번 · 해석[AI 제안] 포함 — 펼치면 계산합니다";
const compatRpc = (reply = { input: SENT, compat: COMPAT }) => ({ selector_compat: () => reply });
// 접힌 절을 펼친다(가짜 DOM 의 details: open 을 바꾸고 toggle 듣개를 부른다).
async function expand(app) {
  const row = app.row("r1");
  const [more] = byClass(row.selRes, "sel-compat-more");
  more.open = true;
  more.listeners.toggle();
  await settle();
  return { row, more };
}

test("호환 절: 재계산은 부르지 않고 접힌 동안 DOM 이 없다 — 펼칠 때만 selector_compat 를 부른다", async () => {
  const app = await open({ rpc: compatRpc() });
  const row = app.row("r1");
  const [more] = byClass(row.selRes, "sel-compat-more");
  assert.ok(more, "접힌 절이 있다");
  assert.equal(more.open, false, "간추림이 기본");
  assert.deepEqual(texts(row.selRes, "sel-compat-sum"), [FOLDED]);
  assert.equal(app.cmds("selector_compat").length, 0, "열기·재계산은 호환 절을 부르지 않는다");
  assert.equal(byClass(row.selRes, "sel-compat-item").length + byClass(row.selRes, "n-ai").length, 0, "접힌 동안 절 안 DOM 을 만들지 않는다");
  await expand(app);
  assert.deepEqual(app.cmds("selector_compat").map((c) => c.args), [{ id: "d1", region: "r1" }]);
  assert.equal(row.compat.open, true);
  assert.deepEqual(texts(row.selRes, "sel-compat-sum"), ["호환 IKO 형번 · 2개 (레일 치수 같음) · 해석[AI 제안] 포함"]);
  assert.equal(byClass(row.selRes, "sel-compat-item").length, 2);
  assert.equal(texts(row.selRes, "n-ai")[0], AI, "해석[AI 제안] 글은 펼친 절 안에서 접지 않고 보인다");
  // 접으면 다시 DOM 이 사라지고, 다시 펼쳐도 같은 입력이면 다시 부르지 않는다.
  const [det] = byClass(row.selRes, "sel-compat-more");
  det.open = false;
  det.listeners.toggle();
  assert.equal(byClass(row.selRes, "sel-compat-item").length, 0);
  det.open = true;
  det.listeners.toggle();
  await settle();
  assert.equal(app.cmds("selector_compat").length, 1);
  assert.equal(byClass(row.selRes, "sel-compat-item").length, 2);
});

test("호환 절 안: 같은 치수·그 밖 치수 표시(같음·다름·짝 없음)·판정 칩·계산 못 함 글", async () => {
  const app = await open({ rpc: compatRpc() });
  const { row } = await expand(app);
  const root = row.selRes;
  assert.deepEqual(texts(root, "sel-compat-model"), ["XX 11", "XX 12"]);
  assert.deepEqual(texts(root, "sel-compat-alias"), ["(XX 11 S)"]);
  assert.deepEqual(texts(root, "sel-compat-dims"), ["같은 치수: 레일 폭 W1=W 11 mm"]);
  const marks = byClass(root, "sel-compat-others")[0].children.map((li) => [li.className, li.children.map((c) => c.textContent).join("")]); // 가짜 DOM 의 textContent 는 자기 글만이라 자식 글을 이어 붙인다
  assert.deepEqual(marks, [
    ["o-same", "같음 조립 높이 · THK M 9.5 / IKO H 9.5"],
    ["o-diff", "다름 블록 폭 · THK W 24 / IKO W2 25"],
    ["o-none", "짝 없음 블록 길이 · THK L 20 / IKO L1 22 · L4 —"],
  ]);
  assert.deepEqual(texts(root, "chip c-error"), ["부적합"]);
  assert.deepEqual(texts(root, "sel-compat-headline"), ["XX 11: 가짜 계산 결과"]);
  assert.deepEqual(texts(root, "sel-compat-err"), ["계산 못 함: 가짜 까닭으로 옮기지 못함"]);
  assert.equal(byClass(root, "sel-compat-calc")[0].open, false, "같은 조건 계산 표는 접힌 채");
  assert.ok(texts(root, "sel-name").includes("정적안전계수"), "상대 제조사 결과 항목 표가 든다");
});

test("호환 형번의 주의·해석 메모·[AI 제안]으로 고른 값이 보인다(결함 찾기 2)", async () => {
  const FW = "해석[AI 제안]: 하중계수 fw 는 1.5 구간으로 골랐다(가짜)";
  const withNotes = { ...COMPAT, items: [{ ...COMPAT.items[0], result: { ...COMPAT.items[0].result, cautions: ["가짜 주의: 유닛 둘의 수명이 다릅니다"], notes: [AI, FW, "해석: 가짜 메모"] }}, COMPAT.items[1]] };
  const app = await open({ rpc: compatRpc({ input: SENT, compat: withNotes }) });
  const { row } = await expand(app);
  const [item] = byClass(row.selRes, "sel-compat-item");
  assert.deepEqual(texts(item, "n-caution"), ["가짜 주의: 유닛 둘의 수명이 다릅니다"], "주의는 형번 아래 늘 보인다");
  assert.deepEqual(texts(item, "n-ai"), [FW], "절 전체에 같은 해석 글(AI)은 절 쪽에 한 번만, 형번 쪽에는 고른 값만");
  const [calc] = byClass(item, "sel-compat-calc");
  assert.equal(calc.open, false);
  assert.deepEqual(texts(calc, "n-note"), ["해석: 가짜 메모"], "그 밖의 메모는 계산 표 옆(펼침 안)");
});

test("호환 형번이 없으면 한 줄, 치수가 없어 판정 못 하면 다른 글 — 둘을 가른다(결함 찾기 5)", async () => {
  const none = await open({ rpc: compatRpc({ input: SENT, compat: { v: 1, from: "THK", to: "IKO", count: 0, undecidable: false, notes: [AI], items: [] } }) });
  await expand(none);
  assert.deepEqual(texts(none.row("r1").selRes, "sel-compat-none"), ["호환 IKO 형번 없음 — 레일 폭·높이·취부 구멍이 모두 같은 IKO 형번이 카탈로그에 없습니다"]);
  assert.deepEqual(texts(none.row("r1").selRes, "sel-compat-sum"), ["호환 IKO 형번 없음"]);
  const unk = await open({ rpc: compatRpc({ input: SENT, compat: { v: 1, from: "THK", to: "IKO", count: 0, undecidable: true, notes: [AI], items: [] } }) });
  await expand(unk);
  assert.deepEqual(texts(unk.row("r1").selRes, "sel-compat-none"), ["호환 판정 못 함(치수 없음) — 이 형번은 카탈로그 치수표의 레일 치수 칸이 비어 있어 IKO 형번과 견줄 수 없습니다"]);
  assert.deepEqual(texts(unk.row("r1").selRes, "sel-compat-sum"), ["호환 판정 못 함(치수 없음)"]);
});

test("compat 선언이 없는 도구는 절이 없다", async () => {
  const plain = await open({ tool: PLAIN, region: selRegion("plain") });
  assert.equal(byClass(plain.row("r1").selRes, "sel-compat").length, 0);
});

test("호환 절 실패 글, 펼쳐 둔 채 입력이 바뀌면 낡음 글 뒤 다시 받는다", async () => {
  const NEW = { load: 3000 };
  let fail = true;
  let current = { input: SENT, compat: COMPAT };
  const app = await open({
    rpc: {
      selector_compat: () => (fail ? new Error("셀렉터 계산 시간 초과") : current),
      doc_apply: () => update(["r1"], { changed: ["r1"], results: { r1: result(NEW) } }),
    },
  });
  const { row } = await expand(app);
  assert.deepEqual(texts(row.selRes, "sel-graph-note"), ["호환 형번을 구하지 못했습니다: Error: 셀렉터 계산 시간 초과"]);
  fail = false;
  const [det] = byClass(row.selRes, "sel-compat-more");
  det.open = false;
  det.listeners.toggle();
  det.open = true;
  det.listeners.toggle();
  await settle();
  assert.equal(byClass(row.selRes, "sel-compat-item").length, 2, "오류 뒤 다시 펼치면 다시 받는다");
  // 입력이 바뀌면(재계산) 옛 값은 안 보이고, 잠깐 뒤 새 입력으로 다시 받는다.
  current = { input: NEW, compat: { ...COMPAT, count: 1, items: [COMPAT.items[1]] } };
  const p = row.pins.find((x) => x.pin === "load");
  p.input.value = "3000 N";
  app.typed(p.input);
  app.fire();
  await settle();
  assert.equal(byClass(row.selRes, "sel-compat-item").length, 0, "낡은 값은 보이지 않는다");
  assert.deepEqual(texts(row.selRes, "sel-graph-note"), ["입력이 바뀜 — 호환 형번을 다시 계산합니다…"]);
  app.fire(); // 입력이 멎은 뒤의 다시 받기 타이머
  await settle();
  assert.equal(app.cmds("selector_compat").length >= 3, true);
});

function fakeDoc() {
  class N {
    constructor(tag) { this.tag = tag; this.children = []; this.className = ""; this.own = ""; this.attrs = {}; this.style = {}; this.listeners = {}; this.dataset = {}; }
    append(...xs) { this.children.push(...xs.map((x) => (typeof x === "string" ? Object.assign(new N("#text"), { own: x }) : x))); }
    setAttribute(k, v) { this.attrs[k] = String(v); }
    addEventListener(t, f) { this.listeners[t] = f; }
    set textContent(v) { this.own = String(v); this.children = []; }
    get textContent() { return this.own + this.children.map((c) => c.textContent).join(""); }
  }
  return { N, doc: { createElement: (t) => new N(t), createElementNS: (ns, t) => new N(t) } };
}

const CAND_LIST = {
  partial: { given: ["load"], missing: { load: [], life: ["stroke_mm", "speed_m_s"] }, assumed: [{ key: "MA_N_mm", value: 0 }, { key: "vibration_or_impact", value: false }], series: "XX", sort: "margin_asc" },
  rows: [
    { model: "AA 10", verdict: "partial", verdict_label: "일부만 판정", verdict_color: "warn", margin: 1.25, missing: ["stroke_mm", "MA_N_mm"], error: null },
    { model: "AA 30", verdict: "ng", verdict_label: "부적합", verdict_color: "error", margin: 0.4, missing: [], error: null },
  ],
};

test("인쇄(drawResult 기본): Rust 가 실은 절과 후보 목록이 전부 펼쳐 찍히고 입력 이름은 한글이다", () => {
  const view = require("../web/selectorview.js");
  const { N, doc } = fakeDoc();
  const printed = result(SENT, { compat: COMPAT, cand_list: CAND_LIST });
  const parts = view.drawResult(doc, printed, { labels: view.labelsOf(TOOL) });
  const root = new N("div");
  root.append(...parts);
  assert.equal(byClass(root, "sel-compat-more")[0].open, true);
  assert.equal(byClass(root, "sel-compat-calc")[0].open, true);
  assert.deepEqual(texts(root, "n-ai"), [AI]);
  assert.deepEqual(texts(root, "sel-cand-title"), ["후보 목록 · 2개"]);
  assert.deepEqual(texts(root, "sel-cand-model"), ["AA 10", "AA 30"]);
  assert.deepEqual(texts(root, "sel-cand-assumed"), ["가정: 모멘트 MA 0 · vibration_or_impact 끔 — 안 넣은 칸을 이 값으로 채워 계산했고, 그 값에 기대는 판정은 '일부만 판정' 입니다"]);
  assert.match(texts(root, "sel-cand-head")[0], /계열 XX 만/);
  assert.deepEqual(texts(root, "sel-cand-why"), ["판정 못 함: 스트로크, 모멘트 MA"]);
  assert.doesNotMatch(texts(root, "sel-cand-head")[0], /stroke_mm|speed_m_s/);
  // 호환 절이나 후보 목록을 못 받았으면 그 까닭이 찍힌다(조용히 빠지지 않는다).
  const failed = new N("div");
  failed.append(...view.drawResult(doc, result(SENT, { compat_error: "가짜 실패", cand_list_error: "가짜 후보 실패" }), {}));
  assert.deepEqual(texts(failed, "sel-graph-note"), ["호환 형번을 구하지 못했습니다: 가짜 실패", "후보 목록을 구하지 못했습니다: 가짜 후보 실패"]);
  assert.deepEqual(texts(failed, "sel-compat-sum"), ["호환 형번"]);
});

test("가정 줄의 값도 한글: 도구 정의의 선택지 이름표(설치 방식 1_block → 1블록 …)를 쓰고, 이름표 없는 값은 그대로", () => {
  const view = require("../web/selectorview.js");
  const { N, doc } = fakeDoc();
  const tool = { ...TOOL, inputs: [
    { key: "mount_type", kind: "select", label: "설치 방식", options: [{ value: "4_block", label: "4블록" }, { value: "1_block", label: "1블록 (레일 1개)" }] },
    { key: "vibration_or_impact", kind: "select", label: "진동·충격", options: [{ value: false, label: "없음" }, { value: true, label: "있음" }] },
    { key: "ball_retained", kind: "select", label: "볼 유지 방식", options: [{ value: "retained", label: "볼 유지식" }] },
    { key: "MA_N_mm", kind: "number", label: "모멘트 MA" },
  ] };
  const list = { ...CAND_LIST, partial: { ...CAND_LIST.partial, assumed: [{ key: "mount_type", value: "1_block" }, { key: "vibration_or_impact", value: false }, { key: "ball_retained", value: "retained" }, { key: "MA_N_mm", value: 0 }, { key: "lateral_direction", value: "right" }] } };
  const root = new N("div");
  root.append(...view.drawResult(doc, result(SENT, { cand_list: list }), { labels: view.labelsOf(tool) }));
  const [line] = texts(root, "sel-cand-assumed");
  assert.match(line, /^가정: 설치 방식 1블록 \(레일 1개\) · 진동·충격 없음 · 볼 유지 방식 볼 유지식 · 모멘트 MA 0 · lateral_direction right — /, line);
  assert.doesNotMatch(line, /1_block|mount_type/);
});

test("내부 이름 바꾸기: 식별자 단위로 한글 이름이 되고, 이름표 없는 이름은 그대로", () => {
  const view = require("../web/selectorview.js");
  const labels = view.labelsOf(TOOL);
  assert.equal(view.kor("stroke_mm, speed_m_s", labels), "스트로크, 속도");
  assert.equal(view.kor("load·MA_N_mm 중 0 이 아닌 값 하나 이상", labels), "하중·모멘트 MA 중 0 이 아닌 값 하나 이상");
  assert.equal(view.kor("unknown_key", labels), "unknown_key");
});

test("후보 목록 단추: partial 선언이 있는 도구에만 보이고, 누르면 selector_partial 을 부른다", async () => {
  const REPLY = {
    input: SENT,
    partial: { given: ["load"], missing: { load: [], life: ["stroke_mm", "speed_m_s"] }, assumed: [{ key: "MA_N_mm", value: 0 }], series: "XX", sort: "margin_asc" },
    rows: [
      { model: "AA 10", verdict: "partial", verdict_label: "일부만 판정", verdict_color: "warn", margin: 1.25, missing: ["stroke_mm", "speed_m_s"], error: null },
      { model: "AA 20", verdict: "partial", verdict_label: "일부만 판정", verdict_color: "warn", margin: 3.5, missing: ["stroke_mm", "speed_m_s"], error: null },
      { model: "AA 30", verdict: "ng", verdict_label: "부적합", verdict_color: "error", margin: 0.4, missing: [], error: null },
      { model: "AA 40", verdict: "unsupported", verdict_label: "계산 거절", verdict_color: "error", margin: null, missing: [], error: { code: "calc_rejected", message: "가짜 거절" } },
    ],
  };
  const app = await open({ rpc: { selector_partial: () => REPLY } });
  const row = app.row("r1");
  assert.equal(row.partBtn.hidden, false);
  assert.equal(row.partBtn.textContent, "후보 목록");
  assert.equal(row.partPanel.hidden, true, "접힘이 기본");
  assert.equal(app.cmds("selector_partial").length, 0, "열기·재계산은 목록을 부르지 않는다");
  row.partBtn.listeners.click();
  await settle();
  assert.deepEqual(app.cmds("selector_partial").map((c) => c.args), [{ id: "d1", region: "r1" }]);
  assert.deepEqual(texts(row.partPanel, "sel-cand-model"), ["AA 10", "AA 20", "AA 30", "AA 40"], "엔진이 정렬한 순서 그대로");
  assert.deepEqual(texts(row.partPanel, "sel-cand-margin"), ["여유 1.25", "여유 3.50", "여유 0.40"]);
  assert.deepEqual(texts(row.partPanel, "sel-cand-why"), ["판정 못 함: 스트로크, 속도", "판정 못 함: 스트로크, 속도", "가짜 거절"], "엔진 내부 이름이 아니라 입력 칸의 한글 이름");
  assert.match(texts(row.partPanel, "sel-cand-head")[0], /넣은 조건 1칸 .*계열 XX 만.*수명 조건이 모자라 수명 항목은 판정 못 함: 스트로크, 속도/s);
  assert.deepEqual(texts(row.partPanel, "sel-cand-assumed"), ["가정: 모멘트 MA 0 — 안 넣은 칸을 이 값으로 채워 계산했고, 그 값에 기대는 판정은 '일부만 판정' 입니다"]);
  const english = texts(row.partPanel, "sel-cand-head").concat(texts(row.partPanel, "sel-cand-why"), texts(row.partPanel, "sel-cand-assumed")).join("\n");
  assert.doesNotMatch(english, /[a-z]+_[a-z_]+/, "영문 내부 이름이 화면에 남지 않는다");
  const plain = await open({ tool: PLAIN, region: selRegion("plain") });
  assert.equal(plain.row("r1").partBtn.hidden, true);
});

test("후보 목록: 실패 글, 입력이 바뀌면 낡음 글", async () => {
  const NEW = { load: 3000 };
  let fail = true;
  const app = await open({
    rpc: {
      selector_partial: () => (fail ? new Error("셀렉터 계산 시간 초과") : { input: SENT, partial: { given: ["load"], missing: { load: [], life: [] }, sort: "margin_asc" }, rows: [{ model: "AA 10", verdict: "ok", verdict_label: "적합", verdict_color: "ok", margin: 2, missing: [], error: null }] }),
      doc_apply: () => update(["r1"], { changed: ["r1"], results: { r1: result(NEW) } }),
    },
  });
  const row = app.row("r1");
  row.partBtn.listeners.click();
  await settle();
  assert.equal(texts(row.partPanel, "sel-graph-note")[0], "후보 목록을 구하지 못했습니다: Error: 셀렉터 계산 시간 초과");
  fail = false;
  row.partBtn.listeners.click(); // 오류 뒤 다시 누르면 다시 구한다
  await settle();
  assert.deepEqual(texts(row.partPanel, "sel-cand-model"), ["AA 10"]);
  const p = row.pins.find((x) => x.pin === "load");
  p.input.value = "3000 N";
  app.typed(p.input);
  app.fire();
  await settle();
  assert.deepEqual(texts(row.partPanel, "sel-graph-note"), ["입력이 바뀜 — 다시 누르세요"]);
});
