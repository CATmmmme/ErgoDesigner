// 두 가상 기기 시나리오(sync_scenarios.mjs)·병합 시나리오(merge_scenarios.mjs)를 디스크 볼트(scripts/vault_disk.mjs)로 돌린다 — 가짜 서버.
// 볼트만 바꿔 끼우므로 메모리 볼트와 같은 결과가 나와야 한다(화면 없는 동기화 도구가 같은 동기화 클라이언트를 쓰는 근거).
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { run, test, web } from "./harness.mjs";
import { FakeServer } from "./fakeserver.mjs";
import { syncScenarios } from "./sync_scenarios.mjs";
import { MemBase, mergeScenarios } from "./merge_scenarios.mjs";
import { DiskVault } from "../../scripts/vault_disk.mjs";
const { SyncClient } = await import(web("sync.js"));
const C = await import(web("vaultcrypto.js"));

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "odyssey-disk-scenarios-"));
process.on("exit", () => fs.rmSync(tmp, { recursive: true, force: true }));
let n = 0;
const disk = (name) => { const root = path.join(tmp, `${name}${++n}`); fs.mkdirSync(root); return new DiskVault(root, name); };

const server = new FakeServer();
syncScenarios((who) => server.api(who), disk);

const FAST = { name: "scrypt", N: 16, r: 1, p: 1 };
mergeScenarios("디스크 볼트", async () => {
  const s = new FakeServer();
  const { header, keys } = await C.createVaultHeader("합성 볼트 암호", FAST);
  await s.api("A기기").initVaultHeader(header);
  const A = disk("A"), B = disk("B"), bases = { A: new MemBase(), B: new MemBase() };
  const ca = new SyncClient({ vault: A, api: s.api("A기기"), keys, deviceName: "A기기", baseStore: bases.A });
  const cb = new SyncClient({ vault: B, api: s.api("B기기"), keys, deviceName: "B기기", baseStore: bases.B });
  return { A, B, ca, cb, bases };
});

await run();
