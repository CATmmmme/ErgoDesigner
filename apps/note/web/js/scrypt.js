// scrypt (RFC 7914)·SHA-256·HMAC·PBKDF2-HMAC-SHA256 — 계산은 Rust 크레이트(core/, WASM)가 한다. R0625 3단계.
// 옛 JS 직접 구현은 tests/js/legacy/scrypt.js 에 두고 같은 입력에 같은 결과인지 견준다(tests/js/core_parity.test.mjs).
// 빈 암호도 다룬다(WebCrypto 는 빈 키를 거절하는 곳이 있어 이 길을 쓴다). 내보내는 이름·인자는 옛 판 그대로다.
import { core, coreLoadError } from "./core.js";

const bytes = (v) => (v instanceof Uint8Array ? v : new Uint8Array(v));

export const sha256 = (data) => core.sha256(bytes(data));
export const hmacSha256 = (key, data) => core.hmac_sha256(key, data);
/** 반복 횟수·길이는 옛 판처럼 다룬다(반복 ≤1 은 1회, 길이 소수는 버림). 32비트로 접히거나 범위 밖(음수·너무 큼)이면 RangeError */
export function pbkdf2Sha256(password, salt, iterations, dkLen) {
  try { return core.pbkdf2_sha256(password, salt, iterations, dkLen); }
  catch (e) { throw coreLoadError() ? e : new RangeError(e.message); }
}

const tick = () => new Promise((res) => setTimeout(res, 0));

/**
 * scrypt(password, salt, N, r, p, dkLen) → Uint8Array
 * WASM 은 한 번에 끝까지 계산한다(기본 인자 N=32768·r=8 은 0.1초 안팎) — 계산 전에 화면에 한 번 양보하고, 끝나면 onProgress(1) 을 부른다.
 */
export async function scrypt(password, salt, N, r, p, dkLen, onProgress) {
  if (onProgress) await tick(); // 진행 줄이 먼저 그려지게
  const out = core.scrypt(password, salt, N, r, p, dkLen);
  if (onProgress) onProgress(1);
  return out;
}

export function toHex(bytes) {
  let s = "";
  for (const b of bytes) s += b.toString(16).padStart(2, "0");
  return s;
}
