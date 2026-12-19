// 셀렉터 영역 후보 목록 화면 시험: 인쇄는 Rust 가 실은 후보 목록을 전부 펼침,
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

const TOOL = { id: "lm", title: "가짜 LM 선정기", maker: "THK", status: "검증 완료", partial: true, inputs: [{ key: "load", kind: "number", label: "하중", unit: "N", value: 1000 }, { key: "stroke_mm", kind: "number", label: "스트로크", unit: "mm", value: 100 }, { key: "speed_m_s", kind: "number", label: "속도", unit: "m/s", value: 1 }, { key: "MA_N_mm", kind: "number", label: "모멘트 MA", unit: "N·mm", value: 0 }] };
const PLAIN = { ...TOOL, id: "plain", title: "목록 없는 도구", partial: undefined };
const ITEM = { key: "fs", name: "정적안전계수", status: "pass", status_label: "통과", unit: "", value_state: "finite", value_text: "3.1", comparison: "ge", allowed_text: "1.5" };
const SENT = { load: 2000 };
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

test("인쇄(drawResult 기본): Rust 가 실은 후보 목록이 전부 펼쳐 찍히고 입력 이름은 한글이다", () => {
  const view = require("../web/selectorview.js");
  const { N, doc } = fakeDoc();
  const printed = result(SENT, { cand_list: CAND_LIST });
  const parts = view.drawResult(doc, printed, { labels: view.labelsOf(TOOL) });
  const root = new N("div");
  root.append(...parts);
  assert.equal(byClass(root, "sel-compat").length, 0, "걷어낸 호환 절이 그려졌다");
  assert.deepEqual(texts(root, "sel-cand-title"), ["후보 목록 · 2개"]);
  assert.deepEqual(texts(root, "sel-cand-model"), ["AA 10", "AA 30"]);
  assert.deepEqual(texts(root, "sel-cand-assumed"), ["가정: 모멘트 MA 0 · vibration_or_impact 끔 — 안 넣은 칸을 이 값으로 채워 계산했고, 그 값에 기대는 판정은 '일부만 판정' 입니다"]);
  assert.match(texts(root, "sel-cand-head")[0], /계열 XX 만/);
  assert.deepEqual(texts(root, "sel-cand-why"), ["판정 못 함: 스트로크, 모멘트 MA"]);
  assert.doesNotMatch(texts(root, "sel-cand-head")[0], /stroke_mm|speed_m_s/);
  // 후보 목록을 못 받았으면 그 까닭이 찍힌다(조용히 빠지지 않는다).
  const failed = new N("div");
  failed.append(...view.drawResult(doc, result(SENT, { cand_list_error: "가짜 후보 실패" }), {}));
  assert.deepEqual(texts(failed, "sel-graph-note"), ["후보 목록을 구하지 못했습니다: 가짜 후보 실패"]);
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
