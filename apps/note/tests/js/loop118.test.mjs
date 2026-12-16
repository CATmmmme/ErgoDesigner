// 학술팀 118회 지적 재현(loop118 A.md 1~8번).
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { resolveObjectURL } from "node:buffer";
import { test, run, web, srcFn, srcCut } from "./harness.mjs";
const src = (m) => readFileSync(new URL(web(m)), "utf8").replace(/\r\n/g, "\n");
const app = src("app.js");
// 실제 함수 본문을 표지(시작 글·끝 글)로 잘라 쓴다 — 줄 번호에 기대지 않게
const cut = srcCut;
const fn = (name) => srcFn(app, name);
const tick = () => new Promise((r) => setTimeout(r, 0));

// ---------- 1. 본문을 기다리는 사이 볼트가 바뀌면 옛 본문을 새 볼트에 쓰지 않는다 ----------
test("1: 틀 입히기 중 볼트 바뀜 → 새 볼트 노트 그대로, 거절", async () => {
  const { setPagesHost } = await import(web("pages/host.js"));
  const { applyTemplate } = await import(web("pages/templates.js"));
  let active = "A", release;
  const files = { A: "A body", B: "B body" }, gate = new Promise((r) => { release = r; });
  setPagesHost({ vault: () => active, readNote: () => (active === "A" ? gate : Promise.resolve(files.B)), writeNote: async (p, t) => { files[active] = t; } });
  const job = applyTemplate("same.md", { text: "template" });
  await Promise.resolve();
  active = "B";
  release(files.A);
  await assert.rejects(job, /볼트/u);
  assert.deepEqual(files, { A: "A body", B: "B body" });
  // 볼트가 그대로면 평소대로 입힌다
  assert.equal(await applyTemplate("same.md", { text: "template" }), "B body\n\ntemplate");
});

// ---------- 2. 설정 파일을 읽지 못한 상태에서 기본값으로 덮어쓰지 않는다 ----------
test("2: app.json 읽기 실패(파일 있음) → 저장 거절·원문 보존, 파일 없음은 평소대로", async () => {
  const body = `let ${fn("readJson").replace(/^async function /u, "readJson = async function ")};\nlet ${fn("saveSettings").replace(/^async function /u, "saveSettings = async function ")};\n` +
    cut(app, "  S.settingsLost = false;", "\n  if (!Array.isArray(S.settings.bookmarks))") + "\nreturn [readJson, saveSettings];";
  const original = JSON.stringify({ bookmarks: ["A.md"], theme: "light" });
  const make = (exists, readFails) => {
    let text = exists ? original : null; const toasts = [];
    const S = { vault: { readText: async () => { if (readFails || text === null) throw new Error("temporary"); return text; }, exists: async () => text !== null, writeText: async (p, t) => { text = t; } } };
    return { S, toasts, text: () => text, load: () => new Function("S", "toast", "refreshFiles", `return (async () => { ${body} })();`)(S, (m) => toasts.push(m), async () => {}) };
  };
  const bad = make(true, true);
  const [, save] = await bad.load();
  bad.S.settings.bookmarks.push("B.md");
  await assert.rejects(save(), /읽지 못해/u);
  assert.equal(bad.text(), original);
  assert.equal(bad.toasts.length, 1);
  const none = make(false, false);
  const [, save2] = await none.load();
  none.S.settings.bookmarks.push("B.md");
  await save2();
  assert.deepEqual(JSON.parse(none.text()).bookmarks, ["B.md"]);
  // 바깥 따라가기 쓰기(refreshFilesNow)도 같은 표시를 본다
  assert.match(cut(app, "async function refreshFilesNow", "await readChanged"), /fx\.changed && !S\.settingsLost/u);
});

