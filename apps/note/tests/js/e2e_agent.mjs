// 화면 없는 동기화 도구(scripts/agent_sync.mjs)를 실제 서버에 붙여 잰다. 사용: node e2e_agent.mjs <서버주소> <A키> <임시 폴더> [no-vault]
// 메모리 볼트 기기 A 가 볼트 암호를 정하고 올리면, 도구가 등록·받기를 하고 디스크에서 고친 것을 다시 올려 A 가 받는다.
// 서버 저장 폴더에 평문이 없는지·임시 폴더 지우기는 tests/test_server.py 가 한다.
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { randomBytes } from "node:crypto";
import { test, run, web } from "./harness.mjs";
import { enroll, syncOnce, status } from "../../scripts/agent_sync.mjs";
import { DiskVault } from "../../scripts/vault_disk.mjs";
const { SyncApi, SyncClient } = await import(web("sync.js"));
const { MemoryVault } = await import(web("vaultfs.js"));
const C = await import(web("vaultcrypto.js"));
const { BASE } = await import("./merge_scenarios.mjs");

const [url, keyA, work, mode] = process.argv.slice(2);
const PASS = "에이전트 시험 암호 ✓ 1234";
const FAST = { name: "scrypt", N: 16, r: 1, p: 1 };
const MB = 1024 * 1024;
const MARK = "AGENT-PLAINTEXT-MARKER-가나다";
const quiet = () => {};
const pass = async () => PASS;
const home = path.join(work, "state"), vaultDir = path.join(work, "vault");
const mode777 = (p) => fs.statSync(p).mode & 0o777;
const walk = (d) => fs.readdirSync(d, { withFileTypes: true }).flatMap((e) => (e.isDirectory() ? walk(path.join(d, e.name)) : [path.join(d, e.name)]));

if (mode === "no-vault") {
  test("서버에 볼트 머리가 없으면 새 볼트를 만들지 않고 오류로 끝난다(등록은 남고 열쇠는 없다)", async () => {
    const h = path.join(work, "state-novault");
    await assert.rejects(() => enroll({ server: url, name: "서버PC", home: h, vault: path.join(work, "v-novault"), askPassword: pass, log: quiet }), /볼트가 아직 없어요/);
    assert.equal(fs.existsSync(path.join(h, "key")), false);
    assert.equal(await new SyncApi(url, JSON.parse(fs.readFileSync(path.join(h, "conf.json"))).deviceKey).getVaultHeader(), null, "서버에 볼트 머리가 생기지 않음");
  });
  await run();
  process.exit();
}

const A = new MemoryVault("A");
const D = new DiskVault(vaultDir);
let ca, keys, big, key1;
const names = ["노트.md", "폴더/하위/한글 이름.md", "큰/큰파일.bin", "그림.png"];
const same = async (p) => Buffer.compare(Buffer.from(await A.read(p)), fs.readFileSync(path.join(vaultDir, p))) === 0;

test("A 가 볼트 암호를 정하고 글·한글 이름·하위 폴더·큰 파일·이진 파일을 올린다", async () => {
  const { header, keys: k } = await C.createVaultHeader(PASS, FAST);
  keys = k;
  await new SyncApi(url, keyA).initVaultHeader(header);
  ca = new SyncClient({ vault: A, api: new SyncApi(url, keyA), keys, deviceName: "A기기" });
  big = randomBytes(21 * MB + 3);
  await A.writeText("노트.md", "# 노트\n" + MARK + "\n");
  await A.writeText("폴더/하위/한글 이름.md", "하위 폴더 글 " + MARK);
  await A.write("큰/큰파일.bin", big);
  await A.write("그림.png", randomBytes(1000));
  assert.deepEqual((await ca.sync()).pushed.sort(), [...names].sort());
});

