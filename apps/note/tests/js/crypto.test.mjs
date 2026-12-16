import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const S = await import(web("scrypt.js"));
const C = await import(web("vaultcrypto.js"));
const e = new TextEncoder();

// RFC 7914 12절 시험 벡터
test("scrypt RFC 7914 벡터 1 (빈 암호, N=16)", async () => {
  assert.equal(S.toHex(await S.scrypt(e.encode(""), e.encode(""), 16, 1, 1, 64)),
    "77d6576238657b203b19ca42c18a0497f16b4844e3074ae8dfdffa3fede21442fcd0069ded0948f8326a753a0fc81f17e8d3e0fb2e0d3628cf35e20c38d18906");
});
test("scrypt RFC 7914 벡터 2 (password/NaCl, N=1024 r=8 p=16)", async () => {
  assert.equal(S.toHex(await S.scrypt(e.encode("password"), e.encode("NaCl"), 1024, 8, 16, 64)),
    "fdbabe1c9d3472007856e7190d01e9fe7c6ad7cbc8237830e77376634b3731622eaf30d92e22a3886ff109279d9830dac727afb94a83ee6d8360cbdfa2cc0640");
});
test("scrypt RFC 7914 벡터 3 (pleaseletmein, N=16384)", async () => {
  assert.equal(S.toHex(await S.scrypt(e.encode("pleaseletmein"), e.encode("SodiumChloride"), 16384, 8, 1, 64)),
    "7023bdcb3afd7348461c06cd81fd38ebfda8fbba904f8e3ea9b543f6545da1f2d5432955613f0fcf62d49705242a9af9e61e85dc0d651e40dfcf017b45575887");
});
test("scrypt 잘못된 매개변수 거절(RFC 7914 §6: p·r·dkLen 양의 정수, N 정수 2의 거듭제곱)", async () => {
  const one = Uint8Array.of(1);
  for (const [N, r, p, dk] of [[16, 1, 0, 16], [16, 0, 1, 16], [16, 1, -1, 16], [16, 1, 1.5, 16], [16, 1, 1, 0], [2.5, 1, 1, 16], [16, 1, 1, NaN]]) {
    await assert.rejects(S.scrypt(one, one, N, r, p, dk), undefined, `${N},${r},${p},${dk}`);
  }
});

