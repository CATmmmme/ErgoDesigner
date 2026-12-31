// 셀렉터 영역 화면 시험(P1 G3, design-plan 5절): 머리띠·항목 표·출처 칩·주의 목록, 입력 핀 150 ms 쉼 뒤 set_selector, 최신 요청만 반영, 흐림, 영역 넣기.
// boot(DOM·IPC·가짜 타이머)는 web_app.test.js 의 것을 그대로 쓴다. 실제 WebView2 가 아니다(실제 엔진 계산은 crates/pad-app/tests/selector_edit.rs).
// 실행: node --test crates/pad-app/tests/selector_region.test.js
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

// 시험용 값: 실제 엔진 응답의 모양만 따른다(필드 이름·source_refs 모양은 실제 볼나사 응답에서 확인한 것). 수치는 화면이 그대로 보이는지만 가리므로 계산 결과가 아니다.
const TOOL = {
  id: "ballscrew",
  title: "볼나사",
  maker: "NSK",
  status: "검증 완료",
  inputs: [
    { key: "load", kind: "number", label: "축방향 하중", unit: "N", value: 1000 },
    { key: "mode", kind: "choice", label: "방식", unit: "", value: "a" },
  ],
};
const REF = { formula_id: "A15-43-(35)", page_pdf: 61, page_printed: "57", file: "515-1K_15_BallScrew.pdf" };
const ITEM = { key: "life", name: "수명", status: "pass", status_label: "통과", unit: "h", value_state: "finite", value_text: "12000", comparison: "ge", allowed_text: "10000", source_refs: [REF] };
const result = (over = {}, rep = {}) => ({
  text: "적합",
  selector: { validity: "complete", verdict: "pass", complete: true, verdict_label: "적합", verdict_color: "ok", report: { items: [ITEM], cautions: ["주의 한 줄"], ...rep }, ...over },
});
const selRegion = (inputs = [{ pin: "load", text: "2000 N" }]) => ({ section: "s", id: "r1", kind: "selector", selector: { tool_id: "ballscrew", inputs, options: {}, selection: null, pins: {} } });

const all = (el, out = []) => (out.push(el), (el.children || []).forEach((c) => all(c, out)), out);
const byClass = (el, cls) => all(el).filter((e) => cls.split(" ").every((c) => String(e.className).split(" ").includes(c)));
const texts = (el, cls) => byClass(el, cls).map((e) => e.textContent);

async function open(extra = {}, tools = [TOOL], rpc = {}) {
  const app = boot({ rpc: { selector_tools: () => tools, ...rpc }, ...extra });
  await settle(); // selector_tools 응답
  app.show(summary("d1", null, [selRegion()], { results: { r1: result() } }));
  return app;
}
const typeIn = (app, pin, text) => {
  const p = app.row("r1").pins.find((x) => x.pin === pin);
  p.input.value = text;
  app.typed(p.input);
  return p.input;
};
const reply = (changed, results) => update(["r1"], { changed: changed ? [changed] : [], results });

test("그리기: 머리띠(이름·판정 칩 색)·입력칸(기본값 안내)·항목 표(단위·허용값·출처 칩)·주의 목록", async () => {
  const app = await open();
  const row = app.row("r1");
  assert.equal(row.el.className, "region sel");
  assert.deepEqual(texts(row.selTop, "sel-title"), ["볼나사"]);
  assert.deepEqual(texts(row.selTop, "chip c-ok"), ["적합"]);
  assert.deepEqual(texts(row.selTop, "sel-headline"), ["적합"]);
  // 입력칸: 도구 명세 순서, 문서에 있는 핀은 식 글, 없는 핀은 비고 엔진 기본값이 안내글
  assert.deepEqual(Array.from(row.pins, (p) => [p.pin, p.input.value, p.input.placeholder]), [["load", "2000 N", "기본 1000 N"], ["mode", "", '기본 "a"']]);
  assert.deepEqual(texts(row.selForm, "sel-label"), ["축방향 하중", "방식"]);
  assert.deepEqual(texts(row.selForm, "sel-unit"), ["", ""]); // 값·안내글에 단위가 이미 붙는 숫자 칸은 옆 단위 글을 비운다
  // 표: 값은 단위와 함께, 허용값은 비교 기호와 단위와 함께, 출처 칩은 엔진 필드만으로
  assert.deepEqual(texts(row.selRes, "sel-name"), ["수명"]);
  assert.deepEqual(texts(row.selRes, "sel-value"), ["12,000 h"]);
  assert.deepEqual(texts(row.selRes, "sel-allowed"), ["≥10,000 h"]);
  assert.deepEqual(texts(row.selRes, "ref"), ["A15-43-(35) · p.57(PDF 61)"]);
  assert.deepEqual(texts(row.selRes, "n-caution"), ["주의 한 줄"]);
});

test("출처가 없는 항목에는 칩이 없고, 쪽 이름표('A15-40')는 p. 를 붙이지 않는다", () => {
  assert.equal(view.chipText({}), null);
  assert.equal(view.chipText(null), null);
  assert.equal(view.chipText(REF), "A15-43-(35) · p.57(PDF 61)");
  assert.equal(view.chipText({ formula_id: "A15-40-(18)", page_pdf: 40, page_printed: "A15-40" }), "A15-40-(18) · A15-40(PDF 40)");
  assert.equal(view.chipText({ page_pdf: 3 }), "PDF 3");
  assert.equal(view.chipText({ formula_id: "F" }), "F");
  assert.deepEqual(view.chipsOf({ source_refs: [REF, REF] }).map((c) => c.text), ["A15-43-(35) · p.57(PDF 61)"], "같은 칩은 한 번만");
  assert.deepEqual(view.chipsOf({}), []);
});

test("표: 항목이 없으면 표가 없고, 값이 유한하지 않으면 줄표, 허용값이 없으면 빈 칸", () => {
  const doc = { createElement: (tag) => ({ tag, className: "", children: [], textContent: "", append(...x) { this.children.push(...x); } }) };
  assert.equal(view.drawTable(doc, { items: [] }), null);
  assert.equal(view.drawTable(doc, undefined), null);
  const t = view.drawTable(doc, { items: [{ key: "k", status: "info", value_state: "nan", value: 1 }] });
  assert.deepEqual(texts(t, "sel-value"), ["—"]);
  assert.deepEqual(texts(t, "sel-allowed"), [""]);
  assert.deepEqual(texts(t, "sel-name"), ["k"], "이름이 없으면 키");
});

