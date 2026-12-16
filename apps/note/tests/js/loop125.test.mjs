// 학술팀 125회 지적 재현(loop125 A.md 1~9번).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web, srcFn, srcCut } from "./harness.mjs";
const src = (m) => readFileSync(new URL(web(m)), "utf8").replace(/\r\n/g, "\n");
const app = src("app.js");
// 실제 함수 본문을 표지(시작 글·끝 글)로 잘라 쓴다 — 줄 번호에 기대지 않게
const cut = srcCut;
const fn = (name) => srcFn(app, name);
const tick = () => new Promise((r) => setTimeout(r, 0));

// ---------- 1. 볼트를 바꾸면 옛 볼트의 나무 되돌리기·잘라내기 기록을 버린다 ----------
test("1: openVault — 새 볼트로 바꾼 뒤 TS.undo·TS.clip 비움", () => {
  const ov = fn("openVault");
  const tail = ov.slice(ov.indexOf("S.vault = vault;"));
  assert.match(tail, /TS\.undo = \[\]/u);
  assert.match(tail, /TS\.clip = null/u);
});

// ---------- 2·5. DB 설정 쓰기: 연 볼트에 고정, 같은 설정 파일을 여는 보기끼리 한 줄로·변경분 합치기 ----------
const fp = src("db/folderpage.js");
const { singleFlight } = await import(web("singleflight.js"));
const { stringifyConfig, parseConfig, starterConfig } = await import(web("db/dbconfig.js"));
const { MemoryVault } = await import(web("vaultfs.js"));
const dbModule = () => new Function("deps", "with(deps){" + cut(fp, "const configChains", "export function mountFolderPage") +
  ";return (c) => { with(c){" + cut(fp, "  const vault = host.vault", "  function changed(") + ";return { saveConfig, setBase: (b) => { base = b; } }; } }; }")({ parseConfig, stringifyConfig });
const dbHost = (S) => ({ vault: () => S.vault, readText: (p, v = S.vault) => v.readText(p), writeText: (p, t, v = S.vault) => v.writeText(p, t) });
const viewOf = (mount, host, config, base) => {
  const c = { config, saveTimer: null, cpath: "x/_db.json", host, singleFlight, say: () => {}, setTimeout: () => 1, clearTimeout: () => {} };
  const v = mount(c); v.setBase(base); return { c, ...v };
};

test("2: 예약 저장 뒤 볼트를 바꿔도 남은 저장은 연 볼트(A)에, B 설정 그대로", async () => {
  const a = new MemoryVault("A"), b = new MemoryVault("B");
  await b.writeText("x/_db.json", stringifyConfig({ title: "B original" }));
  const S = { vault: a };
  const view = viewOf(dbModule(), dbHost(S), parseConfig(stringifyConfig({ title: "A edit" })), null);
  view.saveConfig();
  S.vault = b;
  await view.saveConfig(true); // destroy() 가 하는 일
  assert.equal(JSON.parse(await b.readText("x/_db.json")).title, "B original");
  assert.equal(JSON.parse(await a.readText("x/_db.json")).title, "A edit");
});

