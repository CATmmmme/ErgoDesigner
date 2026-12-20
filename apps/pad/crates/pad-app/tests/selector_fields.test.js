// 선정기 영역 입력칸 사용성(감사 2612 지적 1·2·5·9·10·13·15·16, R0752): show_when 보이기·반복 칸 표·안내글·툴팁·Enter 다음 칸·오류 표시·마지막 정상 결과·판정 요약 표.
// 도구 명세는 지어낸 시험용이다(팩에는 아직 `table` 이 없다). 화면만 본다 — 엔진 오류 글 자체는 crates/pad-core/tests/selector.rs 의 p5_unreadable_* 가 본다.
"use strict";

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
const view = require("../web/selectorview.js");

const grid = (row, col, extra = {}) => ({ table: { id: "st", title: "단계별 조건", row, col }, ...extra });
const TOOL = {
  id: "ballscrew",
  title: "볼나사",
  maker: "NSK",
  status: "검증 완료",
  inputs: [
    { key: "mode", kind: "choice", label: "방식", unit: "", value: "a", options: [{ value: "a", label: "가" }, { value: "b", label: "나" }] },
    { key: "load", kind: "number", label: "축방향 하중", unit: "N", value: 1000, desc: "축 방향으로 걸리는 하중", min: 0, max: 5000 },
    { key: "extra", kind: "number", label: "추가 하중", unit: "N", value: null, empty_text: "자동(표 5 구간 상한)", show_when: { mode: "b" } },
    { key: "m1_a", kind: "number", label: "단계 1 질량", unit: "kg", value: null, ...grid("단계 1", "질량") },
    { key: "m1_v", kind: "number", label: "단계 1 속도", unit: "m/s", value: null, ...grid("단계 1", "속도") },
    { key: "m2_a", kind: "number", label: "단계 2 질량", unit: "kg", value: null, ...grid("단계 2", "질량", { show_when: { mode: "b" } }) },
    { key: "m2_v", kind: "number", label: "단계 2 속도", unit: "m/s", value: null, ...grid("단계 2", "속도", { show_when: { mode: "b" } }) },
    { key: "fs", kind: "number", label: "안전율", unit: "", value: 1.2, min: 1, max: 1.5 },
  ],
};
const ITEMS = [
  { key: "life", name: "수명", status: "pass", status_label: "통과", unit: "h", value_state: "finite", value_text: "12000", comparison: "ge", allowed_text: "≥ 10000", utilization: 0.25 },
  { key: "fs_s", name: "정적 안전계수", status: "fail", status_label: "부적합", unit: "", value_state: "finite", value_text: "1.5", comparison: "ge", allowed_text: "≥ 2", utilization: 1.3333 },
  { key: "temp", name: "온도", status: "pending", unit: "°C", value_state: "finite", value_text: "40", allowed_text: "-" },
  { key: "note", name: "참고 값", status: "info", unit: "mm", value_state: "finite", value_text: "3", allowed_text: "" },
];
const result = () => ({
  text: "부적합",
  selector: { validity: "complete", verdict: "fail", complete: true, verdict_label: "부적합", verdict_color: "error", inputs: {}, report: { items: ITEMS, big_number: { label: "수명", text: "12000", limit_text: "-", ratio: 0.25, color: "ok" } } },
});
const selRegion = (inputs = []) => ({ section: "s", id: "r1", kind: "selector", selector: { tool_id: "ballscrew", inputs, options: {}, selection: null, pins: {} } });

const all = (el, out = []) => (out.push(el), (el.children || []).forEach((c) => all(c, out)), out);
const byClass = (el, cls) => all(el).filter((e) => cls.split(" ").every((c) => String(e.className).split(" ").includes(c)));
const texts = (el, cls) => byClass(el, cls).map((e) => e.textContent);
const inputsOf = (app) => app.cmds("doc_apply").map((c) => c.args.op.inputs);
const patch = (app, r) => app.fn("patch", update(["r1"], { results: { r1: r } }));

