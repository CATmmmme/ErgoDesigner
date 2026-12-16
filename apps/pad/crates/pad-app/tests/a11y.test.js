// 접근성 기초 시험(2026-11-08): 문서 영역의 역할·이름, 결과의 생중계(aria-live), 판정 칩 글, 표 머리 범위. 가짜 DOM(web_app.test.js 의 boot) 위에서 속성만 본다.
// 메뉴 키 이동·Tab 순서는 진짜 DOM 이 필요해 browser_smoke.mjs 19~20 이 본다.
// 실행: node --test crates/pad-app/tests/a11y.test.js
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");

const source = fs.readFileSync(path.join(__dirname, "web_app.test.js"), "utf8");
const a = source.indexOf("const SRC =");
const b = source.indexOf('test("저장 대화상자', a);
assert.ok(a >= 0 && b > a, "web_app.test.js 에서 boot 구간을 못 찾음");
const { boot, summary, update, settle } = new Function("fs", "path", "vm", "__dirname", `${source.slice(a, b)}\nreturn { boot, summary, update, settle };`)(fs, path, vm, __dirname);
const view = require("../web/selectorview.js");

const math = (id, source = "x", latex) => ({ section: "s", id, kind: "math", source, ...(latex === undefined ? {} : { latex }) });
const text = (id) => ({ section: "s", id, kind: "text", source: "", body: { type: "doc", content: [] } });
const TOOL = { id: "ballscrew", title: "볼나사", maker: "NSK", status: "검증 완료", inputs: [{ key: "load", kind: "number", label: "축방향 하중", unit: "N", value: 1000 }] };
const sel = (id) => ({ section: "s", id, kind: "selector", selector: { tool_id: "ballscrew", inputs: [], options: {}, selection: null, pins: {} } });
const selResult = (label, color = "ok", validity = "complete") => ({ text: label, selector: { validity, verdict: "pass", complete: true, verdict_label: label, verdict_color: color, report: { items: [] } } });
const all = (el, out = []) => (out.push(el), (el.children || []).forEach((c) => all(c, out)), out);

test("영역마다 role=group 과 '종류 영역 번호' 이름, 머리줄 단추·결과에도 그 이름이 붙는다", () => {
  const app = boot();
  app.show(summary("d1", null, [math("r1"), text("r2"), math("r3")]));
  const names = app.rows().map((el) => [el.attrs.role, el.attrs["aria-label"]]);
  assert.deepEqual(names, [["group", "수식 영역 1"], ["group", "글 영역 2"], ["group", "수식 영역 3"]]);
  const row = app.row("r3");
  assert.deepEqual(Array.from(row.tools.children, (x) => x.attrs["aria-label"]), ["수식 영역 3 위로 옮기기", "수식 영역 3 아래로 옮기기", "수식 영역 3 뒤에 영역 넣기", "수식 영역 3 영역 지우기", "수식 영역 3 대입값 보이기 켜기·끄기", "수식 영역 3 키워드 숨김 켜기·끄기", "수식 영역 3 결과 서식…", "수식 영역 3 값 고정 (결과를 숫자로 바꾸기, 되돌리기로 풀기)"]);
  assert.equal(row.out.attrs["aria-label"], "수식 영역 3 결과");
  assert.equal(row.out.attrs["aria-live"], "polite");
  assert.equal(row.input.attrs["aria-label"], "수식 영역 3 원문", "글 입력칸 이름");
});

test("순서가 바뀌거나 영역이 더해지면 번호를 다시 매긴다", () => {
  const app = boot();
  app.show(summary("d1", null, [math("r1"), math("r2")]));
  app.fn("patch", update(["r2", "r1", "r3"], { changed: [math("r3")] }));
  assert.deepEqual(app.current().order, ["r2", "r1", "r3"]);
  assert.deepEqual(app.rows().map((el) => el.attrs["aria-label"]), ["수식 영역 1", "수식 영역 2", "수식 영역 3"]);
  assert.equal(app.row("r2").name, "수식 영역 1");
  assert.equal(app.row("r1").name, "수식 영역 2");
});

