// 학술팀 7회 지적(loop7 A2·A4·A6) 재현: 받는 도중 로컬 저장, stat 권한 오류, JSON 키 __proto__
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";

let statFail = null;
const disk = new Map([["C:\\v\\n.md", 4]]);
globalThis.window = { __TAURI__: { fs: {
  stat: async (p) => { if (statFail) throw new Error(statFail); if (p === "C:\\v") return { isDirectory: true }; if (!disk.has(p)) throw new Error("os error 2"); return { isDirectory: false, isFile: true, size: disk.get(p), mtime: 1 }; },
  exists: async (p) => { if (statFail) throw new Error(statFail); return p === "C:\\v" || disk.has(p); },
  readDir: async () => [{ name: "n.md", isFile: true }],
} } };
const { MemoryVault } = await import(web("vaultfs.js"));
const { SyncClient } = await import(web("sync.js"));
const { TauriVault } = await import(web("vault-tauri.js"));
const { mergeJson } = await import(web("merge3.js"));
const C = await import(web("vaultcrypto.js"));
const { header, keys } = await C.createVaultHeader("t", { name: "scrypt", N: 16, r: 1, p: 1 });
const id = await C.pathId(keys, "n.md");

test("A2: 원격 본문을 받는 도중 로컬에 저장하면 덮지 않는다", async () => {
  const v = new MemoryVault(); await v.writeText("n.md", "OLD");
  const b = new TextEncoder().encode("REMOTE"), h = await C.contentMac(keys, b);
  const blob = await C.encryptFile(keys, id, b), meta = await C.encryptMeta(keys, id, { path: "n.md" });
  const e = { id, version: 2, hmac: h, meta, size: blob.length };
  const c = new SyncClient({ vault: v, keys, header, state: { cursor: 1, files: { "n.md": { id, version: 1, hmac: await C.contentMac(keys, await v.read("n.md")), ...await v.stat("n.md") } } },
    api: { call: async (m, p) => {
      if (p === "/api/changes") return { json: { cursor: 2, entries: [e] } };
      await v.writeText("n.md", "LOCAL");
      return { bytes: blob, headers: new Headers({ "X-Hmac": h, "X-Version": "2" }) };
    } } });
  const r = await c.sync();
  assert.equal(await v.readText("n.md"), "LOCAL");
  assert.deepEqual(r.deferred, ["n.md"]);
  assert.equal(c.state.files["n.md"].version, 1, "받지 않은 판을 기록하지 않는다");
});

const tauriSync = () => {
  const t = new TauriVault({ id: "x", path: "C:\\v" });
  let deletes = 0;
  const c = new SyncClient({ vault: t, keys, header, state: { cursor: 1, files: { "n.md": { id, version: 1, hmac: "a", mtime: 1, size: 4 } } },
    api: { call: async (m) => { if (m === "DELETE") { deletes++; return { status: 200, json: {} }; } return { json: { cursor: 2, entries: [] } }; } } });
  return { t, c, deletes: () => deletes };
};
test("A4: stat 권한 오류는 전달되고 증분 동기화가 원격을 지우지 않는다", async () => {
  const { t, c, deletes } = tauriSync();
  t.takeTouched = () => new Set(["n.md"]); c._fullAt = Date.now();
  statFail = "Access denied";
  try {
    await assert.rejects(t.stat("n.md"), /Access denied/);
    await assert.rejects(c.sync(), /Access denied/);
  } finally { statFail = null; }
  assert.equal(deletes(), 0); assert.ok(c.state.files["n.md"]);
});
test("A4: 목록에서 stat 실패한 파일도 빠지지 않아 전체 훑기가 원격을 지우지 않는다", async () => {
  const { t, c, deletes } = tauriSync();
  t.read = async () => { throw new Error("Access denied"); };
  const stat = window.__TAURI__.fs.stat;
  window.__TAURI__.fs.stat = async (p) => { if (p !== "C:\\v") throw new Error("Access denied"); return stat(p); };
  try { await assert.rejects(c.sync(), /Access denied/); } finally { window.__TAURI__.fs.stat = stat; }
  assert.equal(deletes(), 0); assert.ok(c.state.files["n.md"]);
});
test("A4: 없는 파일은 그대로 null", async () => {
  const t = new TauriVault({ id: "x", path: "C:\\v" });
  assert.equal(await t.stat("none.md"), null);
  assert.equal((await t.stat("n.md")).size, 4);
});

test("A6: JSON 키 __proto__ 도 병합 결과에 남는다", () => {
  const j = JSON.stringify;
  const out = JSON.parse(mergeJson(j({ keep: 1 }), j({ ["__proto__"]: { x: 1 }, keep: 1 }), j({ keep: 2 })));
  assert.equal(out.keep, 2); assert.ok(Object.hasOwn(out, "__proto__")); assert.deepEqual(out["__proto__"], { x: 1 });
  // 한쪽에만 있는 키 이름이 Object.prototype 의 것이어도 상속값을 읽지 않는다
  assert.deepEqual(JSON.parse(mergeJson(j({ a: 1 }), j({ a: 1, toString: 3 }), j({ a: 2 }))), { a: 2, toString: 3 });
});

await run();
