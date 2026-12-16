// 학술팀 94회 지적 재현(loop94 A.md 1~5·8·9번, 6·7번은 다루지 않음).
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

// 창을 띄우지 않고 그림 보기·캔버스를 부르기 위한 최소 DOM(loop85 와 같은 방식)
const made = [];
class E {
  constructor(t) { this.tagName = t; this.children = []; this.dataset = {}; this.ev = {}; this.attrs = {}; this.style = {}; this.classList = { add() {}, remove() {}, toggle() {} }; made.push(this); }
  setAttribute(k, v) { this.attrs[k] = v; }
  append(...x) { this.children.push(...x); }
  replaceChildren(...x) { this.children = x; }
  addEventListener(k, f) { this.ev[k] = f; }
  removeEventListener() {}
  replaceWith() {}
  remove() {}
  focus() {}
  querySelector() { return null; }
  getBoundingClientRect() { return { width: 100, height: 100 }; }
  getContext() { return { drawImage() {}, translate() {}, scale() {}, rotate() {} }; }
  toBlob(f) { f(new Blob([this.width + "x" + this.height])); }
}
globalThis.Node = E;
globalThis.window = { addEventListener() {} };
globalThis.document = {
  documentElement: { style: {} }, body: new E("body"), activeElement: null,
  addEventListener() {}, removeEventListener() {},
  createElement: (t) => new E(t), createElementNS: (_, t) => new E(t), createTextNode: (t) => t,
};
globalThis.ResizeObserver = class { observe() {} disconnect() {} };
globalThis.CSS = { escape: (x) => x };

// ---------- 1. 속성 종류 파일 읽기 실패·손상 JSON 이면 쓰지 않는다 ----------
test("1: 종류 파일 읽기 실패면 저장을 멈추고 기존 기록을 지키며 오류를 알린다", async () => {
  const { setPropsHost, saveType } = await import(web("props/host.js"));
  const orig = JSON.stringify({ types: { old: "number" }, extra: 7 });
  let disk = orig;
  setPropsHost({ readFile: async () => { throw new Error("read failed"); }, writeFile: async (p, t) => { disk = t; } });
  await assert.rejects(saveType("new", "text"), /read failed/);
  assert.equal(disk, orig);
  // 손상 JSON 도 빈 기록으로 바꿔 덮지 않는다
  setPropsHost({ readFile: async () => "{ types: broken", writeFile: async (p, t) => { disk = t; } });
  await assert.rejects(saveType("new", "text"));
  assert.equal(disk, orig);
  // 파일 없음(null)은 새로 만든다
  disk = null;
  setPropsHost({ readFile: async () => null, writeFile: async (p, t) => { disk = t; } });
  await saveType("new", "text");
  assert.deepEqual(JSON.parse(disk).types, { new: "text" });
  // 읽기가 나중에 되면 다시 읽어 기존 위에 쓴다(실패가 굳지 않음)
  let fail = true;
  disk = orig;
  setPropsHost({ readFile: async () => { if (fail) throw new Error("x"); return disk; }, writeFile: async (p, t) => { disk = t; } });
  await assert.rejects(saveType("new", "text"));
  fail = false;
  await saveType("new", "text");
  assert.deepEqual(JSON.parse(disk), { types: { old: "number", new: "text" }, extra: 7 });
});

// ---------- 2. 끄는 중 바깥 변경은 그 조작을 취소한다 ----------
test("2: 캔버스 끄는 중 setText 로 바뀐 내용은 끝난 뒤 되돌리기로 지워지지 않는다", async () => {
  const { CanvasView: C } = await import(web("canvasview.js"));
  const ev = {}, root = { addEventListener: (k, f) => (ev[k] = f), focus() {}, setPointerCapture() {}, classList: { add() {}, remove() {} } };
  const target = { tagName: "DIV", dataset: { id: "a" }, closest: (s) => (s === ".cv-node" ? target : null), classList: { contains: () => false }, getAttribute: () => null };
  const v = Object.assign(Object.create(C.prototype), { root, doc: { nodes: [{ id: "a", type: "text", x: 0, y: 0, width: 120, height: 60, text: "OLD" }], edges: [] }, undoStack: [], redoStack: [], sel: new Set(["a"]), world: { querySelectorAll: () => [], querySelector: () => null }, toWorld: (x, y) => ({ x, y }), render() {}, renderEdges() {}, opts: { onChange() {} } });
  v.bind();
  ev.pointerdown({ target, button: 0, clientX: 0, clientY: 0 });
  ev.pointermove({ clientX: 10, clientY: 0 });
  v.setText(JSON.stringify({ nodes: [{ id: "a", type: "text", x: 0, y: 0, width: 120, height: 60, text: "REMOTE" }], edges: [] }));
  ev.pointerup({});
  v.undo();
  assert.equal(v.doc.nodes[0].text, "REMOTE");
  assert.equal(v.doc.nodes[0].x, 0, "옛 끌기 위치가 새 문서에 남지 않음");
});

