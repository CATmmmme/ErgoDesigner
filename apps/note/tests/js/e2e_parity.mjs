// 개인 서버 통로 계약 시험 중 클라이언트 왕복(R0609, 지시서 7~9번). 사용: node e2e_parity.mjs <서버주소> <A키> <B키>
// 실제 서버를 대고 SyncClient 두 대(메모리 볼트 A·B)가 큰 파일을 주고받는다. 기대값은 SPEC.md 2절 '서버 통로(R0609)' 계약에서 뽑았다.
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const { SyncApi, SyncClient } = await import(web("sync.js"));
const { MemoryVault } = await import(web("vaultfs.js"));
const C = await import(web("vaultcrypto.js"));

const [url, keyA, keyB] = process.argv.slice(2);
const MB = 1024 * 1024;
const FAST = { name: "scrypt", N: 16, r: 1, p: 1 };
const SIZE = 21 * MB + 3;
const same = (x, y) => x.length === y.length && Buffer.compare(Buffer.from(x), Buffer.from(y)) === 0;

/** 21MB 남짓 바이트. seed 로 서로 다른 내용 */
function bytes(seed) {
  const d = new Uint8Array(SIZE);
  for (let i = 0; i < SIZE; i += 997) d[i] = (i / 997 + seed) & 255;
  return d;
}
const edit = (src, at, v) => { const d = src.slice(); d[at] = v; return d; };

const A = new MemoryVault("A"), B = new MemoryVault("B");
const tamper = { on: false, seen: 0, flipped: 0, at: 3 }; // 받는 조각 중 at 번째를 한 바이트 바꾼다
async function tamperingFetch(input, init = {}) {
  const res = await globalThis.fetch(input, init);
  if (!tamper.on || !init.headers?.Range || !String(input).includes("/api/file")) return res;
  if (++tamper.seen !== tamper.at) return res;
  const b = new Uint8Array(await res.arrayBuffer());
  b[Math.min(50, b.length - 1)] ^= 0xff;
  tamper.flipped++;
  return new Response(b, { status: res.status, headers: res.headers });
}
let ca, cb, keys;

/** 두 볼트의 모든 파일(휴지통 포함) 중 같은 바이트가 있나 */
const holds = (vault, data) => [...vault.files.values()].some((f) => same(f.data, data));

test("준비: A 가 볼트를 만들고 B 가 같은 열쇠로 연다", async () => {
  const made = await C.createVaultHeader("계약 시험", FAST);
  keys = made.keys;
  await new SyncApi(url, keyA).initVaultHeader(made.header);
  ca = new SyncClient({ vault: A, api: new SyncApi(url, keyA), keys, deviceName: "A기기" });
  cb = new SyncClient({ vault: B, api: new SyncApi(url, keyB, tamperingFetch), keys, deviceName: "B기기" });
});

// ---- 7. 왕복
const T0 = Date.now() + 100000;
test("7a 큰 파일: A 가 올리고 B 가 받아 바이트가 같고, A 가 고치면 B 가 새 판을 받는다", async () => {
  const v1 = bytes(1);
  await A.write("큰/왕복.bin", v1, { mtime: T0 });
  assert.deepEqual((await ca.sync()).pushed, ["큰/왕복.bin"]);
  assert.deepEqual((await cb.sync()).pulled, ["큰/왕복.bin"]);
  assert.ok(same(await B.read("큰/왕복.bin"), v1), "받은 바이트가 다름");
  const v2 = edit(v1, 12345, 77);
  await A.write("큰/왕복.bin", v2, { mtime: T0 + 1000 });
  assert.deepEqual((await ca.sync()).pushed, ["큰/왕복.bin"]);
  assert.deepEqual((await cb.sync()).pulled, ["큰/왕복.bin"]);
  assert.ok(same(await B.read("큰/왕복.bin"), v2), "새 판 바이트가 다름");
  const again = await cb.sync();
  assert.equal(again.pulled.length + again.pushed.length, 0);
});