test("PBKDF2-HMAC-SHA256 RFC 7914 11절 벡터", () => {
  assert.equal(S.toHex(S.pbkdf2Sha256(e.encode("passwd"), e.encode("salt"), 1, 64)),
    "55ac046e56e3089fec1691c22544b605f94185216dde0465e68b9d57c20dacbc49ca9cccf179b645991664b39d77ef317c71b845b1e30bd509112041d3a19783");
});
test("SHA-256 abc", () => {
  assert.equal(S.toHex(S.sha256(e.encode("abc"))), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
});

let header, keys;
test("볼트 머리 만들기·맞는 암호로 열기·암호화 왕복", async () => {
  ({ header, keys } = await C.createVaultHeader("올바른 암호 1234"));
  assert.equal(header.kdf.N, 32768);
  assert.equal(C.b64decode(header.salt).length, 16);
  const k2 = await C.openVaultHeader("올바른 암호 1234", header);
  const id = await C.pathId(k2, "폴더/노트.md");
  assert.match(id, /^[0-9a-f]{64}$/);
  assert.equal(id, await C.pathId(keys, "폴더/노트.md"), "같은 암호면 경로 id 가 같다");
  const plain = e.encode("비밀 내용 PLAINTEXT");
  const blob = await C.encryptFile(keys, id, plain);
  assert.ok(!Buffer.from(blob).includes(Buffer.from("PLAINTEXT")));
  assert.deepEqual(await C.decryptFile(k2, id, blob), plain);
  const meta = await C.encryptMeta(keys, id, { path: "폴더/노트.md", mtime: 5 });
  assert.deepEqual(await C.decryptMeta(k2, id, meta), { path: "폴더/노트.md", mtime: 5 });
});

test("틀린 암호는 WrongPasswordError", async () => {
  await assert.rejects(() => C.openVaultHeader("틀린 암호", header), C.WrongPasswordError);
});

test("다른 키·다른 자리(aad)·한 바이트 변조는 복호화 실패", async () => {
  const { keys: other } = await C.createVaultHeader("다른 볼트");
  const blob = await C.encryptFile(keys, "a".repeat(64), e.encode("x"));
  await assert.rejects(() => C.decryptFile(other, "a".repeat(64), blob), C.DecryptError);
  await assert.rejects(() => C.decryptFile(keys, "b".repeat(64), blob), C.DecryptError);
  const bad = blob.slice(); bad[bad.length - 1] ^= 1;
  await assert.rejects(() => C.decryptFile(keys, "a".repeat(64), bad), C.DecryptError);
});

test("IV 재사용 없음(같은 글 2000번 암호화 → IV 2000개 모두 다름, 암호문도 다름)", async () => {
  const ivs = new Set(), cts = new Set();
  for (let i = 0; i < 2000; i++) {
    const b = await C.encryptBytes(keys, e.encode("같은 글"), "x");
    ivs.add(Buffer.from(b.subarray(1, 13)).toString("hex"));
    cts.add(Buffer.from(b).toString("hex"));
  }
  assert.equal(ivs.size, 2000);
  assert.equal(cts.size, 2000);
});

test("내용 표식은 키가 있어야 같다(서버가 SHA-256 으로 맞춰 볼 수 없음)", async () => {
  const { keys: other } = await C.createVaultHeader("다른 볼트");
  const a = await C.contentMac(keys, e.encode("같은 글"));
  const b = await C.contentMac(other, e.encode("같은 글"));
  assert.notEqual(a, b);
  assert.notEqual(a, S.toHex(S.sha256(e.encode("같은 글"))));
});

// ---------- 큰 파일 조각 형식(사용자 2026-10-25 "모두 동기화") ----------
const bigKeys = await C.deriveKeys("큰 파일 암호", e.encode("소금-큰파일-1234"), { name: "scrypt", N: 16, r: 1, p: 1 });
const BIGID = "ab".repeat(32);
const bigPlain = new Uint8Array(2 * C.BIG_CHUNK + 12345); // 조각 셋(마지막은 짧음)
for (let i = 0; i < bigPlain.length; i += 4096) bigPlain[i] = (i / 4096) & 255;
const readP = (a, b) => Promise.resolve(bigPlain.subarray(a, b));
async function collect(gen) {
  const parts = [];
  for await (const c of gen) parts.push(c);
  const out = new Uint8Array(parts.reduce((n, c) => n + c.length, 0));
  let at = 0;
  for (const c of parts) { out.set(c, at); at += c.length; }
  return out;
}
const bigMacValue = await C.bigContentMac(bigKeys, bigPlain.length, readP);
const bigBlob = await collect(C.encryptBig(bigKeys, BIGID, bigPlain.length, readP, bigMacValue));
const openBig = (blob, mac = bigMacValue, id = BIGID) => collect(C.decryptBig(bigKeys, id, blob.length, (a, b) => Promise.resolve(blob.subarray(a, b)), mac));

test("큰 파일: 조각 형식 크기·왕복(판 2, 조각마다 IV+태그 28바이트)", async () => {
  assert.equal(bigBlob.length, C.bigCipherSize(bigPlain.length));
  assert.equal(bigBlob.length, 1 + bigPlain.length + 3 * 28);
  assert.equal(bigBlob[0], 2);
  assert.equal(C.bigPlainSize(bigBlob.length), bigPlain.length);
  assert.equal(C.bigPlainSize(1 + C.BIG_CHUNK + 28 + 10), -1, "조각 형식 크기가 아니면 -1(둘째 조각이 태그보다 짧음)");
  assert.equal(C.bigPlainSize(1 + 28), -1);
  assert.deepEqual(await openBig(bigBlob), bigPlain);
});

test("큰 파일: 조각 순서 바꾸기·잘라내기·덧붙이기·바이트 바꾸기·다른 자리 id·표식 다름은 모두 거부", async () => {
  const L = C.BIG_CHUNK + 28;
  const swapped = bigBlob.slice();
  swapped.set(bigBlob.subarray(1, 1 + L), 1 + L);
  swapped.set(bigBlob.subarray(1 + L, 1 + 2 * L), 1);
  await assert.rejects(() => openBig(swapped), C.DecryptError, "순서 바꿈");
  await assert.rejects(() => openBig(bigBlob.slice(0, 1 + 2 * L)), C.DecryptError, "조각 경계에서 잘라냄(마지막 표시가 없음)");
  await assert.rejects(() => openBig(bigBlob.slice(0, bigBlob.length - 100)), C.DecryptError, "중간에서 잘라냄");
  const extra = new Uint8Array(bigBlob.length + L);
  extra.set(bigBlob);
  extra.set(bigBlob.subarray(1, 1 + L), bigBlob.length);
  await assert.rejects(() => openBig(extra), C.DecryptError, "덧붙임");
  const flipped = bigBlob.slice();
  flipped[1 + L + 500] ^= 1;
  await assert.rejects(() => openBig(flipped), C.DecryptError, "바이트 바꿈");
  await assert.rejects(() => openBig(bigBlob, bigMacValue, "cd".repeat(32)), C.DecryptError, "다른 파일 자리");
  await assert.rejects(() => openBig(bigBlob, "00".repeat(32)), C.DecryptError, "표식 다름");
  await assert.rejects(() => openBig(bigBlob, null), C.DecryptError, "표식 없음");
});

test("큰 파일: 표식 다름이면 마지막 조각을 내놓지 않는다(받는 쪽이 파일을 바꾸지 못함)", async () => {
  const got = [];
  await assert.rejects(async () => {
    for await (const c of C.decryptBig(bigKeys, BIGID, bigBlob.length, (a, b) => Promise.resolve(bigBlob.subarray(a, b)), "00".repeat(32))) got.push(c);
  }, C.DecryptError);
  assert.equal(got.length, 2);
});

test("큰 파일: 올리는 사이 내용이 바뀌면 마지막 조각 전에 멈춘다", async () => {
  const changed = bigPlain.slice();
  changed[C.BIG_CHUNK + 7] ^= 1;
  const got = [];
  await assert.rejects(async () => {
    for await (const c of C.encryptBig(bigKeys, BIGID, changed.length, (a, b) => Promise.resolve(changed.subarray(a, b)), bigMacValue)) got.push(c);
  }, /바뀌었어요/);
  assert.equal(got.length, 3, "머리 + 앞 두 조각만");
});

test("큰 파일: 작은 파일 형식은 그대로(판 1·같은 표식), 큰 표식과는 값이 다르다", async () => {
  const small = e.encode("작은 파일 그대로");
  const blob = await C.encryptFile(bigKeys, BIGID, small);
  assert.equal(blob[0], 1);
  assert.equal(blob.length, small.length + 29);
  assert.deepEqual(await C.decryptFile(bigKeys, BIGID, blob), small);
  const sm = await C.contentMac(bigKeys, small);
  const bm = await C.bigContentMac(bigKeys, small.length, (a, b) => Promise.resolve(small.subarray(a, b)));
  assert.match(sm, /^[0-9a-f]{64}$/);
  assert.match(bm, /^[0-9a-f]{64}$/);
  assert.notEqual(sm, bm);
  await assert.rejects(() => C.decryptFile(bigKeys, BIGID, bigBlob), C.DecryptError, "조각 형식을 작은 형식으로 풀지 않음");
});

await run();
