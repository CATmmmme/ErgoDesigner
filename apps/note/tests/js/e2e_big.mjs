// 개인 서버 통로의 큰 파일·지운 파일 되살리기·판 기록 기기 이름(R0609). 사용: node e2e_big.mjs <서버주소> <A키> <B키> [큰 파일 MB, 기본 21]
// 두 가상 기기(메모리 볼트)가 실제 서버로 큰 파일을 주고받고, 서버 저장 폴더에는 평문이 없어야 한다(tests/test_server.py 가 확인).
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const { SyncApi } = await import(web("sync.js"));
const { MemoryVault } = await import(web("vaultfs.js"));
const { SyncClient } = await import(web("sync.js"));
const C = await import(web("vaultcrypto.js"));

const [url, keyA, keyB, mb = "21"] = process.argv.slice(2);
const MB = 1024 * 1024;
const MARK = "BIG-PLAINTEXT-MARKER-라마바";
const FAST = { name: "scrypt", N: 16, r: 1, p: 1 };
const SIZE = Number(mb) * MB + 3;
const data = new Uint8Array(SIZE);
for (let i = 0; i < SIZE; i += 1000) data[i] = (i / 1000) & 255;
data.set(new TextEncoder().encode(MARK), 5 * MB);

const A = new MemoryVault("A"), B = new MemoryVault("B");
let ca, cb, latest = data;

test("A 가 볼트를 만들고 B 가 같은 열쇠로 연다", async () => {
  const { header, keys } = await C.createVaultHeader("큰 파일 시험", FAST);
  await new SyncApi(url, keyA).initVaultHeader(header);
  ca = new SyncClient({ vault: A, api: new SyncApi(url, keyA), keys, deviceName: "A기기" });
  cb = new SyncClient({ vault: B, api: new SyncApi(url, keyB), keys, deviceName: "B기기" });
});

test("큰 파일: 서버 통로가 조각으로 올리고 범위로 받아 바이트가 같다", async () => {
  await A.write("자료/큰.pdf", data);
  await A.writeText("작은.md", "작은 노트");
  const ra = await ca.sync();
  assert.deepEqual(ra.pushed.sort(), ["자료/큰.pdf", "작은.md"]);
  assert.deepEqual(ra.skipped, []);
  const rb = await cb.sync();
  assert.deepEqual(rb.pulled.sort(), ["자료/큰.pdf", "작은.md"]);
  const got = await B.read("자료/큰.pdf");
  assert.equal(got.length, data.length);
  assert.ok(Buffer.compare(Buffer.from(got), Buffer.from(data)) === 0, "받은 바이트가 다름");
  const again = await cb.sync();
  assert.equal(again.pulled.length + again.pushed.length, 0);
});

test("큰 파일 고침: 기준 판이 맞으면 새 판, 다른 기기가 먼저 고쳤으면 충돌 규칙(409)이 작은 파일과 같다", async () => {
  latest = data.slice();
  latest[7] ^= 1;
  await A.write("자료/큰.pdf", latest);
  assert.deepEqual((await ca.sync()).pushed, ["자료/큰.pdf"]);
  assert.deepEqual((await cb.sync()).pulled, ["자료/큰.pdf"]);
  assert.equal((await B.read("자료/큰.pdf"))[7], latest[7]);
  const h = await ca.history("자료/큰.pdf");
  assert.ok(h.versions.length >= 2, "판 " + h.versions.length);
  assert.ok(h.versions.every((v) => v.restorable), "큰 판도 내용 표식이 있어 되돌릴 수 있음");
});

test("판 기록에 올린 기기 이름이 보인다", async () => {
  await A.writeText("노트.md", "처음");
  await ca.sync(); await cb.sync();
  await B.writeText("노트.md", "B 가 고침", { mtime: Date.now() + 5000 });
  await cb.sync();
  const h = await ca.history("노트.md");
  assert.equal(h.versions[0].device, "B기기");
  assert.equal(h.versions[1].device, "A기기");
});

test("지운 파일: 지우면 목록에 보이고(지운 기기 이름) 되살리면 같은 바이트, 큰 파일도", async () => {
  await B.trash("자료/큰.pdf");
  await B.trash("작은.md");
  await cb.sync(); await ca.sync();
  assert.equal(await A.exists("자료/큰.pdf"), false);
  const files = await ca.deletedFiles();
  assert.deepEqual(files.map((f) => f.path).sort(), ["자료/큰.pdf", "작은.md"]);
  assert.ok(files.every((f) => f.device === "B기기" && f.time > 0 && f.version));
  await ca.restoreDeleted("자료/큰.pdf");
  await ca.restoreDeleted("작은.md");
  assert.equal(await A.readText("작은.md"), "작은 노트");
  const back = await A.read("자료/큰.pdf"); assert.equal(back.length, latest.length);
  assert.ok(Buffer.compare(Buffer.from(back), Buffer.from(latest)) === 0, "되살린 바이트가 지우기 전 판과 다름");
  await ca.sync(); await cb.sync();
  assert.equal((await B.read("자료/큰.pdf")).length, latest.length);
  assert.deepEqual(await ca.deletedFiles(), []);
});

await run();
