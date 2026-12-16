// 옛 JS 구현 보관본(R0625 3단계 시작 때 web/js/scrypt.js 그대로) — Rust 판과 같은 입력에 같은 출력인지 견주는 데만 쓴다(tests/js/core_parity.test.mjs). 웹 판은 싣지 않는다. 3단계가 끝나 차이 시험을 접을 때 지운다.
// scrypt (RFC 7914) 직접 구현 — SHA-256·HMAC·PBKDF2-HMAC-SHA256 도 같이.
// 빈 암호도 다룰 수 있게 WebCrypto 를 쓰지 않는다(WebCrypto 는 빈 키를 거절하는 곳이 있다).

const K = new Uint32Array([
  0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
  0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
  0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
  0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
  0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
  0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
  0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
  0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
]);

export function sha256(data) {
  const msg = data instanceof Uint8Array ? data : new Uint8Array(data);
  const len = msg.length;
  const total = ((len + 9 + 63) >> 6) << 6;
  const buf = new Uint8Array(total);
  buf.set(msg);
  buf[len] = 0x80;
  const bits = len * 8;
  const dv = new DataView(buf.buffer);
  dv.setUint32(total - 8, Math.floor(bits / 0x100000000));
  dv.setUint32(total - 4, bits >>> 0);
  const H = new Uint32Array([0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19]);
  const W = new Uint32Array(64);
  for (let off = 0; off < total; off += 64) {
    for (let i = 0; i < 16; i++) W[i] = dv.getUint32(off + i * 4);
    for (let i = 16; i < 64; i++) {
      const a = W[i - 15], b = W[i - 2];
      const s0 = ((a >>> 7) | (a << 25)) ^ ((a >>> 18) | (a << 14)) ^ (a >>> 3);
      const s1 = ((b >>> 17) | (b << 15)) ^ ((b >>> 19) | (b << 13)) ^ (b >>> 10);
      W[i] = (W[i - 16] + s0 + W[i - 7] + s1) | 0;
    }
    let a = H[0], b = H[1], c = H[2], d = H[3], e = H[4], f = H[5], g = H[6], h = H[7];
    for (let i = 0; i < 64; i++) {
      const S1 = ((e >>> 6) | (e << 26)) ^ ((e >>> 11) | (e << 21)) ^ ((e >>> 25) | (e << 7));
      const ch = (e & f) ^ (~e & g);
      const t1 = (h + S1 + ch + K[i] + W[i]) | 0;
      const S0 = ((a >>> 2) | (a << 30)) ^ ((a >>> 13) | (a << 19)) ^ ((a >>> 22) | (a << 10));
      const mj = (a & b) ^ (a & c) ^ (b & c);
      const t2 = (S0 + mj) | 0;
      h = g; g = f; f = e; e = (d + t1) | 0; d = c; c = b; b = a; a = (t1 + t2) | 0;
    }
    H[0] += a; H[1] += b; H[2] += c; H[3] += d; H[4] += e; H[5] += f; H[6] += g; H[7] += h;
  }
  const out = new Uint8Array(32);
  const odv = new DataView(out.buffer);
  for (let i = 0; i < 8; i++) odv.setUint32(i * 4, H[i]);
  return out;
}

export function hmacSha256(key, data) {
  let k = key.length > 64 ? sha256(key) : key;
  const ipad = new Uint8Array(64 + data.length);
  const opad = new Uint8Array(64 + 32);
  for (let i = 0; i < 64; i++) {
    const kb = i < k.length ? k[i] : 0;
    ipad[i] = kb ^ 0x36;
    opad[i] = kb ^ 0x5c;
  }
  ipad.set(data, 64);
  opad.set(sha256(ipad), 64);
  return sha256(opad);
}

