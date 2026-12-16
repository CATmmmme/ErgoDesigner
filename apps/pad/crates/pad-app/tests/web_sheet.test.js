// W8-2: 브라우저·앱 없이 DOM과 2D 문맥 호출을 기록한다.
const test = require("node:test"), assert = require("node:assert/strict");
require("../web/ime.js"); // 전역 isImeKeyEvent(조합 중 Enter·Esc 가드) — index.html 의 ime.js 와 같다
const fs = require("node:fs"), path = require("node:path"), vm = require("node:vm");
const S = require("../web/regions/sheet.js"), T = require("../web/regions/table.js");
const tick = () => new Promise((resolve) => setImmediate(resolve));
const colors = { "--input": "input-light", "--card": "card-light", "--text": "text-light", "--text-muted": "muted-light", "--primary": "primary-light", "--primary-bg": "selected-light", "--border-strong": "border-light", "--error": "error-light", "--font-mono": "test-mono" };
class Context {
  constructor() { this.calls = []; this.stack = []; }
  record(op, args) { this.calls.push({ op, args, fill: this.fillStyle, stroke: this.strokeStyle, align: this.textAlign, font: this.font }); }
  save() { this.stack.push({ fillStyle: this.fillStyle, strokeStyle: this.strokeStyle, lineWidth: this.lineWidth, textAlign: this.textAlign, font: this.font }); }
  restore() { Object.assign(this, this.stack.pop()); }
}
for (const op of ["setTransform", "fillRect", "strokeRect", "beginPath", "rect", "clip", "fillText"]) Context.prototype[op] = function (...args) { this.record(op, args); };
class El {
  constructor(tag, doc) { this.tagName = tag; this.ownerDocument = doc; this.children = []; this.dataset = {}; this.attrs = {}; this.handlers = {}; this.style = {}; this.hidden = false; this.value = ""; this.clientWidth = tag === "div" ? 624 : 0; this.textContent = ""; if (tag === "canvas") this.context = new Context(); }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  append(...els) { this.children.push(...els); for (const el of els) el.parentElement = this; }
  replaceChildren(...els) { this.children = []; this.append(...els); }
  addEventListener(type, fn) { this.handlers[type] = fn; }
  focus() { this.ownerDocument.activeElement = this; }
  select() { this.selectionStart = 0; this.selectionEnd = this.value.length; }
  setSelectionRange(start, end) { this.selectionStart = start; this.selectionEnd = end; }
  setPointerCapture(id) { this.pointerId = id; }
  getBoundingClientRect() { return { left: 0, top: 0, width: 624, height: 312 }; }
  getContext() { return this.context; }
  fire(type, extra = {}) {
    const event = { key: "", shiftKey: false, preventDefault() { this.prevented = true; }, stopPropagation() { this.stopped = true; }, ...extra };
    this.handlers[type]?.(event); return event;
  }
}
require("./common/readonly_guard.cjs").guardReadonly(El);
function document() {
  const doc = { createElement: (tag) => new El(tag, doc), activeElement: null };
  doc.head = new El("head", doc); doc.documentElement = new El("html", doc);
  doc.getElementById = (id) => doc.head.children.find((e) => e.id === id);
  doc.palette = { ...colors }; doc.observers = []; doc.media = {};
  class Observer {
    constructor(callback) { this.callback = callback; doc.observers.push(this); }
    observe(target, options) { this.target = target; this.options = options; }
    disconnect() { this.disconnected = true; }
  }
  doc.defaultView = { devicePixelRatio: 2, ResizeObserver: Observer, MutationObserver: Observer, getComputedStyle: () => ({ getPropertyValue: (token) => doc.palette[token] || "" }), matchMedia: () => ({ addEventListener: (type, callback) => { doc.media[type] = callback; }, removeEventListener() {} }) };
  return doc;
}
function setup(spec = { cells: { A1: "1", B1: "=A1*2", A2: "'글", B2: "4" } }, options = {}) {
  const doc = document(), ops = [];
  const editor = S.createGrid(doc, spec, { region: "s1", apply: async (op) => { ops.push(op); return true; }, ...options });
  return { doc, editor, ops, canvas: editor.canvas, input: editor.input, name: editor.name, note: editor.note, context: editor.canvas.context };
}
const texts = (context) => context.calls.filter((c) => c.op === "fillText").map((c) => c.args[0]);
const all = (el, tag) => [...(el.tagName === tag ? [el] : []), ...el.children.flatMap((c) => all(c, tag))];
function clipboard(text = "") { return { text, getData(type) { assert.equal(type, "text/plain"); return this.text; }, setData(type, value) { assert.equal(type, "text/plain"); this.text = value; } }; }

