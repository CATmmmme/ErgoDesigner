// 학술팀 41회 지적 재현(loop41 A.md 1~8번). DOM 은 최소 가짜 객체.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

const overlap = (a, b) => a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h;

// ---------- 1. diagram-layout: 같은 노드의 자기 연결 여럿은 경로·라벨이 겹치지 않는다 ----------
test("1: 자기 연결 두 개 — 경로가 다르고 라벨 칸이 겹치지 않는다(사각형 교차 손계산)", async () => {
  const { parseDiagram } = await import(web("blocks/diagram-parse.js"));
  const { layoutFlow } = await import(web("blocks/diagram-layout.js"));
  const d = parseDiagram("flowchart TB\nA -->|first| A\nA -->|second| A");
  const r = layoutFlow(d);
  const paths = r.items.filter((i) => i.k === "path").map((i) => i.d);
  assert.equal(paths.length, 2);
  assert.notEqual(paths[0], paths[1]);
  const masks = r.items.filter((i) => i.k === "rect" && i.c === "dg-mask");
  assert.equal(masks.length, 2);
  assert.ok(!overlap(masks[0], masks[1]), JSON.stringify(masks));
  for (const m of masks) assert.ok(m.x + m.w <= r.width, "라벨이 그림 폭 안");
});
test("1: 자기 연결 하나는 예전 자리 그대로", async () => {
  const { parseDiagram } = await import(web("blocks/diagram-parse.js"));
  const { layoutFlow } = await import(web("blocks/diagram-layout.js"));
  const r = layoutFlow(parseDiagram("flowchart TB\nA -->|first| A"));
  assert.equal(r.items.find((i) => i.k === "path").d, "M160,46 L176,46 Q184,46 184,54 L184,58 Q184,66 176,66 L160,66");
});

// ---------- 2. columns: 안쪽 코드 펜스의 ---col--- 는 글 그대로 ----------
const f3 = "```";
test("2: 코드 펜스 안 ---col--- 는 열 경계가 아니고, 펼쳐도 남는다(CommonMark 4.5)", async () => {
  const { newColumns, readColumns, unfoldColumns } = await import(web("blocks/columns.js"));
  const code = [f3 + "text", "left", "---col---", "right", f3];
  const lines = newColumns([code, ["other"]]);
  assert.equal(readColumns(lines, 0, lines.length - 1).cols.length, 2);
  assert.equal(unfoldColumns(lines.join("\n"), 0).text, [...code, "", "other"].join("\n"));
});
test("2: 물결 펜스·긴 펜스 안도 그대로, 닫힌 뒤의 ---col--- 는 경계", async () => {
  const { colSeps, splitColumns } = await import(web("blocks/model.js"));
  assert.deepEqual(colSeps(["~~~", "---col---", "```", "---col---", "~~~", "---col---"]), [false, false, false, false, false, true]);
  assert.deepEqual(colSeps(["````", "```", "---col---", "````", "---col---"]), [false, false, false, false, true]);
  assert.deepEqual(splitColumns("a\n```\n---col---\n```\n---col---\nb"), ["a\n```\n---col---\n```", "b"]);
});
test("2: 미리보기도 코드 안 ---col--- 로 열을 나누지 않는다", async () => {
  const { renderMarkdown } = await import(web("markdown.js"));
  const { html } = renderMarkdown(["````columns", f3, "---col---", f3, "---col---", "b", "````"].join("\n"));
  assert.equal((html.match(/class="column[" ]/g) || []).length, 2);
});

// ---------- 3. vaultindex: NFC 파일명 ↔ NFD 링크 ----------
test("3: NFD 로 쓴 링크도 NFC 파일로 해석, 돌려주는 경로는 원래 표기", async () => {
  const { VaultIndex } = await import(web("vaultindex.js"));
  const v = new VaultIndex();
  v.setFiles([{ path: "가.md", kind: "file" }, { path: "d/각.md".normalize("NFD"), kind: "file" }]);
  assert.equal(v.resolve("가.md"), "가.md");
  assert.equal(v.resolve("가".normalize("NFD")), "가.md");
  assert.equal(v.resolve("각"), "d/각.md".normalize("NFD"));
  assert.equal(v.resolve("d/각"), "d/각.md".normalize("NFD"));
});

