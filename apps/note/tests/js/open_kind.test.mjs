// 코드 검토 1차 높음: 최근 목록에 kind:"fsa"(걷어낸 브라우저 폴더 볼트)로 남은 항목을 빈 IndexedDB 볼트로 열면
// 동기화가 원격 노트 삭제를 보낸다 — 모르는 종류는 어떤 볼트도 만들지 않고 거절해야 한다.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";
const app = readFileSync(new URL(web("app.js")), "utf8").replace(/\r\n/g, "\n");
const a = app.search(/async function openVault\(/); assert.ok(a >= 0);
const openVaultSrc = app.slice(a, app.indexOf("\n}", a) + 2);

/** openVault 원문을 대역 환경에서 돌린다 — 볼트 만들기·저장 시도를 기록하고, 만든 직후 'stop' 으로 멈춘다 */
function env() {
  const log = { idb: 0, tauri: 0, kvSet: 0, flush: 0, toasts: [] };
  const stop = () => { throw new Error("stop"); };
  const scope = { S: { vault: null }, log,
    IdbVault: class { constructor() { log.idb++; stop(); } },
    TauriVault: class { constructor() { log.tauri++; stop(); } },
    flushBeforeLeave: async () => { log.flush++; return true; },
    kvSet: async () => { log.kvSet++; } };
  const ctx = new Proxy(scope, { has: (t, k) => typeof k === "string" && (k in t || !(k in globalThis)), get: (t, k) => (k === Symbol.unscopables ? undefined : t[k]) });
  return { log, openVault: new Function("c", `with(c){${openVaultSrc};return openVault}`)(ctx) };
}

test("kind fsa(걷어낸 브라우저 폴더 볼트)는 IdbVault 를 만들지 않고 한국어로 거절", async () => {
  const { log, openVault } = env();
  await assert.rejects(openVault({ id: "v1", name: "옛 폴더", kind: "fsa" }), /다시 골라/u);
  assert.deepEqual([log.idb, log.tauri, log.kvSet, log.flush], [0, 0, 0, 0]);
});
test("모르는 kind·kind 없음도 같은 규칙", async () => {
  for (const meta of [{ id: "v2", name: "x", kind: "zip" }, { id: "v3", name: "y" }]) {
    const { log, openVault } = env();
    await assert.rejects(openVault(meta), /열 수 없/u);
    assert.deepEqual([log.idb, log.tauri, log.kvSet], [0, 0, 0]);
  }
});
test("idb·tauri 는 그대로 각자 볼트를 만든다", async () => {
  for (const [kind, key] of [["idb", "idb"], ["tauri", "tauri"]]) {
    const { log, openVault } = env();
    await assert.rejects(openVault({ id: "v4", name: "z", kind, path: "C:\\x" }), /stop/u);
    assert.equal(log[key], 1);
  }
});
await run();
