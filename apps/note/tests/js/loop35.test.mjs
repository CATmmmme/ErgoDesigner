// 학술팀 35회 지적 재현(loop35 A.md 1~8번). DOM·클립보드는 최소 가짜 객체, 모듈 안 지역 함수는 원문을 잘라 Function 으로 묶는다.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";

const CM = await import(new URL("../../web/vendor/codemirror/codemirror-6.bundle.js", import.meta.url).href);
// 번들을 먼저 읽은 뒤 가짜 document 를 둔다(번들이 읽을 때 진짜 document 를 찾는다)
globalThis.document = { addEventListener() {} };
globalThis.window = { addEventListener() {} };
const { EditorState, StateField, StateEffect } = CM;
const src = (m) => readFileSync(new URL(`../../web/js/${m}`, import.meta.url), "utf8").replace(/\r\n/g, "\n");
const between = (s, a, b, from = 0) => { const i = s.indexOf(a, from); assert.ok(i >= 0, a); const j = s.indexOf(b, i); assert.ok(j >= 0, b); return s.slice(i, j); };
const fakeView = (doc, selection) => ({
  state: EditorState.create({ doc, selection }), dom: { isConnected: true },
  dispatch(t) { this.state = this.state.update(t).state; }, focus() {},
});
const tick = () => new Promise((r) => setImmediate(r));

// ---------- 1. diagram-edit: 고치던 도식을 지우면 같은 원문의 다른 도식을 고치지 않는다 ----------
const dgSrc = src("blocks/diagram-edit.js");
const dgFence = () => {
  let opt;
  const body = dgSrc.slice(dgSrc.indexOf("const FENCE_OPEN =")).replace(/^export /gm, "");
  const edit = Function("openDiagramEditor", "StateField", "StateEffect", body + ";return editDiagramFence")((o) => (opt = o), StateField, StateEffect);
  return { edit, save: (t) => opt.onSave(t) };
};
const F = "~~~diagram\nflowchart TB\nA-->B\n~~~";
test("1: 대상 도식을 지운 뒤 저장하면 남은 다른 도식은 그대로(손계산)", () => {
  const { edit, save } = dgFence();
  const v = fakeView(F + "\n\n" + F);
  edit(v, 0);
  v.dispatch({ changes: { from: 0, to: F.length + 2, insert: "" } });
  save("flowchart TB\nA-->CHANGED");
  assert.equal(v.state.doc.toString(), F);
});
test("1: 위에 글이 들어와 자리가 밀려도 원래 도식을 고친다", () => {
  const { edit, save } = dgFence();
  const v = fakeView(F + "\n\n" + F);
  edit(v, F.length + 2); // 두 번째 도식
  v.dispatch({ changes: { from: 0, insert: "머리\n" } });
  save("flowchart TB\nA-->C");
  assert.equal(v.state.doc.toString(), "머리\n" + F + "\n\n~~~diagram\nflowchart TB\nA-->C\n~~~");
});

// ---------- 2. diagram-edit 나무: 첫 루트 Tab 은 아무것도 바꾸지 않는다 ----------
test("2: 첫 루트에서 Tab — 루트 깊이 변화 0 이면 자손도 그대로(손계산)", () => {
  const helpers = between(dgSrc, "function flatTree(", "\n// ---------- 표");
  const line = dgSrc.split("\n").find((l) => l.includes("g[i].depth = Math.max(0, Math.min(3"));
  assert.ok(line, "Tab 처리 줄");
  const run1 = (roots, i, shiftKey) => {
    const build = Function(helpers + ";return buildTree")();
    const m = { roots: build(roots) };
    Function("T", "i", "f", "e", "put", helpers + "\n" + line)({ commit: (fn) => fn(m) }, i, roots[i], { shiftKey }, (d, g) => { d.roots = build(g); });
    const flat = Function(helpers + ";return flatTree")()(m.roots);
    return flat.map((x) => x.depth + x.name).join(" ");
  };
  const R = [{ depth: 0, name: "R" }, { depth: 1, name: "A" }, { depth: 1, name: "B" }];
  assert.equal(run1(R, 0, false), "0R 1A 1B");
  // 기존 동작 유지: 둘째 칸 Tab → 앞 칸 아래로, 자손도 한 칸
  const S = [{ depth: 0, name: "R" }, { depth: 0, name: "A" }, { depth: 1, name: "a" }];
  assert.equal(run1(S, 1, false), "0R 1A 2a");
  assert.equal(run1([{ depth: 0, name: "R" }, { depth: 1, name: "A" }, { depth: 2, name: "a" }], 1, true), "0R 0A 1a");
});

