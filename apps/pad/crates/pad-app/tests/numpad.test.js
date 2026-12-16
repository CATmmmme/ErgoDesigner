// 숫자 자판 시험(W8-11 MB1): 누름 규칙(선정기 md-number 의 MdNumpad 와 같은 동작) + 셀렉터 영역 숫자 핀에서 열고 확정·취소.
// 실행: node --test crates/pad-app/tests/numpad.test.js   (실제 WebView2 가 아니다 — 가짜 DOM, 진짜 터치·자판 모양은 smoke 70번)
const fs = require("node:fs");
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");
const pad = require("../web/numpad.js");

const run = (keys, buf = "") => keys.reduce((s, k) => ({ buf: pad.press(s.buf, k, s.fresh), fresh: false }), { buf, fresh: true }).buf;

test("누름 규칙: 처음 숫자는 기존 값을 바꿔 씀 · 0 뒤 숫자 · 소수점 한 번 · 부호 · 지우기 · 12자 상한", () => {
  assert.equal(run(["5"], "123"), "5");
  assert.equal(run(["1", "2"], "9"), "12");
  assert.equal(run(["0", "7"]), "7");
  assert.equal(run([".", "5"], "12"), "0.5");
  assert.equal(run(["1", ".", "5", "."]), "1.5");
  assert.equal(run(["sign", "3"], "-8"), "83");
  assert.equal(run(["1", "sign"]), "-1");
  assert.equal(run(["sign", "0", "4"]), "-4");
  assert.equal(run(["back"], "123"), "12");
  assert.equal(run(Array(15).fill("1")), "1".repeat(12));
  assert.equal(pad.committable(""), false);
  assert.equal(pad.committable("-"), false);
  assert.equal(pad.committable("."), false);
  assert.equal(pad.committable("0"), true);
});

// 셀렉터 영역 연결은 selector_region.test.js 와 같은 boot(가짜 DOM)로
const source = fs.readFileSync(path.join(__dirname, "web_app.test.js"), "utf8");
const a = source.indexOf("const SRC =");
const b = source.indexOf('test("저장 대화상자', a);
const { boot, summary, update, settle } = new Function("fs", "path", "vm", "__dirname", `${source.slice(a, b)}\nreturn { boot, summary, update, settle };`)(fs, path, require("node:vm"), __dirname);

const TOOL = { id: "ballscrew", title: "볼나사", maker: "NSK", status: "검증 완료", inputs: [
  { key: "load", kind: "number", label: "축방향 하중", unit: "N", value: 1000 },
  { key: "mode", kind: "choice", label: "방식", unit: "", value: "a" },
  { key: "teeth", kind: "number", label: "잇수", unit: "T", value: 20 },
  { key: "n", kind: "number", label: "회전수", unit: "min⁻¹", value: 100 },
  { key: "angle", kind: "number", label: "각도", unit: "°", value: 30 },
] };
const region = { section: "s", id: "r1", kind: "selector", selector: { tool_id: "ballscrew", inputs: [{ pin: "load", text: "2000" }], options: {}, selection: null, pins: {} } };
const ok = { text: "적합", selector: { validity: "complete", verdict: "pass", complete: true, verdict_label: "적합", verdict_color: "ok", report: { items: [] } } };

async function open() {
  const app = boot({ rpc: { selector_tools: () => [TOOL], doc_apply: () => update(["r1"], { changed: [], results: { r1: ok } }) } });
  await settle();
  app.show(summary("d1", null, [region], { results: { r1: ok } }));
  const row = app.row("r1");
  return { app, row, load: row.pins.find((p) => p.pin === "load").input, mode: row.pins.find((p) => p.pin === "mode").input };
}
const touch = (el, type = "touch") => { el.listeners.pointerdown({ pointerType: type }); el.listeners.click({}); };
const sheet = (app) => app.document.body.children.find((c) => c.className === "numpad");
const keyEl = (app, k) => sheet(app).children[1].children.find((c) => c.dataset.key === k);

