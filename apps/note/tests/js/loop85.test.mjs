// 학술팀 85회 지적 재현(loop85 A.md 1~9번).
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
import { FakeServer } from "./fakeserver.mjs";

// 창을 띄우지 않고 표·그림 보기를 부르기 위한 최소 DOM: 만든 요소와 건 이벤트를 기억한다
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

const C = await import(web("vaultcrypto.js"));
const { SyncClient, SYNC_MAX_FILE } = await import(web("sync.js"));
const { MemoryVault } = await import(web("vaultfs.js"));
const { keys, header } = await C.createVaultHeader("t", { name: "scrypt", N: 16, r: 1, p: 1 });
const E8 = (s) => new TextEncoder().encode(s);

// ---------- 1. 병합 중(원격 GET 사이) 저장한 새 편집을 덮지 않는다 ----------
test("1: 충돌 병합이 GET 중 로컬 편집을 덮지 않고 미룬다", async () => {
  const v = new MemoryVault(), p = "n.md", id = await C.pathId(keys, p);
  const base = "one\n\nmiddle\n\nlast\n", ours = base.replace("last", "LAST");
  await v.writeText(p, ours);
  const blob = await C.encryptFile(keys, id, E8(base.replace("one", "ONE")));
  const c = new SyncClient({ vault: v, keys, api: { call: async () => { await v.writeText(p, ours + "NEW\n"); return { bytes: blob, headers: new Headers() }; } } });
  c._loadBase = async () => E8(base);
  let pushed = 0;
  c._push = async () => { pushed++; };
  const report = { merged: [], deferred: [] };
  assert.equal(await c._tryMerge(p, { id }, E8(ours), { id, version: 2 }, report, new Map()), true);
  assert.equal(await v.readText(p), ours + "NEW\n", "GET 중 더한 NEW 가 남는다");
  assert.deepEqual(report.deferred, [p]);
  assert.equal(pushed, 0);
});

// 같은 원인: 충돌 사본을 남긴 뒤 서버 판을 받을 때도 그사이 로컬 편집을 덮지 않는다
test("1b: 충돌 사본 경로의 받기도 PUT 중 로컬 편집을 덮지 않는다", async () => {
  const v = new MemoryVault(), p = "n.md", id = await C.pathId(keys, p);
  await v.writeText(p, "mine\n");
  const remote = await C.encryptFile(keys, id, E8("theirs\n"));
  const api = { call: async (m, _u, o) => {
    if (m === "GET") return { bytes: remote, headers: new Headers() };
    if (o.query.id === id) { await v.writeText(p, "mine\nNEW\n"); return { status: 409, json: { current: { id, version: 2 } } }; }
    return { status: 200, json: { status: "ok", entry: { version: 1 } } };
  } };
  const c = new SyncClient({ vault: v, keys, api, deviceName: "pc" });
  c._files = { pushed: 0, pulled: 0 };
  const st = await v.stat(p), report = { pushed: [], pulled: [], merged: [], deferred: [], conflicts: [], undecryptable: [] };
  await c._push(p, null, { hmac: "x", mtime: st.mtime, size: st.size }, report, new Map());
  assert.equal(await v.readText(p), "mine\nNEW\n");
  assert.deepEqual(report.deferred, [p]);
  assert.equal(report.conflicts.length, 1, "읽은 판은 충돌 사본으로 남는다");
});

// ---------- 2. 큰 파일 받기도 바꾸기 직전 로컬 변경을 검사한다 ----------
test("2: 20MB 넘는 파일 받기 중 저장한 로컬 편집이 남고 미룬다", async () => {
  const v = new MemoryVault(), p = "big.bin", id = await C.pathId(keys, p);
  const b = new Uint8Array(SYNC_MAX_FILE + 1).fill(7), read = async (a, z) => b.slice(a, z);
  const hm = await C.bigContentMac(keys, b.length, read), cs = [];
  for await (const x of C.encryptBig(keys, id, b.length, read, hm)) cs.push(x);
  const blob = Buffer.concat(cs);
  await v.writeText(p, "OLD");
  const old = await C.contentMac(keys, await v.read(p));
  let edited = false;
  const api = { bigFiles: true, openFile: async () => ({ size: blob.length, version: 2, hmac: hm, read: async (a, z) => { if (!edited) { edited = true; await v.writeText(p, "NEW-LOCAL"); } return blob.slice(a, z); } }) };
  const c = new SyncClient({ vault: v, keys, api }), r = { pulled: [], deferred: [], undecryptable: [] };
  await c._pullOne(p, { id, version: 2, size: blob.length }, r, old);
  assert.ok((await v.read(p)).length < 100 && (await v.readText(p)) === "NEW-LOCAL", "받는 중 저장한 NEW-LOCAL 이 남는다");
  assert.deepEqual(r.deferred, [p]);
  assert.deepEqual(r.pulled, []);
  // 로컬이 그대로면 받는다
  edited = true;
  await v.writeText(p, "OLD");
  const r2 = { pulled: [], deferred: [], undecryptable: [] };
  await c._pullOne(p, { id, version: 2, size: blob.length }, r2, old);
  assert.equal((await v.read(p)).length, b.length);
  assert.deepEqual(r2.pulled, [p]);
});

// ---------- 3. constructor·__proto__ 이름을 동기화 기록으로 오인하지 않는다 ----------
test("3: 상속 속성 이름 파일도 올라간다", async () => {
  for (const p of ["normal", "constructor", "__proto__", "toString"]) {
    const d = new FakeServer(), a = d.api("A"), v = new MemoryVault();
    await a.initVaultHeader(header);
    await v.writeText(p, "LOCAL");
    const c = new SyncClient({ vault: v, api: a, keys, header });
    assert.deepEqual((await c.sync()).pushed, [p], p);
    assert.equal(Object.hasOwn(c.state.files, p), true, p + " 기록은 자체 속성");
    // 저장했다 다시 읽은 상태로도 그대로
    const c2 = new SyncClient({ vault: v, api: a, keys, header, state: JSON.parse(JSON.stringify(c.state)) });
    assert.deepEqual((await c2.sync()).pushed, [], p + " 다시 올리지 않음");
  }
});