test("regression: 100,000칸에서도 한 번 그릴 때 보이는 칸과 머리 수 이내의 fillText", () => {
  const cells = {}; for (let i = 0; i < 100000; i++) cells[S.address({ r: Math.floor(i / 100), c: i % 100 })] = String(i);
  const { editor, context, canvas } = setup({ cells });
  context.calls.length = 0; editor.paint();
  const v = editor.viewport(); assert.equal(v.rows, 12); assert.equal(v.columns, 6);
  assert.ok(texts(context).length <= v.rows * v.columns + v.rows + v.columns);
  assert.equal(all(editor.element, "canvas").length, 1); assert.equal(all(editor.element, "textarea").length, 1);
  assert.equal(canvas.tabIndex, 0); assert.equal(canvas.attrs.role, "grid");
  assert.equal(canvas.width, 1248); assert.equal(canvas.height, 624);
  assert.deepEqual(context.calls[0].args, [2, 0, 0, 2, 0, 0]);
});
test("regression: 엔진 결과 글과 옛 엔진 입력 글, 수는 오른쪽 글은 왼쪽", () => {
  const { editor, context } = setup(undefined, { result: { cells: { B1: { text: "2 m" }, A2: { text: "123" } } } });
  assert.ok(texts(context).includes("2 m")); assert.ok(!texts(context).includes("=A1*2"));
  assert.equal(context.calls.find((c) => c.op === "fillText" && c.args[0] === "2 m").align, "right");
  assert.equal(context.calls.find((c) => c.op === "fillText" && c.args[0] === "123").align, "left");
  context.calls.length = 0; editor.update(editor.snapshot(), null); assert.ok(texts(context).includes("=A1*2"));
});
test("regression: 오류는 짧은 글·오류색·왼쪽 띠와 상태 줄의 까닭·코드", () => {
  const { context, editor, note } = setup({ cells: { A1: "=없는값" } }, { result: { cells: { A1: { error: "정의되지 않은 값", code: "undefined" } } } });
  assert.ok(context.calls.some((c) => c.op === "fillText" && c.args[0] === "! 오류" && c.fill === "error-light"));
  assert.ok(context.calls.some((c) => c.op === "fillRect" && c.args[2] === 3 && c.fill === "error-light"));
  assert.equal(note.attrs.role, "status"); assert.match(note.textContent, /A1 · =없는값 · 오류 \(undefined\): 정의되지 않은 값/);
  editor.select(0, 1); assert.doesNotMatch(note.textContent, /정의되지/);
});
test("regression: 글자 치기 → Enter는 그 칸만 바꾼 op 하나와 아래 이동", async () => {
  const { editor, canvas, input, ops } = setup(), before = editor.snapshot();
  canvas.fire("keydown", { key: "9" }); assert.equal(input.value, "9"); assert.equal(input.hidden, false);
  input.fire("keydown", { key: "Enter" }); await tick();
  assert.equal(ops.length, 1); assert.deepEqual(ops[0], { op: "kind", kind: "sheet", region: "s1", spec: { ...before, cells: { ...before.cells, A1: "9" } } });
  assert.deepEqual(editor.selection().active, { r: 1, c: 0 }); assert.equal(input.hidden, true); assert.equal(editor.pending(), false);
});
test("regression: 빈 글 확정은 키를 지우고 Esc는 op가 없다", async () => {
  const { editor, input, ops } = setup(); editor.open(); input.value = ""; input.fire("keydown", { key: "Enter" }); await tick();
  assert.ok(!Object.hasOwn(ops[0].spec.cells, "A1"));
  editor.open(); input.value = "취소"; input.fire("keydown", { key: "Escape" }); await tick();
  assert.equal(ops.length, 1); assert.equal(input.hidden, true); assert.equal(editor.pending(), false);
});
test("edge: 조합 중 Enter·Tab·화살표는 확정·이동하지 않음", async () => {
  const { editor, input, ops } = setup(); editor.open(); input.fire("compositionstart"); input.value = "한";
  for (const key of ["Enter", "Tab", "ArrowDown", "ArrowRight"]) assert.ok(!input.fire("keydown", { key }).prevented);
  assert.equal(await editor.flush(), false); await tick(); assert.equal(ops.length, 0); assert.deepEqual(editor.selection().active, { r: 0, c: 0 });
  input.fire("compositionend"); assert.ok(!input.fire("keydown", { key: "Enter", isComposing: true }).prevented);
  assert.ok(!input.fire("keydown", { key: "Enter", keyCode: 229 }).prevented); assert.equal(ops.length, 0);
  input.fire("keydown", { key: "Enter" }); await tick(); assert.equal(ops[0].spec.cells.A1, "한");
});
test("edge: Process 키는 한글을 받을 입력칸을 열고 조합 중 blur는 끝난 뒤 한 번 확정", async () => {
  const { editor, canvas, input, ops } = setup(); canvas.fire("keydown", { key: "Process", keyCode: 229 });
  assert.equal(input.hidden, false); assert.equal(input.value, ""); input.fire("compositionstart"); input.value = "한글"; input.fire("blur"); await tick(); assert.equal(ops.length, 0);
  input.fire("compositionend"); await tick(); assert.equal(ops.length, 1); assert.equal(ops[0].spec.cells.A1, "한글"); assert.equal(editor.isComposing(), false);
});
test("regression: F2·두 번 누르기는 기존 입력 글로 고침, Shift+Tab·Enter 이동", async () => {
  const { editor, canvas, input, ops } = setup(); editor.select(1, 1); canvas.fire("keydown", { key: "F2" }); assert.equal(input.value, "4");
  input.value = "5"; input.fire("keydown", { key: "Tab", shiftKey: true }); await tick(); assert.deepEqual(editor.selection().active, { r: 1, c: 0 });
  canvas.fire("dblclick"); assert.equal(input.value, "'글"); input.fire("keydown", { key: "Enter", shiftKey: true }); await tick();
  assert.deepEqual(editor.selection().active, { r: 0, c: 0 }); assert.equal(ops.length, 1);
});
test("regression: TSV 2×2 붙여넣기는 op 하나, 원문 복사는 공유 TSV로 왕복", async () => {
  const { editor, canvas, ops } = setup(); editor.select(2, 2);
  const block = [["=A1", "한\t글"], ["두\n줄", '"글"']];
  canvas.fire("paste", { clipboardData: clipboard(T.toTSV(block)) }); await tick();
  assert.equal(ops.length, 1); assert.equal(ops[0].spec.cells.C3, "=A1"); assert.equal(ops[0].spec.cells.D4, '"글"');
  editor.select(3, 3, true); const clip = clipboard(); canvas.fire("copy", { clipboardData: clip }); assert.deepEqual(T.parseTSV(clip.text), block);
});
test("edge: 주소·UTF-8 글 상한 넘는 붙여넣기는 아무 변경·op 없음", async () => {
  const { editor, canvas, ops, note } = setup(); const before = editor.snapshot(); editor.select(LIMIT_ROW(), S.LIMITS.columns - 1);
  canvas.fire("paste", { clipboardData: clipboard("a\tb") }); await tick(); assert.equal(ops.length, 0); assert.match(note.textContent, /주소 상한/);
  canvas.fire("paste", { clipboardData: clipboard("a\nb") }); await tick(); assert.equal(ops.length, 0);
  editor.select(0, 0); canvas.fire("paste", { clipboardData: clipboard("한".repeat(1366)) }); await tick(); assert.match(note.textContent, /4096 바이트/);
  assert.equal(ops.length, 0); assert.deepEqual(editor.snapshot(), before);
});
function LIMIT_ROW() { return S.LIMITS.rows - 1; }
test("edge: 100,000칸에서 새 칸 붙여넣기는 원자 거부, 기존 칸 바꾸기는 허용", async () => {
  const cells = {}; for (let i = 1; i <= 100000; i++) cells[`A${i}`] = "1";
  const { editor, canvas, ops, note } = setup({ cells }); editor.select(0, 1); canvas.fire("paste", { clipboardData: clipboard("새칸") }); await tick();
  assert.equal(ops.length, 0); assert.match(note.textContent, /100,000개/); assert.equal(Object.keys(editor.snapshot().cells).length, 100000);
  editor.select(0, 0); canvas.fire("paste", { clipboardData: clipboard("2") }); await tick(); assert.equal(ops.length, 1); assert.equal(ops[0].spec.cells.A1, "2");
});
test("edge: 잘못된 TSV·빈 붙여넣기·정확한 UTF-8 경계", async () => {
  const { editor, canvas, ops, note } = setup(); canvas.fire("paste", { clipboardData: clipboard('"미완료') }); await tick(); assert.equal(ops.length, 0); assert.match(note.textContent, /닫히지/);
  const before = editor.snapshot(), empty = canvas.fire("paste", { clipboardData: clipboard("") }); await tick();
  assert.equal(ops.length, 0); assert.deepEqual(editor.snapshot(), before); assert.ok(!empty.prevented);
  const value = "한".repeat(1365) + "a"; assert.equal(new TextEncoder().encode(value).length, 4096);
  canvas.fire("paste", { clipboardData: clipboard(value) }); await tick(); assert.equal(editor.snapshot().cells.A1, value);
});
test("regression: 이름 붙이기·같은 이름 바꾸기·주소로 가기·범위 이름 빼기", async () => {
  const { editor, name, ops } = setup(); editor.select(1, 1, true); name.focus(); name.value = "길이"; name.fire("keydown", { key: "Enter" }); await tick();
  assert.deepEqual(ops[0].spec.names, { 길이: "A1:B2" }); assert.equal(name.value, "길이");
  editor.select(3, 2); name.focus(); name.value = "길이"; name.fire("keydown", { key: "Enter" }); await tick(); assert.equal(ops[1].spec.names.길이, "C4");
  name.focus(); name.value = "B7"; name.fire("keydown", { key: "Enter" }); await tick(); assert.equal(ops.length, 2); assert.deepEqual(editor.selection().active, { r: 6, c: 1 });
  editor.select(3, 2); name.focus(); name.value = ""; name.fire("keydown", { key: "Enter" }); await tick(); assert.deepEqual(ops[2].spec.names, {});
});
test("edge: 이름 규칙은 화면에서 막지 않고 Rust 거절 까닭과 입력을 보임", async () => {
  const { name, ops, note, editor } = setup({}, { apply: async (op) => { ops.push(op); throw new Error("Rust: 이름을 확인하세요"); } });
  name.focus(); name.value = " "; name.fire("keydown", { key: "Enter" }); await tick(); assert.equal(ops.length, 1); assert.equal(ops[0].spec.names[" "], "A1");
  assert.equal(name.value, " "); assert.match(note.textContent, /Rust: 이름/); assert.deepEqual(editor.snapshot(), {});
});
test("edge: 거꾸로 저장된 범위와 같은 범위의 이름도 빈 Enter로 뺌", async () => {
  const { editor, name, ops } = setup({ names: { 범위: "B2:A1", 한칸: "A1:A1", 남김: "C3" } });
  assert.equal(name.value, "한칸"); editor.select(1, 1, true); assert.equal(name.value, "범위");
  name.focus(); name.value = ""; name.fire("keydown", { key: "Enter" }); await tick(); assert.deepEqual(ops[0].spec.names, { 한칸: "A1:A1", 남김: "C3" });
});
test("regression: update는 고치는 글·caret·선택을 지키면서 새 결과·undo 값을 그림", async () => {
  const { editor, input, context, ops } = setup(); editor.select(0, 1); editor.open(); input.value = "초안"; input.setSelectionRange(1, 1);
  context.calls.length = 0; editor.update({ cells: { A1: "10", B1: "=A1" } }, { cells: { A1: { text: "10 m" }, B1: { text: "10 m" } } });
  assert.equal(input.value, "초안"); assert.equal(input.selectionStart, 1); assert.equal(input.hidden, false); assert.equal(editor.selection().active.c, 1); assert.ok(texts(context).includes("10 m"));
  assert.equal(editor.snapshot().cells.A1, "10"); assert.equal(editor.pending(), true);
  await editor.flush(); assert.equal(ops[0].spec.cells.A1, "10"); assert.equal(ops[0].spec.cells.B1, "초안");
});
test("edge: 실패한 확정은 입력칸·초안을 유지하고 Esc는 원본 보존", async () => {
  const { editor, input, ops, note } = setup(undefined, { apply: async (op) => { ops.push(op); throw new Error("잠긴 시트"); } });
  editor.open(); input.value = "고침"; input.fire("keydown", { key: "Enter" }); await tick();
  assert.equal(ops.length, 1); assert.equal(input.hidden, false); assert.equal(input.value, "고침"); assert.match(note.textContent, /잠긴 시트/); assert.equal(editor.pending(), true);
  input.fire("keydown", { key: "Escape" }); assert.equal(editor.snapshot().cells.A1, "1"); assert.equal(editor.pending(), false);
});
test("edge: 전송 중 Enter·blur 중복 op 없음, 전송 중 update의 최신 칸 보존", async () => {
  let resolve; const { editor, input, ops } = setup(undefined, { apply: (op) => { ops.push(op); return new Promise((r) => { resolve = r; }); } });
  editor.open(); input.value = "새값"; input.fire("keydown", { key: "Enter" }); input.fire("keydown", { key: "Enter" }); input.fire("blur");
  assert.equal(ops.length, 1); assert.equal(editor.pending(), true);
  editor.update({ cells: { A1: "새값", B1: "외부 갱신" } }, null); resolve(true); await tick(); assert.equal(editor.snapshot().cells.B1, "외부 갱신"); assert.equal(editor.pending(), false);
});
test("regression: 모르는 키는 보내지 않고 네 키의 기존 값만 보존", async () => {
  const { editor, canvas, input, ops } = setup({ cells: { A1: "1" }, names: { 값: "A1" }, cols: { A: 120 }, rows: { "1": 32 }, future: { keep: true } });
  canvas.fire("keydown", { key: "2" }); input.fire("keydown", { key: "Enter" }); await tick();
  assert.deepEqual(Object.keys(ops[0].spec).sort(), ["cells", "cols", "names", "rows"]); assert.deepEqual(ops[0].spec.cols, { A: 120 }); assert.deepEqual(ops[0].spec.rows, { "1": 32 }); assert.equal(editor.snapshot().future, undefined);
});
test("regression: Shift+화살표 범위 복사·Delete·Backspace는 범위만 비움", async () => {
  const { canvas, editor, ops } = setup(); canvas.fire("keydown", { key: "ArrowRight", shiftKey: true }); canvas.fire("keydown", { key: "ArrowDown", shiftKey: true });
  assert.equal(editor.copy(), "1\t=A1*2\r\n'글\t4"); canvas.fire("keydown", { key: "Delete" }); await tick(); assert.equal(ops.length, 1); assert.deepEqual(ops[0].spec.cells, {});
  editor.update({ cells: { A1: "1", Z99: "남김" } }); editor.select(0, 0); canvas.fire("keydown", { key: "Backspace" }); await tick(); assert.deepEqual(ops[1].spec.cells, { Z99: "남김" });
});
test("regression: 누르기·끌기·Home·Ctrl+Home·내부 휠·먼 주소 이동", async () => {
  const { canvas, editor } = setup(); canvas.fire("pointerdown", { clientX: 160, clientY: 60, pointerId: 1 }); await tick();
  assert.deepEqual(editor.selection().active, { r: 1, c: 1 }); canvas.fire("pointermove", { clientX: 350, clientY: 110 }); canvas.fire("pointerup");
  assert.deepEqual(editor.selection(), { r0: 1, r1: 3, c0: 1, c1: 3, active: { r: 3, c: 3 } });
  canvas.fire("keydown", { key: "Home" }); assert.deepEqual(editor.selection().active, { r: 3, c: 0 }); canvas.fire("keydown", { key: "Home", ctrlKey: true }); assert.deepEqual(editor.selection().active, { r: 0, c: 0 });
  const wheel = canvas.fire("wheel", { deltaY: 100 }); assert.equal(wheel.prevented, true); assert.equal(wheel.stopped, true); assert.equal(editor.viewport().scrollY, 100);
  editor.select(LIMIT_ROW(), S.LIMITS.columns - 1); assert.ok(editor.viewport().scrollY > 20000000); assert.ok(editor.viewport().scrollX > 1000000);
  canvas.fire("keydown", { key: "ArrowDown" }); assert.equal(editor.selection().active.r, LIMIT_ROW());
});
test("edge: cols·rows의 0 크기·먼 숨은 행과 변경 크기로 그리기·hit test", async () => {
  const { editor, canvas, context } = setup({ cells: { B2: "보임" }, cols: { A: 0, B: 120 }, rows: { "1": 0, "2": 40 } });
  assert.ok(texts(context).includes("보임")); assert.ok(!texts(context).includes("A")); assert.ok(!texts(context).includes("1"));
  canvas.fire("pointerdown", { clientX: 60, clientY: 30 }); await tick(); assert.deepEqual(editor.selection().active, { r: 1, c: 1 });
  editor.open(); assert.equal(editor.input.style.width, "120px"); assert.equal(editor.input.style.height, "40px");
});
test("regression: 밝게·어둡게 토큰 재읽기와 ResizeObserver 재그림", () => {
  const { doc, editor, context } = setup(); doc.palette["--text"] = "text-dark"; context.calls.length = 0;
  const theme = doc.observers.find((o) => o.target === doc.documentElement); theme.callback();
  assert.ok(context.calls.some((c) => c.op === "fillText" && c.fill === "text-dark"));
  editor.element.clientWidth = 300; const resize = doc.observers.find((o) => o.target !== doc.documentElement); resize.target.clientWidth = 300; resize.callback(); assert.equal(editor.viewport().width, 300);
});
test("regression: print는 쓰인 B3:C4만 머리 행·열과 결과 글 DOM 표로", () => {
  const doc = document(), node = S.print(doc, { id: "s", spec: { cells: { B3: "=1+1", C4: "4" }, names: { 먼곳: "Z99" } } }, { results: { s: { sheet: { cells: { B3: { text: "2 m" }, C4: { error: "실패", code: "bad" } } } } } });
  assert.equal(all(node, "canvas").length, 0); assert.equal(all(node, "table").length, 1);
  assert.deepEqual(all(node, "th").map((e) => e.textContent), ["", "B", "C", "3", "4"]); assert.equal(all(node, "td").length, 4);
  assert.deepEqual(all(node, "td").map((e) => e.textContent), ["2 m", "", "", "오류 (bad): 실패"]);
  assert.equal(all(S.print(doc, { id: "e", spec: {} }), "td").length, 0);
});
test("regression: 등록 메뉴·생명주기·index 스크립트 순서", async () => {
  const definitions = {}, doc = document(), window = { padKinds: { register: (kind, def) => { definitions[kind] = def; } }, padTable: T };
  vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../web/regions/sheet.js"), "utf8"), { window, TextEncoder });
  const def = definitions.sheet; assert.equal(def.order, 26); assert.equal(def.menu.id, "add-sheet"); assert.equal(def.menu.insert().kind, "sheet"); assert.ok(window.padSheet);
  const row = { body: doc.createElement("div"), view: { id: "s", spec: {} }, edit: async () => true }; def.draw(row);
  assert.equal(row.mode, "sheet"); assert.equal(def.pending(row), false); row.sheet.open(); row.sheet.input.value = "초안"; assert.equal(def.pending(row), true);
  assert.equal(await def.flush(row), true); row.view.spec = { cells: { A1: "초안" } }; row.result = { sheet: { cells: { A1: { text: "결과" } } } }; def.update(row); assert.match(row.sheet.note.textContent, /결과/);
  assert.equal(def.print(doc, row.view).className, "pregion sheet"); assert.equal(def.draw({ view: { spec: null } }), false);
  const html = fs.readFileSync(path.join(__dirname, "../web/index.html"), "utf8"); assert.ok(html.indexOf('src="regions/table.js"') < html.indexOf('src="regions/sheet.js"')); assert.ok(html.indexOf('src="regions/sheet.js"') < html.indexOf('src="app.js"'));
});
test("edge: 주소 변환 XFD1048576 경계와 읽기 전용", async () => {
  assert.equal(S.column(16383), "XFD"); assert.deepEqual(S.parseAddress("XFD1048576"), { r: LIMIT_ROW(), c: 16383 });
  for (const a of ["XFE1", "A1048577", "A0", "A01", "a1", "AAAA1"]) assert.equal(S.parseAddress(a), null);
  const { editor, input, canvas, name, ops } = setup({}, { apply: undefined }); editor.open(); assert.equal(input.hidden, true); assert.equal(name.disabled, true);
  canvas.fire("paste", { clipboardData: clipboard("1") }); await tick(); assert.equal(ops.length, 0);
});
test("edge: 고치는 중 Tab 끝 열 줄바꿈·Shift+Tab 역이동과 첫 칸 경계", async () => {
  const { editor, canvas } = setup(); editor.select(0, S.LIMITS.columns - 1);
  editor.open(); editor.input.fire("keydown", { key: "Tab" }); await tick(); assert.deepEqual(editor.selection().active, { r: 1, c: 0 });
  editor.open(); editor.input.fire("keydown", { key: "Tab", shiftKey: true }); await tick(); assert.deepEqual(editor.selection().active, { r: 0, c: S.LIMITS.columns - 1 });
  editor.select(0, 0); assert.ok(!canvas.fire("keydown", { key: "Tab", shiftKey: true }).prevented); assert.deepEqual(editor.selection().active, { r: 0, c: 0 });
});
test("edge: 편집 글 바이트 상한·false 응답에서 입력 유지·재시도", async () => {
  let accept = false; const { editor, input, ops, note } = setup({}, { apply: async (op) => { ops.push(op); return accept; } });
  editor.open(); input.value = "한".repeat(1366); input.fire("keydown", { key: "Enter" }); await tick(); assert.equal(ops.length, 0); assert.match(note.textContent, /4096 바이트/); assert.equal(input.hidden, false);
  input.value = "한글"; input.fire("keydown", { key: "Enter" }); await tick(); assert.equal(ops.length, 1); assert.match(note.textContent, /저장하지 못/); assert.equal(input.hidden, false);
  accept = true; input.fire("keydown", { key: "Enter" }); await tick(); assert.equal(ops.length, 2); assert.equal(input.hidden, true); assert.equal(editor.snapshot().cells.A1, "한글");
});
test("edge: 너무 큰 빈 범위 복사도 멈추고 입력 중 붙여넣기는 기본 입력", async () => {
  const { editor, canvas, input, ops, note } = setup(); editor.select(100000, 0, true);
  canvas.fire("copy", { clipboardData: clipboard() }); assert.match(note.textContent, /복사 범위 100,000칸/); assert.equal(ops.length, 0);
  editor.select(0, 0); canvas.fire("keydown", { key: "😀" }); assert.equal(input.value, "😀");
  const event = input.fire("paste", { clipboardData: clipboard("a\tb\nc\td") }); await tick();
  assert.ok(!event.prevented); assert.equal(ops.length, 0); assert.equal(input.value, "😀"); assert.equal(input.hidden, false);
});

