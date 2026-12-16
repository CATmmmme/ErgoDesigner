// 옛 판 앱이 만든 동기화 상태를 이어받은 새 판 앱(R0609 Codex 1회차 결함 1). 사용: node e2e_oldstate.mjs <서버주소> <A키> <X키>
// 옛 판 앱(X-Big 을 안 보냄)에는 서버가 큰 항목을 감추지만 changes 커서는 전체 순번까지 간다 — 그 상태를 그대로 쓰는 새 판 앱이 감춰졌던 큰 파일을 받아야 한다.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const { SyncApi, SyncClient } = await import(web("sync.js"));
const { MemoryVault } = await import(web("vaultfs.js"));
const C = await import(web("vaultcrypto.js"));

const [url, keyA, keyX] = process.argv.slice(2);
const MB = 1024 * 1024;
const FAST = { name: "scrypt", N: 16, r: 1, p: 1 };
const SMALL = Number(process.env.OLDSTATE_SMALL || 199); // 기본 200개 볼트. 실제 크기 시험은 OLDSTATE_SMALL=1719(1,720개, 로컬 HTTP 요청마다 약 40ms 라 3분 넘게 걸림)
const same = (x, y) => x.length === y.length && Buffer.compare(Buffer.from(x), Buffer.from(y)) === 0;
const bigBytes = new Uint8Array(21 * MB + 3);
for (let i = 0; i < bigBytes.length; i += 997) bigBytes[i] = (i / 997) & 255;

const log = { gets: 0, since: [] }; // 작은 파일 받기(범위 없는 GET /api/file) 수 · changes 로 물은 커서
async function countingFetch(input, init = {}) {
  const u = String(input);
  if (u.includes("/api/file") && (init.method || "GET") === "GET" && !init.headers?.Range) log.gets++;
  if (u.includes("/api/changes")) log.since.push(Number(new URL(u).searchParams.get("since")));
  return globalThis.fetch(input, init);
}

let keys, A, X, savedOld;
test(`준비: A 가 큰 파일 1 + 작은 파일 ${SMALL} 를 올리고, 옛 판 앱 흉내(X-Big 없음) X 가 작은 것만 받는다`, async () => {
  const made = await C.createVaultHeader("옛 상태 시험", FAST);
  keys = made.keys;
  await new SyncApi(url, keyA).initVaultHeader(made.header);
  A = new MemoryVault("A");
  await A.write("큰/파일.bin", bigBytes, { mtime: 1e12 });
  for (let i = 0; i < SMALL; i++) await A.writeText(`노트/${i % 20}/n${i}.md`, `# ${i}\n내용 ${i}`, { mtime: 1e12 + i });
  const rep = await new SyncClient({ vault: A, api: new SyncApi(url, keyA), keys, deviceName: "A기기" }).sync();
  assert.equal(rep.pushed.length, SMALL + 1);
  X = new MemoryVault("X");
  const oldApi = new SyncApi(url, keyX);
  oldApi.bigFiles = false; // 옛 판 앱: X-Big 을 안 보내고 큰 파일은 건드리지 않는다
  let state = null;
  const cx = new SyncClient({ vault: X, api: oldApi, keys, deviceName: "X기기", saveState: async (st) => { state = JSON.parse(JSON.stringify(st)); } });
  const r = await cx.sync();
  assert.equal(r.pulled.length, SMALL);
  assert.equal(await X.exists("큰/파일.bin"), false, "옛 판 앱은 큰 파일을 못 받는다(서버가 감춤)");
  assert.ok(state.cursor > 0);
  delete state.bigAware; // 옛 판 앱은 이 표시를 쓰지 않았다
  savedOld = state;
});

test(`1 옛 상태를 그대로 쓰는 새 판 앱은 감춰졌던 큰 파일을 받고, 이미 가진 ${SMALL}개는 다시 받지 않으며 충돌 사본이 없다`, async () => {
  log.gets = 0; log.since = [];
  const saved = [];
  const cn = new SyncClient({ vault: X, api: new SyncApi(url, keyX, countingFetch), keys, deviceName: "X기기",
    state: JSON.parse(JSON.stringify(savedOld)), saveState: async (st) => { saved.push(JSON.parse(JSON.stringify(st))); } });
  const r = await cn.sync();
  assert.deepEqual(r.pulled, ["큰/파일.bin"], "받은 것: " + JSON.stringify(r.pulled.slice(0, 5)));
  assert.equal(log.gets, 0, "이미 가진 작은 파일을 다시 받음: " + log.gets);
  assert.equal(r.conflicts.length, 0);
  assert.equal(r.deferred.length, 0);
  assert.equal([...X.files.keys()].filter((p) => p.includes("충돌")).length, 0, "충돌 사본이 생김");
  assert.equal(X.files.size, SMALL + 1);
  assert.ok(same(await X.read("큰/파일.bin"), bigBytes), "받은 큰 파일 바이트가 다름");
  assert.equal(log.since[0], 0, "커서를 0 으로 되돌려 전체를 훑지 않음: " + log.since);
  assert.equal(saved.at(-1).bigAware, true, "큰 파일을 아는 판이 만든 상태라는 표시를 남기지 않음");
  // 표시가 있으면 한 번만 한다 — 다음 동기화는 저장된 커서를 그대로 쓴다
  log.since = [];
  const again = await cn.sync();
  assert.equal(again.pulled.length + again.pushed.length, 0);
  assert.ok(log.since[0] > 0, "표시가 있는데 또 0 부터 훑음: " + log.since);
});

test("1b 새로 등록한 기기(상태 없음)는 표시를 처음부터 갖는다 — 첫 동기화 뒤 두 번째 동기화가 0 부터 다시 훑지 않는다", async () => {
  log.since = [];
  const N = new MemoryVault("N");
  const states = [];
  const cn = new SyncClient({ vault: N, api: new SyncApi(url, keyX, countingFetch), keys, deviceName: "N기기", saveState: async (st) => { states.push(JSON.parse(JSON.stringify(st))); } });
  assert.equal(cn.state.bigAware, true);
  await cn.sync();
  assert.ok(N.files.size === SMALL + 1);
  log.since = [];
  await cn.sync();
  assert.ok(log.since[0] > 0, "두 번째 동기화가 0 부터 훑음: " + log.since);
  assert.equal(states.at(-1).bigAware, true);
});

await run();