test("5: 같은 DB 두 보기 — 차례 저장·동시 저장 모두 두 변경이 다 남음", async () => {
  for (const together of [false, true]) {
    const vault = new MemoryVault("A"), S = { vault };
    await vault.writeText("x/_db.json", stringifyConfig(starterConfig("old")));
    const disk = await vault.readText("x/_db.json");
    const mount = dbModule(), host = dbHost(S);
    const a = viewOf(mount, host, parseConfig(disk), parseConfig(disk));
    const b = viewOf(mount, host, parseConfig(disk), parseConfig(disk));
    a.c.config.title = "new";
    b.c.config.peek = "center";
    if (together) await Promise.all([a.saveConfig(true), b.saveConfig(true)]);
    else { await a.saveConfig(true); await b.saveConfig(true); }
    const out = JSON.parse(await vault.readText("x/_db.json"));
    assert.deepEqual({ title: out.title, peek: out.peek }, { title: "new", peek: "center" }, String(together));
    // 먼저 쓴 보기도 다음 저장에서 뒤 보기 변경을 지우지 않는다
    a.c.config.title = "newer";
    await a.saveConfig(true);
    const again = JSON.parse(await vault.readText("x/_db.json"));
    assert.deepEqual({ title: again.title, peek: again.peek }, { title: "newer", peek: "center" }, String(together));
  }
  // 설정을 읽으면 합치기 기준을 따로 잡아 둔다(제자리 수정이 기준까지 바꾸지 않게)
  assert.match(cut(fp, "  async function load()", "  // ---- 머리"), /config = parseConfig\(text\); base = parseConfig\(text\)/u);
  // 앱 고리가 연 볼트를 알려 주고, 그 볼트로 읽고 쓴다
  const hostSrc = cut(app, "setDbHost({", "\n});");
  assert.match(hostSrc, /vault: \(\) => S\.vault/u);
  assert.match(hostSrc, /writeText: async \(p, text, vault = S\.vault\)/u);
  assert.match(hostSrc, /readText: async \(p, vault = S\.vault\)/u);
});

// ---------- 3. workspace.json 을 읽지 못했으면 배치를 기본값으로 덮어쓰지 않는다 ----------
test("3: 배치 읽기 실패(파일 있음) → 배치 저장 안 함, 파일 없음은 평소대로", async () => {
  const body = cut(app, "async function readJson(", "// 읽기 시작") + ";return {readJson,saveWorkspace,flushWorkspace}";
  const original = JSON.stringify({ tabs: [{ path: "a.md" }], recent: ["a.md"], layout: { leaf: "p1" } });
  for (const exists of [true, false]) {
    let disk = exists ? original : null;
    const S = { vault: { readText: async () => { throw new Error("read failed"); }, exists: async () => disk !== null, writeText: async (p, t) => { disk = t; } } };
    const f = new Function("S", "toast", "refreshFiles", "setTimeout", "clearTimeout", body)(S, () => {}, async () => {}, () => 1, () => {});
    S.wsLost = false;
    S.ws = { tabs: [], recent: [], ...(await f.readJson(".odyssey/workspace.json", true, () => { S.wsLost = true; })) };
    f.saveWorkspace();
    await f.flushWorkspace();
    if (exists) assert.equal(disk, original);
    else assert.deepEqual(JSON.parse(disk), { tabs: [], recent: [] });
  }
  assert.match(fn("openVault"), /S\.wsLost = false;[^\n]*readJson\("\.odyssey\/workspace\.json", true, \(\) => \{ S\.wsLost = true; \}\)/u);
});

// ---------- 4. order.json 을 읽지 못했으면 순서 저장을 거절한다 ----------
test("4: 순서 읽기 실패 → 저장 거절·다른 폴더 순서 보존, 읽히면 평소대로", async () => {
  const { normalizeOrder, orderText, setFolder } = await import(web("pages/order.js"));
  const body = cut(app, "async function readJson(", "let workspaceTimer") + cut(app, "async function loadOrder()", "/** 직접 순서로 본 나무") + ";return {loadOrder,saveOrder}";
  const original = JSON.stringify({ version: 1, folders: { x: ["b.md", "a.md"], y: ["d.md", "c.md"] } });
  for (const fails of [true, false]) {
    let disk = original; const toasts = [];
    const S = { vault: { readText: async () => { if (fails) throw new Error("temporary"); return disk; }, exists: async () => true, writeText: async (p, t) => { disk = t; } }, index: { files: new Map() } };
    const f = new Function("S", "normalizeOrder", "orderText", "ORDER_PATH", "toast", body)(S, normalizeOrder, orderText, ".odyssey/order.json", (m) => toasts.push(m));
    await f.loadOrder();
    S.order = setFolder(S.order, "x", ["a.md", "b.md"]);
    if (fails) {
      await assert.rejects(f.saveOrder(), /읽지 못해/u);
      assert.equal(disk, original);
      assert.equal(toasts.length, 1);
    } else {
      await f.saveOrder();
      assert.deepEqual(JSON.parse(disk).folders.y, ["d.md", "c.md"]);
      assert.deepEqual(JSON.parse(disk).folders.x, ["a.md", "b.md"]);
    }
  }
});

