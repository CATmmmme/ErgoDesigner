// 옛 JS 구현 보관본(R0625 3단계 시작 때 web/js/merge3.js 그대로) — Rust 판과 같은 입력에 같은 출력인지 견주는 데만 쓴다(tests/js/core_parity.test.mjs). 웹 판은 싣지 않는다. 3단계가 끝나 차이 시험을 접을 때 지운다.
// 3방향 병합(동기화 2단계, R0455): 기준본·내 판·서버 판에서 겹치지 않는 수정만 합친다.
// 겹치면 null — 부르는 쪽이 충돌 사본을 남긴다. 병합 기호(<<<<)는 본문에 넣지 않는다.

const MAX_CELLS = 4_000_000; // shortcut: 앞뒤 같은 줄을 뺀 나머지가 이보다 크면 표 LCS 를 하지 않고 겹침으로 본다, 큰 문서 병합이 잦아지면 Myers 로

const splitLines = (s) => (s === "" ? [] : s.split(/(?<=\n)/));

/** base 와 side 의 같은 줄 짝 [[bi, si], ...] (최장 공통 부분열), 너무 크면 null */
function matches(a, b) {
  let pre = 0;
  while (pre < a.length && pre < b.length && a[pre] === b[pre]) pre++;
  let suf = 0;
  while (suf < a.length - pre && suf < b.length - pre && a[a.length - 1 - suf] === b[b.length - 1 - suf]) suf++;
  const n = a.length - pre - suf, m = b.length - pre - suf;
  if (n * m > MAX_CELLS) return null;
  const out = [];
  for (let i = 0; i < pre; i++) out.push([i, i]);
  if (n && m) {
    const w = m + 1, L = new Uint32Array((n + 1) * w);
    for (let i = n - 1; i >= 0; i--)
      for (let j = m - 1; j >= 0; j--)
        L[i * w + j] = a[pre + i] === b[pre + j] ? L[(i + 1) * w + j + 1] + 1 : Math.max(L[(i + 1) * w + j], L[i * w + j + 1]);
    for (let i = 0, j = 0; i < n && j < m;) {
      if (a[pre + i] === b[pre + j]) { out.push([pre + i, pre + j]); i++; j++; }
      else if (L[(i + 1) * w + j] >= L[i * w + j + 1]) i++;
      else j++;
    }
  }
  for (let k = suf; k > 0; k--) out.push([a.length - k, b.length - k]);
  return out;
}

/** 바뀐 덩어리: 기준본 [b0,b1) 이 side [s0,s1) 로 */
function hunks(base, side) {
  const ms = matches(base, side);
  if (!ms) return null;
  const out = [];
  let i = 0, j = 0;
  for (const [bi, si] of [...ms, [base.length, side.length]]) {
    if (bi > i || si > j) out.push({ b0: i, b1: bi, s0: j, s1: si, side });
    i = bi + 1; j = si + 1;
  }
  return out;
}

/** 줄 단위 3방향 병합. 겹침(같은 자리를 서로 다르게 고침, 같은 자리에 서로 다른 끼워 넣기)이면 null */
export function merge3(base, mine, theirs, resolve = false) {
  if (mine === theirs || theirs === base) return mine;
  if (mine === base) return theirs;
  const B = splitLines(base), M = splitLines(mine), T = splitLines(theirs);
  const hm = hunks(B, M), ht = hunks(B, T);
  if (!hm || !ht) return resolve ? joinBoth(mine, theirs) : null;
  const all = [...hm, ...ht].sort((x, y) => x.b0 - y.b0 || x.b1 - y.b1);
  const out = [];
  let pos = 0;
  for (let k = 0; k < all.length;) {
    const group = [all[k]];
    let lo = all[k].b0, hi = all[k].b1;
    // 맞닿은 것도 한 묶음: 같은 자리에 양쪽이 끼워 넣으면 순서를 정할 수 없다
    for (k++; k < all.length && all[k].b0 <= hi; k++) { group.push(all[k]); hi = Math.max(hi, all[k].b1); }
    const text = (side) => {
      const hs = group.filter((h) => h.side === side);
      if (!hs.length) return null;
      const r = [];
      let p = lo;
      for (const h of hs) { put(r, B, p, h.b0); put(r, side, h.s0, h.s1); p = h.b1; }
      put(r, B, p, hi);
      return r.join("");
    };
    const a = text(M), b = text(T);
    if (a !== null && b !== null && a !== b && !resolve) return null;
    put(out, B, pos, lo);
    out.push(a !== null && b !== null && a !== b ? joinBoth(a, b) : (a ?? b));
    pos = hi;
  }
  put(out, B, pos, B.length);
  return out.join("");
}