test("regression: H1 실제 row.edit 계약으로 시트와 표의 확정 op 전송", async () => {
  const definitions = {}, doc = document(), ops = [];
  const window = { padKinds: { register: (kind, def) => { definitions[kind] = def; } } };
  for (const file of ["table", "sheet"]) vm.runInNewContext(fs.readFileSync(path.join(__dirname, `../web/regions/${file}.js`), "utf8"), { window, TextEncoder });
  for (const [kind, spec] of [["sheet", { cells: {} }], ["table", { columns: [{ name: "값" }], cells: [["1"]] }]]) {
    const row = { body: doc.createElement("div"), view: { id: kind, kind, spec }, edit: async (op) => { ops.push(op); return true; } };
    definitions[kind].draw(row); const grid = row[kind];
    if (kind === "table") grid.open(2, 0); else grid.open();
    assert.equal(grid.input.hidden, false); grid.input.value = "9"; assert.equal(await definitions[kind].flush(row), true);
    assert.equal(ops.at(-1).kind, kind); assert.equal(ops.at(-1).region, kind);
  }
});

test("regression: H3 caret 붙여넣기는 초안에 끼우고 확정 전 op 없음", async () => {
  const { editor, input, ops } = setup(); editor.open(); input.value = "=SUM()"; input.setSelectionRange(5, 5);
  const event = input.fire("paste", { clipboardData: clipboard("B1:B3") });
  assert.ok(!event.prevented); assert.ok(!event.stopped); assert.equal(input.selectionStart, 5);
  // textarea 기본 붙여넣기의 결과를 흉내 낸다.
  input.value = input.value.slice(0, input.selectionStart) + "B1:B3" + input.value.slice(input.selectionEnd);
  assert.equal(ops.length, 0); input.fire("keydown", { key: "Enter" }); await tick(); assert.equal(ops[0].spec.cells.A1, "=SUM(B1:B3)");
});

