// 두 가상 기기(메모리 볼트 A·B)가 실제 서버로 동기화한다. 사용: node e2e_sync.mjs <서버주소> <A키> <B키>
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const { SyncApi, SyncError } = await import(web("sync.js"));
const { syncScenarios } = await import("./sync_scenarios.mjs");

const [url, keyA, keyB] = process.argv.slice(2);

test("등록 안 된 키는 401", async () => {
  const api = new SyncApi(url, "no-such-device-key");
  await assert.rejects(() => api.call("GET", "/api/changes"), (e) => e instanceof SyncError && e.status === 401);
});

const s = syncScenarios((who) => new SyncApi(url, who === "A" ? keyA : keyB));

// 서버 통로 병합(R0457 1): 위 시나리오가 만든 볼트 열쇠로 새 기기 둘(빈 메모리 볼트·기준본) — 판 객체 통로 시절 A1 해결과는 별개
const { MemoryVault } = await import(web("vaultfs.js"));
const { SyncClient } = await import(web("sync.js"));
const { MemBase, mergeScenarios } = await import("./merge_scenarios.mjs");
mergeScenarios("서버 통로", async () => {
  const { keys } = s.clients().ca;
  const A = new MemoryVault("MA"), B = new MemoryVault("MB"), bases = { A: new MemBase(), B: new MemBase() };
  const ca = new SyncClient({ vault: A, api: new SyncApi(url, keyA), keys, deviceName: "A기기", baseStore: bases.A });
  const cb = new SyncClient({ vault: B, api: new SyncApi(url, keyB), keys, deviceName: "B기기", baseStore: bases.B });
  return { A, B, ca, cb, bases };
});

await run();