// ---------- 3. DB 설정 저장 — 늦게 끝난 앞 쓰기가 최신 설정을 덮지 않는다 ----------
test("3: 진행 중 쓰기 뒤에 최신 스냅샷을 이어 쓴다", async () => {
  const { stringifyConfig, parseConfig } = await import(web("db/dbconfig.js"));
  const { singleFlight } = await import(web("singleflight.js"));
  let stored = ""; const finish = [];
  const c = { config: { title: "old" }, saveTimer: null, cpath: "_db.json", stringifyConfig, parseConfig, singleFlight, say: () => {}, clearTimeout, setTimeout,
    // 132회: 저장 직전 재읽기 실패면 쓰지 않으므로 가짜 저장소도 읽기를 갖춘다
    host: { readText: async () => stored, writeText: (p, t) => new Promise((r) => finish.push(() => { stored = t; r(); })) } };
  // 125회: 쓰기 차례·합치기 도우미(모듈 위)와 연 볼트 고정 줄까지 함께 자른다
  const fp = src("db/folderpage.js");
  const save = new Function("c", "with(c){" + cut(fp, "const configChains", "export function mountFolderPage") + cut(fp, "  const vault = host.vault", "  function changed(") + ";return saveConfig;}")(c);
  const a = save(true);
  c.config = { title: "new" };
  const b = save(true);
  await tick();
  assert.equal(finish.length, 1); // 앞 쓰기가 끝나기 전엔 두 번째 쓰기를 시작하지 않는다
  finish[0]();
  await tick();
  finish[1]();
  await Promise.all([a, b]);
  assert.equal(JSON.parse(stored).title, "new");
});

// ---------- 4. 여러 줄 도식 이름을 고치지 않고 떠나면 커밋하지 않는다 ----------
test("4: 줄바꿈 든 이름 — 수정 없이 blur 하면 커밋 0회, 고치면 커밋", () => {
  const model = { nodes: [{ id: "A", label: "가\n나" }] };
  let inp, writes = 0; const nop = () => {};
  const c = { model, drawn: { svg: { querySelector: () => ({}) } }, CSS: { escape: (s) => s }, relRect: () => ({ x: 0, y: 0, h: 10, w: 10 }), place: nop, box: { focus: nop }, canvas: { append: nop },
    T: { commit: (f) => { writes++; f(model); } },
    A: () => ({ node: (m, k) => m.nodes.find((n) => n.id === k), name: (n) => n.label, setName: (d, k, v) => { d.nodes.find((n) => n.id === k).label = v; } }),
    // 한 줄 입력칸은 값의 CR/LF 를 지운다(HTML text 입력 규칙) — 그 동작만 흉내 낸 최소 DOM
    el: () => (inp = { events: {}, style: {}, set value(v) { this.v = String(v).replace(/[\r\n]/g, ""); }, get value() { return this.v; }, setAttribute: nop, addEventListener(k, f) { this.events[k] = f; }, remove: nop, focus: nop, select: nop }) };
  const de = src("blocks/diagram-edit.js");
  const rename = new Function("c", "with(c){" + cut(de, "function input(", "function select(") + cut(de, "  function rename(", "  // 미리보기") + ";return rename;}")(c);
  rename("A"); inp.events.blur();
  assert.deepEqual({ label: model.nodes[0].label, writes }, { label: "가\n나", writes: 0 });
  rename("A"); inp.value = "다"; inp.events.blur();
  assert.deepEqual({ label: model.nodes[0].label, writes }, { label: "다", writes: 1 });
});

// ---------- 5. DB 설정 정규화의 자르기가 서로게이트 쌍을 가르지 않는다 ----------
test("5: 제목 200자 경계 이모지 보존(코드 포인트 단위)", async () => {
  const { normalizeConfig } = await import(web("db/dbconfig.js"));
  const s = "가".repeat(199) + "😀";
  const t = normalizeConfig({ title: s }).title;
  assert.ok(t.isWellFormed(), t.slice(-2));
  assert.equal(t, s);
  assert.equal(normalizeConfig({ title: "😀".repeat(210) }).title, "😀".repeat(200));
});

// ---------- 6. 옛 볼트의 본문 묶음 읽기가 새 볼트 색인을 덮지 않는다 ----------
test("6: readChanged·loadVault — 읽는 사이 볼트·색인이 바뀌면 결과 버림", async () => {
  const { VaultIndex, isNote, isCanvas } = await import(web("vaultindex.js"));
  const noop = () => {};
  const make = (S) => new Function("S", "isNote", "isCanvas", "HOME_PATH", "renderSide", "renderRight", "refreshDbViews", `${cut(app, "const indexGen", "\nasync function loadVault")}\n${fn("readChanged")}\n${fn("loadVault")}\nreturn [readChanged, loadVault];`)(S, isNote, isCanvas, "home", noop, noop, noop);
  const list = [{ path: "same.md", kind: "file", mtime: 1 }, { path: "other.md", kind: "file", mtime: 1 }];
  for (const which of [0, 1]) {
    let release;
    const S = { docs: new Map(), index: new VaultIndex(), vault: { list: async () => list, readTexts: () => new Promise((r) => { release = r; }) } };
    const fns = make(S);
    const job = which ? fns[1]() : fns[0](list, new Map());
    await tick();
    S.index = new VaultIndex(); S.vault = { readTexts: async () => [] };
    S.index.setNote("same.md", "B body");
    release(["A body", "A other"]);
    await job;
    assert.equal(S.index.notes.get("same.md").text, "B body", String(which));
    assert.deepEqual([...S.index.notes.keys()], ["same.md"], String(which));
  }
});