test("regression: M3 그림·파일 클립보드의 빈 글은 기존 칸을 보존", async () => {
  const { editor, canvas, ops } = setup(), before = editor.snapshot();
  const e = canvas.fire("paste", { clipboardData: { types: ["Files"], getData: () => "" } }); await tick();
  assert.ok(!e.prevented); assert.equal(ops.length, 0); assert.deepEqual(editor.snapshot(), before);
});

test("regression: M1 print.html 스크립트 순서로 표·시트 인쇄 등록과 결과 표", () => {
  const html = fs.readFileSync(path.join(__dirname, "../web/print.html"), "utf8"), window = {}, doc = document();
  const scripts = [...html.matchAll(/<script[^>]*src="([^"]+)"/g)].map((m) => m[1]);
  for (const file of ["kinds.js", "regions/table.js", "regions/sheet.js", "print.js"]) assert.ok(scripts.includes(file));
  assert.ok(scripts.indexOf("kinds.js") < scripts.indexOf("regions/table.js"));
  assert.ok(scripts.indexOf("regions/table.js") < scripts.indexOf("regions/sheet.js"));
  assert.ok(scripts.indexOf("regions/sheet.js") < scripts.indexOf("print.js"));
  for (const file of scripts.filter((s) => ["kinds.js", "regions/table.js", "regions/sheet.js"].includes(s))) vm.runInNewContext(fs.readFileSync(path.join(__dirname, "../web", file), "utf8"), { window, TextEncoder });
  const ctx = { results: { s: { sheet: { cells: { A1: { text: "2 m" } } } }, t: { table: { cells: [[{ text: "3 N" }]] } } } };
  const s = window.padKinds.get("sheet").print(doc, { id: "s", spec: { cells: { A1: "=1+1" } } }, ctx);
  const t = window.padKinds.get("table").print(doc, { id: "t", spec: { columns: [{ name: "힘" }], cells: [["3"]] } }, ctx);
  assert.equal(all(s, "table").length, 1); assert.equal(all(s, "td")[0].textContent, "2 m"); assert.equal(all(t, "table").length, 1);
});