// 끝줄 개행이 없더라도 두 판의 줄이 붙지 않게 한다. CRLF는 내 판을 따른다.
const joinBoth = (mine, theirs) => mine + (mine && theirs && !mine.endsWith("\n") ? (mine.includes("\r\n") ? "\r\n" : "\n") : "") + theirs;

// push(...큰 배열) 은 인자 수 한도(스택)를 넘으므로 하나씩 넣는다(diff.js pushAll 과 같은 까닭)
function put(dst, src, from, to) { for (let k = from; k < to; k++) dst.push(src[k]); }

const CONFLICT = Symbol("conflict");
const isObj = (v) => v !== null && typeof v === "object" && !Array.isArray(v);
const same = (a, b) => {
  if (a === b) return true;
  if (typeof a !== "object" || typeof b !== "object" || a === null || b === null || Array.isArray(a) !== Array.isArray(b)) return false;
  const ka = Object.keys(a), kb = Object.keys(b);
  return ka.length === kb.length && ka.every((k) => Object.hasOwn(b, k) && same(a[k], b[k]));
};
// canvas 의 nodes·edges 처럼 문자열 id 를 가진 원소 배열 → id 로 묶어 원소 단위로 합친다
const byId = (arr) => {
  if (!Array.isArray(arr) || !arr.every((x) => isObj(x) && typeof x.id === "string")) return null;
  const m = new Map(arr.map((x) => [x.id, x]));
  return m.size === arr.length ? m : null;
};

function mergeVal(b, m, t, resolve) {
  if (same(m, t)) return m;
  if (same(b, m)) return t;
  if (same(b, t)) return m;
  if (isObj(m) && isObj(t) && (b === undefined || isObj(b))) {
    // 자기 키만 읽고 프로토타입 없는 결과 — JSON 키 __proto__·toString 도 데이터로 남게
    const own = (o, k) => (o && Object.hasOwn(o, k) ? o[k] : undefined), out = Object.create(null);
    for (const k of new Set([...Object.keys(m), ...Object.keys(t)])) {
      const r = mergeVal(own(b, k), own(m, k), own(t, k), resolve);
      if (r === CONFLICT) return CONFLICT;
      if (r !== undefined) out[k] = r;
    }
    return out;
  }
  const mm = byId(m), tm = byId(t), bm = b === undefined ? new Map() : byId(b);
  if (mm && tm && bm) {
    const out = [];
    for (const id of new Set([...mm.keys(), ...tm.keys()])) { // 내 순서, 그 뒤 서버에만 새로 생긴 것
      const r = mergeVal(bm.get(id), mm.get(id), tm.get(id), resolve);
      if (r === CONFLICT) return CONFLICT;
      if (r !== undefined) out.push(r);
    }
    return out;
  }
  return resolve ? m : CONFLICT;
}

/** json 키 단위 3방향 병합(.canvas·설정). 겹침이면 null, 셋 중 하나라도 json 이 아니면 undefined(줄 병합으로) */
export function mergeJson(base, mine, theirs, resolve = false) {
  let b, m, t;
  try { b = JSON.parse(base); m = JSON.parse(mine); t = JSON.parse(theirs); } catch { return undefined; }
  const r = mergeVal(b, m, t, resolve);
  if (r === CONFLICT) return null;
  const indent = /\n([ \t]+)\S/.exec(mine)?.[1] ?? "";
  return JSON.stringify(r, null, indent) + (mine.endsWith("\n") ? "\n" : "");
}

/** 경로 종류에 맞게 병합: .canvas·.json 은 키 단위(json 이 아니면 줄 단위), 그 밖은 줄 단위. 겹침이면 null */
export function mergeText(path, base, mine, theirs, resolve = false) {
  if (/\.(canvas|json)$/i.test(path)) {
    const r = mergeJson(base, mine, theirs, resolve);
    if (r !== undefined) return r;
  }
  return merge3(base, mine, theirs, resolve);
}