test("터치로 숫자 핀을 누르면 자판이 열리고 확인하면 칸에 들어가 바로 확정된다", async () => {
  const { app, load } = await open();
  touch(load);
  assert.ok(sheet(app), "자판이 열려야 함");
  assert.equal(sheet(app).children[0].children[0].textContent, "축방향 하중 (N)");
  for (const k of ["3", "5", ".", "5"]) keyEl(app, k).listeners.click();
  assert.equal(sheet(app).children[0].children[1].textContent, "35.5");
  keyEl(app, "ok").listeners.click();
  assert.equal(sheet(app), undefined, "확인하면 닫힘");
  assert.equal(load.value, "35.5 N", "자판 값은 숫자뿐이라 핀 단위를 붙여야 Rust 가 unit_mismatch 로 거절하지 않는다");
  await settle();
  assert.deepEqual(app.cmds("doc_apply").map((c) => c.args.op), [{ op: "set_selector", region: "r1", inputs: [{ pin: "load", text: "35.5 N" }], selection: null }], "150 ms 를 기다리지 않고 바로 set_selector 확정");
  touch(load);
  assert.equal(sheet(app).children[0].children[1].textContent, "35.5", "다시 열면 붙인 단위를 떼고 숫자만 보인다");
});

test("자판 확정 글의 단위: 개수(T)는 붙이지 않고, 분당 횟수는 /min, ° 는 패드 철자 그대로", async () => {
  const { app, row } = await open();
  const pin = (k) => row.pins.find((p) => p.pin === k).input;
  for (const [k, want] of [["teeth", "24"], ["n", "24/min"], ["angle", "24 °"]]) {
    touch(pin(k));
    for (const d of ["2", "4"]) keyEl(app, d).listeners.click();
    keyEl(app, "ok").listeners.click();
    assert.equal(pin(k).value, want, k);
  }
});

test("취소·Esc 는 칸을 그대로 두고, 마우스·고르기 핀은 자판을 열지 않는다", async () => {
  const { app, load, mode } = await open();
  touch(load);
  keyEl(app, "7").listeners.click();
  keyEl(app, "cancel").listeners.click();
  assert.equal(load.value, "2000");
  touch(load);
  app.docKey("7");
  app.docKey("Escape");
  assert.equal(sheet(app), undefined);
  assert.equal(load.value, "2000");
  touch(load, "mouse");
  assert.equal(sheet(app), undefined, "마우스는 바로 타자");
  assert.equal(mode.listeners.click, undefined, "고르기 핀은 자판 연결 없음");
});

test("실제 키보드: 자판이 열린 동안 글자·Backspace·Enter 가 통한다", async () => {
  const { app, load } = await open();
  touch(load);
  app.docKey("4");
  app.docKey("2");
  app.docKey("Backspace");
  app.docKey("9");
  app.docKey("Enter");
  assert.equal(load.value, "49 N");
});

test("고침1-1·2: 자판이 열린 채 문서가 바뀌면 보내지 않고 닫는다", async () => {
  const { app, load } = await open();
  touch(load);
  app.docKey("4");
  app.docKey("9");
  app.show(summary("d2", null, [region], { results: { r1: ok } }));
  assert.equal(sheet(app), undefined, "문서가 바뀌면 닫힘");
  app.docKey("Enter");
  await settle();
  assert.equal(app.cmds("doc_apply").length, 0, "옛 값은 어느 문서로도 가지 않음");
});

test("고침1-3·4·5: 단추 Enter 는 그 단추 동작, 밖 포커스는 확정 뒤 글쇠 통과, 조합 중 Enter 무시", async () => {
  const { app, load, mode } = await open();
  touch(load);
  app.docKey("7");
  const cancel = keyEl(app, "cancel");
  cancel.tagName = "BUTTON";
  sheet(app).contains = (n) => n === cancel; // 가짜 DOM 에는 contains 가 없다
  const enter = app.docKey("Enter", { target: cancel });
  assert.ok(sheet(app), "단추 Enter 는 자판이 가로채 확정하지 않음");
  assert.equal(enter.defaultPrevented, false);
  app.docKey("Enter", { isComposing: true });
  assert.ok(sheet(app), "조합 중 Enter 무시");
  const b = app.docKey("b", { target: mode });
  assert.equal(sheet(app), undefined, "밖 포커스 글쇠: 판 밖 누름과 같게 확정하고 닫음");
  assert.equal(b.defaultPrevented, false, "글쇠는 칸으로 간다");
  assert.equal(load.value, "7 N");
});

test("고침1-7: 값 표시는 aria-live=polite", async () => {
  const { app, load } = await open();
  touch(load);
  assert.equal(sheet(app).children[0].children[1].attrs?.["aria-live"] ?? sheet(app).children[0].children[1].getAttribute?.("aria-live"), "polite");
});