test("7b 같은 큰 파일을 둘이 같은 시각에 다르게 고치면 충돌 사본이 남고 어느 쪽 바이트도 사라지지 않는다", async () => {
  const base = bytes(2);
  await A.write("큰/충돌.bin", base, { mtime: T0 });
  await ca.sync(); await cb.sync();
  assert.ok(same(await B.read("큰/충돌.bin"), base));
  const ea = edit(base, 100, 1), eb = edit(base, 200, 2);
  await A.write("큰/충돌.bin", ea, { mtime: T0 + 5000 });
  await B.write("큰/충돌.bin", eb, { mtime: T0 + 5000 }); // 같은 시각 — 수정 시각으로 가를 수 없어 사본으로 보존
  await ca.sync();
  const rb = await cb.sync();
  assert.ok(rb.conflicts.length >= 1, "B 의 충돌 보고가 없음: " + JSON.stringify(rb));
  await ca.sync(); await cb.sync(); await ca.sync();
  for (const [name, d] of [["A 의 고침", ea], ["B 의 고침", eb]]) {
    assert.ok(holds(A, d) || holds(B, d), name + " 바이트가 두 볼트 어디에도 없음");
  }
  assert.ok(holds(B, ea) && holds(B, eb), "B 볼트가 두 판을 다 갖지 않음");
  assert.ok(holds(A, ea) && holds(A, eb), "A 볼트가 두 판을 다 갖지 않음");
  const names = [...B.files.keys()].filter((p) => p.startsWith("큰/충돌"));
  assert.equal(names.length, 2, "큰/충돌 계열 파일 수 " + names.join(" | "));
  assert.ok(names.some((p) => /\(충돌 /.test(p)), "충돌 사본 이름이 아님: " + names.join(" | "));
});

test("7c 시각이 다르게 고쳤을 때도 진 쪽 바이트가 사라지지 않는다(볼트 파일·휴지통·서버 판 기록 중 어딘가에 남음)", async () => {
  const base = bytes(3);
  await A.write("큰/시각.bin", base, { mtime: T0 });
  await ca.sync(); await cb.sync();
  const ea = edit(base, 300, 3), eb = edit(base, 400, 4);
  await A.write("큰/시각.bin", ea, { mtime: T0 + 5000 });
  await B.write("큰/시각.bin", eb, { mtime: T0 + 9000 });
  await ca.sync(); await cb.sync(); await ca.sync(); await cb.sync();
  const h = await ca.history("큰/시각.bin");
  const stored = [];
  for (const v of h.versions) if (v.restorable) stored.push(await ca.fetchVersion("큰/시각.bin", v.version));
  for (const [name, d] of [["A 의 고침", ea], ["B 의 고침", eb]]) {
    assert.ok(holds(A, d) || holds(B, d) || stored.some((s) => same(s, d)), name + " 바이트가 어디에도 없음");
  }
});

test("7d 받는 도중 조각이 변조되면 로컬 파일은 원래 그대로이고, 변조가 없으면 새 판을 받는다", async () => {
  const v1 = bytes(4);
  await A.write("큰/변조.bin", v1, { mtime: T0 });
  await ca.sync(); await cb.sync();
  assert.ok(same(await B.read("큰/변조.bin"), v1));
  const v2 = edit(v1, 5000, 99);
  await A.write("큰/변조.bin", v2, { mtime: T0 + 7000 });
  await ca.sync();
  tamper.on = true; tamper.seen = 0; tamper.flipped = 0;
  let rep = null, threw = null;
  try { rep = await cb.sync(); } catch (e) { threw = e; }
  tamper.on = false;
  assert.equal(tamper.flipped, 1, "변조가 실제로 일어나지 않음(받은 조각 수 " + tamper.seen + ")");
  assert.ok(threw || (rep && !rep.pulled.includes("큰/변조.bin")), "변조된 파일을 받았다고 보고함: " + JSON.stringify(rep));
  assert.ok(same(await B.read("큰/변조.bin"), v1), "변조된 받기가 로컬 파일을 바꿈");
  assert.ok(threw || rep.undecryptable.length >= 1, "변조를 알리지 않음(조용히 건너뜀): " + JSON.stringify(rep));
  // 서버의 판은 멀쩡하다 — 변조 없는 새 기기는 새 판을 받는다. (같은 기기의 다음 동기화가 다시 받는지는 계약에 없어 굳히지 않는다)
  const D = new MemoryVault("D");
  const cd = new SyncClient({ vault: D, api: new SyncApi(url, keyB), keys, deviceName: "D기기" });
  await cd.sync();
  assert.ok(same(await D.read("큰/변조.bin"), v2), "새 기기가 받은 바이트가 다름");
});

// ---- 8. 지운 파일
test("8a 지운 파일: 지우면 상대 목록에 경로가 나오고, 되살리면 지우기 전(마지막 판)과 같은 바이트이며, 되살린 것은 다시 나오지 않는다(작은 글·큰 파일)", async () => {
  const text2 = "# 둘째 판\n마지막 내용";
  await A.writeText("지움/글.md", "# 첫째 판", { mtime: T0 });
  await A.write("지움/큰.bin", bytes(5), { mtime: T0 });
  await ca.sync(); await cb.sync();
  await A.writeText("지움/글.md", text2, { mtime: T0 + 3000 });
  const big2 = edit(bytes(5), 999, 55);
  await A.write("지움/큰.bin", big2, { mtime: T0 + 3000 });
  await ca.sync(); await cb.sync();
  await A.trash("지움/글.md");
  await A.trash("지움/큰.bin");
  await ca.sync(); await cb.sync();
  assert.equal(await B.exists("지움/글.md"), false);
  const listed = (await cb.deletedFiles()).map((f) => f.path);
  assert.ok(listed.includes("지움/글.md") && listed.includes("지움/큰.bin"), "지운 목록: " + listed.join(", "));
  await cb.restoreDeleted("지움/글.md");
  await cb.restoreDeleted("지움/큰.bin");
  assert.equal(await B.readText("지움/글.md"), text2);
  assert.ok(same(await B.read("지움/큰.bin"), big2), "되살린 큰 파일이 지우기 전 판과 다름");
  await cb.sync(); await ca.sync(); await cb.sync();
  assert.equal(await A.readText("지움/글.md"), text2);
  assert.ok(same(await A.read("지움/큰.bin"), big2));
  const left = (await cb.deletedFiles()).map((f) => f.path);
  assert.ok(!left.includes("지움/글.md") && !left.includes("지움/큰.bin"), "되살린 것이 또 나옴: " + left.join(", "));
  assert.ok(!(await ca.deletedFiles()).map((f) => f.path).includes("지움/글.md"));
});

test("8b 한 번도 올라간 적 없는(내용 판이 없던) 파일은 지운 목록에 없다", async () => {
  await A.writeText("지움/임시.md", "곧 지움");
  await A.trash("지움/임시.md");
  await ca.sync(); await cb.sync();
  const listed = (await cb.deletedFiles()).map((f) => f.path);
  assert.ok(!listed.includes("지움/임시.md"), "목록: " + listed.join(", "));
});

// ---- 9. 판 기록 기기 이름
test("9a 판 기록의 판마다 올린 기기 이름(A 가 올린 판은 A, B 가 올린 판은 B), 작은 글·큰 파일", async () => {
  await A.writeText("이름/글.md", "A 가 처음", { mtime: T0 });
  await A.write("이름/큰.bin", bytes(6), { mtime: T0 });
  await ca.sync(); await cb.sync();
  await B.writeText("이름/글.md", "B 가 고침", { mtime: T0 + 5000 });
  await B.write("이름/큰.bin", edit(bytes(6), 10, 10), { mtime: T0 + 5000 });
  await cb.sync();
  for (const p of ["이름/글.md", "이름/큰.bin"]) {
    const h = await ca.history(p);
    assert.deepEqual(h.versions.map((v) => v.device), ["B기기", "A기기"], p);
  }
});

test("9b 메타가 없는 옛 꼴 판은 서버에 등록된 기기 이름으로 나온다", async () => {
  const id = await C.pathId(keys, "이름/옛꼴.md");
  const api = new SyncApi(url, keyB);
  const r = await api.call("PUT", "/api/file", { query: { id, base: 0 }, body: new Uint8Array([1, 2, 3]), headers: { "X-Hmac": "4".repeat(64) } });
  assert.equal(r.json.status, "ok");
  const h = await ca.history("이름/옛꼴.md");
  assert.equal(h.versions.length, 1);
  assert.equal(h.versions[0].device, "B기기");
});

await run();
