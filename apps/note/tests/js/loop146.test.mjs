// 학술팀 146회 지적 재현(loop146 A.md 1~7번).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web, srcFn } from "./harness.mjs";
import { dom, byTag } from "./db/dom.mjs";
const src = (m) => readFileSync(new URL(web(m)), "utf8").replace(/\r\n/g, "\n");
const app = src("app.js");
const fn = (name) => srcFn(app, name);
const has = (name) => app.search(new RegExp(`(?:async )?function ${name}\\(`)) >= 0;

// ---------- 1. 그림 저장과 파일 가져오기가 같은 볼트별 만들기 대기열 ----------
test("1: saveImage·importFiles — 그림 바이트를 읽는 사이 같은 이름을 가져와도 경로 둘, [1]·[2] 둘 다 남음", async () => {
  const { MemoryVault, importFiles } = await import(web("vaultfs.js"));
  const { saveImage, pastedName } = await import(web("pasteimage.js"));
  const v = new MemoryVault(), now = new Date(2026, 9, 30, 12, 0, 0), name = pastedName(now);
  let release, started;
  const gate = new Promise((r) => { started = r; });
  const p = saveImage({ type: "image/png", arrayBuffer: () => { started(); return new Promise((r) => { release = r; }); } }, { vault: v, notePath: "a.md", rule: "/", now: () => now });
  await gate;
  const q = await importFiles(v, [{ name, arrayBuffer: async () => new Uint8Array([2]).buffer }], "");
  release(new Uint8Array([1]).buffer);
  const a = await p;
  assert.notEqual(a.path, q[0]);
  assert.deepEqual([[...await v.read(a.path)], [...await v.read(q[0])]], [[1], [2]]);
});

// ---------- 2. 새 캔버스는 이름을 검사한 볼트에만 쓴다 ----------
test("2: newCanvas — A 에서 이름 고르는 사이 B 로 바꿔도 B 의 같은 이름 원본 보존", async () => {
  const vfs = await import(web("vaultfs.js"));
  const A = new vfs.MemoryVault(), B = new vfs.MemoryVault(), path = "제목 없는 캔버스.canvas";
  await B.writeText(path, "B ORIGINAL");
  let release;
  A.exists = () => new Promise((r) => { release = r; });
  const S = { vault: A, view: null };
  const c = { S, ...vfs, targetFolder: () => "", refreshFiles: async () => {}, isManual: () => false, openFile: () => {}, placeNew: async () => {}, renderFiles() {}, isSpecial: () => false };
  const extra = has("createIn") ? fn("createIn") : "";
  const f = new Function("c", "with(c){" + extra + ";" + fn("newCanvas") + ";return newCanvas}")(c);
  const p = f("");
  await new Promise((r) => setTimeout(r, 0));
  S.vault = B;
  release(false);
  await p;
  assert.equal(await B.readText(path), "B ORIGINAL");
  assert.match(await A.readText(path), /"nodes"/u);
});

// ---------- 3. 날짜 정렬은 한 가지 비교 규칙(추이성) ----------
test("3: compareValues — 시간대 있는·없는 날짜 셋이 순환하지 않고, 넣은 순서와 무관하게 같은 정렬", async () => {
  const { compareValues: c, sortNotes } = await import(web("db/query.js"));
  const a = "2026-01-01T23:30-02:00", b = "2026-01-02T00:30Z", d = "2026-01-02T00:00";
  const s = [c(a, b), c(b, d), c(d, a)];
  assert.ok(!(s.every((x) => x > 0) || s.every((x) => x < 0)), JSON.stringify(s));
  const order = (vals) => sortNotes(vals.map((x) => ({ path: x + ".md", frontmatter: { x } })), [{ prop: "x" }]).map((n) => n.frontmatter.x);
  const first = order([a, b, d]);
  for (const p of [[a, d, b], [b, a, d], [b, d, a], [d, a, b], [d, b, a]]) assert.deepEqual(order(p), first);
});

