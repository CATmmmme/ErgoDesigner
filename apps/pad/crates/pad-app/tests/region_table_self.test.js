// web/regions/table.js 안에 있던 시험을 옮긴 것(슬롭 정리 1). 실행: node --test crates/pad-app/tests/region_table_self.test.js
const _path = require("node:path");
require("../web/ime.js"); // 전역 isImeKeyEvent(조합 중 Enter·Esc 가드) — index.html 의 ime.js 와 같다
const mod = require("../web/regions/table.js");
const WEB_FILE = _path.join(__dirname, "../web/regions/table.js");
const WEB_DIR = _path.dirname(WEB_FILE);
const test = require("node:test"), assert = require("node:assert/strict");
const T = mod;
class El {
  constructor(tag, doc) { this.tagName = tag; this.ownerDocument = doc; this.children = []; this.dataset = {}; this.attrs = {}; this.handlers = {}; this.hidden = false; this.value = ""; }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  append(...els) {
    for (const el of els) {
      if (el.parent) el.parent.children = el.parent.children.filter((c) => c !== el);
      this.children.push(el); el.parent = this;
    }
  }
  replaceChildren(...els) { for (const el of this.children) el.parent = null; this.children = []; this.append(...els); }
  addEventListener(type, fn) { this.handlers[type] = fn; }
  focus() { this.ownerDocument.activeElement = this; }
  fire(type, extra = {}) {
    const e = { key: "", shiftKey: false, preventDefault() { this.prevented = true; }, stopPropagation() { this.stopped = true; }, ...extra };
    this.handlers[type]?.(e); return e;
  }
}
require("./common/readonly_guard.cjs").guardReadonly(El);
function document() {
  const doc = { createElement: (tag) => new El(tag, doc) };
  doc.head = new El("head", doc);
  doc.getElementById = (id) => doc.head.children.find((el) => el.id === id);
  return doc;
}
const spec = () => ({ columns: [{ name: "힘", unit: "N", future: { keep: true } }, { name: "길이", unit: "m" }], cells: [["1", "2"], ["3", "4"]] });
const tick = () => new Promise((resolve) => setImmediate(resolve));
function setup(options = {}) {
  const doc = document(), ops = [], history = [spec()];
  const editor = T.createGrid(doc, spec(), { region: "t1", apply: async (op) => { ops.push(op); history.push(op.spec); return true; }, ...options });
  return { doc, editor, ops, history, input: editor.input };
}
const all = (el, tag) => [...(el.tagName === tag ? [el] : []), ...el.children.flatMap((c) => all(c, tag))];
test("TSV 회귀: 탭·한글·CRLF와 마지막 줄 구분자", () => {
  assert.deepEqual(T.parseTSV("한글\t2\r\n3\t4\r\n"), [["한글", "2"], ["3", "4"]]);
});
test("TSV 경계: 따옴표 안 탭·줄바꿈·겹따옴표·빈 마지막 셀 왕복", () => {
  const cells = [["a\tb", '"한글"\n둘', ""], ["", "", ""]];
  assert.deepEqual(T.parseTSV(T.toTSV(cells)), cells);
  assert.deepEqual(T.parseTSV(""), [[""]]);
  assert.throws(() => T.parseTSV('"미완료'), /닫히지/);
  assert.throws(() => T.parseTSV('"닫힘"글'), /구분자/);
});
test("블록 확장: 기존 열 메타·원본 보존, 새 이름은 빈 글", () => {
  const original = spec(), before = JSON.stringify(original);
  const next = T.putCells(original, 2, 1, [["5", "6"]]);
  assert.equal(JSON.stringify(original), before);
  assert.equal(next.columns[0].future.keep, true);
  assert.equal(next.columns[2].name, "");
  assert.deepEqual(next.cells, [["1", "2", ""], ["3", "4", ""], ["", "5", "6"]]);
});
test("블록 경계: 승인한 상한은 허용, 초과·음수는 원자 거부", () => {
  assert.equal(T.putCells(spec(), 999, 63, [["x"]]).cells.length, 1000);
  assert.equal(T.putCells(spec(), 0, 0, [["x".repeat(4096)]]).cells[0][0].length, 4096);
  for (const [r, c, b] of [[1000, 0, [["x"]]], [0, 64, [["x"]]], [-1, 0, [["x"]]], [0, 0, [["x".repeat(4097)]]]]) assert.throws(() => T.putCells(spec(), r, c, b));
  assert.throws(() => T.check({ columns: [], cells: [["x"]] }), /행 길이/);
});
test("격자 회귀: 이름·단위 2행과 입력칸 한 개, 재활성화도 같은 칸", () => {
  const { editor, input } = setup();
  assert.equal(all(editor.element, "thead")[0].children.length, 2);
  editor.open(2, 0); editor.open(3, 1);
  assert.equal(input.value, "4");
  assert.equal(all(editor.element, "textarea").length, 1);
});
test("키 이동 회귀: Enter·Tab·Shift+Tab·방향키는 확정 후 이동", async () => {
  for (const [key, shift, target] of [["Enter", false, "3"], ["Tab", false, "2"], ["Tab", true, "m"], ["ArrowDown", false, "3"], ["ArrowRight", false, "2"], ["ArrowUp", false, "N"]]) {
    const { editor, input, ops } = setup();
    editor.open(2, 0); input.value = "10";
    const e = input.fire("keydown", { key, shiftKey: shift }); await tick();
    assert.equal(e.prevented, true); assert.equal(input.value, target);
    assert.equal(ops.length, 1); assert.equal(ops[0].spec.cells[0][0], "10");
  }
});
test("키 이동: 판에서 거른(display:none) 줄·열은 건너뛴다 — 숨은 칸으로 초점이 가 글이 버려지던 것(보드 3단계 결함 찾기 1회차 5)", async () => {
  const hide = (editor, row) => { const tbody = all(editor.element, "table")[0].children[1]; tbody.children[row].style = { display: "none" }; };
  // 데이터 첫 줄(표시 행 2)이 숨음: 단위 칸에서 Enter 하면 숨은 줄을 넘어 다음 줄(3)로
  let { editor, input, ops } = setup();
  editor.open(1, 0); hide(editor, 0); input.value = "kN";
  input.fire("keydown", { key: "Enter" }); await tick();
  assert.equal(input.value, "3", "숨은 줄(1)을 건너뛰어 3 칸"); assert.equal(ops.length, 1);
  // 끝 줄이 숨음: 마지막으로 보이는 줄에서 ArrowDown 하면 제자리(초점을 잃지 않는다)
  ({ editor, input, ops } = setup());
  editor.open(2, 0); hide(editor, 1);
  input.fire("keydown", { key: "ArrowDown" }); await tick();
  assert.equal(input.value, "1", "보이는 칸이 없으면 제자리");
  // 열이 숨음: Tab 이 숨은 열 칸을 건너 다음 줄 첫 칸으로
  ({ editor, input, ops } = setup());
  const cells = all(editor.element, "td"); for (const td of cells) if (td.dataset.col === "1") td.style = { display: "none" };
  const heads = all(editor.element, "th"); for (const th of heads) if (th.dataset.col === "1") th.style = { display: "none" };
  editor.open(2, 0);
  input.fire("keydown", { key: "Tab" }); await tick();
  assert.equal(input.value, "3", "숨은 2열을 건너 다음 줄 1열");
});
test("키 이동 경계: 첫·마지막 칸을 넘지 않는다", () => {
  assert.deepEqual(T.move(0, 0, "Tab", true, 4, 2), [0, 0]);
  assert.deepEqual(T.move(3, 1, "Tab", false, 4, 2), [3, 1]);
  assert.deepEqual(T.move(0, 0, "ArrowLeft", false, 4, 2), [0, 0]);
  assert.deepEqual(T.move(3, 1, "Enter", false, 4, 2), [3, 1]);
});
test("Esc 회귀: 현재 칸만 취소하고 op·문서 undo를 만들지 않는다", async () => {
  const { editor, input, ops } = setup();
  editor.open(2, 0); input.value = "취소"; input.fire("keydown", { key: "Escape" });
  await tick(); assert.equal(input.hidden, true); assert.equal(ops.length, 0);
  editor.open(2, 0); assert.equal(input.value, "1");
});
test("Esc 경계: 한글 조합 중에는 취소하지 않는다", () => {
  const { editor, input } = setup(); editor.open(2, 0);
  input.fire("compositionstart"); input.value = "한";
  input.fire("keydown", { key: "Escape", isComposing: true });
  assert.equal(input.hidden, false); assert.equal(input.value, "한");
});
test("IME 회귀: compositionend 후 Enter에서만 완성 글 확정", async () => {
  const { editor, input, ops } = setup(); editor.open(2, 0);
  input.fire("compositionstart"); input.value = "ㅎ";
  input.fire("keydown", { key: "Enter", isComposing: true });
  assert.equal(ops.length, 0); input.value = "한글"; input.fire("compositionend");
  assert.equal(ops.length, 0); input.fire("keydown", { key: "Enter" }); await tick();
  assert.equal(ops[0].spec.cells[0][0], "한글");
});
test("IME 경계: blur 중 조합은 compositionend까지 대기", async () => {
  const { editor, input, ops } = setup(); editor.open(2, 0);
  input.fire("compositionstart"); input.value = "한"; input.fire("blur");
  assert.equal(ops.length, 0); assert.equal(await editor.flush(), false);
  input.value = "한국"; input.fire("compositionend"); await tick();
  assert.equal(ops.length, 1); assert.equal(ops[0].spec.cells[0][0], "한국");
});
test("TSV 붙여넣기 회귀: C1 교체 op 하나, 한 undo로 블록 전체 복구", async () => {
  const { editor, input, ops, history } = setup(); editor.open(2, 0);
  input.fire("paste", { clipboardData: { getData: () => "5\t6\n7\t8" } }); await tick();
  assert.equal(ops.length, 1); assert.equal(ops[0].op, "kind"); assert.equal(ops[0].kind, "table");
  assert.deepEqual(ops[0].spec.cells, [["5", "6"], ["7", "8"]]);
  history.pop(); editor.update(history.at(-1), null);
  assert.deepEqual(editor.snapshot(), spec());
});
test("붙여넣기 경계: 상한 초과·잘못된 따옴표는 입력·문서 보존", async () => {
  const { editor, input, ops } = setup(); editor.open(2, 0);
  input.fire("paste", { clipboardData: { getData: () => "x".repeat(4097) } }); await tick();
  assert.equal(ops.length, 0); assert.deepEqual(editor.snapshot(), spec());
  assert.match(all(editor.element, "p")[0].textContent, /상한/);
});
test("열 오류 표시: 엔진이 알린 열 오류를 머리 칸에 표시", () => {
  const { editor } = setup({ result: { cells: [], columns: [{ error: "단위 오류" }, {}] } });
  const heads = all(editor.element, "th").filter((th) => th.dataset.row === "0");
  assert.equal(heads[0].attrs["aria-invalid"], "true"); assert.match(heads[0].attrs["aria-label"], /단위 오류/);
  assert.equal(heads[0].className, "table-error"); assert.equal(heads[1].attrs["aria-invalid"], undefined);
});
test("오류 표시 회귀: 엔진 셀 오류·값을 표시하고 HTML은 글로만", () => {
  const { editor } = setup({ result: { cells: [[{ error: "단위 오류" }, { text: "<img>" }]] } });
  const cells = all(editor.element, "td");
  assert.equal(cells[0].attrs["aria-invalid"], "true"); assert.match(cells[0].textContent, /단위 오류/);
  assert.equal(cells[1].textContent, "<img>"); assert.equal(cells[1].children.length, 0);
});
test("오류 표시 경계: 결과 없는 칸은 원문, 빈 글을 숫자로 바꾸지 않는다", () => {
  const doc = document(), s = spec(); s.cells[0][0] = "";
  const editor = T.createGrid(doc, s, {});
  assert.equal(all(editor.element, "td")[0].textContent, "");
  assert.equal(all(editor.element, "td")[1].textContent, "2");
});
test("인쇄 회귀: 모든 행·이름·단위 머리와 결과, 입력칸 없이 인쇄", () => {
  const doc = document(), row = T.print(doc, { id: "t", spec: spec() }, { results: { t: { table: { cells: [[{ text: "100" }]] } } } });
  assert.equal(row.className, "pregion table");
  assert.equal(all(row, "thead")[0].children.length, 2);
  assert.equal(all(row, "tbody")[0].children.length, 2);
  assert.equal(all(row, "td")[0].textContent, "100"); assert.equal(all(row, "textarea").length, 0);
  const css = require("node:fs").readFileSync(require("node:path").join(WEB_DIR, "table.css"), "utf8");
  assert.match(css, /\.pregion\.table thead\s*\{\s*display: table-header-group/);
  assert.match(css, /\.pregion\.table tr\s*\{\s*break-inside: avoid/);
  assert.match(css, /\.pregion\.table\s*\{[^}]*break-inside: auto/);
});
test("인쇄 경계: 빈 표·긴 표 모두 머리 구조 유지, 스타일 중복 없음", () => {
  const doc = document();
  T.print(doc, { spec: { columns: [], cells: [] } });
  const s = spec(); s.cells = Array.from({ length: 1000 }, () => ["a", "b"]);
  const row = T.print(doc, { spec: s });
  assert.equal(all(row, "tbody")[0].children.length, 1000); assert.equal(doc.head.children.length, 1);
});
test("실패 응답은 입력 보존·재시도, 성공 뒤 같은 blur는 중복 op 없음", async () => {
  let ok = false, count = 0;
  const { editor, input } = setup({ apply: async () => { count++; return ok; } });
  editor.open(2, 0); input.value = "수정";
  assert.equal(await editor.flush(), false); assert.equal(input.value, "수정");
  ok = true; assert.equal(await editor.flush(), true); assert.equal(await editor.flush(), true); assert.equal(count, 2);
});
test("대기 응답이 미확정 글을 덮지 않고 읽기 전용은 저장하지 않는다", () => {
  const { editor, input } = setup(); editor.open(2, 0); input.value = "남길 글";
  editor.update(spec(), null); assert.equal(input.value, "남길 글");
  const read = setup({ apply: undefined }); read.editor.open(2, 0);
  assert.equal(read.input.hidden, true); assert.match(all(read.editor.element, "p")[0].textContent, /읽기 전용/);
});
test("실패 후 Esc는 현재 칸만 마지막 확정값으로 되돌린다", async () => {
  const { editor, input } = setup({ apply: async () => false });
  editor.open(2, 0); input.value = "실패한 글"; await editor.flush();
  assert.equal(editor.pending(), true);
  input.fire("keydown", { key: "Escape" });
  assert.equal(editor.snapshot().cells[0][0], "1"); assert.equal(editor.pending(), false);
});
test("blur 확정은 다른 컨트롤로 옮긴 초점을 빼앗지 않는다", async () => {
  const { editor, input, doc, ops } = setup();
  editor.open(2, 0); input.value = "5";
  const outside = doc.createElement("button"); outside.focus(); input.fire("blur"); await tick();
  assert.equal(ops.length, 1); assert.equal(doc.activeElement, outside);
});
test("등록표 회귀: 표 메뉴·draw·인쇄·호스트 생명주기 등록", () => {
  const fs = require("node:fs"), vm = require("node:vm"), path = require("node:path");
  const doc = document(), defs = new Map();
  const window = { document: doc, padKinds: { register: (kind, def) => defs.set(kind, def) } };
  vm.runInNewContext(fs.readFileSync(WEB_FILE, "utf8"), { window });
  const def = defs.get("table");
  assert.equal(def.menu.insert().kind, "table");
  const row = { body: doc.createElement("div"), view: { id: "t", spec: spec() } };
  def.draw(row); assert.equal(row.mode, "table"); assert.equal(def.pending(row), false);
  assert.equal(def.print(doc, row.view).className, "pregion table");
  assert.equal(def.draw({ view: { spec: null } }), false);
});