async function open(rpc = {}) {
  const app = boot({ rpc: { selector_tools: () => [TOOL], doc_apply: () => update(["r1"], { results: { r1: result() } }), ...rpc } });
  await settle();
  app.run("window").padWbState = require("../web/workbench/state.js"); // 브라우저에서는 index.html 이 workbench/state.js 를 먼저 싣는다
  app.show(summary("d1", null, [selRegion()], { results: { r1: result() } }));
  return app;
}
const pin = (app, key) => app.row("r1").pins.find((p) => p.pin === key);
const choose = (app, key, value) => {
  const p = pin(app, key);
  p.input.value = value;
  app.typed(p.input);
};
const typeIn = (app, key, text) => {
  const p = pin(app, key);
  p.input.value = text;
  app.typed(p.input);
  return p.input;
};

test("show_when: 기준 칸 값에 따라 딸린 칸이 바로 숨고 나타나며, 숨긴 칸의 글은 지우지 않고 그대로 보낸다", async () => {
  const app = await open();
  assert.equal(pin(app, "extra").label.hidden, true, "기본(가)에서는 '나' 전용 칸을 숨긴다");
  assert.equal(pin(app, "extra").off, true);
  assert.equal(pin(app, "load").label.hidden, false);
  choose(app, "mode", '"b"');
  assert.equal(pin(app, "extra").label.hidden, false, "확정을 기다리지 않고 바로 보인다");
  typeIn(app, "extra", "5 N");
  choose(app, "mode", "");
  assert.equal(pin(app, "extra").label.hidden, true, "기본으로 되돌리면 다시 숨는다");
  assert.equal(pin(app, "extra").input.value, "5 N", "숨겨도 적은 글은 그대로");
  app.fire();
  await settle();
  assert.deepEqual(inputsOf(app).at(-1), [{ pin: "extra", text: "5 N" }], "숨긴 칸 값도 문서에 남는다(엔진 판단은 엔진 몫)");
});

test("show_when: 작업대 판정 모듈이 없으면(인쇄 화면 등) 칸을 숨기지 않는다", async () => {
  const app = boot({ rpc: { selector_tools: () => [TOOL] } });
  await settle();
  app.show(summary("d1", null, [selRegion()], { results: { r1: result() } }));
  assert.equal(pin(app, "extra").label.hidden, false);
});

test("반복 칸 표(명세 table): 줄×열 격자 하나로 묶고, 칸 차례는 줄 우선이며 show_when 으로 빈 줄은 숨긴다", async () => {
  const app = await open();
  const row = app.row("r1");
  const [box] = byClass(row.selForm, "sel-grid-box");
  assert.ok(box, "표 상자");
  assert.equal(row.selForm.children.filter((c) => c === box).length, 1, "입력 칸 자리에 표 하나");
  assert.deepEqual(texts(box, "sel-grid-title"), ["단계별 조건"]);
  assert.deepEqual(texts(box, "sel-grid-col"), ["질량", "속도"]);
  assert.deepEqual(texts(box, "sel-grid-rh"), ["단계 1", "단계 2"]);
  assert.equal(pin(app, "m1_v").input.attrs["aria-label"], "단계 1 속도", "칸 이름은 낭독용 이름표로");
  assert.deepEqual(Array.from(row.pinOrder, (p) => p.pin), ["mode", "load", "extra", "m1_a", "m1_v", "m2_a", "m2_v", "fs"]);
  // 안내글에 단위가 없는 빈 칸은 칸 옆에 단위 — 표 안이면 그 칸 안에. 안내글이 단위를 지니면('기본 1000 N …') 옆 단위는 비운다.
  assert.equal(pin(app, "m1_a").unit.textContent, "kg");
  assert.ok(pin(app, "m1_a").cell.children.includes(pin(app, "m1_a").unit), "단위 글은 표 칸 안에");
  assert.equal(pin(app, "load").unit.textContent, "");
  const [, r2] = byClass(box, "sel-grid-row");
  assert.equal(r2.hidden, true, "'나' 전용 줄은 기본에서 숨는다");
  choose(app, "mode", '"b"');
  assert.equal(r2.hidden, false);
  assert.equal(box.hidden, false);
});

