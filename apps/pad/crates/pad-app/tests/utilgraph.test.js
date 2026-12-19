// 셀렉터 영역 '후보 그래프' 화면 시험(R-pad-utilgraph, W3-14·X17): 단추 → selector_candidates → drawUtilGraph, 후보 그래프가 없는 도구는 단추 없음, 입력이 바뀌면 낡음 글, 실패 글.
// boot(DOM·IPC·가짜 타이머)는 web_app.test.js 의 것을 그대로 쓴다(selector_region.test.js 와 같은 방식). 실제 WebView2·실제 엔진이 아니다 — Rust 쪽은 utilgraph.rs.
// 실행: node --test crates/pad-app/tests/utilgraph.test.js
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

const TOOL = { id: "ballscrew", title: "볼나사", maker: "NSK", status: "검증 완료", cand_graph: true, inputs: [{ key: "load", kind: "number", label: "축방향 하중", unit: "N", value: 1000 }] };
const PLAIN = { ...TOOL, id: "plain", title: "그래프 없는 도구", cand_graph: undefined };
const ITEM = { key: "life", name: "수명", status: "pass", status_label: "통과", unit: "h", value_state: "finite", value_text: "12000", comparison: "ge", allowed_text: "10000" };
const SENT = { load: 2000 };
const result = (inputs = SENT) => ({ text: "적합", selector: { validity: "complete", verdict: "pass", complete: true, verdict_label: "적합", verdict_color: "ok", report: { items: [ITEM] }, inputs } });
const selRegion = (tool = "ballscrew", text = "2000 N") => ({ section: "s", id: "r1", kind: "selector", selector: { tool_id: tool, inputs: [{ pin: "load", text }], options: {}, selection: null, pins: {} } });
const POINTS = [
  { label: "BS-A", graph: { state: "point", y: 0.42, reason: "" } },
  { label: "BS-B", graph: { state: "point", y: 1.31, reason: "" } },
  { label: "BS-C", graph: { state: "unsupported", y: null, reason: "사용률을 정할 수 없어요." } },
];
const REPLY = { input: SENT, points: POINTS };

const all = (el, out = []) => (out.push(el), (el.children || []).forEach((c) => all(c, out)), out);
const byClass = (el, cls) => all(el).filter((e) => cls.split(" ").every((c) => String(e.className).split(" ").includes(c)));
const texts = (el, cls) => byClass(el, cls).map((e) => e.textContent);

async function open({ tool = TOOL, region = selRegion(tool.id), res = result(), rpc = {} } = {}) {
  const app = boot({ rpc: { selector_tools: () => [tool], ...rpc } });
  await settle();
  app.show(summary("d1", null, [region], { results: { r1: res } }));
  return app;
}
const press = async (app) => {
  const row = app.row("r1");
  row.graphBtn.listeners.click();
  await settle();
  return row;
};
const edited = (app, text) => {
  const p = app.row("r1").pins.find((x) => x.pin === "load");
  p.input.value = text;
  app.typed(p.input);
  app.fire();
};

test("단추: 후보 그래프를 그리는 도구에만 보이고, 접힘이 기본이며, 열기·그리기는 엔진을 부르지 않는다", async () => {
  const app = await open({ rpc: { selector_candidates: () => REPLY } });
  const row = app.row("r1");
  assert.equal(row.graphBtn.hidden, false);
  assert.equal(row.graphBtn.textContent, "후보 그래프");
  assert.equal(row.graphBtn.attrs["aria-expanded"], "false");
  assert.equal(row.graphPanel.hidden, true, "접힘이 기본");
  assert.equal(app.cmds("selector_candidates").length, 0, "열기·재계산은 후보를 부르지 않는다");
  assert.ok(byClass(row.selTail, "sel-graph-toggle").length === 1 && row.selTail.children.includes(row.graphBox), "긴 목록이라 결과 아래 꼬리 줄(sel-tail)에 둔다");
  // 후보 그래프가 없는 도구(엔진이 unknown_tool 로 답할 도구)는 단추가 안 보인다.
  const plain = await open({ tool: PLAIN, region: selRegion("plain") });
  assert.equal(plain.row("r1").graphBtn.hidden, true);
  assert.equal(plain.cmds("selector_candidates").length, 0);
});