test("표: 허용값이 '-' 뿐이면 단위만 남지 않고 빈 칸, 맨 숫자 값·허용값은 천 단위 쉼표(R0737 polish)", () => {
  const doc = { createElement: (tag) => ({ tag, className: "", children: [], textContent: "", append(...x) { this.children.push(...x); } }) };
  const t = view.drawTable(doc, { items: [
    { key: "a", status: "info", value_state: "finite", value_text: "73820", unit: "h", allowed_text: "-" },
    { key: "b", status: "info", value_state: "finite", value_text: "6.3", unit: "", allowed_text: "–" },
  ] });
  assert.deepEqual(texts(t, "sel-value"), ["73,820 h", "6.3"]);
  assert.deepEqual(texts(t, "sel-allowed"), ["", ""]);
});

test("validity 칩·도구 상태 칩·묵은 값 경고: stale 이면 경고 줄, 검증 완료가 아닌 도구는 상태 칩", async () => {
  const app = boot({ rpc: { selector_tools: () => [{ ...TOOL, status: "검증 중" }] } });
  await settle();
  app.show(summary("d1", null, [selRegion()], { results: { r1: result({ validity: "stale", verdict_color: "warn", verdict_label: "주의" }) } }));
  const row = app.row("r1");
  assert.deepEqual(texts(row.selTop, "chip v-stale"), ["묵은 값"]);
  assert.deepEqual(texts(row.selTop, "chip v-checking"), ["검증 중"]);
  assert.deepEqual(texts(row.selTop, "chip c-warn"), [], "묵은 값은 판정 색을 쓰지 않는다(고침 3)");
  assert.deepEqual(texts(row.selTop, "chip c-none"), ["주의"]);
  assert.ok(texts(row.selRes, "n-warn").includes(view.STALE_WARNING));
});

test("입력 편집으로 영역을 다시 흐리게 해도 구역 쪽 표지(section-flow·section-sized)를 지우지 않는다", async () => {
  const app = await open({}, [TOOL], { doc_apply: () => reply(null, { r1: result({}, { cautions: [] }) }) });
  const row = app.row("r1");
  row.el.className += " section-flow section-sized";
  typeIn(app, "load", "3000 N");
  assert.equal(row.el.className, "region sel pending section-flow section-sized");
  app.fire();
  await settle();
  assert.equal(row.el.className, "region sel section-flow section-sized");
});

test("오류 결과: 머리띠에 오류 칩과 원인 글, 표는 없다", async () => {
  const app = await open();
  app.show(summary("d1", null, [selRegion()], { results: { r1: { error: "엔진이 거절함", origin: "r1" } } }));
  const row = app.row("r1");
  assert.deepEqual(texts(row.selTop, "chip c-error"), ["오류"]);
  assert.deepEqual(texts(row.selTop, "sel-headline"), ["엔진이 거절함"]);
  assert.equal(byClass(row.selRes, "sel-table").length, 0);
});

test("입력 핀 편집: 150 ms 쉰 뒤 set_selector 하나, 그 전엔 IPC 없고 영역이 흐리다", async () => {
  const app = await open({}, [TOOL], { doc_apply: () => reply(null, { r1: result({}, { cautions: [] }) }) });
  const row = app.row("r1");
  typeIn(app, "load", "3");
  typeIn(app, "load", "30");
  typeIn(app, "load", "3000 N");
  assert.equal(app.timers().length, 1, "더 칠 때마다 예약을 다시 센다");
  assert.equal(app.timers()[0].ms, 150);
  assert.equal(app.cmds("doc_apply").length, 0);
  assert.equal(row.el.className, "region sel pending");
  app.fire();
  assert.equal(row.el.className, "region sel pending", "응답 전까지 흐리다");
  await settle();
  assert.deepEqual(app.cmds("doc_apply").map((c) => c.args), [{ id: "d1", op: { op: "set_selector", region: "r1", inputs: [{ pin: "load", text: "3000 N" }], selection: null } }]);
  assert.equal(row.el.className, "region sel", "응답이 오면 흐림이 걷힌다");
  assert.equal(texts(row.selRes, "n-caution").length, 0, "새 결과로 다시 그렸다");
});

test("비운 칸은 문서에서 빠지고(엔진 기본값), 공백뿐인 칸도 같다", async () => {
  const app = await open({}, [TOOL], { doc_apply: () => reply(null, {}) });
  typeIn(app, "load", "  ");
  typeIn(app, "mode", '"b"');
  app.fire();
  await settle();
  assert.deepEqual(app.cmds("doc_apply")[0].args.op.inputs, [{ pin: "mode", text: '"b"' }]);
});

test("Enter 와 칸 떠나기는 150 ms 를 기다리지 않고 바로 확정한다(이어진 blur 가 다시 보내지 않는다)", async () => {
  const app = await open({}, [TOOL], { doc_apply: () => reply(null, {}) });
  const input = typeIn(app, "load", "3000 N");
  const e = app.keyIn(input, "Enter");
  assert.equal(e.defaultPrevented, true);
  assert.equal(app.timers().length, 0, "예약은 지워졌다");
  assert.equal(app.row("r1").el.className, "region sel pending");
  app.leave(input); // Enter 뒤 blur
  await settle();
  assert.equal(app.cmds("doc_apply").length, 1);

  const other = typeIn(app, "load", "4000 N");
  app.leave(other);
  assert.equal(app.timers().length, 0);
  await settle();
  assert.equal(app.cmds("doc_apply").length, 2);
  assert.equal(app.cmds("doc_apply")[1].args.op.inputs[0].text, "4000 N");
});

test("바뀐 게 없으면(쳤다 되돌림) 예약이 울려도 IPC 가 없다", async () => {
  const app = await open();
  typeIn(app, "load", "9");
  typeIn(app, "load", "2000 N");
  app.fire();
  await settle();
  assert.equal(app.cmds("doc_apply").length, 0);
  assert.equal(app.row("r1").el.className, "region sel");
});

test("최신 요청만 반영: 앞 응답은 그리지 않고 마지막 응답만 그린다, 응답이 더 친 글을 덮지 않는다", async () => {
  let n = 0;
  const seen = [];
  const app = await open({}, [TOOL], {
    doc_apply: () => {
      n += 1;
      seen.push(app.row("r1").painted); // 이 호출 시점에 마지막으로 그린 결과
      const view = { ...selRegion([{ pin: "load", text: n === 1 ? "3000 N" : "4000 N" }]) };
      return reply(view, { r1: result({ verdict_label: `응답${n}` }) });
    },
  });
  const first = app.row("r1").painted;
  typeIn(app, "load", "3000 N");
  app.fire(); // 첫 확정(응답 대기)
  typeIn(app, "load", "4000 N");
  app.fire(); // 둘째 확정
  await settle();
  assert.equal(n, 2);
  assert.deepEqual(app.cmds("doc_apply").map((c) => c.args.op.inputs[0].text), ["3000 N", "4000 N"]);
  assert.equal(seen[1], first, "첫 응답은 둘째가 기다리는 동안 그려지지 않았다");
  const row = app.row("r1");
  assert.deepEqual(texts(row.selTop, "chip c-ok"), ["응답2"]);
  assert.equal(row.pins[0].input.value, "4000 N");
  assert.equal(row.el.className, "region sel");
});

