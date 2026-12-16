// 종단간 암호화: 볼트 암호 → scrypt → AES-256-GCM 키 + HMAC-SHA256 키.
// 서버에는 암호문·경로 id(HMAC)·내용 표식(HMAC)만 간다. 키·암호는 기기 밖으로 나가지 않는다.
import { scrypt } from "./scrypt.js";

export const KDF = Object.freeze({ name: "scrypt", N: 32768, r: 8, p: 1 });
const CHECK_TEXT = "odyssey-notes-vault-check-v1"; // 옛 이름 — 기존 자료 호환(R0656): 이미 암호화된 볼트가 이 글자로 암호를 확인하므로 바꾸지 않는다
/** 디자이너 동기화 볼트의 확인문(R0739 4c) — Rust `todosync::crypto::DESIGNER_CHECK_TEXT` 와 같은 값. 옛 노트·허브 판은 이 볼트를 '암호 틀림'으로 열지 못하고, 노트의 디자이너 영역(`area`)은 옛 두 볼트를 '다른 앱 자료'로 거절한다 */
export const DESIGNER_CHECK_TEXT = "ergo-designer-vault-check-v1";
/** 알려진 확인문과 그 앱 이름(Rust `KNOWN_CHECK_TEXTS` 와 같은 목록) — 확인문을 **직접 정해 부를 때만** 자기 것이 아닌 알려진 것을 '다른 앱' 으로 가른다(기본 호출은 옛 그대로 '암호 틀림') */
const KNOWN_CHECK_TEXTS = [["ergohub-todo-vault-check-v1", "ErgoHub"], [CHECK_TEXT, "ErgoNote"], [DESIGNER_CHECK_TEXT, "ErgoDesigner"]];
const FORMAT = 1;
const enc = new TextEncoder();
const dec = new TextDecoder();

function subtle() {
  const s = globalThis.crypto && globalThis.crypto.subtle;
  if (!s) throw new Error("이 브라우저 주소에서는 암호화를 쓸 수 없어요. https 주소나 이 PC(localhost)로 열어 주세요.");
  return s;
}

export class WrongPasswordError extends Error {
  constructor(msg = "볼트 암호가 맞지 않아요.") { super(msg); this.name = "WrongPasswordError"; }
}
/** 암호는 맞는데 다른 앱(이름)의 볼트다 — 틀린 서버 주소·옛 볼트에 붙은 것(`WrongPasswordError` 가 아니라서 '암호를 다시' 로 안내하지 않는다) */
export class OtherAppError extends Error {
  constructor(app) { super(`이 서버에는 다른 앱(${app})의 자료가 있어요 — 서버 주소가 맞는지 확인해 주세요.`); this.name = "OtherAppError"; this.app = app; }
}
export class DecryptError extends Error {
  constructor(msg = "암호를 풀지 못했어요(암호가 다르거나 자료가 망가졌어요).") { super(msg); this.name = "DecryptError"; }
}

export function b64encode(bytes) {
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}
export function b64decode(text) {
  const s = atob(text);
  const out = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) out[i] = s.charCodeAt(i);
  return out;
}
function hex(buf) {
  return [...new Uint8Array(buf)].map((b) => b.toString(16).padStart(2, "0")).join("");
}

export function randomBytes(n) {
  const b = new Uint8Array(n);
  globalThis.crypto.getRandomValues(b);
  return b;
}

/** 암호와 소금에서 두 키를 만든다. 키는 꺼낼 수 없는(non-extractable) CryptoKey. */
export async function deriveKeys(password, salt, kdf = KDF, onProgress) {
  if (kdf.name !== "scrypt") throw new Error("모르는 키 도출 방식입니다");
  const raw = await scrypt(enc.encode(String(password).normalize("NFKC")), salt, kdf.N, kdf.r, kdf.p, 64, onProgress);
  try {
    const encKey = await subtle().importKey("raw", raw.slice(0, 32), { name: "AES-GCM" }, false, ["encrypt", "decrypt"]);
    const macKey = await subtle().importKey("raw", raw.slice(32, 64), { name: "HMAC", hash: "SHA-256" }, false, ["sign"]);
    return { encKey, macKey };
  } finally {
    raw.fill(0);
  }
}

/** 암호화: [판 1바이트][IV 12바이트][암호문+태그]. IV 는 매번 새로 뽑는다. aad 로 자리(파일 id)를 묶는다. */
export async function encryptBytes(keys, plain, aad = "") {
  const iv = randomBytes(12);
  const ct = new Uint8Array(await subtle().encrypt({ name: "AES-GCM", iv, additionalData: enc.encode(aad) }, keys.encKey, plain));
  const out = new Uint8Array(1 + 12 + ct.length);
  out[0] = FORMAT;
  out.set(iv, 1);
  out.set(ct, 13);
  return out;
}