test("누르면 영역 id 로 selector_candidates 를 부르고 계산 중 글 → drawUtilGraph 그래프, 다시 누르면 접힌다", async () => {
  let release;
  const gate = new Promise((r) => (release = r));
  const app = await open({ rpc: { selector_candidates: () => gate } });
  const row = app.row("r1");
  row.graphBtn.listeners.click();
  assert.deepEqual(texts(row.graphPanel, "sel-graph-note"), ["계산 중…"]);
  assert.equal(row.graphPanel.hidden, false);
  assert.equal(row.graphBtn.attrs["aria-expanded"], "true");
  release(REPLY);
  await settle();
  assert.deepEqual(app.cmds("selector_candidates").map((c) => c.args), [{ id: "d1", region: "r1" }]);
  assert.deepEqual(texts(row.graphPanel, "sel-graph-note"), [], "계산 중 글은 그래프로 바뀐다");
  assert.deepEqual(texts(row.graphPanel, "sel-graph-label"), ["BS-A", "BS-B", "BS-C"]);
  assert.deepEqual(texts(row.graphPanel, "sel-graph-y"), ["0.42", "1.31", "사용률을 정할 수 없어요."]);
  assert.equal(byClass(row.graphPanel, "sel-graph-bar ok").length, 1);
  assert.equal(byClass(row.graphPanel, "sel-graph-bar over").length, 1);
  // 영역 결과(표)는 그대로.
  assert.deepEqual(texts(row.selRes, "sel-name"), ["수명"]);
  // 열린 단추를 다시 누르면 접힌다(엔진은 다시 부르지 않는다).
  row.graphBtn.listeners.click();
  assert.equal(row.graphPanel.hidden, true);
  assert.equal(row.graphBtn.attrs["aria-expanded"], "false");
  assert.equal(app.cmds("selector_candidates").length, 1);
});

test("실패하면 오류 글(알림 역할)만 보이고 영역 결과·판정은 그대로이며, 다시 누르면 다시 구한다", async () => {
  let fail = true;
  const app = await open({ rpc: { selector_candidates: () => (fail ? new Error("셀렉터 계산 시간 초과") : REPLY) } });
  const row = await press(app);
  const note = byClass(row.graphPanel, "sel-graph-note")[0];
  assert.equal(note.textContent, "후보 그래프를 구하지 못했습니다: Error: 셀렉터 계산 시간 초과");
  assert.equal(note.attrs.role, "alert");
  assert.equal(byClass(row.graphPanel, "sel-graph").length, 0);
  assert.deepEqual(texts(row.selTop, "chip c-ok"), ["적합"], "영역 판정은 그대로");
  assert.deepEqual(texts(row.selRes, "sel-name"), ["수명"]);
  assert.equal(row.el.className, "region sel", "영역 전체의 실패 표시(failed)는 켜지 않는다");
  fail = false;
  await press(app);
  assert.deepEqual(texts(row.graphPanel, "sel-graph-label"), ["BS-A", "BS-B", "BS-C"]);
  assert.equal(app.cmds("selector_candidates").length, 2);
});

test("입력을 확정하면(응답의 입력이 달라지면) 낡음 글, 다시 누르면 새 입력의 그래프", async () => {
  const NEW = { load: 3000 };
  let calls = 0;
  const app = await open({
    rpc: {
      selector_candidates: () => (++calls === 1 ? REPLY : { input: NEW, points: [POINTS[0]] }),
      doc_apply: () => update(["r1"], { changed: ["r1"], results: { r1: result(NEW) } }),
    },
  });
  const row = await press(app);
  assert.equal(byClass(row.graphPanel, "sel-graph-row").length, 3);
  edited(app, "3000 N");
  await settle();
  assert.deepEqual(texts(row.graphPanel, "sel-graph-note"), ["입력이 바뀜 — 다시 누르세요"]);
  assert.equal(byClass(row.graphPanel, "sel-graph").length, 0, "낡은 그래프는 지운다");
  assert.equal(row.graphPanel.hidden, false);
  await press(app);
  assert.deepEqual(texts(row.graphPanel, "sel-graph-label"), ["BS-A"]);
  assert.deepEqual(texts(row.graphPanel, "sel-graph-note"), []);
});

test("응답이 오기 전에 입력이 이미 바뀌었으면 그리지 않고 낡음 글", async () => {
  const NEW = { load: 3000 };
  const app = await open({ rpc: { selector_candidates: () => ({ input: SENT, points: POINTS }), doc_apply: () => update(["r1"], { changed: ["r1"], results: { r1: result(NEW) } }) } });
  const row = app.row("r1");
  row.result = result(NEW); // 화면은 이미 새 입력의 결과를 받았다(Rust 가 옛 입력으로 후보를 구한 경쟁)
  row.graphBtn.listeners.click();
  await settle();
  assert.deepEqual(texts(row.graphPanel, "sel-graph-note"), ["입력이 바뀜 — 다시 누르세요"]);
  assert.equal(byClass(row.graphPanel, "sel-graph").length, 0);
});

test("계산 중에 접으면 늦은 응답은 버린다", async () => {
  let release;
  const app = await open({ rpc: { selector_candidates: () => new Promise((r) => (release = r)) } });
  const row = app.row("r1");
  row.graphBtn.listeners.click();
  row.graphBtn.listeners.click(); // 접기
  assert.equal(row.graphPanel.hidden, true);
  release(REPLY);
  await settle();
  assert.equal(row.graphPanel.hidden, true, "늦은 응답이 접힌 그릇을 다시 열지 않는다");
  assert.equal(byClass(row.graphPanel, "sel-graph").length, 0);
});