test("응답을 기다리며 더 친 글은 응답이 와도 남고 다시 확정된다", async () => {
  const app = await open({}, [TOOL], { doc_apply: () => reply(selRegion([{ pin: "load", text: "3000 N" }]), { r1: result() }) });
  typeIn(app, "load", "3000 N");
  app.fire();
  const input = typeIn(app, "load", "3000 N 5"); // 응답 전에 더 침
  await settle();
  assert.equal(input.value, "3000 N 5");
  assert.equal(app.timers().length, 1);
  assert.equal(app.row("r1").el.className, "region sel pending");
});

test("확정이 실패하면 오류를 보이고 입력 글은 그대로이며 대기 흐림은 걷힌다", async () => {
  const app = await open({}, [TOOL], { doc_apply: () => new Error("입력 핀 load: 숫자가 아님") });
  const input = typeIn(app, "load", "abc");
  app.fire();
  await settle();
  assert.equal(input.value, "abc");
  assert.match(app.note().textContent, /숫자가 아님/);
  assert.equal(app.row("r1").el.className, "region sel failed", "대기 흐림은 걷히고 실패 표지가 남는다(고침 4)");
});

test("영역 넣기: 선택기는 도구 목록으로 채워지고, 고르면 문서 맨 뒤에 insert_region(selector, tool_id) 하나", async () => {
  const app = boot({ rpc: { selector_tools: () => [TOOL], doc_apply: () => update(["r0", "r1"], { changed: [selRegion()], results: { r1: result() } }) } });
  await settle();
  const pick = app.get("pick-tool");
  assert.deepEqual(pick.children.map((o) => [o.value, o.textContent]), [["", "선정기 영역 넣기…"], ["ballscrew", "볼나사 (NSK)"]]);
  assert.equal(pick.disabled, true, "문서가 없으면 꺼져 있다");
  app.show(summary("d1", null, [{ section: "s", id: "r0", kind: "math", source: "x" }]));
  assert.equal(pick.disabled, false);
  pick.value = "ballscrew";
  pick.onchange();
  assert.equal(pick.value, "", "선택기는 처음 안내글로 돌아간다");
  await settle();
  assert.deepEqual(app.cmds("doc_apply").map((c) => c.args), [{ id: "d1", op: { op: "insert_region", kind: "selector", tool_id: "ballscrew", after: "r0" } }]);
  assert.ok(app.row("r1"), "새 영역이 그려졌다");
  assert.equal(app.row("r1").mode, "sel");
});

test("영역 넣기: 영역을 누르거나 포커스해 고르면 그 아래(below)에, 지워지면 다시 문서 맨 뒤(after)에 넣는다 (R0716 ②-B)", async () => {
  const app = boot({ rpc: { selector_tools: () => [TOOL], doc_apply: () => update(["r0", "r9"], { changed: [], results: {} }) } });
  await settle();
  app.show(summary("d1", null, [{ section: "s", id: "r0", kind: "math", source: "x" }, { section: "s", id: "r9", kind: "math", source: "y" }]));
  const pick = app.get("pick-tool");
  const add = async () => {
    pick.value = "ballscrew";
    pick.onchange();
    await settle();
    return app.cmds("doc_apply").at(-1).args.op;
  };
  const target = (id) => ({ closest: () => ({ dataset: { regionId: id } }) });
  assert.equal((await add()).after, "r9", "고른 것이 없으면 문서 맨 뒤");
  app.get("regions").listeners.pointerdown({ target: target("r0") });
  const op = await add();
  assert.deepEqual([op.below, op.after], ["r0", undefined], "고른 영역 아래");
  app.get("regions").listeners.focusin({ target: target("r9") });
  assert.equal((await add()).below, "r9", "포커스도 고름");
  app.get("regions").listeners.pointerdown({ target: target("없는영역") });
  app.get("regions").listeners.pointerdown({ target: target("없는영역") });
  const gone = await add();
  assert.deepEqual([gone.below, gone.after], [undefined, "r9"], "고른 영역이 문서에서 사라졌으면 문서 맨 뒤");
});

test("도구 목록이 비거나 못 받으면 영역 넣기가 꺼져 있고 화면은 멀쩡하다", async () => {
  for (const rpc of [{ selector_tools: () => [] }, { selector_tools: () => new Error("엔진 없음") }, {}]) {
    const app = boot({ rpc });
    await settle();
    app.show(summary("d1"));
    assert.equal(app.get("pick-tool").disabled, true);
  }
});

test("도구 목록이 늦게 와도 이미 그려진 영역의 이름표·안내글이 새로 그려진다", async () => {
  let give;
  const app = boot({ rpc: { selector_tools: () => new Promise((r) => (give = r)) } });
  app.show(summary("d1", null, [selRegion()], { results: { r1: result() } }));
  const row = app.row("r1");
  assert.deepEqual(texts(row.selTop, "sel-title"), ["ballscrew"], "도구를 모르면 id 를 이름으로");
  assert.deepEqual(Array.from(row.pins, (p) => p.pin), ["load"]);
  give([TOOL]);
  await settle();
  assert.deepEqual(texts(row.selTop, "sel-title"), ["볼나사"]);
  assert.deepEqual(Array.from(row.pins, (p) => p.pin), ["load", "mode"]);
});

test("Ctrl+Z: 확정 안 된 입력칸 글이 있으면 IPC 없이 브라우저에, 없으면 Rust undo", async () => {
  const app = await open({}, [TOOL], { doc_undo: () => reply(selRegion([]), { r1: result() }) });
  const input = typeIn(app, "load", "9");
  app.focusIn(input);
  const e = app.docKey("z", { ctrlKey: true });
  assert.equal(e.defaultPrevented, false);
  assert.equal(app.cmds("doc_undo").length, 0);
  input.value = "2000 N"; // 원래 글로 돌아오면 미확정이 아니다
  app.docKey("z", { ctrlKey: true });
  await settle();
  assert.equal(app.cmds("doc_undo").length, 1);
  assert.equal(app.row("r1").pins[0].input.value, "", "undo 응답이 칸을 Rust 판으로 맞춘다");
});