test("regression: M4 응답 전 1 Enter 2 Tab 3 입력은 즉시 이동·직렬 확정·초안 보존", async () => {
  const releases = [], ops = []; const { editor, canvas, input } = setup({}, { apply: (op) => { ops.push(op); return new Promise((r) => releases.push(r)); } });
  canvas.fire("keydown", { key: "1" }); input.fire("keydown", { key: "Enter" });
  assert.deepEqual(editor.selection().active, { r: 1, c: 0 }); assert.equal(input.disabled, undefined);
  canvas.fire("keydown", { key: "2" }); input.fire("keydown", { key: "Tab" });
  assert.deepEqual(editor.selection().active, { r: 1, c: 1 }); canvas.fire("keydown", { key: "3" }); input.setSelectionRange(1, 1);
  assert.equal(ops.length, 1); assert.equal(editor.pending(), true);
  releases.shift()(true); await tick(); assert.equal(ops.length, 2); assert.equal(ops[1].spec.cells.A1, "1"); assert.equal(ops[1].spec.cells.A2, "2");
  releases.shift()(true); await tick(); assert.equal(input.value, "3"); assert.equal(input.selectionStart, 1); assert.equal(input.hidden, false);
  const flushed = editor.flush(); assert.equal(ops.length, 3); releases.shift()(true); assert.equal(await flushed, true); assert.equal(ops[2].spec.cells.B2, "3");
});

