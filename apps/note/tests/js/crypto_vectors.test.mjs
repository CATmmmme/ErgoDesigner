// 암호 호환 시험(R0625 3단계): core/tests/vectors/crypto.json 은 3단계 때 옛 JS 판(보관본은 슬롭 정리 6 으로 지움)이 고정 난수로 만든 정답표다.
// 이 시험은 새 판(web/js/vaultcrypto.js — 키 도출만 Rust/WASM)이 같은 난수에서 같은 표를 만들고 표의 암호문·표식을 그대로 푸는지 본다.
// Rust 판(core/tests/crypto_vectors.rs)도 같은 표를 풀고 같은 암호문을 만든다. 형식이 바뀌어 표를 새로 쓸 때만: node tests/js/crypto_vectors.test.mjs --write
import assert from "node:assert/strict";
import fs from "node:fs";
import { test, run, web } from "./harness.mjs";

const VECTORS = new URL("../../core/tests/vectors/crypto.json", import.meta.url);
const NEW = await import(web("vaultcrypto.js"));
const NEW_S = await import(web("scrypt.js"));
const enc = new TextEncoder();
const hex = (b) => Buffer.from(b).toString("hex");

// 난수 고정: 두 판이 같은 순서로 바이트를 받는다
const realCrypto = globalThis.crypto;
function fixRandom(seed) {
  let s = seed >>> 0;
  const getRandomValues = (b) => { for (let i = 0; i < b.length; i++) { s = (Math.imul(s, 1664525) + 1013904223) >>> 0; b[i] = s >>> 24; } return b; };
  Object.defineProperty(globalThis, "crypto", { value: { subtle: realCrypto.subtle, getRandomValues }, configurable: true });
}
const unfixRandom = () => Object.defineProperty(globalThis, "crypto", { value: realCrypto, configurable: true });

const FAST = [{ name: "scrypt", N: 16, r: 1, p: 1 }, { name: "scrypt", N: 64, r: 2, p: 1 }, { name: "scrypt", N: 1024, r: 8, p: 2 }];
const CASES = [
  { password: "올바른 암호 1234", kdf: FAST[0] },
  { password: "", kdf: FAST[1] },
  { password: "Ｐａｓｓ１２３ ㎏ ①", kdf: FAST[0] }, // NFKC 로 바뀌는 글자
  { password: "한글 NFD 한", kdf: FAST[2] },
  { password: "p".repeat(100), kdf: FAST[1] },
  { password: "기본 인자 암호", kdf: { name: "scrypt", N: 32768, r: 8, p: 1 } },
];
const PATHS = ["", "a.md", "폴더/노트.md", "한글.md", "한글.md", "a/".repeat(60) + "z", "😀 emoji.md", "Ａ.md"];
const PLAINS = [0, 1, 15, 16, 17, 100, 1000].map((n) => Uint8Array.from({ length: n }, (_, i) => (i * 31 + 7) & 255));
const META = [{ path: "폴더/노트.md", mtime: 5, device: "서버컴" }, { path: "a.md", mtime: 1700000000000.5, device: "" }];

async function makeVectors() {
  const cases = [];
  let seed = 100;
  for (const c of CASES) {
    seed++;
    fixRandom(seed);
    const { header, keys } = await NEW.createVaultHeader(c.password, c.kdf);
    const raw = await NEW_S.scrypt(enc.encode(c.password.normalize("NFKC")), NEW.b64decode(header.salt), c.kdf.N, c.kdf.r, c.kdf.p, 64);
    const out = { password: c.password, kdf: c.kdf, derived_hex: hex(raw), header, paths: [], macs: [], files: [], metas: [] };
    for (const path of PATHS) out.paths.push({ path, id: await NEW.pathId(keys, path) });
    for (const plain of PLAINS) out.macs.push({ data_hex: hex(plain), mac: await NEW.contentMac(keys, plain) });
    let n = 0;
    for (const plain of PLAINS) {
      fixRandom(seed * 1000 + ++n);
      const id = out.paths[n % out.paths.length].id;
      const blob = await NEW.encryptFile(keys, id, plain);
      out.files.push({ id, plain_hex: hex(plain), iv_hex: hex(blob.subarray(1, 13)), blob_hex: hex(blob) });
    }
    for (const meta of META) {
      fixRandom(seed * 1000 + ++n);
      const id = out.paths[n % out.paths.length].id;
      const text = await NEW.encryptMeta(keys, id, meta);
      out.metas.push({ id, json: JSON.stringify(meta), iv_hex: hex(NEW.b64decode(text).subarray(1, 13)), text });
    }
    cases.push(out);
  }
  // 큰 파일(조각 형식): 평문 8 MiB + 17 바이트 = 조각 둘. 평문은 plain[i] = (i·31+7) & 255
  fixRandom(777);
  const { header, keys } = await NEW.createVaultHeader("큰 파일 암호", FAST[0]);
  const size = NEW.BIG_CHUNK + 17;
  const plain = Uint8Array.from({ length: size }, (_, i) => (i * 31 + 7) & 255);
  const id = await NEW.pathId(keys, "큰/파일.pdf");
  const read = async (a, b) => plain.subarray(a, b);
  const mac = await NEW.bigContentMac(keys, size, read);
  fixRandom(778);
  const pieces = [];
  for await (const p of NEW.encryptBig(keys, id, size, read, mac)) pieces.push(p);
  const cipher = Buffer.concat(pieces);
  const crypto = await import("node:crypto");
  const big = { password: "큰 파일 암호", kdf: FAST[0], header, id, size, mac, cipher_size: cipher.length, cipher_sha256: crypto.createHash("sha256").update(cipher).digest("hex"), ivs_hex: [hex(pieces[1].subarray(0, 12)), hex(pieces[2].subarray(0, 12))] };
  unfixRandom();
  return { 설명: "3단계 때 옛 JS 판(보관본은 지움)이 고정 난수로 만든 정답표 — 형식이 바뀔 때만 node tests/js/crypto_vectors.test.mjs --write", version: 1, cases, big };
}