export function pbkdf2Sha256(password, salt, iterations, dkLen) {
  const out = new Uint8Array(dkLen);
  const block = new Uint8Array(salt.length + 4);
  block.set(salt);
  for (let i = 1, pos = 0; pos < dkLen; i++) {
    block[salt.length] = (i >>> 24) & 0xff;
    block[salt.length + 1] = (i >>> 16) & 0xff;
    block[salt.length + 2] = (i >>> 8) & 0xff;
    block[salt.length + 3] = i & 0xff;
    let u = hmacSha256(password, block);
    const t = u.slice();
    for (let j = 1; j < iterations; j++) {
      u = hmacSha256(password, u);
      for (let k = 0; k < 32; k++) t[k] ^= u[k];
    }
    const n = Math.min(32, dkLen - pos);
    out.set(t.subarray(0, n), pos);
    pos += n;
  }
  return out;
}

function salsa208(B, x) {
  for (let i = 0; i < 16; i++) x[i] = B[i];
  for (let i = 0; i < 8; i += 2) {
    let u;
    u = x[0] + x[12]; x[4] ^= (u << 7) | (u >>> 25);
    u = x[4] + x[0]; x[8] ^= (u << 9) | (u >>> 23);
    u = x[8] + x[4]; x[12] ^= (u << 13) | (u >>> 19);
    u = x[12] + x[8]; x[0] ^= (u << 18) | (u >>> 14);
    u = x[5] + x[1]; x[9] ^= (u << 7) | (u >>> 25);
    u = x[9] + x[5]; x[13] ^= (u << 9) | (u >>> 23);
    u = x[13] + x[9]; x[1] ^= (u << 13) | (u >>> 19);
    u = x[1] + x[13]; x[5] ^= (u << 18) | (u >>> 14);
    u = x[10] + x[6]; x[14] ^= (u << 7) | (u >>> 25);
    u = x[14] + x[10]; x[2] ^= (u << 9) | (u >>> 23);
    u = x[2] + x[14]; x[6] ^= (u << 13) | (u >>> 19);
    u = x[6] + x[2]; x[10] ^= (u << 18) | (u >>> 14);
    u = x[15] + x[11]; x[3] ^= (u << 7) | (u >>> 25);
    u = x[3] + x[15]; x[7] ^= (u << 9) | (u >>> 23);
    u = x[7] + x[3]; x[11] ^= (u << 13) | (u >>> 19);
    u = x[11] + x[7]; x[15] ^= (u << 18) | (u >>> 14);
    u = x[0] + x[3]; x[1] ^= (u << 7) | (u >>> 25);
    u = x[1] + x[0]; x[2] ^= (u << 9) | (u >>> 23);
    u = x[2] + x[1]; x[3] ^= (u << 13) | (u >>> 19);
    u = x[3] + x[2]; x[0] ^= (u << 18) | (u >>> 14);
    u = x[5] + x[4]; x[6] ^= (u << 7) | (u >>> 25);
    u = x[6] + x[5]; x[7] ^= (u << 9) | (u >>> 23);
    u = x[7] + x[6]; x[4] ^= (u << 13) | (u >>> 19);
    u = x[4] + x[7]; x[5] ^= (u << 18) | (u >>> 14);
    u = x[10] + x[9]; x[11] ^= (u << 7) | (u >>> 25);
    u = x[11] + x[10]; x[8] ^= (u << 9) | (u >>> 23);
    u = x[8] + x[11]; x[9] ^= (u << 13) | (u >>> 19);
    u = x[9] + x[8]; x[10] ^= (u << 18) | (u >>> 14);
    u = x[15] + x[14]; x[12] ^= (u << 7) | (u >>> 25);
    u = x[12] + x[15]; x[13] ^= (u << 9) | (u >>> 23);
    u = x[13] + x[12]; x[14] ^= (u << 13) | (u >>> 19);
    u = x[14] + x[13]; x[15] ^= (u << 18) | (u >>> 14);
  }
  for (let i = 0; i < 16; i++) B[i] = (B[i] + x[i]) | 0;
}