// ---------- 3. 표 바로 뒤 제목은 표가 아니다(GFM 표: 다른 블록 시작이 표를 끝낸다) ----------
test("3: 표 뒤 '# 제목 | …' 줄은 표 영역에 들지 않는다(GFM tables-extension)", async () => {
  const { scanDoc } = await import(web("blocks/livescan.js"));
  const { parseTable, setCell, writeTable } = await import(web("blocks/mdtable.js"));
  const text = "| h |\n| --- |\n| old |\n# KEEP | heading";
  const t = scanDoc(text).regions.find((s) => s.type === "table");
  assert.equal(t.source, "| h |\n| --- |\n| old |");
  assert.equal(writeTable(setCell(parseTable(t.source), 0, 0, "new")), "| h |\n| --- |\n| new |");
  const { parseBlocks } = await import(web("blocks/model.js"));
  assert.deepEqual(parseBlocks(text).blocks.map((b) => b.kind), ["table", "heading"]);
});

// ---------- 4. ctxedit 잘라내기: 복사 기다리는 사이 문서가 바뀌면 지우지 않는다 ----------
test("4: 잘라내기 대기 중 들어온 글을 지우지 않는다(문자 위치 손계산)", async () => {
  const s = src("blocks/ctxedit.js");
  const body = between(s, "cut: async () => {", "      paste: async");
  const mk = (v, copy) => { const st = v.state, sel = st.selection.main; return Function("view", "st", "sel", "selText", "copyText", "toast", "return ({" + body + "}).cut")(v, st, sel, () => st.doc.sliceString(sel.from, sel.to), copy, () => {}); };
  const v = fakeView("OLD rest", { anchor: 0, head: 3 });
  await mk(v, async () => { v.dispatch({ changes: { from: 0, insert: "NEW " } }); return true; })();
  assert.ok(v.state.doc.toString().startsWith("NEW "), v.state.doc.toString());
  const w = fakeView("OLD rest", { anchor: 0, head: 3 });
  await mk(w, async () => true)();
  assert.equal(w.state.doc.toString(), " rest");
});

// ---------- 5. calcview 손잡이: toFixed 자릿수 0~100(MDN Number.prototype.toFixed) ----------
test("5: 소수 101자리 값은 손잡이를 달지 않는다, 100자리는 단다", async () => {
  const { knobParts, knobStep } = await import(web("blocks/calcview.js"));
  assert.equal(knobParts("x = 0." + "0".repeat(100) + "1"), null);
  const n100 = "0." + "0".repeat(99) + "1";
  assert.ok(knobParts("x = " + n100));
  assert.equal(knobStep(n100, -1).length, n100.length);
  assert.equal(knobStep("1.5", 1), "1.6");
});

