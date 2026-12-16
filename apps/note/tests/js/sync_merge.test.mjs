// 동기화 2단계 저장 연동(R0455): 기기 안 기준본(암호문)으로 409 때 3방향 병합 — 가짜 서버 + 합성 볼트만.
// 겹친 글도 두 줄로 보존하고 기준본이 없거나 낡으면 수정 시각 우선.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
import { FakeServer } from "./fakeserver.mjs";
const { MemoryVault } = await import(web("vaultfs.js"));
const { SyncClient } = await import(web("sync.js"));
const C = await import(web("vaultcrypto.js"));

const FAST = { name: "scrypt", N: 16, r: 1, p: 1 };
const { MemBase, BASE, BASE_MARK: MARK, edits, mergeScenarios } = await import("./merge_scenarios.mjs");

async function pair() {
  const server = new FakeServer();
  const api = (name) => server.api(name);
  const { header, keys } = await C.createVaultHeader("합성 볼트 암호", FAST);
  await api("A기기").initVaultHeader(header);
  const A = new MemoryVault("A"), B = new MemoryVault("B"), bases = { A: new MemBase(), B: new MemBase() };
  const ca = new SyncClient({ vault: A, api: api("A기기"), keys, deviceName: "A기기", baseStore: bases.A });
  const cb = new SyncClient({ vault: B, api: api("B기기"), keys, deviceName: "B기기", baseStore: bases.B });
  return { A, B, ca, cb, bases };
}

mergeScenarios("서버 통로", () => pair());

test("낡은 기준본(기록 표식과 다름)은 쓰지 않는다 → 늦은 수정 우선", async () => {
  const t = await pair();
  await t.A.writeText("노트.md", BASE);
  await t.ca.sync(); await t.cb.sync();
  const id = t.cb.state.files["노트.md"].id;
  await t.bases.B.put(id, await C.encryptFile(t.cb.keys, id, new TextEncoder().encode("엉뚱한 옛 판\n")));
  await t.A.writeText("노트.md", BASE.replace("첫 문단", "첫 문단 A"), { mtime: 300 });
  await t.B.writeText("노트.md", BASE.replace("셋째 문단", "셋째 문단 B"), { mtime: 200 });
  await t.ca.sync();
  const rb = await t.cb.sync();
  assert.equal(rb.merged.length, 0);
  assert.equal(rb.conflicts.length, 0);
  assert.equal(await t.B.readText("노트.md"), BASE.replace("첫 문단", "첫 문단 A"));
  assert.equal(await t.B.readText(".trash/노트.md"), BASE.replace("셋째 문단", "셋째 문단 B"));
});

test("canvas: 두 기기가 따로 노드를 더하면 합쳐진다", async () => {
  const t = await pair();
  const cv = (ids) => JSON.stringify({ nodes: ids.map((id) => ({ id, type: "text", x: 0, y: 0, width: 9, height: 9, text: id })), edges: [] }, null, "\t");
  const rb = await edits(t, "판.canvas", cv(["a", "m"]), cv(["a", "t"]), cv(["a"]));
  assert.deepEqual(rb.merged, ["판.canvas"]);
  assert.deepEqual(JSON.parse(await t.A.readText("판.canvas")).nodes.map((n) => n.id), ["a", "t", "m"]);
});

test("글이 아닌 파일·이진은 늦은 원격 판 우선, 내 바이트는 휴지통", async () => {
  const t = await pair();
  await t.A.write("그림.png", new Uint8Array([1, 2, 3]));
  await t.ca.sync(); await t.cb.sync();
  await t.A.write("그림.png", new Uint8Array([1, 2, 4]), { mtime: 300 });
  await t.B.write("그림.png", new Uint8Array([0, 2, 3]), { mtime: 200 });
  await t.ca.sync();
  const rb = await t.cb.sync();
  assert.equal(rb.merged.length, 0);
  assert.equal(rb.conflicts.length, 0);
  assert.deepEqual(await t.B.read("그림.png"), new Uint8Array([1, 2, 4]));
  assert.deepEqual(await t.B.read(".trash/그림.png"), new Uint8Array([0, 2, 3]));
});

test("기준본은 암호문만(평문 표시가 없음), 지워진 파일의 기준본은 지운다", async () => {
  const t = await pair();
  await t.A.writeText("노트.md", BASE);
  await t.ca.sync(); await t.cb.sync();
  const dec = new TextDecoder();
  for (const b of [...t.bases.A.values(), ...t.bases.B.values()]) assert.ok(!dec.decode(b).includes(MARK));
  assert.equal(t.bases.B.size, 1);
  await t.A.trash("노트.md");
  await t.ca.sync(); await t.cb.sync();
  assert.equal(t.bases.A.size + t.bases.B.size, 0);
});

test("전송 중 편집: 올린 바이트와 다른 파일 상태에 옛 표식을 붙이지 않는다(R0507 1)", async () => {
  const t = await pair();
  await t.A.writeText("노트.md", BASE, { mtime: 1000 });
  const call = t.ca.api.call.bind(t.ca.api);
  t.ca.api.call = async (method, url, opts) => {
    if (method === "PUT" && url === "/api/file") await t.A.writeText("노트.md", BASE + "전송 중 더함\n", { mtime: 2000 });
    return call(method, url, opts);
  };
  await t.ca.sync();
  t.ca.api.call = call;
  const now = await t.A.read("노트.md");
  const scan = await t.ca._scan([]);
  assert.equal(scan.get("노트.md").hmac, await C.contentMac(t.ca.keys, now));
});

await run();
