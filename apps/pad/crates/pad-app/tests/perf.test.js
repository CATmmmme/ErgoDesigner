// 측정 장치 시험(web/perf.js + app.js 연결): 꺼짐이면 아무것도 안 하고, 켜짐이면 값을 계산한다. 앱을 띄우지 않는다.
// 실행: node --test crates/pad-app/tests/perf.test.js
// app.js 쪽은 print_button.test.js 와 같이 web_app.test.js 의 boot 를 잘라 쓰되 window.padPerf 를 시험이 정한 값으로 바꿔 끼운다.
const fs = require("node:fs");
const path = require("node:path");
const vm = require("node:vm");
const test = require("node:test");
const assert = require("node:assert/strict");

const PERF_SRC = fs.readFileSync(path.join(__dirname, "..", "web", "perf.js"), "utf8");
const loadPerf = () => {
  const context = vm.createContext({ window: {} });
  vm.runInContext(PERF_SRC, context);
  return context.window.padPerf;
};

// 가짜 document: addEventListener 로 단 처리기를 모은다. frame 은 시험이 풀 때까지 보류한다(시계를 시험이 정한다).
function rig(extra = {}) {
  const padPerf = loadPerf();
  const listeners = [];
  const document = { addEventListener: (type, fn, capture) => listeners.push({ type, fn, capture }) };
  let clock = 0;
  const frames = [];
  const shown = [];
  const handle = padPerf.start({ document, show: (t) => shown.push(t), now: () => clock, frame: (cb) => frames.push(cb), ...extra });
  const fire = (type, e = {}) => listeners.filter((l) => l.type === type).forEach((l) => l.fn(e));
  const keydown = (e) => fire("keydown", e);
  const editor = { isContentEditable: true, tagName: "DIV" };
  // 키를 timeStamp=t0 에 눌렀고 내용이 바뀌었고(input) 프레임이 t1 에 끝난 한 표본. changes=false 면 글을 안 바꾼 키(input 없음).
  const sample = (t0, t1, e = {}, changes = true) => {
    keydown({ key: "a", timeStamp: t0, target: editor, ...e });
    if (changes) fire("beforeinput");
    fire("keyup");
    clock = t1;
    frames.shift()?.();
  };
  return { padPerf, listeners, handle, fire, keydown, shown, frames, sample, editor };
}

test("백분위: nearest-rank — 1..10 의 p50 은 5, p95 는 10, 한 표본은 그 값", () => {
  const { pct } = loadPerf();
  const xs = [10, 3, 5, 1, 9, 2, 8, 4, 7, 6];
  assert.equal(pct(xs, 50), 5);
  assert.equal(pct(xs, 95), 10);
  assert.equal(pct([7], 50), 7);
  assert.equal(pct([7], 95), 7);
  assert.deepEqual(xs, [10, 3, 5, 1, 9, 2, 8, 4, 7, 6], "입력을 정렬해 바꾸지 않는다");
});

test("켜짐: 글자 키 하나가 keydown 시각 → 프레임 끝 시각의 차로 표본이 되고 p50·p95 가 글줄에 나온다", () => {
  const r = rig();
  assert.deepEqual(r.listeners.map((l) => l.type).sort(), ["beforeinput", "input", "keydown", "keyup"]);
  assert.ok(r.listeners.every((l) => l.capture === true), "캡처 단계(수식칸이 삼키기 전)");
  assert.match(r.shown.at(-1), /n=0/, "켜지면 첫 키 전에도 글줄이 보인다");
  r.sample(100, 106);
  assert.match(r.shown.at(-1), /n=1 · p50 6\.0 ms · p95 6\.0 ms/);
  for (const ms of [2, 4, 6, 8, 10, 12, 14, 16, 18]) r.sample(1000, 1000 + ms); // 표본 {6,2,4,...,18}
  assert.match(r.shown.at(-1), /n=10 · p50 8\.0 ms · p95 18\.0 ms/); // 정렬 {2,4,6,6,8,10,12,14,16,18}: 5번째 8, 10번째 18
});