// ---------- 7. 끼운 첨부(PDF·소리·영상) 캐시가 볼트를 넘지 않는다 ----------
test("7: mountFileEmbed — 볼트 바뀌면 새 볼트에서 다시 읽고, 늦은 옛 읽기는 캐시에 안 남음", async () => {
  const blobs = [], U = { createObjectURL: (b) => (blobs.push(b), "blob:" + blobs.length), revokeObjectURL() {} };
  const files = new Map([["x.wav", { mtime: 100, size: 1 }]]);
  const make = (S) => new Function("S", "fileKind", "streamUrl", "BLOB_MAX", "URL", "Blob", "mimeOf", "h", cut(app, "const embedUrls =", "/** 빈 새 탭") + ";return mountFileEmbed")(S, () => "audio", async () => null, 100, U, Blob, () => "audio/wav", (tag, a) => a);
  const vault = (t) => ({ read: async () => new TextEncoder().encode(t) });
  const el = { replaceChildren(n) { this.n = n; } };
  const S = { vault: vault("A"), index: { files } }, mount = make(S);
  await mount(el, "x.wav");
  S.vault = vault("B");
  await mount(el, "x.wav");
  assert.equal(await blobs[blobs.length - 1].text(), "B");
  // 읽는 사이 볼트가 바뀌면 옛 결과를 캐시·화면에 쓰지 않는다
  let release;
  const S2 = { vault: { read: () => new Promise((r) => { release = r; }) }, index: { files } }, mount2 = make(S2);
  const el2 = { replaceChildren(n) { this.n = n; } };
  const job = mount2(el2, "x.wav");
  await tick();
  S2.vault = vault("B2");
  release(new TextEncoder().encode("A2"));
  assert.equal(await job, false);
  assert.equal(el2.n, undefined);
  await mount2(el2, "x.wav");
  assert.equal(await blobs[blobs.length - 1].text(), "B2");
  // 볼트를 여는 곳이 끼운 첨부 캐시를 비우고 blob: 도 놓는다
  assert.match(fn("openVault"), /forgetEmbeds\(\)/u);
  assert.match(fn("forgetEmbeds"), /revokeObjectURL[\s\S]*embedUrls\.clear\(\)/u);
});

// ---------- 8. 속성·옵션 이름 자르기가 서로게이트 쌍을 가르지 않는다 ----------
test("8: 속성 이름 200 코드 포인트 경계 이모지 보존 — 열·필터 참조도 남음", async () => {
  const { normalizeConfig } = await import(web("db/dbconfig.js"));
  const name = "a".repeat(199) + "😀";
  const c = normalizeConfig({ properties: [{ name, type: "text" }, { name: "state", type: "select", options: [name] }], views: [{ columns: ["@name", name], filter: [{ prop: name, op: "=", value: "yes" }] }] });
  assert.equal(c.properties[0].name, name);
  assert.equal(c.properties[1].options[0].name, name);
  assert.deepEqual(c.views[0].columns, ["@name", name]);
  assert.deepEqual(c.views[0].filter, [{ prop: name, op: "=", value: "yes" }]);
  assert.equal(normalizeConfig({ properties: [{ name: "😀".repeat(210), type: "text" }] }).properties[0].name, "😀".repeat(200));
});

// ---------- 9. 숫자 속성 칸의 공백만 입력은 빈 값 ----------
test("9: coerceValue('number') — 공백·탭만이면 null, 앞뒤 공백 든 숫자는 숫자", async () => {
  const { coerceValue } = await import(web("db/props.js"));
  for (const s of ["", "   ", "\t", " \n "]) assert.equal(coerceValue("number", s), null, JSON.stringify(s));
  assert.equal(coerceValue("number", " 5 "), 5);
  assert.equal(coerceValue("number", 0), 0);
  assert.throws(() => coerceValue("number", "abc"), /숫자/u);
});

await run();