test("edge: M4 첫 op 실패는 그 칸과 까닭을 복원하고 뒤 칸 초안도 재시도", async () => {
  let release, accept = false; const ops = [];
  const { editor, canvas, input, note } = setup({}, { apply: (op) => { ops.push(op); return accept ? true : new Promise((r) => { release = r; }); } });
  canvas.fire("keydown", { key: "1" }); input.fire("keydown", { key: "Enter" });
  canvas.fire("keydown", { key: "2" }); input.fire("keydown", { key: "Tab" }); canvas.fire("keydown", { key: "3" });
  release(false); await tick(); assert.equal(ops.length, 1); assert.deepEqual(editor.selection().active, { r: 0, c: 0 });
  assert.equal(input.value, "1"); assert.equal(input.hidden, false); assert.match(note.textContent, /저장하지 못/);
  accept = true; assert.equal(await editor.flush(), true); assert.deepEqual(editor.snapshot().cells, { A1: "1", A2: "2", B2: "3" });
});

test("regression: M5 편집 밖 Tab·Shift+Tab은 격자 초점을 가두지 않음", () => {
  const { editor, canvas } = setup(); editor.select(4, 3);
  for (const shiftKey of [false, true]) { const e = canvas.fire("keydown", { key: "Tab", shiftKey }); assert.ok(!e.prevented); assert.ok(!e.stopped); assert.deepEqual(editor.selection().active, { r: 4, c: 3 }); }
});

test("regression: L4 화살표는 연속 숨은 열·행과 끝의 숨은 칸을 건너뜀", () => {
  const { editor, canvas } = setup({ cols: { B: 0, C: 0, XFD: 0 }, rows: { "2": 0, "3": 0, "1048576": 0 } });
  for (const [key, target] of [["ArrowRight", { r: 0, c: 3 }], ["ArrowDown", { r: 3, c: 3 }], ["ArrowLeft", { r: 3, c: 0 }], ["ArrowUp", { r: 0, c: 0 }]]) { canvas.fire("keydown", { key }); assert.deepEqual(editor.selection().active, target); }
  editor.select(S.LIMITS.rows - 2, S.LIMITS.columns - 2);
  for (const key of ["ArrowRight", "ArrowDown"]) canvas.fire("keydown", { key });
  assert.deepEqual(editor.selection().active, { r: S.LIMITS.rows - 2, c: S.LIMITS.columns - 2 }); editor.open(); assert.notEqual(editor.input.style.width, "0px");
});