test("도구 등록·받기: 디스크 파일이 바이트까지 같고, conf·key 는 600, 상태 폴더에 암호가 없다", async () => {
  const r = await enroll({ server: url, name: "서버PC", home, vault: vaultDir, askPassword: pass, log: quiet });
  assert.equal(r.registered, true);
  for (const f of ["conf.json", "key"]) assert.equal(mode777(path.join(home, f)), 0o600, f);
  assert.equal(mode777(home), 0o700);
  assert.equal(mode777(vaultDir), 0o700);
  assert.equal(fs.statSync(path.join(home, "key")).size, 64);
  key1 = fs.readFileSync(path.join(home, "key"));
  const conf = JSON.parse(fs.readFileSync(path.join(home, "conf.json"), "utf8"));
  assert.deepEqual(Object.keys(conf).sort(), ["deviceId", "deviceKey", "deviceName", "server", "vault"]);
  assert.equal(conf.deviceName, "서버PC");
  const s = await syncOnce({ home });
  assert.deepEqual([s.pulled, s.pushed, s.conflicts, s.skipped], [4, 0, 0, 0]);
  for (const p of names) assert.ok(await same(p), p + " 바이트가 다름");
  assert.deepEqual(fs.readdirSync(home).sort(), ["base", "conf.json", "key", "state.json"], "잠금 파일이 남지 않음");
  assert.ok(fs.readdirSync(path.join(home, "base")).length >= 2, "글 파일 기준본");
  for (const f of walk(home)) assert.equal(fs.readFileSync(f).includes(Buffer.from(PASS)), false, f + " 에 암호 평문");
  const st = await status({ home });
  assert.deepEqual([st.registered, st.key, st.files, typeof st.lastSyncAt], [true, true, 4, "number"]);
  const again = await syncOnce({ home });
  assert.deepEqual([again.pulled, again.pushed], [0, 0]);
});

test("디스크에서 고치기·이름 바꾸기·지우기 → 도구 올리기 → A 가 받는다(지운 것은 A 의 .trash)", async () => {
  await D.writeText("노트.md", "# 노트\n디스크에서 고침 " + MARK + "\n");
  fs.renameSync(path.join(vaultDir, "폴더/하위/한글 이름.md"), path.join(vaultDir, "폴더/하위/새 이름.md"));
  fs.rmSync(path.join(vaultDir, "그림.png")); // 그냥 지움 — 도구는 그 사실만 올린다
  await D.trash("큰/큰파일.bin");
  await D.writeText("신규/새글.md", "새 폴더의 새 글");
  const s = await syncOnce({ home });
  assert.deepEqual(s.report.pushed.sort(), ["노트.md", "신규/새글.md", "폴더/하위/새 이름.md"]);
  assert.deepEqual(s.report.deletedRemote.sort(), ["그림.png", "큰/큰파일.bin", "폴더/하위/한글 이름.md"]);
  assert.equal(s.conflicts, 0);
  const r = await ca.sync();
  assert.deepEqual([r.conflicts.length, r.undecryptable.length], [0, 0]);
  assert.equal(await A.readText("노트.md"), "# 노트\n디스크에서 고침 " + MARK + "\n");
  assert.equal(await A.readText("폴더/하위/새 이름.md"), "하위 폴더 글 " + MARK);
  assert.equal(await A.readText("신규/새글.md"), "새 폴더의 새 글");
  assert.equal(await A.exists("폴더/하위/한글 이름.md"), false);
  assert.equal(await A.readText(".trash/한글 이름.md"), "하위 폴더 글 " + MARK);
  assert.equal(Buffer.compare(Buffer.from(await A.read(".trash/큰파일.bin")), big), 0, "지운 큰 파일은 A 의 .trash 에 그대로");
  assert.equal((await A.read(".trash/그림.png")).length, 1000);
});

test("큰 파일 두 방향: 디스크에서 올린 20MiB 넘는 파일을 A 가, A 가 올린 큰 파일을 도구가 받는다", async () => {
  const up = randomBytes(22 * MB + 5);
  await D.write("큰/디스크에서.bin", up);
  const s = await syncOnce({ home });
  assert.deepEqual(s.report.pushed, ["큰/디스크에서.bin"]);
  await ca.sync();
  assert.equal(Buffer.compare(Buffer.from(await A.read("큰/디스크에서.bin")), up), 0);
  const down = randomBytes(21 * MB + 11);
  await A.write("큰/A에서.bin", down);
  await ca.sync();
  const t = await syncOnce({ home });
  assert.deepEqual(t.report.pulled, ["큰/A에서.bin"]);
  assert.equal(Buffer.compare(fs.readFileSync(path.join(vaultDir, "큰/A에서.bin")), down), 0);
});