// ---------- 7. 표지 그림 캐시가 볼트를 넘지 않는다 ----------
test("7: 홈 카드 표지 — 볼트 바뀌면 새 볼트에서 다시 읽고, 늦은 옛 읽기는 캐시에 안 남음", async () => {
  const enc = (s) => new TextEncoder().encode(s);
  let release, readsB = 0;
  const S = { vault: { read: () => new Promise((r) => { release = r; }) } };
  const body = cut(app, "const cardCoverUrls", "/** 표지 색 정하기") + cut(app, "const coverUrls", "setDbHost(");
  const [cover, forget] = new Function("S", "extname", "IMG_EXT", "refreshDbViews", body + ";return [cardCoverUrl, forgetCovers];")(S, () => "png", new Set(["png"]), () => {});
  const a = cover("cover.png");
  S.vault = { read: async () => { readsB++; return enc("B image"); } };
  forget();
  release(enc("A image"));
  assert.equal(await a, null); // 옛 볼트 결과는 버림
  const u = await cover("cover.png");
  assert.equal(await resolveObjectURL(u).text(), "B image");
  assert.equal(readsB, 1);
  forget();
  await tick();
  assert.equal(resolveObjectURL(u), undefined); // 바꿀 때 blob: 주소 해제
  // 볼트를 여는 곳이 부른다
  assert.match(fn("openVault"), /forgetCovers\(\)/u);
});

test("7: 갤러리 표지(coverUrls) — 늦은 옛 읽기를 새 볼트 캐시에 넣지 않는다", async () => {
  const enc = (s) => new TextEncoder().encode(s);
  let release, redraw = 0;
  const S = { index: { resolve: (v) => v }, vault: { read: () => new Promise((r) => { release = r; }) } };
  const body = cut(app, "const cardCoverUrls", "/** 표지 색 정하기") + cut(app, "const coverUrls", "setDbHost(");
  const [resolveCover, forget] = new Function("S", "extname", "IMG_EXT", "refreshDbViews", body + ";return [resolveCover, forgetCovers];")(S, () => "png", new Set(["png"]), () => { redraw++; });
  assert.equal(resolveCover("cover.png", "n.md"), null);
  S.vault = { read: async () => enc("B image") };
  forget();
  release(enc("A image"));
  await tick();
  assert.equal(redraw, 0);
  assert.equal(resolveCover("cover.png", "n.md"), null); // 새 볼트에서 다시 읽기 시작
  await tick();
  assert.equal(await resolveObjectURL(resolveCover("cover.png", "n.md")).text(), "B image");
});

// ---------- 8. 속성 날짜·날짜시각의 달력·시각 범위 ----------
test("8: 2월 29일(평년)·25시·61분·오프셋 24시 → 날짜 아님, 경계값은 통과", async () => {
  const { coerce, mismatch, inferType } = await import(web("props/proptypes.js"));
  for (const s of ["2026-02-29", "2026-10-30T25:61:61+24:60", "2026-10-30T23:60", "2026-13-01", "2026-10-30T10:00+09:60"]) {
    assert.equal(coerce(s, "datetime"), null, s);
    assert.equal(mismatch("datetime", s), true, s);
    assert.notEqual(inferType("k", s), "date", s);
    assert.notEqual(inferType("k", s), "datetime", s);
  }
  assert.equal(coerce("2026-02-29", "date"), null);
  assert.equal(mismatch("date", "2026-02-29"), true);
  for (const [s, dt] of [["2024-02-29", "2024-02-29T00:00"], ["2026-10-30T23:59:60Z", "2026-10-30T23:59"], ["2026-10-30 00:00+0900", "2026-10-30T00:00"]]) {
    assert.equal(coerce(s, "datetime"), dt, s);
    assert.equal(mismatch("datetime", s), false, s);
    assert.equal(coerce(s, "date"), s.slice(0, 10), s);
    assert.equal(mismatch("date", s), false, s);
  }
  assert.equal(inferType("k", "2024-02-29"), "date");
  assert.equal(inferType("k", "2026-10-30T23:59"), "datetime");
});

await run();