export async function decryptBytes(keys, blob, aad = "") {
  const b = blob instanceof Uint8Array ? blob : new Uint8Array(blob);
  if (b.length < 13 + 16 || b[0] !== FORMAT) throw new DecryptError("암호문 모양이 맞지 않아요.");
  try {
    const pt = await subtle().decrypt({ name: "AES-GCM", iv: b.subarray(1, 13), additionalData: enc.encode(aad) }, keys.encKey, b.subarray(13));
    return new Uint8Array(pt);
  } catch {
    throw new DecryptError();
  }
}

async function hmacHex(keys, label, bytes) {
  const l = enc.encode(label + "\0");
  const msg = new Uint8Array(l.length + bytes.length);
  msg.set(l);
  msg.set(bytes, l.length);
  return hex(await subtle().sign("HMAC", keys.macKey, msg));
}

/** 경로 → 서버용 파일 id(64자리 16진). 같은 경로는 어느 기기에서나 같은 id. */
// NFC 로 맞춰 잰다: 맥(NFD)·윈도(NFC)가 같은 한글 이름에 같은 id(검토 A4). NFC 이름은 옛 id 그대로
export function pathId(keys, path) { return hmacHex(keys, "path", enc.encode(String(path).normalize("NFC"))); }
/** 내용 → 내용 표식(키 넣은 HMAC). 서버는 같은지 다른지만 안다. */
export function contentMac(keys, bytes) { return hmacHex(keys, "data", bytes); }

export async function encryptMeta(keys, id, meta) {
  return b64encode(await encryptBytes(keys, enc.encode(JSON.stringify(meta)), id + "|meta"));
}
export async function decryptMeta(keys, id, text) {
  return JSON.parse(dec.decode(await decryptBytes(keys, b64decode(text), id + "|meta")));
}
export const encryptFile = (keys, id, bytes) => encryptBytes(keys, bytes, id + "|data");
export const decryptFile = (keys, id, blob) => decryptBytes(keys, blob, id + "|data");

/** 새 볼트 머리: 소금·검증 블록·kdf. 서버에 올려도 되는 값만 들어 있다. */
export async function createVaultHeader(password, kdf = KDF, onProgress, checkText = CHECK_TEXT) {
  const salt = randomBytes(16);
  const keys = await deriveKeys(password, salt, kdf, onProgress);
  const check = await encryptBytes(keys, enc.encode(checkText), "vault-check");
  return { header: { salt: b64encode(salt), check: b64encode(check), kdf: { ...kdf } }, keys };
}

/** 암호를 넣어 볼트를 연다. 틀리면 WrongPasswordError — 아무것도 덮어쓰지 않는다. */
export async function openVaultHeader(password, header, onProgress, checkText = CHECK_TEXT) {
  const keys = await deriveKeys(password, b64decode(header.salt), header.kdf || KDF, onProgress);
  try {
    const pt = dec.decode(await decryptBytes(keys, b64decode(header.check), "vault-check"));
    if (pt !== checkText) throw otherOrWrong(pt, checkText);
  } catch (e) {
    throw e instanceof OtherAppError ? e : new WrongPasswordError();
  }
  return keys;
}

/** 풀린 확인문이 자기 것이 아닐 때: 직접 정해 부른 경우(`checkText !== CHECK_TEXT`)에 한해 알려진 다른 앱의 것이면 `OtherAppError`, 아니면 `WrongPasswordError` */
function otherOrWrong(pt, checkText) {
  const known = checkText !== CHECK_TEXT && KNOWN_CHECK_TEXTS.find(([t]) => t === pt);
  return known ? new OtherAppError(known[1]) : new WrongPasswordError();
}

/** 이 키가 볼트 머리와 맞는지(동기화 전에 확인 — 틀린 키로 올려 서버를 더럽히지 않게) */
export async function verifyKeys(keys, header, checkText = CHECK_TEXT) {
  // 다시 열기(openVaultHeader)에 쓰일 소금·kdf 가 손상됐으면 여기서 거절 — 틀린 암호와 구별해 일반 오류로
  const k = header.kdf || KDF;
  let salt = null;
  try { salt = b64decode(header.salt); } catch { /* 아래에서 거절 */ }
  if (!salt?.length || k.name !== "scrypt" || ![k.N, k.r, k.p].every((v) => Number.isInteger(v) && v > 0)) throw new Error("볼트 머리가 손상되었습니다");
  try {
    const pt = dec.decode(await decryptBytes(keys, b64decode(header.check), "vault-check"));
    if (pt !== checkText) throw otherOrWrong(pt, checkText);
  } catch (e) {
    throw e instanceof OtherAppError ? e : new WrongPasswordError();
  }
}