// ---- P1 G3 Codex 1차 고침 ----
const fakeDoc = { createElement: (tag) => ({ tag, className: "", children: [], textContent: "", append(...x) { this.children.push(...x); } }) };

test("고침 1: undo 응답을 기다리며 한 핀만 고쳐도, 건드리지 않은 핀은 undo 결과로 맞춰지고 다음 확정이 옛 값을 되보내지 않는다", async () => {
  let give;
  const app = boot({ rpc: { selector_tools: () => [TOOL], doc_undo: () => new Promise((r) => (give = r)), doc_apply: () => reply(null, { r1: result() }) } });
  await settle();
  app.show(summary("d1", null, [selRegion([{ pin: "load", text: "2000 N" }, { pin: "mode", text: '"b"' }])], { results: { r1: result() } }));
  app.get("undo").onclick();
  await settle();
  typeIn(app, "load", "3000 N"); // undo 응답 전에 load 만 고침
  give(reply(selRegion([{ pin: "load", text: "2000 N" }, { pin: "mode", text: '"a"' }]), { r1: result() }));
  await settle();
  assert.deepEqual(Array.from(app.row("r1").pins, (p) => p.input.value), ["3000 N", '"a"'], "고친 핀은 남고 안 고친 핀은 undo 결과");
  app.fire();
  await settle();
  assert.deepEqual(app.cmds("doc_apply")[0].args.op.inputs, [{ pin: "load", text: "3000 N" }, { pin: "mode", text: '"a"' }]);
});

test("고침 3: 묵은 값·지원 안 함·미완료·오류면 판정 색이 없고 표 값이 흐리며, 완료일 때만 판정 색을 쓴다", () => {
  for (const validity of ["stale", "unsupported", "partial"]) {
    const res = result({ validity }).selector;
    const band = view.drawBand(fakeDoc, null, "t", { text: "적합", selector: res });
    assert.deepEqual(texts(band, "chip c-ok"), [], `${validity}: 녹색 판정 칩 없음`);
    assert.deepEqual(texts(band, "chip c-none"), ["적합"], `${validity}: 중립 색`);
    assert.ok(band.className.split(" ").includes("unsure"), `${validity}: 머리띠가 흐림 표지`);
    assert.ok(view.drawTable(fakeDoc, res.report, validity).className.split(" ").includes("unsure"), `${validity}: 표가 흐림 표지`);
  }
  const ok = result().selector;
  assert.deepEqual(texts(view.drawBand(fakeDoc, null, "t", { text: "적합", selector: ok }), "chip c-ok"), ["적합"]);
  assert.equal(view.drawTable(fakeDoc, ok.report, "complete").className, "sel-table");
});

test("고침 3(화면): 묵은 값 영역의 항목 표도 흐림 표지를 달아 통과로 보이지 않는다", async () => {
  const app = boot({ rpc: { selector_tools: () => [TOOL] } });
  await settle();
  app.show(summary("d1", null, [selRegion()], { results: { r1: result({ validity: "stale" }) } }));
  assert.equal(byClass(app.row("r1").selRes, "sel-table unsure").length, 1);
});

test("고침 4: 확정이 실패하면 이전 결과는 흐린 채 남고 그 영역에 오류가 남으며, 다른 영역 편집 응답은 지우지 않고 그 영역이 다시 성공할 때만 지운다", async () => {
  let fail = true;
  const app = boot({ rpc: { selector_tools: () => [TOOL], doc_apply: (args) => (args.op.op === "set_selector" && fail ? new Error("입력 핀 load: 숫자가 아님") : update(["r1", "r2"], { changed: [], results: {} })) } });
  await settle();
  app.show(summary("d1", null, [selRegion(), { section: "s", id: "r2", kind: "math", source: "x" }], { results: { r1: result() } }));
  const row = app.row("r1");
  typeIn(app, "load", "abc");
  app.fire();
  await settle();
  assert.ok(row.el.className.split(" ").includes("failed"), "이전 결과를 흐리게");
  assert.match(texts(row.body, "sel-fail").join(), /숫자가 아님/);
  assert.deepEqual(texts(row.selTop, "chip c-ok"), ["적합"], "이전 결과는 그대로");
  const other = app.row("r2").input;
  other.value = "y";
  app.leave(other); // 다른 영역의 편집 확정 — 응답이 오면 전역 오류 글을 지운다
  await settle();
  assert.equal(app.cmds("doc_apply").length, 2);
  assert.ok(row.el.className.split(" ").includes("failed"));
  assert.match(texts(row.body, "sel-fail").join(), /숫자가 아님/, "다른 영역의 응답이 이 영역 오류를 지우지 않는다");
  fail = false;
  typeIn(app, "load", "5");
  app.fire();
  await settle();
  assert.ok(!row.el.className.split(" ").includes("failed"));
  assert.deepEqual(texts(row.body, "sel-fail").filter(Boolean), [], "이 영역이 다시 성공하면 지운다");
});

test("고침 6: 엔진 허용 글이 이미 비교 기호로 시작하면 기호를 또 붙이지 않는다", () => {
  const t = view.drawTable(fakeDoc, { items: [
    { key: "a", status: "pass", value_state: "finite", value_text: "1", comparison: "lt", allowed_text: "< 74", unit: "N" },
    { key: "b", status: "pass", value_state: "finite", value_text: "1", comparison: "ge", allowed_text: "≥ 5" },
    { key: "c", status: "pass", value_state: "finite", value_text: "1", comparison: "le", allowed_text: "<= 5" },
    { key: "d", status: "pass", value_state: "finite", value_text: "1", comparison: "le", allowed_text: "5" },
  ] }, "complete");
  assert.deepEqual(texts(t, "sel-allowed"), ["< 74 N", "≥ 5", "<= 5", "≤5"]);
});

// ---- P1 G3 Codex 2차 고침: 칸의 '고친 상태'(edited)는 글 비교가 아니라 칸별 명시 상태 ----
const inputsOf = (app) => app.cmds("doc_apply").map((c) => c.args.op.inputs);

test("2차 1: 확정 응답을 기다리며 이전 값으로 되돌려 쳐도 늦은 응답이 덮지 않고 그 글을 다시 보낸다", async () => {
  let n = 0;
  const app = await open({}, [TOOL], { doc_apply: () => reply(selRegion([{ pin: "load", text: n++ === 0 ? "3000 N" : "2000 N" }]), { r1: result() }) });
  typeIn(app, "load", "3000 N");
  app.fire(); // 확정 1 (2000 → 3000), 응답 전
  const input = typeIn(app, "load", "2000 N"); // 응답 전에 이전 값으로 되돌려 침
  await settle();
  assert.equal(input.value, "2000 N", "늦은 응답(3000)이 칸을 덮지 않는다");
  assert.equal(app.timers().length, 1);
  app.fire();
  await settle();
  assert.deepEqual(inputsOf(app), [[{ pin: "load", text: "3000 N" }], [{ pin: "load", text: "2000 N" }]], "이전 값과 같은 글이라도 Rust 는 3000 이라 다시 보낸다");
  assert.equal(app.row("r1").pins[0].input.value, "2000 N");
});

