// 합성 IDB: 요청 성공과 트랜잭션 확정을 따로 발생시키고 메모리·재개방 값을 비교한다.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

const tick = () => new Promise((r) => setImmediate(r));
const deadline = (p) => Promise.race([p, new Promise((_, reject) => { const t = setTimeout(() => reject(new Error("대기가 끝나지 않음")), 1000); t.unref(); })]);
class FakeDb {
  data = new Map(); writes = []; options = []; fallback = false;
  transaction(store, mode, opts) {
    if (opts && this.fallback) throw new TypeError("옛 엔진");
    this.options.push(opts);
    const next = new Map(this.data);
    const requests = [];
    const request = (result) => {
      const r = { result }; requests.push(r); setImmediate(() => r.onsuccess?.()); return r;
    };
    const tx = { error: null, abort: () => tx.onabort?.(), objectStore: () => st };
    const st = {
      transaction: tx,
      put: (v, k) => { next.set(k, structuredClone(v)); return request(k); },
      delete: (k) => { next.delete(k); return request(); },
      add: (v) => { next.set(99, structuredClone(v)); return request(99); },
      getAll: () => request([...this.data.values()].map((v) => structuredClone(v))),
      index: () => ({ getAll: () => request([]), openCursor: () => request(null) }),
    };
    if (mode === "readwrite") this.writes.push({ tx, requests, next });
    return tx;
  }
  finish(mode) {
    const { tx, requests, next } = this.writes.at(-1);
    if (mode === "complete") { this.data = next; tx.oncomplete(); }
    else {
      tx.error = new Error(mode);
      if (mode === "error") { requests[0].error = tx.error; requests[0].onerror?.(); tx.onerror(); }
      else tx.onabort();
    }
  }
}
const meta = new FakeDb();
let opening = meta;
globalThis.IDBKeyRange = { only: (v) => v, bound: (a, b) => [a, b] };
globalThis.indexedDB = { open: () => { const r = {}; setImmediate(() => { r.result = opening; r.onsuccess(); }); return r; } };
const { kvSet, kvDel, addSnapshot, IdbVault } = await import(web("storage.js"));
const { commitWrite } = await import(web("idb-commit.js"));

for (const [name, start] of [
  ["kvSet", () => kvSet("sync", "k", "새 값")],
  ["kvDel", () => kvDel("sync", "k")],
  ["addSnapshot", () => addSnapshot("v", "a.md", "새 글", true)],
]) for (const mode of ["abort", "error", "complete"]) test(`${name}: 요청 성공 뒤 ${mode}`, async () => {
  meta.data = new Map([["k", "옛 값"]]); meta.writes = [];
  let settled = false;
  const p = start(); p.then(() => { settled = true; }, () => { settled = true; });
  for (let i = 0; i < 5; i++) await tick();
  assert.equal(settled, false, "요청만 성공한 상태에서 완료하지 않는다");
  assert.deepEqual(meta.options.at(-1), { durability: "strict" });
  meta.finish(mode);
  if (mode === "complete") await deadline(p);
  else { await assert.rejects(deadline(p), new RegExp(mode)); assert.equal(meta.data.get("k"), "옛 값"); }
});

test("strict 미지원만 기본 트랜잭션으로 재시도, 권한 오류는 그대로 전달", async () => {
  const db = new FakeDb(); db.fallback = true;
  const p = commitWrite(db, "entries", (s) => s.put("값", "k"));
  db.finish("complete"); await p;
  assert.equal(db.data.get("k"), "값");
  const denied = { transaction: () => { throw Object.assign(new Error("권한"), { name: "SecurityError" }); } };
  await assert.rejects(commitWrite(denied, "entries", () => {}), /권한/);
});

const bytes = (s) => new TextEncoder().encode(s);
for (const op of ["write", "mkdir", "remove", "rename"]) for (const mode of ["abort", "error", "complete"]) test(`IDB ${op}: ${mode}, 재개방과 메모리 일치`, async () => {
  const db = new FakeDb();
  db.data = new Map([
    ["old", { path: "old", kind: "folder" }],
    ["old/a.md", { path: "old/a.md", kind: "file", data: bytes("원본"), mtime: 1 }],
    ["old/b.md", { path: "old/b.md", kind: "file", data: bytes("둘째"), mtime: 1 }],
  ]);
  opening = db;
  const v = await new IdbVault("fake", "합성").open();
  const before = await v.list();
  const actions = { write: () => v.writeText("new/a.md", "새 글"), mkdir: () => v.mkdir("new/sub"), remove: () => v.remove("old"), rename: () => v.rename("old", "parent/new") };
  const p = actions[op](); p.catch(() => {});
  await tick();
  assert.deepEqual(await v.list(), before, "확정 전에 메모리 변경을 공개하지 않는다");
  assert.equal(db.writes.length, 1, "폴더 전체 변경도 한 트랜잭션");
  db.finish(mode);
  if (mode === "complete") await deadline(p);
  else { await assert.rejects(deadline(p), new RegExp(mode)); assert.deepEqual(await v.list(), before); }
  v.close(); // 새로고침처럼 탭 잠금(R0524)을 놓고 다시 연다 — 안 놓으면 다음 판이 읽기 전용
  const reopened = await new IdbVault("fake", "다시 열기").open();
  assert.ok(!reopened.readOnly);
  assert.deepEqual((await v.list()).sort((a, b) => a.path.localeCompare(b.path)), (await reopened.list()).sort((a, b) => a.path.localeCompare(b.path)));
  for (const [path, file] of v.files) assert.deepEqual(file.data, await reopened.read(path));
  reopened.close();
});

test("IDB 동시 쓰기: 앞 abort 후 다음 저장은 성공하고 부모 폴더도 재개방", async () => {
  opening = new FakeDb(); const db = opening;
  const v = await new IdbVault("queue", "합성").open();
  const a = v.writeText("a.md", "실패"); a.catch(() => {});
  const b = v.writeText("parent/b.md", "성공");
  await tick(); assert.equal(db.writes.length, 1); db.finish("abort"); await assert.rejects(a);
  await tick(); db.finish("complete"); await b;
  assert.equal(await v.exists("a.md"), false);
  const reopened = await new IdbVault("queue", "합성").open();
  assert.equal(await reopened.readText("parent/b.md"), "성공"); assert.ok(await reopened.exists("parent"));
});

const { SyncClient } = await import(web("sync.js"));
const { MemoryVault } = await import(web("vaultfs.js"));
test("동기화 상태 확정 실패는 sync 성공으로 반환하지 않고 다시 저장한다", async () => {
  let fail = true, saves = 0;
  const { createVaultHeader } = await import(web("vaultcrypto.js"));
  const { header, keys } = await createVaultHeader("합성 암호", { name: "scrypt", N: 16, r: 1, p: 1 });
  const c = new SyncClient({ vault: new MemoryVault(), header, api: { call: async () => ({ json: { entries: [], cursor: 1 } }) }, keys, saveState: async () => { saves++; if (fail) throw new Error("상태 커밋 실패"); } });
  await assert.rejects(c.sync(), /상태 커밋 실패/); assert.equal(c.running, false); assert.equal(c._fullAt, 0);
  c._dirty = true; await assert.rejects(c._saveDirty()); assert.equal(c._dirty, true);
  fail = false; await c.sync(); await c._saveDirty(); assert.equal(c._dirty, false); assert.ok(saves >= 3);
});
await run();
