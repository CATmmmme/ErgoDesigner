// 계산 도구 구조 그림(R-toolfigs) 화면 시험: 도구마다 한 번 selector_figure 를 불러 입력 칸 아래 '구조 그림' 접힘 칸에 보인다.
// boot(DOM·IPC·가짜 타이머)는 web_app.test.js 의 것을 그대로 쓴다(selector_region.test.js 와 같은 방식). 실제 WebView2 가 아니다(실제 배치·색은 browser_smoke.mjs 52l).
// 실행: node --test crates/pad-app/tests/tool_figure.test.js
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

// 선정기 볼나사 구조 그림(우리가 그린 그림)을 묶은 꼴(figure.json) — 제목·캡션·svg 그대로.
const FIGURE_TEXT = fs.readFileSync(path.join(__dirname, "fixtures/toolfig/ballscrew_figure.json"), "utf8");
const FIGURE = JSON.parse(FIGURE_TEXT);

const TOOL = { id: "ballscrew", title: "볼나사", maker: "NSK", status: "검증 완료", inputs: [{ key: "load", kind: "number", label: "축방향 하중", unit: "N", value: 1000 }] };
const ITEM = { key: "life", name: "수명", status: "pass", status_label: "통과", unit: "h", value_state: "finite", value_text: "12000", comparison: "ge", allowed_text: "10000" };
const result = () => ({ text: "적합", selector: { validity: "complete", verdict: "pass", complete: true, verdict_label: "적합", verdict_color: "ok", report: { items: [ITEM] } } });
const region = (id = "r1", tool = "ballscrew") => ({ section: "s", id, kind: "selector", selector: { tool_id: tool, inputs: [{ pin: "load", text: "2000 N" }], options: {}, selection: null, pins: {} } });