test("2차 2: 핀을 공백으로 비워 확정 → undo 하면 칸은 Rust 로 복구되고 이어진 blur 가 복구를 취소하지 않는다", async () => {
  const app = await open({}, [TOOL], { doc_apply: () => reply(selRegion([]), { r1: result() }), doc_undo: () => reply(selRegion([{ pin: "load", text: "2000 N" }]), { r1: result() }) });
  const input = typeIn(app, "load", "   ");
  app.leave(input);
  await settle();
  assert.deepEqual(inputsOf(app), [[]], "공백뿐인 칸은 빈 칸");
  assert.equal(input.value, "", "확정이 끝나면 칸은 Rust 판(핀 없음)");
  app.get("undo").onclick();
  await settle();
  assert.equal(app.row("r1").pins[0].input.value, "2000 N");
  app.leave(app.row("r1").pins[0].input); // blur
  await settle();
  assert.equal(app.cmds("doc_apply").length, 1, "복구를 되돌리는 빈 입력을 다시 보내지 않는다");
});

test("2차 2(비교): 글 앞뒤 공백은 비교·전송 모두 잘라 낸다", async () => {
  const app = await open({}, [TOOL], { doc_apply: () => reply(null, { r1: result() }) });
  typeIn(app, "load", " 2000 N "); // Rust 판과 공백만 다르다 — 보낼 것이 없다
  app.fire();
  await settle();
  assert.equal(app.cmds("doc_apply").length, 0);
  typeIn(app, "load", " 3000 N ");
  app.fire();
  await settle();
  assert.deepEqual(inputsOf(app), [[{ pin: "load", text: "3000 N" }]]);
});

test("2차 3: 문서에만 있는 핀을 지우는 undo 를 기다리며 그 핀을 고쳐도 칸과 글이 남고, 계약 밖 키면 오류 표지를 달고 보내지 않는다", async () => {
  let give;
  const app = boot({ rpc: { selector_tools: () => [TOOL], doc_undo: () => new Promise((r) => (give = r)), doc_apply: () => reply(null, { r1: result() }) } });
  await settle();
  app.show(summary("d1", null, [selRegion([{ pin: "load", text: "2000 N" }, { pin: "advanced", text: "1" }])], { results: { r1: result() } }));
  app.get("undo").onclick();
  await settle();
  const typed = typeIn(app, "advanced", "2"); // undo 응답 전에 문서에만 있는 핀을 고침
  give(reply(selRegion([{ pin: "load", text: "2000 N" }]), { r1: result() })); // undo 가 그 핀을 지운다
  await settle();
  const pin = app.row("r1").pins.find((p) => p.pin === "advanced");
  assert.ok(pin, "칸이 사라지지 않는다");
  assert.equal(pin.input.value, "2", "최신 글이 남는다");
  assert.equal(pin.input, typed, "칸을 다시 만들지 않았다");
  assert.ok(pin.input.className.split(" ").includes("bad"), "계약 밖 키라 오류 표지");
  assert.match(pin.unit.textContent, /보낼 수 없음/);
  typeIn(app, "load", "3000 N");
  app.fire();
  await settle();
  assert.deepEqual(inputsOf(app), [[{ pin: "load", text: "3000 N" }]], "계약 밖 칸은 보내지 않는다");
  assert.equal(pin.input.value, "2", "보내지 않았다고 조용히 버리지 않는다");
});

test("2차 4: 확정 실패 뒤 입력을 Rust 값으로 되돌리고 undo 가 성공하면 실패 표지가 지워진다", async () => {
  const app = await open({}, [TOOL], { doc_apply: () => new Error("입력 핀 load: 숫자가 아님"), doc_undo: () => reply(selRegion([{ pin: "load", text: "2000 N" }]), { r1: result() }) });
  const row = app.row("r1");
  typeIn(app, "load", "abc");
  app.fire();
  await settle();
  assert.ok(row.el.className.split(" ").includes("failed"));
  typeIn(app, "load", "2000 N"); // Rust 값으로 복원
  app.get("undo").onclick();
  await settle();
  assert.ok(!row.el.className.split(" ").includes("failed"), "undo 성공이 이 영역 실패 표지를 지운다");
  assert.deepEqual(texts(row.body, "sel-fail").filter(Boolean), []);
  assert.equal(row.pins[0].input.value, "2000 N");
});

test("1차 1(새 구조): 확정 응답이 와도 고치지 않은 칸은 Rust 판으로 맞춰지고, 고친 칸 글만 남아 다음 확정에 실린다", async () => {
  const app = boot({ rpc: { selector_tools: () => [TOOL], doc_apply: () => reply(selRegion([{ pin: "load", text: "3000 N" }, { pin: "mode", text: '"a"' }]), { r1: result() }) } });
  await settle();
  app.show(summary("d1", null, [selRegion([{ pin: "load", text: "2000 N" }, { pin: "mode", text: '"a"' }])], { results: { r1: result() } }));
  typeIn(app, "load", "3000 N");
  app.fire();
  typeIn(app, "mode", '"b"'); // 확정 대기 중 다른 핀을 고침
  await settle();
  assert.deepEqual(Array.from(app.row("r1").pins, (p) => p.input.value), ["3000 N", '"b"'], "응답(mode a)이 고친 칸을 덮지 않는다");
  app.fire();
  await settle();
  assert.deepEqual(inputsOf(app)[1], [{ pin: "load", text: "3000 N" }, { pin: "mode", text: '"b"' }]);
});

// ---- 맨 숫자 칸 글에 칸 단위 붙이기(작업대 칸·터치 자판과 같은 규칙, fields.js unitText 한 벌) ----
const echoDoc = () => (args) => reply(selRegion(args.op.inputs), { r1: result() });
const sentLoad = (app, n = 0) => inputsOf(app)[n].find((i) => i.pin === "load").text;

