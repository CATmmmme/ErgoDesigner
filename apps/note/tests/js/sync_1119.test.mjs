// 결함 찾기 2026-11-19 묶음 D: 설치형이 목록에서 빼는 폴더(어느 깊이든 .git·node_modules)를 동기화도 뺀다, 서버 429(Retry-After) 다시 보내기.
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test, run, web } from "./harness.mjs";
import { FakeServer } from "./fakeserver.mjs";
import { DiskVault } from "../../scripts/vault_disk.mjs";
const { MemoryVault } = await import(web("vaultfs.js"));
const { SyncApi, SyncClient, SyncError, syncIgnored } = await import(web("sync.js"));
const C = await import(web("vaultcrypto.js"));
const FAST = { name: "scrypt", N: 16, r: 1, p: 1 };
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "odyssey-sync-1119-"));
process.on("exit", () => fs.rmSync(tmp, { recursive: true, force: true }));

test("syncIgnored: 어느 깊이든 .git·node_modules·.ergo(R0739) 조각은 뺀다(vault-tauri.js SKIP 과 같게), 비슷한 이름은 그대로", () => {
  for (const p of [".git/config", "x/.git/HEAD", "x/node_modules/a.md", "node_modules/p/index.js", "a/b/node_modules/c/d.md", ".ergo/hub/data/todo.json", "x/.ergo/pad/library/a.json"])
    assert.equal(syncIgnored(p), true, p);
  for (const p of ["x/.github/w.yml", "node_modules_old/a.md", "x/my.git/a.md", "x/node_modules.md", "a.md", "x/.ergonote/a.md"])
    assert.equal(syncIgnored(p), false, p);
});

test("웹 기기 x/node_modules·하위 .git 노트: 설치형(디스크 볼트)이 받았다가 서버에서 지우지 않는다", async () => {
  const server = new FakeServer();
  const { header, keys } = await C.createVaultHeader("pw", FAST);
  await server.api("Web").initVaultHeader(header);
  const W = new MemoryVault("W"), D = new DiskVault(fs.mkdtempSync(path.join(tmp, "disk-")), "D");
  const cw = new SyncClient({ vault: W, api: server.api("Web"), keys, deviceName: "Web" });
  const cd = new SyncClient({ vault: D, api: server.api("Disk"), keys, deviceName: "Disk" });
  await W.writeText("proj/node_modules/memo.md", "note");
  await W.writeText("a/.git/x.md", "g");
  await W.writeText("proj/keep.md", "k");
  await cw.sync();
  await cd.sync();
  assert.deepEqual((await cd.sync()).deletedRemote, []);
  assert.deepEqual((await cw.sync()).removed, []);
  assert.equal(await W.readText("proj/node_modules/memo.md"), "note");
  assert.equal(await W.readText("a/.git/x.md"), "g");
  assert.equal(await D.readText("proj/keep.md"), "k");
});

test("옛 판이 남긴 기록(뺀 경로의 rec)이 있어도 원격 삭제를 보내지 않는다", async () => {
  const server = new FakeServer();
  const { header, keys } = await C.createVaultHeader("pw", FAST);
  const api = server.api("Disk");
  await api.initVaultHeader(header);
  const p = "proj/node_modules/memo.md", bytes = new TextEncoder().encode("note");
  const id = await C.pathId(keys, p), hmac = await C.contentMac(keys, bytes);
  const put = await api.call("PUT", "/api/file", { query: { id, base: 0 }, body: await C.encryptFile(keys, id, bytes),
    headers: { "X-Meta": await C.encryptMeta(keys, id, { path: p, mtime: 1, device: "옛 웹" }), "X-Hmac": hmac } });
  const D = new DiskVault(fs.mkdtempSync(path.join(tmp, "disk-")), "D");
  const cd = new SyncClient({ vault: D, api, keys, deviceName: "Disk" });
  cd.state.files[p] = { id, version: put.json.entry.version, hmac, mtime: 1, size: bytes.length };
  assert.deepEqual((await cd.sync()).deletedRemote, []);
  const e = (await api.call("GET", "/api/changes", { query: { since: 0 } })).json.entries.find((x) => x.id === id);
  assert.equal(!!e.deleted, false);
});

const fakeFetch = (codes) => {
  const seen = [];
  const f = async (url, init) => {
    seen.push(init.method);
    const [status, retry] = codes[Math.min(seen.length - 1, codes.length - 1)];
    const headers = { "Content-Type": "application/json" };
    if (retry !== undefined) headers["Retry-After"] = retry;
    return new Response(JSON.stringify(status === 200 ? { ok: 1 } : { error: "많음" }), { status, headers });
  };
  return { f, seen };
};

test("429 + Retry-After: 기다렸다 다시 보내 성공", async () => {
  const { f, seen } = fakeFetch([[429, "0"], [429, "0"], [200]]);
  const r = await new SyncApi("http://s", "k", f).call("PUT", "/api/file", { body: new Uint8Array([1, 2]) });
  assert.equal(r.status, 200);
  assert.equal(seen.length, 3);
});

test("429 인데 Retry-After 가 없으면(등록 잠금 15분) 다시 보내지 않는다", async () => {
  const { f, seen } = fakeFetch([[429]]);
  await assert.rejects(new SyncApi("http://s", null, f).call("POST", "/api/pair", { body: "{}" }), (e) => e instanceof SyncError && e.status === 429);
  assert.equal(seen.length, 1);
});

test("429 가 계속되면 끝없이 돌지 않고 SyncError 429", async () => {
  const { f, seen } = fakeFetch([[429, "0"]]);
  await assert.rejects(new SyncApi("http://s", "k", f).call("GET", "/api/changes"), (e) => e instanceof SyncError && e.status === 429);
  assert.ok(seen.length > 1 && seen.length <= 10, String(seen.length));
});

await run();