test("같은 결과 글을 다시 받으면 출력 요소를 다시 쓰지 않는다(낭독기가 또 읽지 않게), 바뀌면 쓴다", () => {
  const app = boot();
  app.show(summary("d1", null, [math("r1")]));
  const row = app.row("r1");
  let writes = 0;
  let v = "";
  Object.defineProperty(row.out, "textContent", { get: () => v, set: (x) => ((v = x), (writes += 1)) });
  for (const t of ["7 mm", "7 mm", "8 mm", "8 mm"]) app.fn("setResult", row, { text: t });
  assert.equal(writes, 2);
  assert.equal(v, "8 mm");
});

test("셀렉터 영역: 이름에 도구 이름, 판정 머리띠는 aria-live=polite·글 칩, 실패 글은 role=alert, 같은 결과면 머리띠를 다시 만들지 않는다", async () => {
  const app = boot({ rpc: { selector_tools: () => [TOOL] } });
  await settle();
  app.show(summary("d1", null, [sel("s1")], { results: { s1: selResult("적합") } }));
  const row = app.row("s1");
  assert.equal(row.el.attrs["aria-label"], "선정기 영역 1: 볼나사");
  assert.equal(row.selTop.attrs["aria-live"], "polite");
  assert.equal(row.selFail.attrs.role, "alert");
  const chips = all(row.selTop).filter((e) => String(e.className).startsWith("chip"));
  assert.ok(chips.length >= 1 && chips.every((c) => c.textContent.length > 0), "칩마다 글자가 있다(색만으로 뜻을 알리지 않는다)");
  const before = row.selTop.children[0];
  app.fn("setResult", row, selResult("적합"));
  assert.equal(row.selTop.children[0], before, "같은 결과 — 그대로");
  app.fn("setResult", row, selResult("부적합", "error"));
  assert.notEqual(row.selTop.children[0], before, "바뀐 결과 — 새로 그림");
});

test("판정 칩: 색 클래스와 별개로 항상 글이 있다(통과·부적합·오류·미완료)", () => {
  const doc = { createElement: (tag) => ({ tag, className: "", children: [], textContent: "", append(...x) { this.children.push(...x); } }) };
  const chips = (band) => all(band).filter((e) => String(e.className).startsWith("chip")).map((e) => e.textContent);
  assert.deepEqual(chips(view.drawBand(doc, TOOL, "ballscrew", selResult("적합"))), ["적합"]);
  assert.deepEqual(chips(view.drawBand(doc, TOOL, "ballscrew", selResult("부적합", "error"))), ["부적합"]);
  assert.deepEqual(chips(view.drawBand(doc, TOOL, "ballscrew", selResult("적합", "ok", "stale"))), ["적합", "묵은 값"]);
  assert.deepEqual(chips(view.drawBand(doc, TOOL, "ballscrew", { error: "x" })), ["오류"]);
  const t = view.drawTable(doc, { items: [{ key: "k", name: "수명", status: "fail", status_label: "부적합", value_state: "finite", value_text: "1" }, { key: "j", status: "pending" }] });
  assert.deepEqual(all(t).filter((e) => String(e.className).startsWith("chip")).map((e) => e.textContent), ["부적합", "대기"]);
  assert.equal(t.ariaLabel, "항목 표");
  assert.ok(all(t).filter((e) => e.tag === "th").every((th) => th.scope === "col"));
});

test("팩 가져오기·팩 목록은 띠의 아이콘 단추이고 접근성 이름이 있다", () => {
  const html = fs.readFileSync(path.join(__dirname, "../web/index.html"), "utf8");
  const imp = html.match(/<button id="pack-import"[^>]*>([\s\S]*?)<\/button>/)[0];
  assert.match(imp, /aria-label="팩 가져오기"/);
  assert.match(imp, /<use href="#i-import"/);
  assert.doesNotMatch(imp, /role="menuitem"/);
  const list = html.match(/<button id="pack-list"[^>]*>([\s\S]*?)<\/button>/)[0];
  assert.match(list, /aria-label="팩 목록"/);
  assert.match(list, /title="팩 목록"/);
  assert.match(list, /<use href="#i-sel"/);
  assert.doesNotMatch(list, /role="menuitem"/);
});

