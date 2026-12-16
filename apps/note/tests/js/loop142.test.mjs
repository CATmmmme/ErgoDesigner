// 학술팀 142회 지적 재현(loop142 A.md 1~8번).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web, srcFn, srcCut } from "./harness.mjs";
import { dom, byTag } from "./db/dom.mjs";
const src = (m) => readFileSync(new URL(web(m)), "utf8").replace(/\r\n/g, "\n");
const app = src("app.js");
// 실제 함수 본문을 표지(시작 글·끝 글)로 잘라 쓴다 — 줄 번호에 기대지 않게
const cut = srcCut;
const fn = (name) => srcFn(app, name);
const has = (name) => app.search(new RegExp(`(?:async )?function ${name}\\(`)) >= 0;

// DB 행 만들기(createNote)·새 노트(newNote)를 실제 본문으로 — 생성 대기열 함수가 있으면 같이 넣는다
async function makers() {
  const { MemoryVault, uniquePath, inCreateQueue } = await import(web("vaultfs.js"));
  const S = { vault: new MemoryVault(), index: { addFile() {}, setNote() {} }, settings: {}, view: null };
  const c = { S, uniquePath, refreshFiles: async () => {}, inCreateQueue, targetFolder: (f) => f ?? "", isSpecial: () => false,
    placeNew: async () => {}, openFile: async () => {} };
  const extra = has("createIn") ? fn("createIn") : "";
  const create = new Function("c", "with(c){" + extra + ";return ({" + cut(app, "  createNote: async (", "  hasFile:") + "}).createNote}")(c);
  const neu = new Function("c", "with(c){" + extra + ";" + fn("newNote") + ";return newNote}")(c);
  return { S, MemoryVault, create, neu: (dir, name, text) => neu(dir, name, text) };
}

// ---------- 1. 이름 검사한 볼트와 쓰는 볼트가 같다 ----------
test("1: createNote·newNote — A 에서 이름 고르는 사이 B 로 바꿔도 B 의 같은 이름 원본 보존", async () => {
  for (const which of ["create", "neu"]) {
    const m = await makers();
    const A = new m.MemoryVault(), B = new m.MemoryVault();
    await B.writeText("row.md", "B ORIGINAL");
    let release;
    A.exists = () => new Promise((r) => { release = r; });
    m.S.vault = A;
    const p = m[which]("", "row", "A ROW");
    await new Promise((r) => setTimeout(r, 0));
    m.S.vault = B;
    release(false);
    await p;
    assert.equal(await B.readText("row.md"), "B ORIGINAL", which);
    assert.equal(await A.readText("row.md"), "A ROW", which);
  }
});

// ---------- 2. 같은 이름 동시 생성은 서로 다른 경로 ----------
test("2: createNote·newNote — 같은 이름 둘을 동시에 만들면 경로 2개, 둘 다 남음", async () => {
  for (const which of ["create", "neu"]) {
    const m = await makers();
    const paths = await Promise.all([m[which]("", "row", "FIRST"), m[which]("", "row", "SECOND")]);
    assert.notEqual(paths[0], paths[1], which);
    assert.deepEqual([await m.S.vault.readText(paths[0]), await m.S.vault.readText(paths[1])], ["FIRST", "SECOND"], which);
  }
});

// ---------- 3. 틀 입히기는 요청한 때의 볼트에만 ----------
test("3: applyTemplate — A 에서 예약한 두 번째 요청도 B 로 바꾼 뒤 B 를 고치지 않는다", async () => {
  const { setPagesHost } = await import(web("pages/host.js"));
  const { applyTemplate } = await import(web("pages/templates.js"));
  let vault = "A", release, started;
  const gate = new Promise((r) => { started = r; });
  const notes = { A: "A BODY", B: "B BODY" }, writes = [];
  setPagesHost({ vault: () => vault, readNote: () => (vault === "A" ? (started(), new Promise((r) => { release = r; })) : Promise.resolve(notes.B)),
    writeNote: async (p, t) => { notes[vault] = t; writes.push(vault); } });
  const p = applyTemplate("same.md", { text: "FIRST" }).catch(() => "stopped");
  await gate;
  const q = applyTemplate("same.md", { text: "A TEMPLATE" }).catch(() => "stopped");
  vault = "B";
  release(notes.A);
  assert.equal(await p, "stopped");
  assert.equal(await q, "stopped");
  assert.equal(notes.B, "B BODY");
  assert.deepEqual(writes, []);
});

// ---------- 4. 여러 파일 휴지통 옮기기는 시작한 볼트에서만 ----------
test("4: trashPaths — 첫 이동 중 B 로 바꾸면 B 파일 안 옮기고 B 탭 그대로", async () => {
  let release, started;
  const gate = new Promise((r) => { started = r; }), deleted = [];
  const S = { vault: { trash: (p) => { deleted.push("A/" + p); started(); return new Promise((r) => { release = r; }); } }, docs: new Map(), index: { folders: [] },
    settings: {}, order: {}, ws: { tabs: [{ path: "b.md" }], active: 0 }, v: { run: (p, job) => job() } };
  const c = { S, TS: {}, topLevel: (x) => x, isSpecial: () => false, isFolderPath: () => false, basename: (x) => x, confirmDanger: async () => true, flushBeforeLeave: async () => true,
    cloneOrder: (x) => x, isNote: () => false, subFolderOf: () => null, dropHidden: () => ({ dropped: [] }), pushUndo: () => [], dropFromOrder: (x) => x, orderText: JSON.stringify,
    saveOrder: async () => {}, saveSettings: async () => {}, remapPaths: (x) => x, NEW_TAB: "NEW", refreshFiles: async () => {}, renderTabs() {}, showTab() {}, toast() {}, HTML_SCRIPTS: { forget() {} } };
  const f = new Function("c", "with(c){" + fn("trashPaths") + ";return trashPaths}")(c);
  const p = f(["a.md", "b.md"]);
  await gate;
  S.vault = { trash: async (p) => { deleted.push("B/" + p); return ".trash/" + p; } };
  release(".trash/a.md");
  await p;
  assert.deepEqual(deleted, ["A/a.md"]);
  assert.deepEqual(S.ws.tabs, [{ path: "b.md" }]);
});