test("맨 숫자 칸 글: 숫자 핀의 맨 숫자(지수 표기 포함)는 칸 단위를 붙여 보내고, 식·변수·단위 글·고르기 핀은 그대로", async () => {
  for (const [typed, want] of [["28000", "28000 N"], [" 12.5 ", "12.5 N"], ["-3", "-3 N"], [".5", ".5 N"], ["2.1e5", "2.1e5 N"], ["1E-3", "1E-3 N"],
    ["3000 N", "3000 N"], ["2 kN", "2 kN"], ["m*g", "m*g"], ["2*3", "2*3"], ["(5)", "(5)"], ["1e", "1e"], ["5 e", "5 e"]]) {
    const app = await open({}, [TOOL], { doc_apply: echoDoc() });
    typeIn(app, "load", typed);
    app.fire();
    await settle();
    assert.equal(sentLoad(app), want, typed);
  }
  const app = await open({}, [TOOL], { doc_apply: echoDoc() });
  typeIn(app, "mode", "5");
  app.fire();
  await settle();
  assert.equal(inputsOf(app)[0].find((i) => i.pin === "mode").text, "5", "고르기 핀은 단위 없이 그대로");
});

test("맨 숫자 칸 글: 치는 중 응답이 글을 '28 N' 으로 돌려줘도 초점 있는 칸 글은 그대로, 이어 치기·떠나기가 맞게 간다", async () => {
  const app = await open({}, [TOOL], { doc_apply: echoDoc() });
  const input = app.row("r1").pins.find((p) => p.pin === "load").input;
  app.focusIn(input);
  typeIn(app, "load", "28");
  app.fire();
  await settle();
  assert.equal(sentLoad(app, 0), "28 N");
  assert.equal(input.value, "28", "응답이 와도 커서 앞에서 글이 깨지지 않는다");
  typeIn(app, "load", "28000"); // 이어 치기
  app.fire();
  await settle();
  assert.equal(sentLoad(app, 1), "28000 N");
  assert.equal(input.value, "28000");
  assert.equal(app.row("r1").pins[0].edited, false);
  app.leave(input);
  assert.equal(input.value, "28000 N", "초점을 떠나면 문서 글로 맞춘다");
  assert.equal(app.cmds("doc_apply").length, 2, "떠나기가 다시 보내지 않는다");
});

test("맨 숫자 칸 글: 초점 있는 칸이라도 문서 글과 다르면(지우기·다른 글) 문서 글로 맞춘다 — 되돌리기 응답", async () => {
  const app = await open({}, [TOOL], { doc_apply: echoDoc() });
  const input = app.row("r1").pins.find((p) => p.pin === "load").input;
  app.focusIn(input);
  typeIn(app, "load", "28");
  app.fire();
  await settle();
  typeIn(app, "load", ""); // 지움 — 칸을 비워 확정 = 핀 삭제
  app.fire();
  await settle();
  assert.equal(input.value, "", "빈 칸은 빈 채");
  assert.deepEqual(inputsOf(app)[1], []);
  typeIn(app, "load", "7");
  app.fire(); // 예약 확정(초점은 이 칸에 그대로) — Enter 는 다음 칸으로 초점을 옮기므로(감사 2612 지적 13) 초점 있는 칸 길은 예약 확정으로 본다
  await settle();
  assert.equal(sentLoad(app, 2), "7 N");
  assert.equal(input.value, "7");
});

test("맨 숫자 칸 글: 이미 '28000' 으로 저장된 문서는 열기만 해서는 고치지 않고, 다른 칸을 고쳐 확정할 때 단위가 붙는다", async () => {
  const app = boot({ rpc: { selector_tools: () => [TOOL], doc_apply: echoDoc() } });
  await settle();
  app.show(summary("d1", null, [selRegion([{ pin: "load", text: "28000" }, { pin: "mode", text: '"a"' }])], { results: { r1: result() } }));
  const load = app.row("r1").pins[0].input;
  assert.equal(load.value, "28000", "열기만으로 글을 바꾸지 않는다");
  app.focusIn(load);
  app.leave(load); // 떠나기 확정: 바뀐 게 없다
  await settle();
  assert.equal(app.cmds("doc_apply").length, 0, "열고 떠나기만으로 문서가 바뀌지 않는다");
  typeIn(app, "mode", '"b"');
  app.fire();
  await settle();
  assert.deepEqual(inputsOf(app)[0], [{ pin: "load", text: "28000 N" }, { pin: "mode", text: '"b"' }]);
});

test("맨 숫자 칸 글: '28000' 으로 저장돼 오류인 칸에 같은 수를 다시 치면 단위가 붙어 확정된다", async () => {
  const app = boot({ rpc: { selector_tools: () => [TOOL], doc_apply: echoDoc() } });
  await settle();
  app.show(summary("d1", null, [selRegion([{ pin: "load", text: "28000" }])], { results: { r1: result() } }));
  typeIn(app, "load", "28000");
  app.fire();
  await settle();
  assert.deepEqual(inputsOf(app)[0], [{ pin: "load", text: "28000 N" }]);
});

test("검토 3: 펼친 도식이 든 영역의 순서를 바꾸면 줄을 떼기 전에 접어 문맥을 놓는다(떼인 뒤 접으면 md-scene 이 renderer 를 이미 버려 forceContextLoss 를 못 한다)", async () => {
  // 대역: 펼친 도식 핸들. 접힐 때 그 줄이 아직 붙어 있으면 문맥을 놓고(forceContextLoss), 이미 떼였으면 놓지 못한다(실제 md-scene.disconnectedCallback).
  const released = [];
  let app;
  const withScene3d = {
    create: (o) => {
      const h = {
        expanded: true,
        update() {},
        destroy() {},
        collapse() {
          if (!h.expanded) return;
          h.expanded = false;
          const row = [...app.current().rows.values()].find((r) => r.sel3dHost === o.host);
          released.push(row.el.detached ? "떼인 뒤" : "forceContextLoss");
        },
      };
      return h;
    },
  };
  app = boot({ rpc: { selector_tools: () => [{ ...TOOL, scene: { path: "a.json" } }] }, withScene3d });
  await settle();
  app.show(summary("d1", null, [selRegion(), { section: "s", id: "r0", kind: "math", source: "x" }], { results: { r1: result() } }));
  assert.equal(app.row("r1").sel3d.expanded, true);
  // 가짜 DOM 의 조각(fragment)은 붙이는 줄을 옛 부모에서 떼지 않으므로, 떼였다는 표지만 단다(진짜 DOM 은 append 순간 뗀다).
  app.run("{ const mk = document.createDocumentFragment; document.createDocumentFragment = () => { const f = mk(); const add = f.append.bind(f); f.append = (...xs) => (xs.forEach((x) => (x.detached = true)), add(...xs)); return f; }; }");
  app.fn("patch", update(["r0", "r1"]));
  assert.deepEqual(released, ["forceContextLoss"]);
  assert.deepEqual(app.rows().map((el) => el === app.row("r0").el), [true, false], "순서는 바뀐다");
});