test("표본은 최근 max 개만: 오래된 것부터 버린다", () => {
  const r = rig({ max: 3 });
  r.sample(0, 100);
  for (const ms of [1, 2, 3]) r.sample(0, ms);
  assert.match(r.shown.at(-1), /n=3 · p50 2\.0 ms · p95 3\.0 ms/);
});

test("글자 키가 아니거나 편집칸이 아니면 표본으로 세지 않는다", () => {
  const r = rig();
  const press = (e) => (r.keydown({ timeStamp: 0, target: r.editor, ...e }), r.fire("input"), r.fire("keyup"));
  press({ key: "a", ctrlKey: true });
  press({ key: "Enter" });
  press({ key: "Shift" });
  press({ key: "a", target: { tagName: "BUTTON" } });
  press({ key: "a", target: null });
  assert.equal(r.frames.length, 0);
  press({ key: "Backspace", target: { tagName: "TEXTAREA" } });
  press({ key: "Process", target: { tagName: "MATH-FIELD" } }); // 한글 조합 키
  press({ key: "가", target: { tagName: "INPUT" } });
  assert.equal(r.frames.length, 3);
});

test("글을 안 바꾼 키(input 이 안 이어진 `]` 이동·빈칸 Backspace)는 표본이 아니고, 늦게 온 input 이 옛 키에 붙지 않는다", () => {
  const r = rig();
  r.sample(0, 5, { key: "]" }, false);
  r.sample(0, 5, { key: "Backspace" }, false);
  assert.equal(r.frames.length, 0);
  assert.match(r.shown.at(-1), /n=0/);
  r.fire("input"); // 키 뗀 뒤(붙여넣기 등)의 input: 짝이 없다
  assert.equal(r.frames.length, 0);
  r.sample(0, 7); // 글자를 바꾼 키는 센다
  assert.match(r.shown.at(-1), /n=1 · p50 7\.0 ms/);
  r.keydown({ key: "a", timeStamp: 0, target: r.editor });
  r.fire("beforeinput");
  r.fire("input"); // 한 키에 beforeinput+input 이 같이 와도 표본은 하나
  assert.equal(r.frames.length, 1);
});

test("reset: 표본을 비우고, 비우기 전에 시작한 측정은 버린다 — 위치를 바꿔 따로 잴 수 있다", () => {
  const r = rig();
  for (const ms of [2, 2, 2]) r.sample(0, ms);
  r.keydown({ key: "a", timeStamp: 0, target: r.editor });
  r.fire("input"); // 프레임은 아직 안 끝남
  r.handle.reset();
  assert.match(r.shown.at(-1), /n=0/);
  r.frames.shift()(); // 옛 측정이 끝나도 반영 안 됨
  assert.match(r.shown.at(-1), /n=0/);
  for (const ms of [30, 30, 30]) r.sample(0, ms);
  assert.match(r.shown.at(-1), /n=3 · p50 30\.0 ms · p95 30\.0 ms/, "앞 위치의 2 ms 가 섞이지 않는다");
});

test("timeStamp 가 없으면 처리기가 불린 시각을 시작으로 쓴다", () => {
  const r = rig();
  r.sample(undefined, 9); // keydown 은 시계 0 에서 불렸고 프레임은 9 에 끝남
  assert.match(r.shown.at(-1), /p50 9\.0 ms/);
});

test("PDF 시간 문구: 시작 시각 이후 경과를 초 한 자리로", () => {
  const r = rig({ now: () => 12345 });
  assert.equal(r.handle.pdfNote(0), " (측정: 12.3 초)");
});