// ---------- 6. cells: 쉼표 든 파일 링크 왕복 ----------
const fakeDoc = () => ({ createElement: (tag) => ({ tagName: tag.toUpperCase(), children: [], dataset: {}, ev: {}, append(...x) { this.children.push(...x); }, replaceChildren(...x) { this.children = x; }, setAttribute() {}, removeAttribute() {}, addEventListener(k, f) { this.ev[k] = f; }, focus() {}, select() {} }) });
const fileCell = async (file, edit) => {
  const { typedCell } = await import(web("db/cells.js"));
  let saved;
  const h = typedCell({ path: "N.md", frontmatter: { file } }, "file", { type: "file" }, { doc: fakeDoc(), onEdit: true, editors: new Set(), save: async (n, p, v) => { saved = v; }, alive: () => true, redraw() {}, flush() {} });
  h.children[1].ev.click(); // 고치기 → [입력, 저장, 취소, 오류]
  if (edit) edit(h.children[0]);
  await h.children[1].ev.click();
  return saved;
};
test("6: 쉼표 든 파일 이름은 그대로 열었다 저장해도 하나로 남는다(왕복 손계산)", async () => {
  assert.equal(await fileCell(["[[a,b.png]]", "[[c.png]]"]), undefined); // 같은 값이면 저장하지 않는다(갈라지면 저장이 불린다)
  const saved = await fileCell(["[[a,b.png]]", "[[c.png]]"], (i) => { i.value += ", d.png"; });
  assert.deepEqual(saved, ["[[a,b.png]]", "[[c.png]]", "[[d.png]]"]);
});
test("6: 쉼표 없는 이름은 예전처럼 쉼표로 나눈다", async () => {
  const saved = await fileCell([], (i) => { assert.equal(i.tagName, "INPUT"); i.value = "x.png, y.png , [[p,q.png]]"; });
  assert.deepEqual(saved, ["[[x.png]]", "[[y.png]]", "[[p,q.png]]"]);
});

// ---------- 7. views/rowui: 찾기로 숨긴 행은 고르기·지우기 대상이 아니다 ----------
test("7: 찾기 뒤 모두 고르기 → Delete 는 보이는 행만(보이는 집합 손계산)", async () => {
  const { renderView } = await import(web("db/views.js"));
  const made = [];
  const doc = { createElement: (tag) => { const n = { tagName: tag.toUpperCase(), children: [], dataset: {}, ev: {}, classList: { toggle() {} }, append(...x) { this.children.push(...x); }, replaceChildren(...x) { this.children = x; }, contains() { return true; }, querySelectorAll() { return []; }, setAttribute() {}, addEventListener(k, f) { this.ev[k] = f; } }; made.push(n); return n; } };
  let deleted;
  const container = doc.createElement("div");
  container.ownerDocument = doc;
  renderView(container, { source: {}, view: "table", columns: ["@name"], filter: [], sort: [] }, [{ path: "Keep.md", frontmatter: {} }, { path: "Hidden.md", frontmatter: {} }], { search: "Keep", rowActions: { state: { selected: new Set() }, trash: async (p) => { deleted = p; } } });
  const all = made.find((n) => n.className === "odb-row-check odb-row-all");
  all.checked = true;
  all.ev.change();
  all.ev.keydown({ key: "Delete", preventDefault() {}, stopPropagation() {} });
  await new Promise((r) => setImmediate(r));
  assert.deepEqual(deleted, ["Keep.md"]);
});

// ---------- 8. odbcols: 열 이름 바꾸기가 필터·group·date·cover 도 따라간다 ----------
test("8: 이름 바꾼 뒤 필터·group·date·cover 도 새 이름, 결과 1행 유지(이름 치환 손계산)", async () => {
  const { propColumns } = await import(web("props/odbcols.js"));
  const { queryNotes } = await import(web("db/query.js"));
  const made = [];
  const doc = { createElement: () => { const n = { children: [], ev: {}, dataset: {}, classList: { add() {} }, append(...a) { this.children.push(...a); }, setAttribute() {}, querySelector() { return null; }, addEventListener(k, f) { this.ev[k] = f; }, remove() {}, focus() {}, select() {} }; made.push(n); return n; }, addEventListener() {}, removeEventListener() {} };
  const notes = new Map([["N.md", { text: "---\nold: 1\n---\nbody" }]]);
  let s = { source: {}, view: "table", columns: ["@name", "old"], sort: [], filter: [{ prop: "old", op: "=", value: 1 }], group: "old", date: "old", cover: "keep" };
  const p = propColumns({ doc, wrap: doc.createElement("div"), host: { getNotes: () => notes, readText: async (q) => notes.get(q).text, writeNote: async (q, text) => notes.set(q, { text }) }, spec: () => s, write: (n) => { s = n; } });
  const actions = [];
  p.headMenu(doc.createElement("div"), "old", (label, fn) => { actions.push({ label, fn }); return doc.createElement("button"); }, doc.createElement("th"));
  actions.find((x) => x.label.includes("이름 바꾸기")).fn();
  made.find((n) => n.value === "old").value = "new";
  await made.find((n) => n.textContent === "바꾸기").ev.click();
  assert.deepEqual(s.filter, [{ prop: "new", op: "=", value: 1 }]);
  assert.deepEqual([s.group, s.date, s.cover], ["new", "new", "keep"]);
  assert.equal(queryNotes(notes, { ...s, group: undefined, date: undefined, cover: undefined }).length, 1);
});

await run();
