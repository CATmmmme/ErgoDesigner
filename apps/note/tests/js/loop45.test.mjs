// 학술팀 45회 지적 재현(loop45 A.md 1~8번). DOM 은 최소 가짜 객체.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

const { EditorState } = await import(new URL("../../web/vendor/codemirror/codemirror-6.bundle.js", import.meta.url).href);
globalThis.document = { addEventListener() {} };
globalThis.window = { addEventListener() {} };

// ---------- 1. db/rows: 순서 열쇠의 앞뒤 공백은 실제 이름이라 보존 ----------
test("1: 공백으로 시작하는 노트 열쇠도 저장 왕복 뒤 같은 순서", async () => {
  const { normalizeOrder, applyOrder } = await import(web("db/rows.js"));
  const x = [{ path: "b.md" }, { path: " a.md" }];
  assert.deepEqual(normalizeOrder([" a", "b"]), [" a", "b"]);
  assert.deepEqual(applyOrder(x, normalizeOrder([" a", "b"])).map((v) => v.path), [" a.md", "b.md"]);
  assert.deepEqual(normalizeOrder(["", "  ", "a", "a"]), ["a"], "빈 값·공백뿐·겹침은 여전히 뺀다");
});

// ---------- 2. db/editorwidget: 백틱 펜스 정보 문자열에 백틱이 있으면 펜스가 아니다(CommonMark 4.5) ----------
test("2: ```odb`bad 는 odb 펜스가 아니다", async () => {
  const { findOdbFences } = await import(web("db/editorwidget.js"));
  const b = "`".repeat(3);
  assert.equal(findOdbFences(EditorState.create({ doc: b + "odb`bad\nview: table\n" + b }).doc).length, 0);
  assert.equal(findOdbFences(EditorState.create({ doc: "~~~odb`ok\nview: table\n~~~" }).doc).length, 0, "물결 펜스의 언어는 odb`ok");
  assert.equal(findOdbFences(EditorState.create({ doc: b + "odb\nview: table\n" + b }).doc).length, 1);
});

// ---------- 3. pages/order: '__proto__' 폴더 순서도 저장된다 ----------
test("3: __proto__ 폴더 순서 저장 왕복", async () => {
  const { emptyOrder, setFolder, orderText, normalizeOrder } = await import(web("pages/order.js"));
  const o = setFolder(emptyOrder(), "__proto__", ["b.md", "a.md"]);
  const saved = JSON.parse(orderText(o));
  assert.ok(Object.hasOwn(saved.folders, "__proto__"));
  assert.deepEqual(saved.folders.__proto__, ["b.md", "a.md"]);
  assert.deepEqual(normalizeOrder(saved).folders.__proto__, ["b.md", "a.md"]);
  assert.equal(emptyOrder().folders.toString, undefined, "없는 폴더는 상속 속성도 없다");
});

// ---------- 4. pages/homespec: 따옴표 안 ' #' 는 주석이 아니다 ----------
test("4: folder: \"A # B\" 는 A # B, 따옴표 밖 # 는 주석", async () => {
  const { parseHomeSpec } = await import(web("pages/homespec.js"));
  let s = parseHomeSpec("home-pages", 'folder: "A # B"');
  assert.deepEqual([s.folder, s.errors], ["A # B", []]);
  s = parseHomeSpec("home-pages", "folder: 'A # B' # 설명");
  assert.deepEqual([s.folder, s.errors], ["A # B", []]);
  s = parseHomeSpec("home-pages", "folder: A # B");
  assert.deepEqual([s.folder, s.errors], ["A", []]);
});

// ---------- 5. pages/templates: 따옴표 키와 맨 키는 같은 속성 ----------
test("5: 기존 \"status\" 가 있으면 틀의 status 를 더하지 않는다", async () => {
  const { mergeTemplate } = await import(web("pages/templates.js"));
  const { readFrontmatter } = await import(web("db/frontmatter.js"));
  const out = mergeTemplate('---\n"status": old\n---\n', "---\nstatus: new\ntags: x\n---\n");
  const fm = readFrontmatter(out); // 엄격 읽기: 중복 속성이면 던진다
  assert.equal(fm.data.status, "old");
  assert.equal(fm.data.tags, "x");
});

// ---------- 6·7. pages/templates: 대상 읽기 실패면 안 쓰고, 같은 노트 동시 적용은 차례로 ----------
test("6: 대상 노트를 못 읽으면 쓰지 않고 오류", async () => {
  const { applyTemplate } = await import(web("pages/templates.js"));
  const { setPagesHost } = await import(web("pages/host.js"));
  let text = "ORIGINAL", writes = 0;
  setPagesHost({ readNote: async () => null, writeNote: async (p, t) => { text = t; writes++; } });
  await assert.rejects(applyTemplate("n.md", { text: "TEMPLATE" }));
  assert.deepEqual({ writes, text }, { writes: 0, text: "ORIGINAL" });
});
test("7: 같은 노트에 틀 둘을 동시에 입혀도 둘 다 남는다", async () => {
  const { applyTemplate } = await import(web("pages/templates.js"));
  const { setPagesHost } = await import(web("pages/host.js"));
  let text = "BASE";
  const tick = () => new Promise((r) => setTimeout(r, 1));
  setPagesHost({ readNote: async () => { await tick(); return text; }, writeNote: async (p, t) => { await tick(); text = t; } });
  await Promise.all([applyTemplate("n.md", { text: "A" }), applyTemplate("n.md", { text: "B" })]);
  assert.equal(text, "BASE\n\nA\n\nB");
  // 앞 적용이 실패해도 뒤 적용은 돈다
  setPagesHost({ readNote: async (p) => (p === "bad.md" ? null : text), writeNote: async (p, t) => { text = t; } });
  text = "X";
  const r = await Promise.allSettled([applyTemplate("bad.md", { text: "A" }), applyTemplate("bad.md", { text: "B" }), applyTemplate("n.md", { text: "C" })]);
  assert.deepEqual(r.map((x) => x.status), ["rejected", "rejected", "fulfilled"]);
  assert.equal(text, "X\n\nC");
});

// ---------- 8. recovery: 앞 80자 같은 대상이 여럿이면 하나와 같아도 후보를 남긴다 ----------
test("8: 대상 여럿 중 하나와 같아도 복구 후보 유지, 대상 하나와 같으면 뺀다", async () => {
  const { MemoryVault } = await import(web("vaultfs.js"));
  const { collectRecovery } = await import(web("recovery.js"));
  const v = new MemoryVault(), s = "a".repeat(80), tmp = "." + s + ".123e4567-e89b-12d3-a456-426614174000.odtmp";
  await v.writeText(s + "A.md", "NEW");
  await v.writeText(s + "B.md", "OLD");
  await v.writeText(tmp, "NEW");
  const c = await collectRecovery(v);
  assert.equal(c.length, 1);
  assert.equal(c[0].targetPath, null, "대상을 골라야 한다");
  const w = new MemoryVault();
  await w.writeText(s + "A.md", "NEW");
  await w.writeText(tmp, "NEW");
  assert.equal((await collectRecovery(w)).length, 0);
});

await run();