// ---- app.js 연결 ----
const source = fs.readFileSync(path.join(__dirname, "web_app.test.js"), "utf8");
const a = source.indexOf("const SRC =");
const b = source.indexOf('test("저장 대화상자', a);
assert.ok(a >= 0 && b > a, "web_app.test.js 에서 도구 구간을 못 찾음");
let tools = source.slice(a, b);
assert.ok(/padText,\s+__TAURI__/.test(tools), "web_app.test.js 가 바뀌어 window 흉내를 못 찾음");
tools = tools.replace(/padText,(\s+)__TAURI__/, "padText,$1padPerf: extra.padPerf,$1__TAURI__");
const { boot, summary, settle } = new Function("fs", "path", "vm", "__dirname", "extra", `${tools}\nreturn { boot, summary, settle };`)(fs, path, vm, __dirname, {
  get padPerf() {
    return globalThis.__fakePerf;
  },
});

const fakePerf = () => {
  const fake = { starts: [], resets: 0 };
  fake.start = (o) => (fake.starts.push(o), { now: () => 1000, reset: () => (fake.resets += 1), pdfNote: (t0) => ` (측정 ${t0})` });
  return fake;
};

test("꺼짐(perf_enabled 가 거짓·오류): start 를 안 부르고 PDF 문구에 아무것도 안 붙는다", async () => {
  for (const rpc of [{}, { perf_enabled: () => false }, { perf_enabled: () => "1" }, { perf_enabled: () => new Error("없는 명령"), doc_print_pdf: () => null }]) {
    globalThis.__fakePerf = fakePerf();
    const app = boot({ saveTo: "C:/o.pdf", rpc: { doc_print_pdf: () => null, ...rpc } });
    await settle();
    assert.equal(globalThis.__fakePerf.starts.length, 0);
    assert.equal(app.get("perf").textContent, "", "perf 칸을 건드리지 않는다");
    app.show(summary("d1", "C:/a.odpad"));
    await app.get("pdf").onclick();
    assert.equal(app.note().textContent, "PDF 로 내보냈습니다: C:/o.pdf");
  }
});

test("켜짐(perf_enabled 가 true): start 가 document·show 를 받고 PDF 문구에 측정이 붙는다", async () => {
  globalThis.__fakePerf = fakePerf();
  const app = boot({ saveTo: "C:/o.pdf", rpc: { perf_enabled: () => true, doc_print_pdf: () => null } });
  await settle();
  const [opts] = globalThis.__fakePerf.starts;
  assert.ok(opts, "start 호출");
  opts.show("키 지연 …");
  assert.equal(app.get("perf").textContent, "키 지연 …");
  assert.equal(app.get("perf").hidden, false);
  app.show(summary("d1", "C:/a.odpad"));
  await app.get("pdf").onclick();
  assert.equal(app.note().textContent, "PDF 로 내보냈습니다: C:/o.pdf (측정 1000)");
});

test("측정 글줄을 누르면 표본을 비운다(reset)", async () => {
  globalThis.__fakePerf = fakePerf();
  const app = boot({ rpc: { perf_enabled: () => true } });
  await settle();
  assert.equal(globalThis.__fakePerf.resets, 0);
  app.get("perf").onclick();
  assert.equal(globalThis.__fakePerf.resets, 1);
});

test("perf_enabled 응답보다 PDF 시작이 먼저면 시작 시각이 없어 시간을 붙이지 않는다(NaN 방지)", async () => {
  globalThis.__fakePerf = fakePerf();
  let answer;
  let finish;
  const app = boot({
    saveTo: "C:/o.pdf",
    rpc: { perf_enabled: () => new Promise((r) => (answer = r)), doc_print_pdf: () => new Promise((r) => (finish = r)) },
  });
  await settle();
  app.show(summary("d1", "C:/a.odpad"));
  const running = app.get("pdf").onclick(); // 측정 초기화 응답 전에 시작
  await settle();
  answer(true); // 인쇄 도중에 측정이 켜진다
  await settle();
  assert.equal(globalThis.__fakePerf.starts.length, 1);
  finish(null);
  await running;
  assert.equal(app.note().textContent, "PDF 로 내보냈습니다: C:/o.pdf");
});