// ---------- 3. 여는 펜스와 맞지 않는 마지막 줄은 내용이다 ----------
test("3: ```` 로 연 미완성 블록 끝의 ``` 는 바꾸기·열 펼치기에서 지우지 않는다", async () => {
  const { turnIntoEx } = await import(web("blocks/notion.js"));
  const { unfoldColumns } = await import(web("blocks/columns.js"));
  const b = "`".repeat(3), b4 = "`".repeat(4);
  assert.equal(turnIntoEx(`${b4}\nkeep\n${b}`, 0, "text").text, `keep\n${b}`);
  assert.equal(unfoldColumns(`${b4}columns\nkeep\n${b}`, 0).text, `${b4}columns\nkeep\n${b}`);
  // 제대로 닫힌 펜스는 그대로 벗긴다
  assert.equal(turnIntoEx(`${b4}\nkeep\n${b4}`, 0, "text").text, "keep");
  assert.equal(unfoldColumns(`${b}columns\nkeep\n${b}`, 0).text, "keep");
});

// ---------- 4. 그림 dirty 는 저장본과 지금 그림을 비교 ----------
test("4: 그림 저장 중 되돌리면 끝난 뒤에도 dirty, 되돌린 원본도 다시 저장된다", async () => {
  const { imageView } = await import(web("fileview.js"));
  const n0 = made.length, mine = () => made.slice(n0);
  let release, saved;
  const v = imageView({ path: "x.png", bytes: new Uint8Array(), neighbors: {}, save: async (b) => { saved = new TextDecoder().decode(b); await new Promise((r) => (release = r)); } });
  const img = mine().find((e) => e.tagName === "img");
  img.naturalWidth = 2; img.naturalHeight = 3; img.ev.load();
  const click = (t) => mine().find((e) => e.attrs.title === t).ev.click();
  click("오른쪽으로 돌리기");
  const saving = click("저장 (Ctrl+S)");
  mine().find((e) => e.textContent === "원본 덮어쓰기").ev.click();
  await new Promise(setImmediate);
  click("되돌리기 (Ctrl+Z)");
  release();
  await saving;
  assert.equal(saved, "3x2");
  assert.equal(v.dirty, true, "저장한 3x2 와 화면 2x3 이 다르다");
  const again = click("저장 (Ctrl+S)");
  mine().filter((e) => e.textContent === "원본 덮어쓰기").at(-1).ev.click();
  await new Promise(setImmediate);
  release();
  await again;
  assert.equal(saved, "2x3");
  assert.equal(v.dirty, false);
});

// ---------- 5. 따옴표 안 콜론은 키를 자르지 않는다 ----------
test("5: 틀 합치기에서 \"a:b\"·\"a:c\" 는 다른 키", async () => {
  const { mergeTemplate } = await import(web("pages/templates.js"));
  const { readFrontmatter } = await import(web("db/frontmatter.js"));
  const out = mergeTemplate('---\n"a:b": old\n---\n', '---\n"a:c": new\n---\n');
  assert.deepEqual({ ...readFrontmatter(out).data }, { "a:b": "old", "a:c": "new" });
  // 같은 키(따옴표 유무만 다름)는 여전히 하나
  const same = mergeTemplate('---\n"status": a\n---\n', "---\nstatus: b\nextra: c\n---\n");
  assert.deepEqual({ ...readFrontmatter(same).data }, { status: "a", extra: "c" });
});

// ---------- 8. 날짜 구간은 1~2값, 값마다 형식 검사 ----------
test("8: 날짜 세 값·뒤 꼬리 붙은 값은 거절", async () => {
  const { coerceValue, parseDateValue } = await import(web("db/props.js"));
  const v = "2024-02-29/2024-03-01/2024-03-02";
  assert.equal(parseDateValue(v), null);
  assert.throws(() => coerceValue("date", v), /YYYY/u);
  assert.equal(parseDateValue("2024-02-29junk"), null);
  assert.equal(parseDateValue("2024-02-29/"), null);
  assert.deepEqual(parseDateValue("2024-02-29/2024-03-01"), { start: "2024-02-29", end: "2024-03-01" });
  assert.deepEqual(parseDateValue("2024-02-29T10:30"), { start: "2024-02-29", end: null });
});

// ---------- 9. 선 끝점은 있는 노드여야 ----------
test("9: 없는 노드를 가리키는 선은 손상 문서로 거절(원문은 그대로)", async () => {
  const { parseCanvas, CanvasFormatError } = await import(web("jsoncanvas.js"));
  const node = { id: "a", type: "text", x: 0, y: 0, width: 10, height: 10, text: "" };
  assert.throws(() => parseCanvas(JSON.stringify({ nodes: [], edges: [{ id: "e", fromNode: "a", toNode: "b" }] })), CanvasFormatError);
  assert.throws(() => parseCanvas(JSON.stringify({ nodes: [node], edges: [{ id: "e", fromNode: "a", toNode: "b" }] })), /b/);
  assert.equal(parseCanvas(JSON.stringify({ nodes: [node], edges: [{ id: "e", fromNode: "a", toNode: "a" }] })).edges.length, 1);
});

await run();