// ---- W9-1 SH3: 정렬·필터·조건부 서식·채우기·잘라 붙이기 (참조 조정은 Rust sheet.rs 시험 — 여기 call 은 대역) ----
function withCall(spec, reply, options = {}) {
  const calls = [], s = setup(spec, { call: async (name, args) => { calls.push({ name, args }); if (reply instanceof Error) throw reply; return reply; }, ...options });
  Object.assign(s.doc.palette, { "--warn-bg": "warn-bg-light", "--warn-ink": "warn-ink-light", "--error-bg": "error-bg-light", "--ok-bg": "ok-bg-light" });
  return { ...s, calls };
}
const buttons = (editor) => editor.tools.children.filter((c) => c.tagName === "button");
const settle = async () => { for (let i = 0; i < 4; i++) await tick(); };
test("regression: SH3 조건 글 해석과 비교(수 앞 토큰·글 같음·사이)", () => {
  const P = S.parseCondition, M = S.matches;
  assert.ok(M(P(">5"), "6 m")); assert.ok(!M(P(">5"), "5")); assert.ok(M(P("<5"), "4.5")); assert.ok(!M(P("<5"), "글"));
  assert.ok(M(P("=글"), "글")); assert.ok(M(P("=A"), "a")); assert.ok(M(P("=2"), "2.0")); assert.ok(!M(P("=2"), "3"));
  assert.ok(M(P("7..3"), "5")); assert.ok(M(P("3..7"), "7")); assert.ok(!M(P("3..7"), "7.1")); assert.ok(!M(P(">5"), ""));
  for (const bad of ["", "5", "..", "a..b", ">"]) assert.equal(P(bad), null, bad);
});
test("regression: SH3 정렬·채우기는 Rust transform 응답 spec 을 op 하나로 보낸다(단축키·단추)", async () => {
  const next = { cells: { A1: "1", A2: "3" } };
  const { editor, canvas, ops, calls } = withCall({ cells: { A1: "3", A2: "1" } }, { spec: next }, { result: { cells: { A1: { text: "3" }, A2: { text: "1" } } } });
  assert.equal(buttons(editor).length, 4); assert.ok(buttons(editor).every((b) => !b.disabled && b.attrs["aria-label"]));
  editor.select(0, 0); editor.select(1, 0, true); canvas.fire("keydown", { key: "ArrowDown", altKey: true, shiftKey: true }); await settle();
  assert.deepEqual([calls[0].name, calls[0].args.action, calls[0].args.range, calls[0].args.key, calls[0].args.desc, calls[0].args.keys], ["transform", "sort", "A1:A2", "A", true, ["3", "1"]]);
  assert.deepEqual(ops, [{ op: "kind", kind: "sheet", region: "s1", spec: next }]);
  editor.select(1, 1); const f = canvas.fire("keydown", { key: "d", ctrlKey: true }); await settle();
  assert.ok(f.prevented); assert.deepEqual([calls[1].args.action, calls[1].args.range], ["fill_down", "B1:B2"]);
  canvas.fire("keydown", { key: "r", ctrlKey: true }); await settle(); assert.deepEqual([calls[2].args.action, calls[2].args.range], ["fill_right", "A2:B2"]);
  editor.select(0, 0); editor.select(1, 0, true); buttons(editor)[2].fire("click"); await settle(); assert.deepEqual([calls[3].args.action, calls[3].args.range], ["fill_down", "A1:A2"]);
});
test("edge: SH3 한 칸 정렬은 쓴 범위 전체, 기준 열 범위 밖·채울 곳 없음·call 오류·그 사이 바뀜은 op 없이 까닭만", async () => {
  const same = { cells: { A1: "2", B1: "1", A2: "1", B2: "2" } }, a = withCall(same, { spec: same });
  a.editor.select(1, 0); await a.editor.sortRange(false); assert.deepEqual([a.calls[0].args.range, a.calls[0].args.key], ["A1:B2", "A"]);
  a.editor.select(0, 0); await a.editor.fillRange(true); assert.match(a.note.textContent, /채울 칸이 없습니다/); assert.equal(a.calls.length, 1);
  a.editor.select(0, 3); await a.editor.sortRange(false); assert.match(a.note.textContent, /정렬 범위 안에 없습니다/); assert.equal(a.calls.length, 1);
  const e = withCall({ cells: { A1: "1" } }, new Error("Rust 가 거절")); await e.editor.sortRange(false); assert.match(e.note.textContent, /Rust 가 거절/); assert.equal(e.ops.length, 0);
  let release; const slow = setup({ cells: { A1: "1", A2: "0" } }, { call: () => new Promise((r) => { release = () => r({ spec: { cells: {} } }); }) });
  const pending = slow.editor.sortRange(false); await settle(); slow.editor.update({ cells: { A1: "5" } }, null); release(); assert.equal(await pending, false);
  assert.match(slow.note.textContent, /그 사이 바뀌어/); assert.equal(slow.ops.length, 0);
  const view = setup({ cells: { A1: "1" } }); assert.ok(buttons(view.editor).every((b) => b.disabled), "call 없으면 편집 단추는 꺼짐");
  assert.equal(await view.editor.sortRange(false), false); assert.equal(view.ops.length, 0);
});
test("regression: SH3 잘라 붙이기는 잘라 둔 범위와 같은 글일 때만 move, 다른 글은 보통 붙여넣기", async () => {
  const { editor, canvas, ops, calls, note } = withCall({ cells: { A1: "1", A2: "2" } }, { spec: { cells: { C1: "1", C2: "2" } } });
  editor.select(0, 0); editor.select(1, 0, true); const clip = clipboard(); const cut = canvas.fire("cut", { clipboardData: clip });
  assert.ok(cut.prevented); assert.equal(clip.text, "1\r\n2"); assert.match(note.textContent, /잘라 둠/); assert.equal(ops.length, 0, "자르기만으로는 op 없음");
  editor.select(0, 2); canvas.fire("paste", { clipboardData: clipboard("1\r\n2") }); await settle();
  assert.deepEqual([calls[0].args.action, calls[0].args.range, calls[0].args.to], ["move", "A1:A2", "C1"]); assert.equal(ops.length, 1);
  canvas.fire("paste", { clipboardData: clipboard("1\r\n2") }); await settle(); assert.equal(calls.length, 1, "한 번 붙이면 표시가 풀려 다음은 보통 붙여넣기");
  editor.select(0, 0); editor.select(1, 0, true); canvas.fire("cut", { clipboardData: clipboard() }); editor.select(0, 3);
  canvas.fire("paste", { clipboardData: clipboard("남의 글") }); await settle(); assert.equal(calls.length, 1); assert.equal(ops.at(-1).spec.cells.D1, "남의 글");
});
test("regression: SH3 필터는 보기 전용 — 맞지 않는 행을 숨기고 칸·op 는 그대로, 해제하면 돌아온다", () => {
  const cells = { A1: "값", A2: "50", A3: "120", A4: "글", A5: "80" }, { editor, ops, note, canvas, context } = withCall({ cells }, { spec: {} });
  editor.select(0, 0); assert.equal(editor.setFilter(">60"), true);
  const seen = () => { context.calls.length = 0; editor.paint(); return texts(context); };
  assert.deepEqual(seen().filter((t) => ["50", "120", "글", "80", "값"].includes(t)), ["값", "120", "80"], "머리·120·80 만 보임"); assert.match(note.textContent, /필터 A열 >60 \(2행 숨김\)/);
  assert.deepEqual(editor.snapshot().cells, cells); assert.equal(ops.length, 0);
  editor.select(0, 0); canvas.fire("keydown", { key: "ArrowDown" }); assert.deepEqual(editor.selection().active, { r: 2, c: 0 }, "숨은 행은 화살표가 건너뜀");
  assert.equal(editor.setFilter("뜻모를"), false); assert.match(note.textContent, /필터 조건 모양/); assert.match(note.textContent, /필터 A열 >60/, "잘못된 조건은 기존 필터를 지우지 않음");
  assert.equal(editor.setFilter(""), true); assert.equal(seen().filter((t) => ["50", "120", "글", "80", "값"].includes(t)).length, 5); assert.doesNotMatch(note.textContent, /필터/);
  editor.select(1, 0); editor.select(3, 0, true); editor.setFilter("=글"); assert.match(note.textContent, /필터 A열 =글 \(1행 숨김\)/);
  editor.filterBox.value = "<9"; assert.ok(editor.filterBox.fire("keydown", { key: "Enter" }).prevented);
});
test("regression: SH3 조건부 서식은 토큰 색으로 바탕·글자를 칠하고 같은 범위 빈 조건은 지운다", () => {
  const { editor, context } = withCall({ cells: { A1: "5", A2: "20", A3: "글" } }, { spec: {} }, { result: { cells: { A1: { text: "5" }, A2: { text: "20" }, A3: { text: "글" } } } });
  editor.select(0, 0); editor.select(2, 0, true); editor.toneBox.value = "warn"; assert.equal(editor.setRule(">10"), true);
  const filled = () => context.calls.filter((c) => c.op === "fillRect" && c.fill === "warn-bg-light"), inked = (t) => context.calls.find((c) => c.op === "fillText" && c.args[0] === t);
  context.calls.length = 0; editor.paint();
  assert.equal(filled().length, 1); assert.equal(inked("20").fill, "warn-ink-light"); assert.notEqual(inked("5").fill, "warn-ink-light");
  assert.equal(editor.setRule("값아님"), false);
  assert.equal(editor.setRule(""), true); context.calls.length = 0; editor.paint(); assert.equal(filled().length, 0);
  for (let i = 0; i < 64; i++) editor.setRule(">1"); assert.equal(editor.setRule(">1"), false);
});

