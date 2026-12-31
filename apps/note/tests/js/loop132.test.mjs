// 학술팀 132회 지적 재현(loop132 A.md 1~9번).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web, srcFn, srcCut } from "./harness.mjs";
const src = (m) => readFileSync(new URL(web(m)), "utf8").replace(/\r\n/g, "\n");
const app = src("app.js");
const fp = src("db/folderpage.js");
// 실제 함수 본문을 표지(시작 글·끝 글)로 잘라 쓴다 — 줄 번호에 기대지 않게
const cut = srcCut;
const fn = (name) => srcFn(app, name);
const tick = () => new Promise((r) => setTimeout(r, 0));
const openVaultTail = () => { const ov = fn("openVault"); return ov.slice(ov.indexOf("S.vault = vault;")); };

// ---------- 1. DB 설정 저장 직전 재읽기가 실패하면 쓰지 않는다 ----------
test("1: writeConfig — 재읽기 실패(파일 있음)면 디스크 설정 그대로·오류 알림, 파일 없음은 이 보기 설정을 씀", async () => {
  const { singleFlight } = await import(web("singleflight.js"));
  const { stringifyConfig, parseConfig } = await import(web("db/dbconfig.js"));
  const { errText } = await import(web("errtext.js"));
  const mount = new Function("deps", "with(deps){" + cut(fp, "const configChains", "export function mountFolderPage") +
    ";return (c) => { with(c){" + cut(fp, "  const vault = host.vault", "  function changed(") + ";return { saveConfig, setBase: (b) => { base = b; } }; } }; }")({ parseConfig, stringifyConfig, errText });
  for (const exists of [true, false]) {
    let disk = stringifyConfig({ title: "disk-new", peek: "center" });
    const said = [];
    const host = { readText: async () => { throw new Error("EACCES"); }, writeText: async (p, t) => { disk = t; }, hasFile: () => exists };
    const c = { config: parseConfig(stringifyConfig({ title: "mine", peek: "side" })), saveTimer: null, cpath: "x/_db.json", host, singleFlight,
      say: (m) => said.push(m), setTimeout: () => 1, clearTimeout: () => {} };
    const v = mount(c); v.setBase(parseConfig(stringifyConfig({ title: "base", peek: "side" })));
    await v.saveConfig(true);
    if (exists) {
      assert.equal(JSON.parse(disk).peek, "center");
      assert.equal(JSON.parse(disk).title, "disk-new");
      assert.match(said.join(" "), /EACCES/u);
    } else assert.equal(JSON.parse(disk).title, "mine");
  }
});