test("같은 글을 서로 다른 문단에서 고치면 기준본(상태 폴더 base/)으로 합쳐진다", async () => {
  await A.writeText("병합.md", BASE);
  await ca.sync(); await syncOnce({ home });
  await A.writeText("병합.md", BASE.replace("첫 문단", "첫 문단 A"));
  await D.writeText("병합.md", BASE.replace("셋째 문단", "셋째 문단 디스크"));
  await ca.sync();
  const s = await syncOnce({ home });
  assert.deepEqual([s.report.merged, s.conflicts], [["병합.md"], 0]);
  const want = BASE.replace("첫 문단", "첫 문단 A").replace("셋째 문단", "셋째 문단 디스크");
  assert.equal(fs.readFileSync(path.join(vaultDir, "병합.md"), "utf8"), want);
  await ca.sync();
  assert.equal(await A.readText("병합.md"), want);
});

test("--pull-only 는 받기만 한다: 로컬 변경은 올리지 않고 서버 판은 받는다", async () => {
  await D.writeText("노트.md", "# 노트\n로컬에서 또 고침 " + MARK + "\n");
  await D.writeText("로컬만.md", "로컬에만 있는 글");
  await A.writeText("A가만듦.md", "A 에서 만든 글");
  await ca.sync();
  const s = await syncOnce({ home, pullOnly: true });
  assert.deepEqual([s.pulled, s.pushed, s.report.deletedRemote.length], [1, 0, 0]);
  assert.equal(fs.readFileSync(path.join(vaultDir, "A가만듦.md"), "utf8"), "A 에서 만든 글");
  await ca.sync();
  assert.equal(await A.exists("로컬만.md"), false, "올라가지 않음");
  assert.equal((await A.readText("노트.md")).includes("로컬에서 또 고침"), false, "고친 글도 올라가지 않음");
  const t = await syncOnce({ home });
  assert.deepEqual(t.report.pushed.sort(), ["노트.md", "로컬만.md"]);
  await ca.sync();
  assert.equal(await A.readText("로컬만.md"), "로컬에만 있는 글");
});

test("틀린 암호는 열쇠를 만들지 않고(3번까지 다시 묻는다), 이미 등록돼 있으면 다시 등록하지 않고 같은 열쇠를 만든다", async () => {
  const h = path.join(work, "state2"), v = path.join(work, "vault2");
  let calls = 0;
  await assert.rejects(() => enroll({ server: url, name: "둘째 서버PC", home: h, vault: v, askPassword: async () => (++calls, "틀린 암호"), log: quiet }), /3번 틀렸어요/);
  assert.equal(calls, 3);
  assert.equal(fs.existsSync(path.join(h, "key")), false, "key 없음");
  assert.deepEqual(fs.readdirSync(h), ["conf.json"], "등록은 남는다(기기는 이미 서버에 올라감)");
  await assert.rejects(() => syncOnce({ home: h }), /열쇠가 없어요/);
  const before = (await new SyncApi(url, keyA).devices()).devices.length;
  let n = 0;
  const r = await enroll({ server: url, name: "무시됨", home: h, vault: v, askPassword: async () => (++n === 1 ? "한 번 틀림" : PASS), log: quiet });
  assert.equal(r.registered, false);
  assert.equal((await new SyncApi(url, keyA).devices()).devices.length, before, "기기를 또 등록하지 않음");
  assert.equal(mode777(path.join(h, "key")), 0o600);
  assert.equal(Buffer.compare(fs.readFileSync(path.join(h, "key")), key1), 0, "같은 암호·소금이면 같은 키");
  assert.equal((await status({ home: h })).deviceName, "둘째 서버PC");
});

test("같은 상태 폴더로 둘이 돌지 않는다: 살아 있는 잠금은 거절, 죽은 프로세스의 잠금은 치우고 진행", async () => {
  const lock = path.join(home, "lock");
  fs.writeFileSync(lock, String(process.pid));
  await assert.rejects(() => syncOnce({ home }), /다른 동기화가 돌고 있어요/);
  assert.ok(fs.existsSync(lock), "남의 잠금은 건드리지 않음");
  fs.rmSync(lock);
  const two = await Promise.allSettled([syncOnce({ home }), syncOnce({ home })]);
  assert.deepEqual(two.map((x) => x.status).sort(), ["fulfilled", "rejected"]);
  assert.ok(!fs.existsSync(lock));
  fs.writeFileSync(lock, "999999999");
  await syncOnce({ home });
  assert.ok(!fs.existsSync(lock));
});

await run();