// ---------- 4. 같은 source·view 인라인 DB 두 개는 선택 상태가 따로 ----------
test("4: mountInline 선택 상태 — 보기마다 따로, B 에서 휴지통은 누른 행만", async () => {
  const { rowActions, rowMenuItems } = await import(web("db/rowui.js"));
  const s = src("db/mount.js");
  const fragment = s.slice(s.indexOf("  const stateKey ="), s.indexOf("  const pcols ="));
  const get = new Function("inlineRowState", "rowActions", "spec", "host", "folder", "opts", fragment + ";return rows");
  const cache = new Map(), targets = [], h = { trashNotes: (p) => targets.push(...p) }, spec = { source: { folder: "db" }, view: "table" };
  const A = get(cache, rowActions, spec, h, "db", {}), B = get(cache, rowActions, spec, h, "db", {});
  A.state.selected.add("db/a.md"); A.state.selected.add("db/b.md");
  assert.notEqual(A.state, B.state);
  await rowMenuItems({ rowActions: B, rows: [{ path: "db/a.md" }, { path: "db/b.md" }] }, "db/b.md").find((x) => x.icon === "trash").run();
  assert.deepEqual(targets, ["db/b.md"]);
  // 같은 블록 다시 붙이기(순서 쓰기 뒤)는 고른 행을 이어받는다
  const A2 = get(cache, rowActions, spec, h, "db", { stateKey: "n.md|0" }), A3 = get(cache, rowActions, spec, h, "db", { stateKey: "n.md|0" });
  const B2 = get(cache, rowActions, spec, h, "db", { stateKey: "n.md|1" });
  assert.equal(A2.state, A3.state);
  assert.notEqual(A2.state, B2.state);
});

// ---------- 5. 인라인 DB 빈 속성 칸 초안이 새로 그리기에 사라지지 않는다 ----------
test("5: propColumns 칸 편집기 — 입력 중 refresh 해도 같은 입력칸·초안 유지, 초점 떠나면 미룬 그리기", async () => {
  const { propColumns } = await import(web("props/odbcols.js"));
  const { renderView } = await import(web("db/views.js"));
  const { setPropsHost, loadTypes } = await import(web("props/host.js"));
  const { document, host } = dom();
  const prev = globalThis.document;
  globalThis.document = document;
  try {
    setPropsHost({}); await loadTypes();
    const notes = [{ path: "a.md", frontmatter: { x: null } }], spec = { view: "table", columns: ["@name", "x"] };
    const pc = propColumns({ doc: document, wrap: host, host: { getNotes: () => notes }, spec: () => spec });
    await Promise.resolve();
    const view = renderView(host, spec, notes, { onEdit: async () => {}, cellEditor: pc.cellEditor });
    const old = byTag(host, "input")[0];
    old.focus(); old.value = "입력 중 초안";
    view.refresh(notes);
    assert.ok(host.contains(old));
    assert.equal(byTag(host, "input")[0].value, "입력 중 초안");
    // 초점이 떠나면 미뤘던 그리기가 돈다
    document.activeElement = document.body;
    const box = old.parentNode && (() => { let n = old; while (n && !(n.className || "").includes("props-cell")) n = n.parentNode; return n; })();
    await box.fire("focusout", { relatedTarget: null });
    await new Promise((r) => setTimeout(r, 0));
    assert.ok(!host.contains(old));
  } finally { globalThis.document = prev; }
});

// ---------- 6. 중간 NaN 은 오류로 ----------
test("6: evaluateFormula — sqrt(-1) 을 비교·분기에 넣어도 오류", async () => {
  const { parseFormula: p, evaluateFormula: e } = await import(web("db/formula.js"));
  for (const s of ["sqrt(-1)", "if(sqrt(-1)<10,1,999)", "sqrt(-1) == sqrt(-1)", "empty(sqrt(-1))"]) assert.throws(() => e(p(s)), /숫자 범위/u, s);
});

// ---------- 7. 수식 날짜 함수는 공통 날짜 파서 ----------
test("7: dateStart·dateEnd — 25:00·경계 셋은 거절, 정상 구간 끝은 그대로", async () => {
  const { parseFormula: p, evaluateFormula: e } = await import(web("db/formula.js"));
  const { parseDateValue } = await import(web("db/props.js"));
  const bad = "2026-10-30T25:00";
  assert.equal(parseDateValue(bad), null);
  assert.throws(() => e(p(`dateStart("${bad}")`)), /날짜/u);
  assert.throws(() => e(p(`year("${bad}")`)), /날짜/u);
  assert.throws(() => e(p('dateEnd("2026-10-30/2026-11-01/2026-12-01")')), /날짜/u);
  assert.equal(e(p('dateEnd("2026-10-30T09:00/2026-11-01T10:00")')), "2026-11-01");
  assert.equal(e(p('dateStart("2026-10-30T23:59+09:00")')), "2026-10-30");
});

await run();