test("엔진에 보낸 입력이 없는 영역(오류 결과)은 단추를 누를 수 없고, 후보가 없으면 그 글", async () => {
  const app = await open({ res: { error: "엔진이 거절함", origin: "r1" }, rpc: { selector_candidates: () => ({ input: SENT, points: [] }) } });
  const row = app.row("r1");
  assert.equal(row.graphBtn.hidden, false);
  assert.equal(row.graphBtn.disabled, true);
  const ok = await open({ rpc: { selector_candidates: () => ({ input: SENT, points: [] }) } });
  const r2 = await press(ok);
  assert.deepEqual(texts(r2.graphPanel, "sel-graph-note"), ["후보가 없습니다"]);
});

// ---- 2차(Codex 1회차): 낡은 입력·바뀐 팩으로 구한 그래프를 정상 그래프로 보이지 않게 ----
const STALE_NOTE = ["입력이 바뀜 — 다시 누르세요"];

test("2차 1번: 계산하지 않은 편집이 있어 Rust 가 stale_input 으로 거절하면 오류가 아니라 낡음 글(알림 아님)", async () => {
  let stale = true;
  const app = await open({ rpc: { selector_candidates: () => (stale ? new Error("stale_input: 입력이 바뀜 — 계산하지 않은 편집이 있습니다. 먼저 계산하세요") : REPLY) } });
  const row = await press(app);
  assert.deepEqual(texts(row.graphPanel, "sel-graph-note"), STALE_NOTE);
  assert.equal(byClass(row.graphPanel, "sel-graph-note")[0].attrs.role, "status");
  assert.equal(byClass(row.graphPanel, "sel-graph").length, 0);
  stale = false;
  await press(app); // 계산한 뒤 다시 누르면 구한다
  assert.deepEqual(texts(row.graphPanel, "sel-graph-label"), ["BS-A", "BS-B", "BS-C"]);
});

test("2차 1번: 열려 있던 그래프도 수동 모드에서 편집이 쌓였다는 응답(calc.stale)이 오면 낡음 글로 바뀐다", async () => {
  const app = await open({
    rpc: {
      selector_candidates: () => REPLY,
      doc_apply: () => update(["r1"], { changed: [], results: {}, calc: { auto: false, stale: true } }), // 결과는 그대로(수동 모드)
    },
  });
  const row = await press(app);
  assert.equal(byClass(row.graphPanel, "sel-graph-row").length, 3);
  edited(app, "3000 N");
  await settle();
  assert.deepEqual(texts(row.graphPanel, "sel-graph-note"), STALE_NOTE);
  assert.equal(byClass(row.graphPanel, "sel-graph").length, 0);
});

test("2차 1번: 후보를 기다리는 중에 편집이 쌓이면(calc.stale) 늦게 온 응답은 버리고 낡음 글", async () => {
  let release;
  const app = await open({
    rpc: {
      selector_candidates: () => new Promise((r) => (release = r)),
      doc_apply: () => update(["r1"], { changed: [], results: {}, calc: { auto: false, stale: true } }),
    },
  });
  const row = app.row("r1");
  row.graphBtn.listeners.click();
  edited(app, "3000 N");
  await settle();
  release(REPLY);
  await settle();
  assert.deepEqual(texts(row.graphPanel, "sel-graph-note"), STALE_NOTE);
  assert.equal(byClass(row.graphPanel, "sel-graph").length, 0);
});

test("2차 3번: 후보를 기다리는 중에 팩 교체로 도구 목록이 바뀌면 늦게 온 옛 응답은 그리지 않는다", async () => {
  let release;
  let tools = [TOOL];
  const app = await open({ rpc: { selector_tools: () => tools, selector_candidates: () => new Promise((r) => (release = r)), pack_import_many: () => ({ lines: [{ file: "p.odpack", name: "p", title: "P", version: "1", status: "installed", tools: 1, replaced: true, superseded: [] }], removed: [], counts: { installed: 1, unchanged: 0, failed: 0, removed: 0 } }) } });
  const row = app.row("r1");
  row.graphBtn.listeners.click();
  tools = [{ ...TOOL }];
  await app.get("pack-import").onclick();
  await settle();
  release({ input: SENT, points: [{ label: "OLD", graph: { state: "point", y: 0.5, reason: "" } }] });
  await settle();
  assert.equal(byClass(row.graphPanel, "sel-graph").length, 0, "옛 응답이 그려지지 않는다");
  assert.deepEqual(texts(row.graphPanel, "sel-graph-note"), STALE_NOTE);
});