if (process.argv.includes("--write")) {
  fs.writeFileSync(VECTORS, JSON.stringify(await makeVectors(), null, 1) + "\n");
  console.log("정답표를 썼어요:", VECTORS.pathname);
  process.exit(0);
}

test("정답표(core/tests/vectors/crypto.json)가 새 판이 같은 난수로 만드는 것과 같다", async () => {
  const saved = JSON.parse(fs.readFileSync(VECTORS, "utf8"));
  assert.deepEqual(await makeVectors(), saved);
});

test("새 판(키 도출 Rust/WASM + WebCrypto)이 정답표의 머리·경로 id·표식·암호문·메타를 그대로 열고 낸다", async () => {
  const saved = JSON.parse(fs.readFileSync(VECTORS, "utf8"));
  let seed = 100;
  for (const c of saved.cases) {
    seed++;
    const keys = await NEW.openVaultHeader(c.password, c.header);
    for (const { path, id } of c.paths) assert.equal(await NEW.pathId(keys, path), id, path);
    for (const m of c.macs) assert.equal(await NEW.contentMac(keys, Uint8Array.from(Buffer.from(m.data_hex, "hex"))), m.mac);
    for (const f of c.files) {
      const plain = Uint8Array.from(Buffer.from(f.plain_hex, "hex")), blob = Uint8Array.from(Buffer.from(f.blob_hex, "hex"));
      assert.deepEqual(await NEW.decryptFile(keys, f.id, blob), plain, "정답표의 암호문을 푼다");
    }
    for (const m of c.metas) assert.deepEqual(await NEW.decryptMeta(keys, m.id, m.text), JSON.parse(m.json));
    // 같은 난수로 만든 새 암호문은 정답표와 바이트까지 같다
    let n = 0;
    for (const plain of PLAINS) {
      fixRandom(seed * 1000 + ++n);
      assert.equal(hex(await NEW.encryptFile(keys, c.paths[n % c.paths.length].id, plain)), c.files[n - 1].blob_hex);
    }
    unfixRandom();
    await assert.rejects(NEW.openVaultHeader(c.password + "x", c.header), NEW.WrongPasswordError);
  }
});

test("큰 파일 조각 형식: 옛 판이 만든 암호문을 새 판이 풀고 표식이 같다", async () => {
  const v = JSON.parse(fs.readFileSync(VECTORS, "utf8")).big;
  const keys = await NEW.openVaultHeader(v.password, v.header);
  const plain = Uint8Array.from({ length: v.size }, (_, i) => (i * 31 + 7) & 255);
  fixRandom(778);
  const pieces = [];
  for await (const p of NEW.encryptBig(keys, v.id, v.size, async (a, b) => plain.subarray(a, b), v.mac)) pieces.push(p);
  unfixRandom();
  const cipher = Buffer.concat(pieces);
  assert.equal(cipher.length, v.cipher_size);
  assert.equal((await import("node:crypto")).createHash("sha256").update(cipher).digest("hex"), v.cipher_sha256);
  const got = [];
  for await (const p of NEW.decryptBig(keys, v.id, cipher.length, async (a, b) => cipher.subarray(a, b), v.mac)) got.push(p);
  assert.ok(Buffer.concat(got).equals(Buffer.from(plain)));
});

await run();