// ---------- 2. DB 옆 창 본문 저장: 닫을 때 남은 저장을 바로 쓰고, 연 볼트에만 쓴다 ----------
test("2: 옆 창 본문 저장 예약 뒤 닫고 볼트 바꿔도 A 에 저장, B 본문 그대로", async () => {
  const { readFrontmatter } = await import(web("db/frontmatter.js"));
  const body = cut(fp, "    let record = null, editor = null", "    const one = ()") +
    cut(fp, "      const save = (bodyText)", "      if (host.createBodyEditor)") + fp.match(/    function destroy\(\) \{[^\n]+/u)[0];
  const files = { A: "---\nx: A\n---\nA body", B: "---\nx: B\n---\nB body" };
  const S = { vault: "A" };
  let task = null;
  const c = { path: "same.md", vault: "A", readFrontmatter, say: () => {},
    setTimeout: (f) => { task = f; return 1; }, clearTimeout: () => { task = null; },
    host: { vault: () => S.vault, readText: async (p, v = S.vault) => files[v], writeNote: async (p, t, v = S.vault) => { files[v] = t; } } };
  const [save, destroy] = new Function("c", "with(c){" + body + ";return [save, destroy];}")(c);
  save("A edited");
  destroy();
  S.vault = "B";
  if (task) await task();
  for (let i = 0; i < 5; i++) await tick();
  assert.equal(files.B, "---\nx: B\n---\nB body");
  assert.equal(files.A, "---\nx: A\n---\nA edited");
});

// ---------- 3. 이름 바꾸는 중 새로 친 본문을 마지막 다시 읽기가 덮지 않는다 ----------
test("3: movePath — 옮기는 사이 입력한 본문 보존·저장 안 됨 표시 유지", async () => {
  let release;
  const d = { text: "[[a]] old", saved: "[[a]] old", dirty: false };
  const S = { vault: { exists: async () => false, writeText: async () => {}, readText: async () => "[[b]] old", remove: async () => {} },
    index: { files: new Map([["a.md", {}], ["source.md", {}]]), folders: [], notes: new Map(), notesLinkingTo: () => ["source.md"] },
    docs: new Map([["source.md", d]]), ws: { tabs: [], wide: {}, open: {} }, view: null };
  const toasts = [];
  const c = { S, tellMoved() {}, flushBeforeLeave: async () => true, MOVE_JOB: "job", normPath: (p) => p, cloneOrder: (x) => x, isNote: (p) => p.endsWith(".md"),
    subFolderOf: (p) => p.slice(0, -3), finishMove: () => new Promise((r) => { release = r; }), refreshFiles: async () => {}, renderTabs() {}, saveWorkspace() {},
    toast: (m) => toasts.push(m), basename: (p) => p, dirname: () => "", pushUndo: (u) => u, TS: { undo: [] }, remapPaths: (x) => x, showTab() {}, HTML_SCRIPTS: { move() {}, forget() {}, release() {} } };
  const move = new Function("c", "with(c){" + fn("movePath") + ";return movePath}")(c);
  const p = move("a.md", "b.md", { quiet: true, record: false });
  await tick();
  d.text = "[[a]] NEW INPUT"; d.dirty = true;
  release(1);
  await p;
  assert.equal(d.text, "[[a]] NEW INPUT");
  assert.ok(!toasts.some((m) => /못했어요|먼저 복구|이미 있어요/.test(m)), "movePath 가 오류로 끝나 본문 보존 확인을 건너뛰면 안 된다: " + JSON.stringify(toasts)); // '고친 노트는 그대로 두었어요' 안내는 정상
  assert.equal(d.dirty, true);
});

// ---------- 4. 볼트 전환 전에 시작한 문서 읽기가 새 볼트 캐시에 들어가지 않는다 ----------
test("4: loadDoc — 읽는 사이 볼트가 바뀌면 새 볼트 본문", async () => {
  let release;
  globalThis.document ??= { addEventListener() {} }; globalThis.window ??= { addEventListener() {} }; // fileview.js(decodeText)가 불러오는 ui.js 용
  const { decodeText } = await import(web("fileview.js"));
  const bytes = (s) => new TextEncoder().encode(s); // 문서는 바이트로 읽는다(UTF-8 판별)
  const S = { docs: new Map(), vault: { read: () => new Promise((r) => { release = r; }) } };
  const load = new Function("S", "isNote", "decodeText", fn("loadDoc") + ";return loadDoc")(S, () => true, decodeText);
  const p = load("same.md");
  S.docs.clear(); S.vault = { read: async () => bytes("B body") };
  release(bytes("A body"));
  assert.equal((await p).text, "B body");
  assert.equal((await load("same.md")).text, "B body");
});

// ---------- 5. 볼트를 바꾸면 남은 실시간 색인 예약을 버린다 ----------
test("5: openVault — liveIndex.cancel() 로 옛 볼트 본문 색인 예약 취소", () => {
  assert.match(openVaultTail(), /liveIndex\.cancel\(\)/u);
});

// ---------- 6. 복구: 임시 이름 접두사는 코드 포인트 80 개(vault-tauri 와 같게) ----------
test("6: collectRecovery·recoveryTarget — 80 경계 이모지 이름도 원래 파일로 인정", async () => {
  const { collectRecovery, recoveryTarget } = await import(web("recovery.js"));
  const name = "a".repeat(78) + "😀.md", stem = Array.from(name).slice(0, 80).join("");
  const tmp = "." + stem + ".00000000-0000-4000-8000-000000000000.odtmp";
  // vault-tauri 가 실제로 쓰는 접두사 규칙
  assert.match(src("vault-tauri.js"), /Array\.from\(name\)\.slice\(0, 80\)/u);
  const [c] = await collectRecovery({}, [{ path: name, kind: "file", size: 3 }, { path: tmp, kind: "file", size: 4 }]);
  assert.deepEqual(c.targetPaths, [name]);
  assert.equal(c.targetPath, name);
  assert.equal(recoveryTarget(c, name), name);
  // 대상이 없고 이름이 80 코드 포인트보다 짧으면 임시 이름에서 되살린 이름
  const short = "😀".repeat(50) + ".md", t2 = "." + short + ".00000000-0000-4000-8000-000000000001.odtmp";
  const [c2] = await collectRecovery({}, [{ path: t2, kind: "file", size: 4 }]);
  assert.equal(c2.targetPath, short);
});

// ---------- 7. 인라인 DB 고른 행은 볼트를 넘지 않는다 ----------
test("7: openVault — 인라인 DB 고른 행·초점 비움", () => {
  assert.match(openVaultTail(), /forgetDbRows\(\)/u);
  const mount = src("db/mount.js");
  assert.match(mount, /export function forgetDbRows\(\) \{ inlineRowState\.clear\(\); \}/u);
});

// ---------- 8. 날짜 칸: 바꾸지 않고 저장하면 시각·시간대 원문 그대로 ----------
test("8: formatDateValue — 무수정이면 원문, 바꾼 날짜는 새 값, 날짜 칸이 원문을 넘김", async () => {
  const { parseDateValue, formatDateValue } = await import(web("db/props.js"));
  const original = "2026-10-30T09:15:30+09:00/2026-10-31T18:45:30+09:00";
  const d = parseDateValue(original);
  assert.equal(formatDateValue(d.start, d.end, original), original);
  const one = "2026-10-30T09:15:30+09:00", d1 = parseDateValue(one);
  assert.equal(formatDateValue(d1.start, null, one), one);
  assert.equal(formatDateValue("2026-11-01", d.end, original), "2026-11-01/2026-10-31");
  assert.equal(formatDateValue("2026-10-30", null), "2026-10-30");
  assert.match(src("db/cells.js"), /formatDateValue\(a\.value, hasEnd\.checked \? b\.value : null, value\)/u);
});

// ---------- 9. 끝 날짜만 있는 구간은 거절(값을 지우지 않음) ----------
test("9: formatDateValue('', 끝) — 거절, 둘 다 비면 null", async () => {
  const { formatDateValue } = await import(web("db/props.js"));
  assert.throws(() => formatDateValue("", "2026-10-31"), /시작 날짜/u);
  assert.equal(formatDateValue("", null), null);
  assert.equal(formatDateValue("", ""), null);
});

await run();