// ---------- 5. 정렬·거르기 날짜 인식이 공통 파서(parseDateValue)와 같다 ----------
test("5: sortNotes·matchesFilter — 시간대 없는 날짜시각도 날짜로, 29일 < 30일 (dateKey 계약은 그대로)", async () => {
  const { dateKey, sortNotes, matchesFilter } = await import(web("db/query.js"));
  const a = "2026-10-29T09:15", b = "2026-10-30";
  const rows = [{ path: "late.md", frontmatter: { d: b } }, { path: "early.md", frontmatter: { d: a } }];
  assert.deepEqual(sortNotes(rows, [{ prop: "d", dir: "asc" }]).map((n) => n.path), ["early.md", "late.md"]);
  assert.equal(matchesFilter(rows[1], { prop: "d", op: "<", value: b }), true);
  assert.equal(matchesFilter(rows[0], { prop: "d", op: ">", value: a }), true);
  assert.equal(dateKey(a), null); // query.test.mjs 계약: 시간대 없는 값은 dateKey 에서 null
});

// ---------- 6. 숫자 속성 거르기 값은 유한한 숫자만 ----------
test("6: renderToolbar — 숫자 속성 값 NaN·Infinity·abc 는 거절하고 기존 조건 유지, 42 는 적용", async () => {
  const { renderToolbar } = await import(web("db/toolbar.js"));
  for (const bad of ["NaN", "Infinity", "abc"]) {
    const { document } = dom();
    let saved;
    const t = renderToolbar(document, { spec: { view: "table", filter: [{ prop: "n", op: "<", value: 1 }], sort: [] }, props: ["n"], schema: new Map([["n", { type: "number" }]]), onSpec: (s) => { saved = s; } });
    await byTag(t, "button")[0].fire("click");
    const v = byTag(t, "input").find((n) => n.type === "text");
    v.value = bad;
    await v.fire("change");
    assert.ok(saved === undefined || saved.filter[0].value === 1, bad + " " + JSON.stringify(saved?.filter));
    assert.equal(v.getAttribute("aria-invalid"), "true", bad);
    v.value = "42";
    await v.fire("change");
    assert.equal(saved.filter[0].value, 42);
    assert.equal(v.getAttribute("aria-invalid"), null);
  }
});

// ---------- 7. 표 저장 뒤 다시 그려도 펼친 행 수 유지 ----------
test("7: renderView 표 — 150행 펼쳐 121번째 행 저장 뒤에도 그 행이 있고 초점 복원", async () => {
  const { renderView } = await import(web("db/views.js"));
  const { host } = dom();
  const notes = Array.from({ length: 150 }, (_, i) => ({ path: "n" + i + ".md", frontmatter: { x: "old" } }));
  renderView(host, { view: "table", columns: ["@name", "x"] }, notes, { onEdit: async () => {} });
  await byTag(host, "button").find((n) => n.className.includes("odb-more")).fire("click");
  await byTag(host, "button").find((n) => n.dataset.path === "n120.md").fire("click");
  byTag(host, "input")[0].value = "NEW";
  await byTag(host, "button").find((n) => n.textContent === "저장").fire("click");
  assert.equal(byTag(host, "tbody")[0].children.length, 150);
  assert.ok(byTag(host, "button").some((n) => n.dataset.path === "n120.md"));
  assert.notEqual(host.ownerDocument.activeElement.tagName, "BODY");
});

// ---------- 8. 도식 연결 글 입력 중 미리보기만 다시 그리고 입력칸은 그대로 ----------
test("8: diagram-edit — 연결 글에 글자를 쳐도 같은 입력칸·초점 유지", async () => {
  const { el } = await import(web("dom.js"));
  const { editableModel, SAMPLES } = await import(web("blocks/diagram-serial.js"));
  const s = src("blocks/diagram-edit.js");
  const { document, host } = dom();
  const prev = globalThis.document;
  globalThis.document = document;
  try {
    const c = { el, model: editableModel(SAMPLES.flow), canvas: host, notes: el("p"), undoB: {}, redoB: {}, hi: 0, hist: [""], sel: { edge: 0 }, clone: structuredClone,
      layoutDiagram: () => ({}), drawDiagram: () => { const svg = el("svg"); svg.querySelector = () => el("path"); return svg; },
      A: () => ({ edges: { list: (m) => m.edges, kind: (e) => e.kind } }), relRect: () => ({ x: 0, y: 0, w: 100, h: 20 }), place() {}, markPanel() {}, KIND_OPTS: [], removeSel() {} };
    const f = new Function("c", "with(c){let drawn;const T={commit(mut){mut(model);renderPreview()}};" + cut(s, "function button(", "function check(") +
      cut(s, "  function renderPreview()", "  const relRect") + cut(s, "  function controls(", "  function svgPoint") + ";renderPreview();}");
    f(c);
    const old = byTag(host, "input")[0];
    old.focus(); old.value = "H";
    await old.fire("input");
    old.value = "Hi";
    await old.fire("input");
    assert.equal(byTag(host, "input")[0], old);
    assert.equal(document.activeElement, old);
    assert.equal(byTag(host, "input").length, 1);
    assert.equal(c.model.edges[0].label, "Hi");
  } finally { globalThis.document = prev; }
});

await run();