test("반복 칸 표: 명세에 table 이 없으면 한 줄에 한 칸 그대로", async () => {
  const plain = { ...TOOL, inputs: TOOL.inputs.map(({ table, ...rest }) => rest) };
  const app = boot({ rpc: { selector_tools: () => [plain] } });
  await settle();
  app.show(summary("d1", null, [selRegion()], { results: { r1: result() } }));
  assert.equal(byClass(app.row("r1").selForm, "sel-grid-box").length, 0);
  assert.equal(app.row("r1").selForm.children.length, TOOL.inputs.length);
});

test("안내글: 기본값은 '기본 …', 없으면 명세의 빈 칸 뜻(empty_text), 둘 다 없으면 빈 글 — 위·아래가 다 있으면 범위 '1~1.5'", async () => {
  const app = await open();
  assert.equal(pin(app, "load").input.placeholder, "기본 1000 N · 0~5000 N");
  assert.equal(pin(app, "extra").input.placeholder, "자동(표 5 구간 상한)");
  assert.equal(pin(app, "fs").input.placeholder, "기본 1.2 · 1~1.5");
  assert.equal(pin(app, "m1_a").input.placeholder, "", "명세에 없는 일반 문구는 지어내지 않는다");
});

test("툴팁: 원시 키 대신 이름표, 그 아래 설명·범위·빈 칸 뜻", async () => {
  const app = await open();
  assert.equal(pin(app, "load").input.title, "축방향 하중\n축 방향으로 걸리는 하중\n범위 0~5000 N");
  assert.equal(pin(app, "extra").input.title, "추가 하중\n비우면 자동(표 5 구간 상한)");
  assert.equal(pin(app, "load").label.children[0].title, pin(app, "load").input.title, "이름표에도 같은 툴팁");
});

test("Enter: 글 칸에서 확정하고 다음 보이는 칸으로 — 숨은 칸은 건너뛰고, 표 안은 줄 우선, 마지막 칸이면 그대로", async () => {
  const app = await open();
  const load = typeIn(app, "load", "2000 N");
  app.focusIn(load);
  app.keyIn(load, "Enter");
  assert.equal(app.timers().length, 0, "예약을 기다리지 않고 바로 확정");
  assert.equal(app.run("document.activeElement"), pin(app, "m1_a").input, "숨은 '추가 하중' 을 건너뛴다");
  app.keyIn(pin(app, "m1_a").input, "Enter");
  assert.equal(app.run("document.activeElement"), pin(app, "m1_v").input, "표 안은 같은 줄 다음 칸");
  app.keyIn(pin(app, "m1_v").input, "Enter");
  assert.equal(app.run("document.activeElement"), pin(app, "fs").input, "숨은 둘째 줄을 건너뛴다");
  app.keyIn(pin(app, "fs").input, "Enter");
  assert.equal(app.run("document.activeElement"), pin(app, "fs").input, "마지막 칸이면 그대로");
  await settle();
});

test("오류: 내부 키는 이름표로, 오류 난 칸에 표시(.bad·aria-invalid·칸 아래 짧은 글), 마지막 정상 결과는 흐리게 남긴다", async () => {
  const app = await open();
  const row = app.row("r1");
  patch(app, { error: "입력 load: 숫자와 단위만 넣으세요 — 예: 20 N", code: "parse_error", origin: "r1" });
  assert.deepEqual(texts(row.selTop, "sel-headline"), ["축방향 하중: 숫자와 단위만 넣으세요 — 예: 20 N"]);
  const load = pin(app, "load");
  assert.equal(load.err.textContent, "숫자와 단위만 넣으세요 — 예: 20 N");
  assert.equal(load.err.hidden, false);
  assert.equal(load.input.className, "sel-in bad");
  assert.equal(load.input.attrs["aria-invalid"], "true");
  assert.equal(pin(app, "fs").err.hidden, true, "다른 칸은 그대로");
  assert.deepEqual(texts(row.selRes, "sel-kept-note"), ["마지막 정상 결과 — 지금 입력은 위 오류로 계산되지 않았습니다"]);
  assert.equal(byClass(byClass(row.selRes, "sel-kept")[0], "sel-sum").length, 1, "직전 결과의 요약 표가 흐린 상자 안에 남는다");
  patch(app, result());
  assert.equal(load.err.hidden, true, "정상 결과가 오면 걷힌다");
  assert.equal(load.input.className, "sel-in");
  assert.equal(load.input.attrs["aria-invalid"], undefined);
  assert.equal(byClass(row.selRes, "sel-kept").length, 0);
});