test("띠: 명령 단추와 더 보기는 순서대로 아이콘·이름·단축키를 갖고 옛 명령 줄은 없다", () => {
  const html = fs.readFileSync(path.join(__dirname, "../web/index.html"), "utf8");
  const rail = html.match(/<nav class="ribbon"[\s\S]*?<\/nav>/)[0];
  const buttons = [...rail.matchAll(/<button id="([^"]+)"([^>]*)>([\s\S]*?)<\/button>/g)];
  assert.deepEqual(buttons.map((m) => m[1]), ["new", "open", "save", "undo", "redo", "add-open", "find-open", "pack-list", "pack-import", "styles-open", "docopts-open", "page", "pdf", "ribbon-more", "background-settings", "close"]);
  const keys = { new: "Ctrl+N", open: "Ctrl+O", save: "Ctrl+S", undo: "Ctrl+Z", redo: "Ctrl+Y", find: "Ctrl+K", close: "Ctrl+W" };
  for (const [, id, attrs, inner] of buttons) {
    assert.match(attrs, /class="ribbon-btn"/, id);
    assert.match(attrs, /title="[^"]+"/, id);
    assert.match(attrs, /aria-label="[^"]+"/, id);
    assert.equal(inner.replace(/<[^>]*>/g, "").trim(), "", `${id}: 글자 없이 아이콘만`);
    const k = keys[id] || keys[id.replace("-open", "")];
    if (k) assert.ok(attrs.includes(`(${k})`), `${id}: 이름에 단축키 ${k}`);
  }
  assert.doesNotMatch(html, /background-toggle|i-background/);
  assert.match(rail, /id="add-open"[^>]*aria-haspopup="menu"[^>]*aria-expanded="false"/);
  assert.match(rail, /id="ribbon-more"[^>]*aria-label="더 보기"[^>]*aria-haspopup="menu"[^>]*aria-expanded="false"[^>]*hidden/);
  assert.match(html, /id="ribbon-more-pop"[^>]*role="menu"[^>]*aria-label="더 보기"[^>]*hidden/);
  assert.doesNotMatch(html, /id="more-open"|id="more-pop"|class="cmdrow"|id="cmds"/);
});

test("정적 수식은 role=button 에 영역 이름과 식을 이름으로 갖는다", () => {
  const app = boot({ withMath: true });
  app.show(summary("d1", null, [math("r1", "x", "x+1")]));
  const row = app.row("r1");
  assert.equal(row.stat.attrs.role, "button");
  assert.equal(row.stat.attrs["aria-label"], "수식 영역 1 고치기: x+1");
});

test("셀렉터 실패 글: 입력을 고쳐 다시 그려도 같은 글이면 role=alert 요소에 다시 쓰지 않고, 새 실패면 쓴다", async () => {
  const app = boot({ rpc: { selector_tools: () => [TOOL] } });
  await settle();
  app.show(summary("d1", null, [sel("s1")], { results: { s1: selResult("적합") } }));
  const row = app.row("s1");
  let writes = 0;
  let v = "";
  Object.defineProperty(row.selFail, "textContent", { get: () => v, set: (x) => ((v = x), (writes += 1)) });
  row.selError = "엔진 시간 초과";
  for (let i = 0; i < 3; i++) app.fn("dim", row);
  assert.equal(writes, 1);
  row.selError = "다른 실패";
  app.fn("dim", row);
  assert.equal(writes, 2);
});

test("판정 머리띠: 표 수치만 바뀌면 머리띠를 교체하지 않고, 보이는 글(판정·요약)이 바뀌면 교체한다", async () => {
  const app = boot({ rpc: { selector_tools: () => [TOOL] } });
  await settle();
  const withItems = (label, v) => {
    const r = selResult(label);
    r.selector.report = { items: [{ key: "k", name: "수명", status: "pass", value_state: "finite", value_text: v }] };
    return r;
  };
  app.show(summary("d1", null, [sel("s1")], { results: { s1: withItems("적합", "1") } }));
  const row = app.row("s1");
  const before = row.selTop.children[0];
  app.fn("setResult", row, withItems("적합", "2"));
  assert.equal(row.selTop.children[0], before, "표 수치만 바뀜 — 머리띠 그대로");
  app.fn("setResult", row, withItems("부적합", "2"));
  assert.notEqual(row.selTop.children[0], before);
});