// ---------- 큰 파일(SYNC_MAX_FILE 넘는 것, 큰 파일을 아는 통로만) 조각 형식 — 사용자 2026-10-25 "모두 동기화" ----------
// 암호문 = [판 2] 다음 조각마다 [IV 12][암호문 + 태그 16]. 조각 = 평문 BIG_CHUNK(마지막만 짧음), 조각마다 따로 암호화해 메모리는 조각 몇 개분만 쓴다.
// AAD = 파일 id·조각 번호·마지막 여부 → 조각 순서 바꾸기·잘라내기·덧붙이기는 풀리지 않는다.
// 내용 표식 = HMAC("bigdata", 조각별 SHA-256 을 이어 붙인 것) — WebCrypto 에 증분 HMAC 이 없어서. 작은 파일 표식("data")과 값이 겹치지 않는다.
export const BIG_CHUNK = 8 * 1024 * 1024;
const BIG_FORMAT = 2;
const OVER = 12 + 16;
const bigAad = (id, i, last) => enc.encode(`${id}|data|big|${i}|${last ? 1 : 0}`);
const bigCount = (size) => Math.ceil(size / BIG_CHUNK);
/** 평문 크기 → 조각 형식 암호문 크기 */
export const bigCipherSize = (size) => 1 + size + bigCount(size) * OVER;
/** 암호문 크기 → 평문 크기(조각 형식 크기가 아니면 -1) */
export function bigPlainSize(csize) {
  const n = Math.ceil((csize - 1) / (BIG_CHUNK + OVER));
  const s = csize - 1 - n * OVER;
  return n > 0 && s > (n - 1) * BIG_CHUNK && s <= n * BIG_CHUNK ? s : -1;
}

export class BigMac {
  constructor(keys) { this.keys = keys; this.parts = []; }
  async add(plain) { this.parts.push(new Uint8Array(await subtle().digest("SHA-256", plain))); }
  done() {
    const all = new Uint8Array(this.parts.length * 32);
    this.parts.forEach((p, i) => all.set(p, i * 32));
    return hmacHex(this.keys, "bigdata", all);
  }
}

/** 큰 파일 내용 표식: readPlain(start, end) 로 조각씩 읽는다 */
export async function bigContentMac(keys, size, readPlain, onChunk) {
  const mac = new BigMac(keys);
  for (let at = 0; at < size; at += BIG_CHUNK) {
    await mac.add(await readPlain(at, Math.min(size, at + BIG_CHUNK)));
    onChunk?.(Math.min(size, at + BIG_CHUNK));
  }
  return mac.done();
}

/** 조각 형식 암호문을 조각씩 내놓는다. 다 읽은 뒤 표식이 expectMac 과 다르면(읽는 사이 파일이 바뀜) 마지막 조각 전에 멈춘다 */
export async function* encryptBig(keys, id, size, readPlain, expectMac, onChunk) {
  yield Uint8Array.of(BIG_FORMAT);
  const n = bigCount(size), mac = new BigMac(keys);
  for (let i = 0; i < n; i++) {
    const end = Math.min(size, (i + 1) * BIG_CHUNK);
    const plain = await readPlain(i * BIG_CHUNK, end);
    if (plain.length !== end - i * BIG_CHUNK) throw new Error("올리는 사이 파일이 바뀌었어요 — 다음 동기화 때 다시 올려요.");
    await mac.add(plain);
    if (i === n - 1 && (await mac.done()) !== expectMac) throw new Error("올리는 사이 파일이 바뀌었어요 — 다음 동기화 때 다시 올려요.");
    const iv = randomBytes(12);
    const ct = new Uint8Array(await subtle().encrypt({ name: "AES-GCM", iv, additionalData: bigAad(id, i, i === n - 1) }, keys.encKey, plain));
    const out = new Uint8Array(12 + ct.length);
    out.set(iv);
    out.set(ct, 12);
    onChunk?.(end);
    yield out;
  }
}

/** 조각 형식 암호문(csize 바이트, readCipher(start, end) 로 읽음)을 평문 조각으로. 끝에서 표식이 expectMac 과 다르면 DecryptError */
export async function* decryptBig(keys, id, csize, readCipher, expectMac, onChunk) {
  const size = bigPlainSize(csize);
  if (size <= 0 || !expectMac) throw new DecryptError("암호문 모양이 맞지 않아요.");
  const head = await readCipher(0, 1);
  if (head[0] !== BIG_FORMAT) throw new DecryptError("암호문 모양이 맞지 않아요.");
  const n = bigCount(size), mac = new BigMac(keys);
  for (let i = 0; i < n; i++) {
    const at = 1 + i * (BIG_CHUNK + OVER);
    const len = Math.min(BIG_CHUNK, size - i * BIG_CHUNK) + OVER;
    const b = await readCipher(at, at + len);
    if (b.length !== len) throw new DecryptError("암호문이 잘렸어요.");
    let plain;
    try { plain = new Uint8Array(await subtle().decrypt({ name: "AES-GCM", iv: b.subarray(0, 12), additionalData: bigAad(id, i, i === n - 1) }, keys.encKey, b.subarray(12))); }
    catch { throw new DecryptError(); }
    await mac.add(plain);
    if (i === n - 1 && (await mac.done()) !== expectMac) throw new DecryptError("내용 표식이 맞지 않아요.");
    onChunk?.(i * BIG_CHUNK + plain.length);
    yield plain;
  }
}