// 진짜 DOMParser 대역(handbook_card.test.js 와 같은 작은 XML 읽개)과 SVG 요소를 만들 createElementNS — boot 의 가짜 DOM 에는 둘 다 없다.
function parseXml(text) {
  const stack = [{ nodeType: 9, childNodes: [] }];
  for (const m of text.matchAll(/<(\/?)([A-Za-z][\w:-]*)((?:\s+[^\s=>]+="[^"]*")*)\s*(\/?)>|([^<]+)/g)) {
    if (m[5] !== undefined) { stack.at(-1).childNodes.push({ nodeType: 3, nodeValue: m[5] }); continue; }
    if (m[1]) { stack.pop(); continue; }
    const attributes = [...m[3].matchAll(/([^\s=]+)="([^"]*)"/g)].map((x) => ({ name: x[1], value: x[2] }));
    const node = { nodeType: 1, localName: m[2], attributes, childNodes: [] };
    stack.at(-1).childNodes.push(node);
    if (!m[4]) stack.push(node);
  }
  return stack[0].childNodes[0];
}
class FakeParser { parseFromString(t) { return { documentElement: parseXml(t) }; } }

const all = (el, out = []) => (out.push(el), (el.children || []).forEach((c) => all(c, out)), out);
const byClass = (el, cls) => all(el).filter((e) => String(e.className).split(" ").includes(cls) || e.attrs?.class?.split(" ").includes(cls));

async function open({ figure = () => FIGURE_TEXT, tools = [TOOL], regions = [region()], svg = true } = {}) {
  const calls = [];
  const app = boot({ rpc: { selector_tools: () => tools, selector_figure: (args) => (calls.push(args), figure(args)) } });
  if (svg) {
    const win = app.run("window");
    win.DOMParser = FakeParser;
    app.document.createElementNS = (ns, tag) => {
      const e = app.document.createElement(tag);
      e.localName = tag;
      return e;
    };
    app.document.createTextNode = (text) => Object.assign(app.document.createElement("#text"), { textContent: text });
  }
  await settle();
  app.show(summary("d1", null, regions, { results: Object.fromEntries(regions.map((r) => [r.id, result()])) }));
  await settle(); // selector_figure 응답
  return { app, calls };
}

test("regression: 선정기 영역은 도식 → 입력칸 → 결과 요약 → 긴 목록(후보 목록) 차례(문서 순서 = Tab 차례)", async () => {
  const { app } = await open();
  const row = app.row("r1");
  const order = [];
  const walk = (n) => { order.push(n); (n.children ?? []).forEach(walk); };
  walk(row.body);
  const at = [row.selTop, row.sel3dHost, row.selForm, row.selRes, row.partBox].map((n) => order.indexOf(n));
  assert.ok(at[0] >= 0 && at.every((v, i) => i === 0 || v > at[i - 1]), `머리띠 → 도식 → 입력칸 → 결과 → 후보 목록: ${at}`);
});

test("그림이 있는 도구: 입력 칸 위 '구조 그림' 접힘 칸에 그림과 캡션이 보이고 기본은 펼침", async () => {
  const { app, calls } = await open();
  const row = app.row("r1");
  assert.deepEqual(JSON.parse(JSON.stringify(calls)), [{ tool: "ballscrew" }], "도구마다 한 번");
  assert.equal(row.selFig.hidden, false);
  assert.equal(row.selFig.open, true, "기본 펼침");
  assert.deepEqual(row.selSide.children, [row.selFig, row.selForm], "구조 그림이 입력 칸 바로 위(같은 왼쪽 묶음)");
  assert.deepEqual(row.selMain.children, [row.sel3dHost, row.selSide, row.selCalc, row.selOut], "3D 도식 → 구조 그림·입력 → (계산 칸, 없으면 숨김) → 결과");
  assert.deepEqual(row.selOut.children, [row.selEv, row.selRes, row.selTail], "조건 줄 → 결과 요약 → 후보 그래프·후보 목록(긴 목록)");
  assert.equal(row.selFig.children[0].textContent, "구조 그림");
  const svg = byClass(row.selFigBody, "mf-svg")[0];
  assert.ok(svg, "sanitizeSvg 가 만든 svg");
  assert.match(String(svg.attrs.class), /hb-svg/, "편람 카드와 같은 sanitizeSvg 길");
  assert.equal(svg.attrs["aria-label"], FIGURE.title);
  assert.ok(byClass(row.selFigBody, "mf").length === 1, "색 토큰을 거는 .mf 그릇");
  assert.deepEqual(byClass(row.selFigBody, "sel-fig-cap").map((p) => p.textContent), [FIGURE.caption]);
});

test("다시 그려도 있던 노드를 쓰고(깜박임 없음) 접힘은 줄이 기억하며 selector_figure 는 다시 부르지 않는다", async () => {
  const { app, calls } = await open();
  const row = app.row("r1");
  const svg = byClass(row.selFigBody, "mf-svg")[0];
  row.selFig.open = false;
  row.selFig.listeners.toggle();
  app.fn("paintSel", row);
  app.fn("paintSel", row);
  assert.equal(byClass(row.selFigBody, "mf-svg")[0], svg, "같은 노드");
  assert.equal(row.selFig.open, false, "접은 채");
  assert.equal(row.figOpen, false);
  assert.equal(calls.length, 1, "다시 그려도 한 번");
});

test("가상화로 줄이 비워진 뒤 늦게 온 toggle 도 던지지 않고 접힘을 기억한다(보드 1단계 200장 판에서 잡힘)", async () => {
  const { app } = await open();
  const row = app.row("r1");
  const fig = row.selFig;
  fig.open = false;
  row.selFig = null; // 가상화가 비운 꼴(app.js 줄 비우기 목록)
  assert.doesNotThrow(() => fig.listeners.toggle());
  assert.equal(row.figOpen, false);
});

test("계산이 오류여도 그림은 남는다", async () => {
  const { app } = await open();
  const row = app.row("r1");
  row.result = { error: "엔진이 응답하지 않음" };
  app.fn("paintSel", row);
  assert.equal(row.selFig.hidden, false);
  assert.equal(byClass(row.selFigBody, "mf-svg").length, 1);
});

test("같은 도구의 영역이 여럿이어도 selector_figure 는 한 번, 영역마다 제 그림 노드", async () => {
  const { app, calls } = await open({ regions: [region("r1"), region("r2")] });
  assert.equal(calls.length, 1);
  const [x, y] = ["r1", "r2"].map((id) => byClass(app.row(id).selFigBody, "mf-svg")[0]);
  assert.ok(x && y && x !== y, "한 노드를 두 곳에 붙이지 않는다");
});

for (const [name, figure] of [
  ["그림 없음(null)", () => null],
  ["명령 실패", () => new Error("그림 파일이 묶음 목록과 다름")],
  ["JSON 이 아님", () => "{"],
  ["svg 없음", () => JSON.stringify({ title: "t", caption: "c" })],
  ["캡션 없음", () => JSON.stringify({ title: "t", svg: "<svg/>" })],
]) {
  test(`${name}: 칸 자체를 그리지 않는다(숨김·빈 칸)`, async () => {
    const row = (await open({ figure })).app.row("r1");
    assert.equal(row.selFig.hidden, true);
    assert.equal(row.selFigBody.children.length, 0);
  });
}

test("svg 를 걸러내지 못하는 환경(DOMParser 없음)이어도 그림만 빠지고 영역은 그대로", async () => {
  const row = (await open({ svg: false })).app.row("r1");
  assert.equal(row.selFig.hidden, true);
  assert.equal(byClass(row.selRes, "sel-kpi").length + byClass(row.selRes, "sel-more").length > 0, true, "결과는 그려졌다");
});

test("팩을 넣거나 지워 도구 목록이 바뀌면 그림을 다시 받는다(없어지면 칸이 사라진다)", async () => {
  let text = FIGURE_TEXT;
  const { app, calls } = await open({ figure: () => text });
  const row = app.row("r1");
  assert.equal(row.selFig.hidden, false);
  text = null; // 팩을 지운 뒤
  app.fn("useTools", [TOOL]);
  await settle();
  assert.equal(calls.length, 2, "비운 뒤 다시 받는다");
  assert.equal(row.selFig.hidden, true, "그림이 없어지면 칸도 없다");
  text = FIGURE_TEXT; // 다시 넣은 뒤
  app.fn("useTools", [TOOL]);
  await settle();
  assert.equal(row.selFig.hidden, false);
  assert.equal(calls.length, 3);
});

test("받는 중에는 있던 칸을 그대로 둔다(팩을 바꿀 때 깜박이지 않음)", async () => {
  const { app } = await open();
  const row = app.row("r1");
  const svg = byClass(row.selFigBody, "mf-svg")[0];
  const rpcCalls = app.cmds("selector_figure").length;
  app.fn("useTools", [TOOL]); // 비우고 다시 받는 중(응답은 settle 때 온다)
  assert.equal(row.selFig.hidden, false, "응답 전에는 그대로");
  assert.equal(byClass(row.selFigBody, "mf-svg")[0], svg);
  await settle();
  assert.equal(app.cmds("selector_figure").length, rpcCalls + 1);
  assert.notEqual(byClass(row.selFigBody, "mf-svg")[0], svg, "새로 받은 그림은 새 노드(한 번만 바뀐다)");
});

test("도구 이름이 모르는 도구(지원 안 함)는 그림을 부르지 않는다", async () => {
  const { app, calls } = await open({ regions: [region("r1", "gone")] });
  assert.equal(calls.length, 0);
  assert.equal(app.row("r1").selFig.hidden, true);
});

const TOOL_B = { ...TOOL, id: "lmguide", title: "리니어 가이드" };
const toB = (app) => app.fn("patch", update(["r1"], { changed: [region("r1", "lmguide")], results: { r1: result() } }));

test("같은 영역의 도구가 A→B 로 바뀌면 B 그림을 받기 전에는 A 의 그림·캡션이 남지 않는다(칸을 숨긴다)", async () => {
  let release;
  const { app } = await open({ tools: [TOOL, TOOL_B], figure: ({ tool }) => (tool === "ballscrew" ? FIGURE_TEXT : new Promise((r) => (release = r))) });
  const row = app.row("r1");
  assert.equal(row.selFig.hidden, false);
  toB(app);
  assert.equal(row.selFig.hidden, true, "B 의 그림이 오기 전");
  assert.equal(row.selFigBody.children.length, 0, "A 의 그림·캡션이 없다");
  release(JSON.stringify({ ...FIGURE, title: "B 그림", caption: "B 캡션" }));
  await settle();
  assert.equal(row.selFig.hidden, false);
  assert.deepEqual(byClass(row.selFigBody, "sel-fig-cap").map((p) => p.textContent), ["B 캡션"]);
});

test("명령이 실패하면 맡기지 않고 다음에 다시 부른다(성공하면 그림이 선다), 실패가 되풀이돼도 같은 세대에서는 한 번만 다시 부른다", async () => {
  let fail = true;
  const { app, calls } = await open({ figure: () => (fail ? new Error("일시 오류") : FIGURE_TEXT) });
  const row = app.row("r1");
  assert.equal(row.selFig.hidden, true);
  assert.equal(calls.length, 1);
  fail = false;
  app.fn("patch", update(["r1"], { changed: [region("r1")], results: { r1: result() } })); // 다시 그리기
  await settle();
  assert.equal(calls.length, 2, "실패는 맡지 않아 다시 부른다");
  assert.equal(row.selFig.hidden, false);
});

test("실패가 계속되면 같은 세대에서 다시 부르는 것은 한 번뿐(그리기마다 부르지 않는다), 팩을 바꾸면(세대가 바뀌면) 다시 부른다", async () => {
  const { app, calls } = await open({ figure: () => new Error("계속 실패") });
  for (let i = 0; i < 4; i++) {
    app.fn("patch", update(["r1"], { changed: [region("r1")], results: { r1: result() } }));
    await settle();
  }
  assert.equal(calls.length, 2, "처음 1 + 다시 1");
  app.fn("useTools", [TOOL]);
  await settle();
  assert.equal(calls.length, 3, "세대가 바뀌면 다시");
});