// B: 32r 낱말(Int32Array), Y: 같은 크기 임시, X: 16 낱말, T: salsa 임시
function blockMix(B, Y, X, T, r) {
  const last = (2 * r - 1) * 16;
  for (let i = 0; i < 16; i++) X[i] = B[last + i];
  for (let i = 0; i < 2 * r; i++) {
    const o = i * 16;
    for (let k = 0; k < 16; k++) X[k] ^= B[o + k];
    salsa208(X, T);
    const dst = ((i & 1) ? r + (i >> 1) : (i >> 1)) * 16;
    for (let k = 0; k < 16; k++) Y[dst + k] = X[k];
  }
  B.set(Y);
}

function toWordsLE(bytes, off, n) {
  const w = new Int32Array(n);
  for (let i = 0; i < n; i++) {
    const p = off + i * 4;
    w[i] = bytes[p] | (bytes[p + 1] << 8) | (bytes[p + 2] << 16) | (bytes[p + 3] << 24);
  }
  return w;
}

function fromWordsLE(words, bytes, off) {
  for (let i = 0; i < words.length; i++) {
    const v = words[i], p = off + i * 4;
    bytes[p] = v & 0xff; bytes[p + 1] = (v >>> 8) & 0xff; bytes[p + 2] = (v >>> 16) & 0xff; bytes[p + 3] = (v >>> 24) & 0xff;
  }
}

const tick = () => new Promise((res) => setTimeout(res, 0));

/**
 * scrypt(password, salt, N, r, p, dkLen) → Uint8Array
 * onProgress(0..1) 를 주면 중간중간 화면에 양보한다.
 */
export async function scrypt(password, salt, N, r, p, dkLen, onProgress) {
  if (!Number.isInteger(N) || !(N > 1) || (N & (N - 1)) !== 0) throw new Error("N 은 2의 거듭제곱이어야 합니다");
  // RFC 7914 §6: r·p·dkLen 은 양의 정수 — p=0 이면 ROMix 를 건너뛰어 소금이 키에 들지 않는다
  const posInt = (v) => Number.isSafeInteger(v) && v > 0;
  if (!posInt(r) || !posInt(p) || !posInt(dkLen)) throw new Error("r·p·dkLen 은 양의 정수여야 합니다");
  if (r * p >= 1 << 30) throw new Error("r·p 가 너무 큽니다");
  if (r < 4 && N >= 2 ** (16 * r)) throw new Error("N 은 2^(16r) 보다 작아야 합니다"); // RFC 7914 §6, 기본 KDF(N=2^15, r=8)는 만족
  const blockWords = 32 * r;
  const B = pbkdf2Sha256(password, salt, 1, p * 128 * r);
  const V = new Int32Array(N * blockWords);
  const Y = new Int32Array(blockWords);
  const X16 = new Int32Array(16);
  const T = new Int32Array(16);
  const total = 2 * N * p;
  let done = 0;
  for (let i = 0; i < p; i++) {
    const X = toWordsLE(B, i * 128 * r, blockWords);
    for (let j = 0; j < N; j++) {
      V.set(X, j * blockWords);
      blockMix(X, Y, X16, T, r);
      if (onProgress && (++done & 1023) === 0) { onProgress(done / total); await tick(); }
    }
    for (let j = 0; j < N; j++) {
      const k = (X[(2 * r - 1) * 16] & (N - 1)) * blockWords;
      for (let m = 0; m < blockWords; m++) X[m] ^= V[k + m];
      blockMix(X, Y, X16, T, r);
      if (onProgress && (++done & 1023) === 0) { onProgress(done / total); await tick(); }
    }
    fromWordsLE(X, B, i * 128 * r);
  }
  V.fill(0);
  const out = pbkdf2Sha256(password, B, 1, dkLen);
  B.fill(0);
  if (onProgress) onProgress(1);
  return out;
}

export function toHex(bytes) {
  let s = "";
  for (const b of bytes) s += b.toString(16).padStart(2, "0");
  return s;
}