test("오류: 머리 없는 엔진 글은 글 속 첫 칸 이름으로 칸을 찾고, 표 안 칸이면 표 아래 한 줄", async () => {
  const app = await open();
  const row = app.row("r1");
  patch(app, { error: "load 는 0 이상이어야 합니다", origin: "r1" });
  assert.deepEqual(texts(row.selTop, "sel-headline"), ["축방향 하중 는 0 이상이어야 합니다"]);
  assert.equal(pin(app, "load").err.textContent, "축방향 하중 는 0 이상이어야 합니다");
  patch(app, { error: "입력 m1_v: 숫자와 단위만 넣으세요 — 예: 1 m/s", origin: "r1" });
  const [box] = byClass(row.selForm, "sel-grid-box");
  const [err] = box.children.filter((c) => c.className === "sel-err");
  assert.equal(err.textContent, "단계 1 속도: 숫자와 단위만 넣으세요 — 예: 1 m/s");
  assert.equal(err.hidden, false);
  assert.equal(pin(app, "m1_v").input.className, "sel-in bad");
  assert.equal(pin(app, "load").err.hidden, true);
});

test("오류: 다른 영역이 원인이면 칸에 표시하지 않고 원인 영역을 밝힌다, 도구가 바뀌면 옛 결과를 남기지 않는다", async () => {
  const app = await open();
  const row = app.row("r1");
  patch(app, { error: "입력 load: 정의되지 않은 이름", origin: "r0" });
  assert.deepEqual(texts(row.selTop, "sel-headline"), ["입력 load: 정의되지 않은 이름 (원인 영역 r0)"]);
  assert.equal(pin(app, "load").err.hidden, true);
  assert.equal(row.goodResult.tool, "ballscrew");
  row.view.selector.tool_id = "other";
  patch(app, { error: "x", origin: "r1" });
  assert.equal(byClass(row.selRes, "sel-kept").length, 0, "다른 도구의 옛 결과는 남기지 않는다");
});

test("편집 거절(row.selError)도 이름표로 실패 줄에 보이고 그 칸에 표시한다", async () => {
  const app = await open({ doc_apply: () => Promise.reject("입력 load: 차원이 서로 다릅니다 — N 단위로 적으세요") });
  const row = app.row("r1");
  typeIn(app, "load", "3 kg");
  app.fire();
  await settle();
  assert.equal(row.selFail.textContent, "축방향 하중: 차원이 서로 다릅니다 — N 단위로 적으세요");
  assert.equal(pin(app, "load").err.textContent, "차원이 서로 다릅니다 — N 단위로 적으세요");
});