test("식 줄(mathbook items[].tex): 수식 그리기가 있으면 식으로, 없으면 엔진 글 그대로", () => {
  const doc = { createElement: () => ({ className: "", children: [], append(...x) { this.children.push(...x); }, setAttribute() {}, set ariaLabel(v) {} }) };
  const report = { items: [{ key: "formula_1", name: "식 1", status: "info", value_state: "unavailable", value_text: "F = m a", tex: "F=ma" }] };
  const cell = (t) => all(t).find((e) => String(e.className).startsWith("sel-value"));
  const plain = cell(view.drawTable(doc, report, "complete"));
  assert.equal(plain.textContent, "F = m a");
  assert.equal(plain.innerHTML, undefined);
  const drawn = cell(view.drawTable(doc, report, "complete", { markup: (t) => `<m>${t}</m>` }));
  assert.equal(drawn.innerHTML, "<m>F=ma</m>");
  assert.equal(drawn.className, "sel-value sel-tex");
  const broken = cell(view.drawTable(doc, report, "complete", { markup: () => { throw new Error("x"); } }));
  assert.equal(broken.textContent, "F = m a");
});

// 선택지가 있는 입력(tool.json options)은 글 칸이 아니라 고르는 칸(콤보박스)으로 그린다. 보이는 글은 라벨, 저장은 식 문법 그대로("…" JSON 글).
const COMBO_TOOL = { ...TOOL, inputs: [TOOL.inputs[0], { key: "mode", kind: "chips", label: "방식", unit: "", value: "any", options: [{ value: "any", label: "전체" }, { value: "rotary", label: "회전" }, { value: "linear", label: "직선" }] }] };
const comboPin = (app) => app.row("r1").pins.find((p) => p.pin === "mode").input;

test("콤보박스: 선택지가 있는 입력은 select 로 그려 라벨을 보이고, 고르면 저장 형식 그대로 보내며, 숫자 입력은 그대로 input", async () => {
  const app = await open({}, [COMBO_TOOL]);
  const row = app.row("r1");
  const sel = comboPin(app);
  assert.equal(typeof sel.choices?.has, "function", "선택 칸(select)");
  assert.equal(row.pins.find((p) => p.pin === "load").input.choices, undefined, "숫자 칸은 글 칸 그대로");
  assert.deepEqual(sel.children.map((o) => [o.value, o.textContent]), [["", "전체"], ['"any"', "전체"], ['"rotary"', "회전"], ['"linear"', "직선"]]);
  assert.equal(sel.attrs["aria-label"], "방식", "이름표와 연결");
  assert.equal(sel.value, "", "저장된 값이 없으면 기본(핀 없음)");
  const def = row.pins.find((p) => p.pin === "mode").def;
  assert.equal(def.textContent, "기본", "'기본' 은 항목 글이 아니라 칸 밖 작은 표지(감사 2612 지적 16)");
  assert.equal(def.hidden, false, "기본값을 고른 동안 보인다");
  sel.value = '"rotary"';
  app.typed(sel);
  assert.equal(def.hidden, true, "다른 값을 고르면 바로 숨는다");
  app.fire();
  await settle();
  assert.deepEqual(inputsOf(app).at(-1), [{ pin: "load", text: "2000 N" }, { pin: "mode", text: '"rotary"' }]);
});

test("콤보박스: 저장된 글이 선택지에 없으면(식·옛 값) 그 글 항목을 더해 잃지 않고, 저장된 선택지는 그 라벨로 고른다", async () => {
  const app = boot({ rpc: { selector_tools: () => [COMBO_TOOL] } });
  await settle();
  app.show(summary("d1", null, [selRegion([{ pin: "mode", text: '"linear"' }, { pin: "load", text: "2000 N" }])], { results: { r1: result() } }));
  assert.equal(comboPin(app).value, '"linear"');
  app.show(summary("d2", null, [selRegion([{ pin: "mode", text: "m1" }])], { results: { r1: result() } }));
  assert.equal(comboPin(app).value, "m1");
  assert.ok(comboPin(app).children.some((o) => o.value === "m1"));
  // 변수·식을 쓴 옛 값도 바꾸지 않고 그 글 그대로 보인다(편집하지 않으면 저장도 그대로).
  app.show(summary("d3", null, [selRegion([{ pin: "mode", text: "pick_mode" }])], { results: { r1: result() } }));
  assert.equal(comboPin(app).value, "pick_mode");
});

// 고른 값을 저장한 글은 패드 평가기가 오류 없이 그 선택지 값으로 읽어야 한다. 패드 식에는 참거짓 리터럴이 없어(`true` 는 이름 → undefined_name) 비교식으로 쓴다.
// 여기서는 저장 글을 작은 기준 해석기로 값으로 되돌려 보고, 같은 글이 실제 평가기를 지나 엔진 입력이 되는 것은 crates/pad-app/tests/selector_edit.rs 가 본다.
const readText = (t) => {
  if (t === "") return null;
  if (t === "1 < 2") return true;
  if (t === "2 < 1") return false;
  if (/^"[^"\\\u0000-\u001f]*"$/.test(t)) return JSON.parse(t);
  const m = /^(-?\d+(?:\.\d+)?)(?: (\S+))?$/.exec(t);
  assert.ok(m, `패드 식으로 읽히지 않는 저장 글: ${t}`);
  return Number(m[1]);
};
// 선택지가 있는 입력의 작은 정의(R0768) — 선정기 저장소에 어떤 도구가 남아 있는지에 기대지 않는다. 문자열(빈칸·한글)·수(단위 있음·없음)·참거짓·null. 값은 모두 지어낸 것.
const CHOICE_INPUTS = [
  { key: "grade", kind: "choice", label: "등급", value: "any", options: [{ value: "any", label: "상관없음" }, { value: "C0", label: "C0 예압" }, { value: "시험 등급 2" }] },
  { key: "angle", kind: "number", label: "각도", unit: "°", value: 90, options: [{ value: 0 }, { value: 90 }, { value: -45.5 }] },
  { key: "count", kind: "int", label: "개수", value: 2, options: [{ value: 2 }, { value: 4 }] },
  { key: "tapped", kind: "choice", label: "탭 가공", value: false, options: [{ value: false, label: "아니오" }, { value: true, label: "예" }] },
  { key: "factor", kind: "choice", label: "계수", value: null, options: [{ value: null, label: "자동" }, { value: 1.5 }] },
];