// ---------- 4. 제목 앵커는 모두 다르다 ----------
test("4: 자동 접미사와 실제 제목·Setext 제목이 앵커를 겹치지 않는다", async () => {
  const { renderMarkdown } = await import(web("markdown.js"));
  const slugs = (t) => renderMarkdown(t).headings.map((x) => x.slug);
  assert.deepEqual(slugs("# A\n# A\n# A-1"), ["a", "a-1", "a-1-1"]);
  assert.deepEqual(slugs("A\n===\n\n# A"), ["a", "a-1"]);
  assert.deepEqual(slugs("# A-1\n# A\n# A"), ["a-1", "a", "a-2"]);
  const html = renderMarkdown("A\n===\n\n# A").html;
  assert.equal((html.match(/id="h-a"/g) || []).length, 1);
});

// ---------- 5. 공백만 든 코드 스팬은 공백 그대로(CommonMark 0.31.2 §6.1) ----------
test("5: 공백만 든 코드 스팬", async () => {
  const { inline } = await import(web("markdown.js"));
  assert.equal(inline("`  `"), "<code>  </code>");
  assert.equal(inline("` `"), "<code> </code>");
  assert.equal(inline("` a `"), "<code>a</code>", "양끝 한 칸 빼기는 그대로");
});

// ---------- 6. 같은 폴더 상대 링크 고치기는 ./ 를 남긴다 ----------
test("6: 이름 바꾸기 뒤 ./ 상대 링크가 볼트 기준 링크로 바뀌지 않는다", async () => {
  const { rewriteLinks, makeResolver, extractLinks } = await import(web("links.js"));
  const old = ["d/s.md", "d/a.md", "b.md"], next = ["d/s.md", "d/b.md", "b.md"];
  const r = rewriteLinks("[x](./a.md)", "d/s.md", old, new Map([["d/a.md", "d/b.md"]]), next);
  assert.equal(r.text, "[x](./b.md)");
  assert.equal(makeResolver(next).resolve(extractLinks(r.text)[0].target, "d/s.md"), "d/b.md");
});

// ---------- 7. 선택 끝이 다음 블록 시작이면 그 블록은 대상이 아니다 ----------
test("7: 다음 블록 시작에서 끝난 선택은 그 블록을 지우지 않는다", async () => {
  const { EditorState } = await import("../../web/vendor/codemirror/codemirror-6.bundle.js");
  const N = await import(web("blocks/notionui.js"));
  for (const [anchor, head] of [[0, 5], [5, 0]]) {
    const v = { state: EditorState.create({ doc: "# A\n\n# B", selection: { anchor, head }, extensions: [N.blockSelField] }), dom: { classList: { toggle() {} } }, dispatch(t) { this.state = this.state.update(t).state; } };
    assert.deepEqual(N.targetStarts(v), [0]);
    N.multiActions.remove(v);
    assert.equal(v.state.doc.toString().includes("# B"), true, `${anchor}→${head}`);
  }
});

// ---------- 8. 표: 바깥 바뀜 뒤 Ctrl+Z 가 옛 내용으로 되돌려 저장하지 않는다 ----------
test("8: CSV 외부 변경 뒤 편집 없는 Ctrl+Z 는 그대로", async () => {
  const { sheetView } = await import(web("fileview.js"));
  const out = [], n0 = made.length;
  const s = sheetView({ path: "x.csv", text: "a,b\n", onChange: (t) => out.push(t) });
  s.setText("REMOTE,NEW\n");
  made.slice(n0).find((e) => e.tagName === "table").ev.keydown({ ctrlKey: true, key: "z", preventDefault() {} });
  assert.equal(s.getText(), "REMOTE,NEW\n");
  assert.deepEqual(out, []);
  s.destroy();
});

// ---------- 9. 그림: 저장 중 더한 편집은 저장 끝나도 '저장 안 됨' ----------
test("9: 그림 저장 중 편집하면 끝난 뒤에도 dirty", async () => {
  const { imageView } = await import(web("fileview.js"));
  const n0 = made.length, mine = () => made.slice(n0);
  let release, saved;
  const v = imageView({ path: "x.png", bytes: new Uint8Array(), neighbors: {}, save: async (b) => { saved = new TextDecoder().decode(b); await new Promise((r) => (release = r)); } });
  const img = mine().find((e) => e.tagName === "img");
  img.naturalWidth = 2; img.naturalHeight = 3; img.ev.load();
  mine().find((e) => e.attrs.title === "좌우 뒤집기").ev.click();
  const saving = mine().find((e) => e.attrs.title === "저장 (Ctrl+S)").ev.click();
  mine().find((e) => e.textContent === "사본으로 저장").ev.click();
  await new Promise(setImmediate);
  mine().find((e) => e.attrs.title === "오른쪽으로 돌리기").ev.click();
  release();
  await saving;
  assert.equal(saved, "2x3");
  assert.equal(v.dirty, true, "저장한 2x3 과 지금 3x2 가 다르다");
  // 편집 없이 저장이 끝나면 깨끗
  const again = mine().find((e) => e.attrs.title === "저장 (Ctrl+S)").ev.click();
  mine().filter((e) => e.textContent === "사본으로 저장").at(-1).ev.click();
  await new Promise(setImmediate);
  release();
  await again;
  assert.equal(v.dirty, false);
});

await run();