// ---- W9-1 SH3 고침1: 결함 목록 1·4·5 ----
test("edge: SH3 고침1-1 복사는 잘라내기 표시를 풀고, 잘라 둔 뒤 원본이 바뀌면 표시가 풀린다", async () => {
  const { editor, canvas, ops, calls } = withCall({ cells: { A1: "1", B1: "1" } }, { spec: { cells: {} } });
  editor.select(0, 0); canvas.fire("cut", { clipboardData: clipboard() });
  editor.select(0, 1); canvas.fire("copy", { clipboardData: clipboard() });
  editor.select(0, 2); canvas.fire("paste", { clipboardData: clipboard("1") }); await settle();
  assert.equal(calls.length, 0, "복사 뒤 붙여넣기는 A1 을 옮기지 않는다"); assert.equal(ops.at(-1).spec.cells.C1, "1"); assert.equal(ops.at(-1).spec.cells.A1, "1");
  editor.select(0, 0); canvas.fire("cut", { clipboardData: clipboard() }); editor.update({ cells: { A1: "9", B1: "1" } }, null);
  editor.select(0, 3); canvas.fire("paste", { clipboardData: clipboard("1") }); await settle(); assert.equal(calls.length, 0, "원본이 바뀐 뒤에는 보통 붙여넣기");
  editor.select(0, 0); canvas.fire("cut", { clipboardData: clipboard() }); editor.update(editor.snapshot(), { cells: {} });
  editor.select(0, 4); canvas.fire("paste", { clipboardData: clipboard("9") }); await settle(); assert.equal(calls.length, 1, "내용이 그대로면(결과 갱신만) 표시 유지");
});
test("edge: SH3 고침1-4 필터로 숨긴 행은 Enter 이동이 건너뛰고, 여러 행 붙여넣기가 덮으려 하면 막고 알린다", async () => {
  const cells = { A1: "값", A2: "50", A3: "120" }, { editor, canvas, input, ops, note } = withCall({ cells }, { spec: {} });
  editor.select(0, 0); editor.setFilter(">60");
  canvas.fire("keydown", { key: "Enter" }); assert.deepEqual(editor.selection().active, { r: 2, c: 0 }, "Enter 가 숨은 A2 를 건너뜀");
  canvas.fire("keydown", { key: "Enter", shiftKey: true }); assert.deepEqual(editor.selection().active, { r: 0, c: 0 });
  canvas.fire("keydown", { key: "9" }); input.fire("keydown", { key: "Enter" }); await settle();
  assert.deepEqual(editor.selection().active, { r: 2, c: 0 }); assert.equal(ops.at(-1).spec.cells.A2, "50", "숨은 칸은 그대로");
  const before = ops.length; editor.select(0, 0); canvas.fire("paste", { clipboardData: clipboard("x\ny") }); await settle();
  assert.equal(ops.length, before, "op 없음"); assert.match(note.textContent, /필터/); assert.equal(editor.snapshot().cells.A2, "50");
  canvas.fire("paste", { clipboardData: clipboard("z") }); await settle(); assert.equal(ops.length, before + 1, "한 행은 그대로 허용");
  editor.select(2, 5); canvas.fire("paste", { clipboardData: clipboard("x\ny") }); await settle(); assert.equal(ops.length, before + 2, "숨은 행을 안 덮는 곳은 허용");
});
test("edge: SH3 고침1-5 편집 중 정렬은 먼저 확정한 값으로 키를 만든다", async () => {
  const { editor, input, ops, calls } = withCall({ cells: { A1: "3", A2: "1" } }, { spec: { cells: {} } });
  editor.select(0, 0); editor.open(); input.value = "0";
  await editor.sortRange(false);
  assert.deepEqual(calls[0].args.keys, ["0", "1"]); assert.equal(calls[0].args.spec.cells.A1, "0"); assert.equal(ops[0].spec.cells.A1, "0", "확정 op 가 정렬 op 보다 먼저");
});

// ---- W9-1 SH3 고침2: 2회차 회귀 둘 ----
test("edge: SH3 고침2-1 정렬은 명령을 받은 순간의 범위·기준 열로, 저장 응답 사이 선택을 옮겨도 안 바뀐다", async () => {
  let release; const gate = new Promise((r) => { release = r; });
  const cells = { A1: "2", A2: "1", B1: "9", B2: "8" }, { editor, input, calls } = withCall({ cells }, { spec: { cells: {} } }, { apply: async (op) => { await gate; return true; } });
  editor.select(0, 0); editor.open(); input.value = "3"; editor.select(1, 0, true);
  const pending = editor.sortRange(false); await settle(); editor.select(0, 1); release(); await pending; await settle();
  assert.equal(calls.length, 1); assert.deepEqual([calls[0].args.range, calls[0].args.key, calls[0].args.keys], ["A1:A2", "A", ["3", "1"]]);
});
test("edge: SH3 고침2-2 값이 같고 cells 키 순서만 다른 갱신은 잘라내기 표시를 풀지 않는다", async () => {
  const { editor, canvas, calls } = withCall({ cells: { A1: "1", B1: "2" } }, { spec: { cells: {} } });
  editor.select(0, 0); canvas.fire("cut", { clipboardData: clipboard() }); editor.update({ cells: { B1: "2", A1: "1" } }, { cells: {} });
  editor.select(0, 2); canvas.fire("paste", { clipboardData: clipboard("1") }); await settle(); assert.equal(calls.length, 1, "표시 유지 — 옮기기 호출");
});