test("콤보박스: 선택지 입력마다 저장 글이 오류 없는 식이고 그 선택지 값으로 되읽힌다(문자열·수·참거짓·null)", async () => {
  const seen = { string: 0, number: 0, boolean: 0, null: 0 };
  const tool = { id: "ballscrew", title: "시험 도구", maker: "x", status: "검증 완료", inputs: CHOICE_INPUTS };
  const app = boot({ rpc: { selector_tools: () => [tool] } });
  await settle();
  app.show(summary("d1", null, [selRegion([])], { results: { r1: result() } }));
  for (const spec_in of CHOICE_INPUTS) {
    const sel = app.row("r1").pins.find((p) => p.pin === spec_in.key).input;
    const opts = sel.children.map((o) => o.value);
    assert.equal(new Set(opts).size, opts.length, `${spec_in.key}: 항목 글이 겹침`);
    const read = opts.map(readText);
    for (const o of spec_in.options) {
      const reachable = o.value !== null || spec_in.value === null; // null 은 빈 글(= 기본값)뿐이라 기본값이 null 일 때만 고를 수 있다
      if (!reachable) continue;
      seen[o.value === null ? "null" : typeof o.value]++;
      assert.ok(read.some((v) => v === o.value), `${spec_in.key}: 선택지 ${JSON.stringify(o.value)} 를 저장한 글이 없다 (${opts.join(" | ")})`);
    }
    // 고르면 그 글 그대로 보낸다
    const last = sel.children.at(-1);
    if (last.value !== "") {
      sel.value = last.value;
      app.typed(sel);
      app.fire();
      await settle();
      assert.equal(inputsOf(app).at(-1).find((p) => p.pin === spec_in.key).text, last.value);
    }
  }
  for (const k of Object.keys(seen)) assert.ok(seen[k] > 0, `${k} 선택지를 시험하지 못했다`);
});

// 종류가 쥔 자원(펼쳐보기의 IntersectionObserver)은 영역이 사라지는 길(영역 지움·문서 바꿈·닫기·가상화 접기)에서 종류의 drop 으로 놓는다.
const spyApp = async (extra = {}) => {
  const app = boot(extra);
  await settle();
  app.run(`window.padKinds.register("spy", { draw(row) { row.mode = "keep"; }, drop(row) { (window.__drops ||= []).push(row.view.id); } })`);
  app.show(summary("d1", null, [{ section: "s", id: "r1", kind: "spy", spec: {} }]));
  return app;
};
const dropped = (app) => Array.from(app.run("window.__drops || []"));

test("종류 drop: 영역을 지우면 그 영역만 drop 이 불린다", async () => {
  const app = await spyApp();
  assert.deepEqual(dropped(app), []);
  app.fn("patch", update([]), null);
  assert.deepEqual(dropped(app), ["r1"]);
});

test("종류 drop: 다른 문서로 바꾸거나 문서를 닫으면 떠나는 문서의 영역에 drop 이 불린다", async () => {
  const app = await spyApp();
  app.show(summary("d2", null, []));
  assert.deepEqual(dropped(app), ["r1"]);
});

// ---- R-sel-refs-fold: 항목 표 출처 칩은 접혀 있고 '출처 N' 단추를 눌러야 보인다 ----
const TWO_REFS = [REF, { formula_id: "A15-40-(18)", page_pdf: 40, page_printed: "A15-40" }];
const foldResult = () => result({}, { items: [{ ...ITEM, source_refs: TWO_REFS }, { ...ITEM, key: "bare", name: "수명 둘", source_refs: [] }] });
const foldOpen = async () => {
  const app = boot({ rpc: { selector_tools: () => [TOOL] } });
  await settle();
  app.show(summary("d1", null, [selRegion()], { results: { r1: foldResult() } }));
  return app;
};
const foldOf = (app) => byClass(app.row("r1").selRes, "sel-ref-fold");

test("출처 접기: 출처 있는 줄에만 '출처 N' 접힘 단추가 있고 기본은 접힘, 출처 없는 줄은 칸만 남고 단추가 없다", async () => {
  const app = await foldOpen();
  const folds = foldOf(app);
  assert.equal(folds.length, 1, "출처 없는 줄에는 단추 없음");
  assert.equal(folds[0].open, false);
  assert.deepEqual(texts(folds[0], "sel-ref-sum"), ["출처 2"]);
  assert.equal(byClass(app.row("r1").selRes, "sel-refs").length, 2, "출처 칸은 두 줄 다 남긴다");
});

test("출처 접기: 누르면 펼쳐지고 펼친 상태가 다시 그려도(응답이 와도) 유지된다", async () => {
  const app = await foldOpen();
  const row = app.row("r1");
  const f = foldOf(app)[0];
  f.open = true;
  f.listeners.toggle();
  app.fn("setResult", row, foldResult());
  assert.equal(foldOf(app)[0].open, true, "다시 그려도 펼침");
  assert.equal(foldOf(app).length, 1);
  const g = foldOf(app)[0];
  g.open = false;
  g.listeners.toggle();
  app.fn("setResult", row, foldResult());
  assert.equal(foldOf(app)[0].open, false);
});

test("출처 접기: 접힘 단추는 쓰는 쪽이 fold 를 줄 때만(직접 호출은 칩을 다 그린다)", () => {
  const plain = view.drawTable(fakeDoc, { items: [{ key: "a", status: "pass", source_refs: TWO_REFS }] }, "complete");
  assert.equal(byClass(plain, "sel-ref-fold").length, 0);
  assert.equal(byClass(plain, "ref").length, 2);
});

test("출처 접기: 열쇠는 key 와 이름을 합쳐 쓰고(자리 번호 열쇠가 표가 바뀌면 다른 줄), 둘 다 없으면 펼침을 기억하지 않고, 단추 이름에 항목 이름이 든다", async () => {
  const app = await foldOpen();
  const row = app.row("r1");
  const draw = (item) => app.fn("setResult", row, result({}, { items: [{ ...ITEM, source_refs: TWO_REFS, ...item }] }));
  draw({ key: "cell_0_1", name: "가" });
  const f = foldOf(app)[0];
  f.open = true;
  f.listeners.toggle();
  draw({ key: "cell_0_1", name: "가" });
  assert.equal(foldOf(app)[0].open, true, "같은 열쇠·이름은 유지");
  assert.equal(byClass(foldOf(app)[0], "sel-ref-sum")[0].ariaLabel, "가 출처 2");
  draw({ key: "cell_0_1", name: "나" });
  assert.equal(foldOf(app)[0].open, false, "같은 자리에 다른 항목이 오면 접힘");
  draw({ key: "", name: "" });
  const g = foldOf(app)[0];
  assert.equal(g.listeners.toggle, undefined, "열쇠가 없으면 접힘 상태를 듣지 않는다");
  g.open = true;
  draw({ key: "", name: "" });
  assert.equal(foldOf(app)[0].open, false, "열쇠가 없으면 기억하지 않는다");
});