// ---------- 6. notionui 블록 Ctrl+X: 복사 실패면 지우지 않는다(MDN Clipboard.writeText 는 거절될 수 있는 Promise) ----------
const nuSrc = src("blocks/notionui.js");
const { isImeKeyEvent } = await import(web("ime.js"));
const nuKeys = (remove, toasts) => {
  const cls = between(nuSrc, "class NotionKeys {", "\n}\n") + "\n}";
  return Function("selected", "docText", "multiActions", "blockSelField", "toast", "isImeKeyEvent", cls + ";return NotionKeys")(() => [0], () => "KEEP", { remove }, {}, (m) => toasts.push(m), isImeKeyEvent);
};
const ctrlX = (K, view) => K.prototype.key.call({ view }, { target: {}, ctrlKey: true, key: "x", preventDefault() {}, stopPropagation() {} });
test("6: 클립보드 거절이면 블록을 지우지 않고 알린다", async () => {
  let removed = false; const toasts = [];
  const K = nuKeys(() => { removed = true; }, toasts);
  globalThis.Element = class {};
  Object.defineProperty(globalThis, "navigator", { configurable: true, value: { clipboard: { writeText: () => Promise.reject(new Error("denied")) } } });
  ctrlX(K, { contentDOM: { contains: () => true }, state: { doc: 1, field: () => ({ ranges: [[0, 0]] }) } });
  await tick();
  assert.equal(removed, false);
  assert.equal(toasts.length, 1);
});
test("6: 복사 성공이면 지운다, 기다리는 사이 문서가 바뀌면 지우지 않는다", async () => {
  let removed = 0;
  const K = nuKeys(() => { removed++; }, []);
  Object.defineProperty(globalThis, "navigator", { configurable: true, value: { clipboard: { writeText: async () => {} } } });
  ctrlX(K, { contentDOM: { contains: () => true }, state: { doc: 1, field: () => ({ ranges: [[0, 0]] }) } });
  await tick();
  assert.equal(removed, 1);
  const view = { contentDOM: { contains: () => true }, state: { doc: 1, field: () => ({ ranges: [[0, 0]] }) } };
  ctrlX(K, view);
  view.state = { ...view.state, doc: 2 };
  await tick();
  assert.equal(removed, 1);
});

// ---------- 7. canvasview: 바깥 변경을 받으면 그 전 되돌리기가 바깥 추가분을 지우지 않는다(JSON Canvas nodes/edges 집합 차이) ----------
test("7: setText 로 바깥 변경을 받은 뒤 undo 는 바깥 노드·간선을 지우지 않는다", async () => {
  const { CanvasView } = await import(web("canvasview.js"));
  const n = (id) => ({ id, type: "text", x: 0, y: 0, width: 120, height: 60, text: id });
  let saved = null;
  const v = Object.assign(Object.create(CanvasView.prototype), { doc: { nodes: [n("a")], edges: [] }, undoStack: [], redoStack: [], sel: new Set(), opts: { onChange: (s) => { saved = JSON.parse(s); } }, render() {} });
  v.mutate(() => { v.doc.nodes[0].x = 10; });
  v.setText(JSON.stringify({ nodes: [n("a"), n("remote")], edges: [{ id: "e", fromNode: "a", toNode: "remote" }] }));
  saved = null;
  v.undo();
  assert.ok(saved === null || saved.nodes.some((x) => x.id === "remote"), JSON.stringify(saved));
  assert.equal(v.doc.nodes.length, 2); assert.equal(v.doc.edges.length, 1);
  // 같은 내용이 되돌아오면(자기 저장 메아리) 되돌리기는 남는다
  const w = Object.assign(Object.create(CanvasView.prototype), { doc: { nodes: [n("a")], edges: [] }, undoStack: [], redoStack: [], sel: new Set(), opts: { onChange: (s) => w.setText(s) }, render() {} });
  w.mutate(() => { w.doc.nodes[0].x = 10; });
  assert.equal(w.undoStack.length, 1);
});

// ---------- 8. editor 그림 붙여넣기: 저장이 모두 실패하면 고른 글을 지우지 않는다 ----------
const edSrc = src("editor.js");
const pasteWith = (saveImage) => {
  const image = between(edSrc, "  const insertImages = async", "  const followAt =");
  const handler = between(edSrc, "        paste: (e, view) => {", "\n      }),");
  return Function("opts", "imageFiles", image + ";return ({" + handler + "}).paste")({ saveImage }, () => [{}]);
};
test("8: 그림 저장 실패면 고른 글 'KEEP' 유지(손계산)", async () => {
  const v = fakeView("KEEP", { anchor: 0, head: 4 });
  pasteWith(async () => { throw new Error("disk full"); })({ preventDefault() {} }, v);
  await tick();
  assert.equal(v.state.doc.toString(), "KEEP");
});
test("8: 그림 저장 성공이면 고른 글을 링크로 바꾼다", async () => {
  const v = fakeView("a KEEP b", { anchor: 2, head: 6 });
  pasteWith(async () => "p.png")({ preventDefault() {} }, v);
  await tick();
  assert.equal(v.state.doc.toString(), "a ![[p.png]] b");
});


await run();