test("판정 요약 표: 큰 수 밑에 판정 걸린 항목만 항목·값·한계·여유·판정, 한계 없음은 '기준 없음(값만)', 허용 '-' 도 같은 글", () => {
  const doc = { createElement: () => ({ className: "", children: [], style: {}, append(...x) { this.children.push(...x); }, setAttribute() {}, set ariaLabel(v) { this.label = v; } }) };
  const r = result();
  const box = view.drawConclusion(doc, r, { summary: true });
  const [sum] = byClass(box, "sel-sum");
  assert.equal(sum.label, "판정 요약");
  assert.deepEqual(texts(sum, "sel-sum-name"), ["수명", "정적 안전계수", "온도"], "참고(info) 항목은 '자세히' 몫");
  assert.deepEqual(texts(sum, "sel-sum-v"), ["12,000 h", "1.5", "40 °C"]);
  assert.deepEqual(texts(sum, "sel-sum-lim"), ["≥ 10,000 h", "≥ 2", "기준 없음(값만)"], "한계 숫자도 값과 같은 꼴(감사 2612 지적 21)");
  assert.deepEqual(texts(sum, "sel-sum-m"), ["75%", "−33%", "—"], "여유 = 1 − 엔진 사용률");
  assert.deepEqual(byClass(sum, "chip").map((c) => [c.className, c.textContent]), [["chip s-pass", "통과"], ["chip s-fail", "부적합"], ["chip s-pending", "대기"]]);
  assert.deepEqual(texts(box, "sel-kpi-s"), ["기준 없음(값만)"], "큰 수의 '허용 -' 대신");
  const r2 = result();
  r2.selector.report.big_number = { label: "수명", text: "7112", limit_text: "≥ 20000", ratio: 2.8, color: "bad" };
  assert.deepEqual(texts(view.drawConclusion(doc, r2), "sel-kpi-s"), ["허용 ≥ 20,000"], "큰 수의 허용 숫자도 표의 한계 칸과 같은 꼴(R0752 2차)");
  assert.equal(texts(view.drawConclusion(doc, r2), "sel-kpi-v")[0], "7,112");
  assert.equal(byClass(view.drawConclusion(doc, r), "sel-sum").length, 0, "요약 표는 화면 옵션일 때만(작업대·인쇄는 그대로)");
  const printed = view.drawResult(doc, r, {});
  assert.equal(printed.flatMap((p) => byClass(p, "sel-sum")).length, 0, "인쇄(more 없음)는 전부 찍는 항목 표");
});

test("작업대 도구: 계산·조회·고르기 작업대 모두 입력칸을 영역·카드에 바로 보인다([사용자 2026-12-20] '입력칸은 늘 보이기', R0752 2차)", async () => {
  for (const kind of ["calc", "lookup", "pick"]) {
    const tool = { ...TOOL, workbench: { kind } };
    const app = boot({ rpc: { selector_tools: () => [tool] } });
    await settle();
    app.run("window").padWbState = require("../web/workbench/state.js");
    app.show(summary("d1", null, [selRegion()], { results: { r1: result() } }));
    const row = app.row("r1");
    assert.equal(row.selForm.hidden, false, `${kind}: 입력칸`);
    assert.equal(row.selSide.hidden, false, `${kind}: 입력 묶음`);
    assert.equal(row.selWrap.className, "sel-wrap", `${kind}: 배치(도식 → 입력칸 → 결과)`);
  }
});

test("고르기 작업대 도구의 영역 칸: 작업대가 칸을 보이는 묶음(켠 묶음 — 정한 적 없으면 작업대를 열 때 켜는 묶음)의 키만, 묶음 밖 입력은 숨겨도 글은 보낸다", async () => {
  // 묶음 g1(load·m1_a·m1_v, 검토를 켬)·g2(fs, 검토 없음 — 처음에는 꺼짐). mode 는 묶음 밖(형번을 고르면 맞추는 계열 같은 입력).
  const tool = { ...TOOL, workbench: { kind: "pick", groups: [{ id: "g1", label: "하중", keys: ["load", "m1_a", "m1_v"], enables: ["c1"] }, { id: "g2", label: "여유", keys: ["fs"] }], checks: [{ id: "c1", label: "수명" }] } };
  const shown = (row) => [...row.pins.filter((p) => !p.off).map((p) => p.pin)]; // vm 판 배열을 이 판 배열로
  const S = require("../web/workbench/state.js");
  {
    const app = boot({ rpc: { selector_tools: () => [tool] } });
    await settle();
    app.run("window").padWbState = S;
    app.show(summary("d1", null, [selRegion([{ pin: "mode", text: '"a"' }])], { results: { r1: result() } }));
    const row = app.row("r1");
    assert.deepEqual(shown(row), ["load", "m1_a", "m1_v"], "검토를 정한 적 없음 → 작업대를 열 때 켜는 묶음(g1)의 칸");
    assert.equal(row.pins.find((p) => p.pin === "mode").label.hidden, true, "묶음 밖 입력(계열)은 칸을 숨김");
    assert.deepEqual(JSON.parse(row.selEd.value).map(([pin]) => pin).includes("mode"), true, "숨긴 칸의 글도 보낸다(형번이 맞춘 계열)");
    assert.ok(row.selTables.get("st") && !row.selTables.get("st").box.hidden, "반복 칸 표도 그대로(1차 칸 그리기)");
  }
  {
    const app = boot({ rpc: { selector_tools: () => [tool] } });
    await settle();
    app.run("window").padWbState = S;
    const region = selRegion();
    region.selector.workbench = { facets: [], checks: [], groups: ["g2"] }; // 사용자가 작업대에서 g1 을 끄고 g2 만 켠 상태
    app.show(summary("d1", null, [region], { results: { r1: result() } }));
    assert.deepEqual(shown(app.row("r1")), ["fs"], "켠 묶음의 칸만 — 작업대와 같은 칸");
  }
});

test("안내글: 명세가 칸 안 글(placeholder)과 빈 칸 뜻(empty_text)을 둘 다 주면 칸 안 글 하나만 — 툴팁에도 빈 칸 뜻을 겹쳐 적지 않는다(실린더 도구)", async () => {
  const both = { ...TOOL, inputs: [{ key: "F_req", kind: "number", label: "필요 추력", unit: "N", value: null, desc: "비우면 안 봄", empty_text: "판정 안 봄", placeholder: "비움 = 판정 안 봄", min: 0 }] };
  const app = boot({ rpc: { selector_tools: () => [both] } });
  await settle();
  app.show(summary("d1", null, [selRegion()], { results: { r1: result() } }));
  const p = app.row("r1").pins.find((x) => x.pin === "F_req");
  assert.equal(p.input.placeholder, "비움 = 판정 안 봄");
  assert.equal(p.input.title, "필요 추력\n비우면 안 봄\n0 N 이상");
});

test("작업대 도구 영역: 입력칸이 보이므로 증빙 줄의 '입력 N개(기본값) 보기' 접힘은 뺀다 — 칸과 겹치지 않게(R0752 2차, 인쇄는 그대로)", async () => {
  for (const kind of ["calc", "pick"]) {
    const tool = { ...TOOL, workbench: { kind, groups: [{ id: "g1", label: "하중", keys: ["load", "fs"], enables: kind === "pick" ? ["c1"] : [] }], checks: kind === "pick" ? [{ id: "c1", label: "수명" }] : [] } };
    const app = boot({ rpc: { selector_tools: () => [tool] } });
    await settle();
    const w = app.run("window");
    w.padWbState = require("../web/workbench/state.js");
    w.padWbEvidence = require("../web/workbench/evidence.js");
    const region = selRegion();
    if (kind === "pick") region.selector.workbench = { facets: [], checks: ["c1"], groups: ["g1"] };
    app.show(summary("d1", null, [region], { results: { r1: result() } }));
    const row = app.row("r1");
    const texts = (el) => [el.textContent ?? "", ...[...(el.children ?? [])].flatMap(texts)];
    const all = texts(row.selEv).join(" ");
    assert.ok(row.selEv.children.length > 0, `${kind}: 증빙 줄은 그대로(바꾸기 단추)`);
    assert.ok(!/입력 \d+개\(기본값\) 보기/.test(all), `${kind}: 기본값 입력 접힘 없음 — ${all}`);
    assert.equal(row.selForm.hidden, false, `${kind}: 입력칸은 보인다`);
    const bare = w.padWbEvidence.drawLive(app.run("document"), w.padWbState.evidenceOf(region.selector, tool, result()), {}); // 칸이 없는 곳(fields 없음)은 그대로 접힘을 둔다 — 대조
    assert.ok(/입력 \d+개\(기본값\) 보기/.test(texts(bare).join(" ")), `${kind}: fields 없으면 접힘이 있다`);
  }
  // 인쇄 모델은 그대로: 기본값 입력 표를 찍는다
  const S = require("../web/workbench/state.js");
  const tool = { ...TOOL, workbench: { kind: "calc", groups: [{ id: "g1", label: "하중", keys: ["load", "fs"] }] } };
  const ev = S.evidenceOf({ tool_id: "ballscrew", inputs: [], workbench: {} }, tool, result());
  assert.ok(ev.inputs.some((c) => c.origin !== "direct"), "인쇄가 쓰는 증빙 모델에는 기본값 입력이 남는다");
});
