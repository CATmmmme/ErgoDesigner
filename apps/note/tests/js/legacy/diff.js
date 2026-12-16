// 옛 JS 구현 보관본(R0625 3단계 시작 때 web/js/diff.js 그대로) — Rust 판과 같은 입력에 같은 출력인지 견주는 데만 쓴다(tests/js/core_parity.test.mjs). 웹 판은 싣지 않는다. 3단계가 끝나 차이 시험을 접을 때 지운다.
// 줄 단위 비교만 남김(덩어리·3-way 병합은 R0657 로 앱에서 걷혀 Rust·WASM 판과 함께 지움).

export function splitLines(text) {
  return text === "" ? [] : String(text).split("\n");
}

const MAX_EDITS = 2000; // 넘으면 통째 바꿈으로 본다(기억 O(D²) 상한)

/**
 * Myers O((N+M)·D) 차이. 결과는 [종류, a 줄, b 줄] 목록(0 같음·1 지움·2 더함), D 가 maxD 를 넘으면 null.
 * 줄 글은 정수 번호로 바꿔 비교한다.
 */
function myers(A0, B0, maxD) {
  const ids = new Map();
  const id = (s) => { let v = ids.get(s); if (v === undefined) { v = ids.size; ids.set(s, v); } return v; };
  const A = Int32Array.from(A0, id), B = Int32Array.from(B0, id);
  const n = A.length, m = B.length;
  const max = n + m;
  if (max === 0) return [];
  const off = max + 1;
  const v = new Int32Array(2 * max + 3);
  const trace = [];
  let D = -1;
  for (let d = 0; d <= Math.min(max, maxD); d++) {
    trace.push(v.slice(off - d - 1, off + d + 2)); // 이번 회 전의 v[-d-1 .. d+1]
    for (let k = -d; k <= d; k += 2) {
      let x = k === -d || (k !== d && v[off + k - 1] < v[off + k + 1]) ? v[off + k + 1] : v[off + k - 1] + 1;
      let y = x - k;
      while (x < n && y < m && A[x] === B[y]) { x++; y++; }
      v[off + k] = x;
      if (x >= n && y >= m) { D = d; break; }
    }
    if (D >= 0) break;
  }
  if (D < 0) return null;
  const out = [];
  let x = n, y = m;
  for (let d = D; d >= 0; d--) {
    const t = trace[d];
    const at = (k) => t[k + d + 1];
    const k = x - y;
    const prevK = k === -d || (k !== d && at(k - 1) < at(k + 1)) ? k + 1 : k - 1;
    const prevX = d === 0 ? 0 : at(prevK);
    const prevY = d === 0 ? 0 : prevX - prevK;
    while (x > prevX && y > prevY) { x--; y--; out.push([0, x, y]); }
    if (d > 0) {
      if (x === prevX) out.push([2, -1, prevY]); // 더함 B[prevY]
      else out.push([1, prevX, -1]); // 지움 A[prevX]
      x = prevX; y = prevY;
    }
  }
  return out.reverse();
}

/** 두 줄 목록의 차이:[{type:'eq'|'del'|'add', a, b, line}] (a·b 는 각 쪽 줄 번호) */
export function diffLines(aLines, bLines) {
  let pre = 0;
  while (pre < aLines.length && pre < bLines.length && aLines[pre] === bLines[pre]) pre++;
  let suf = 0;
  while (suf < aLines.length - pre && suf < bLines.length - pre && aLines[aLines.length - 1 - suf] === bLines[bLines.length - 1 - suf]) suf++;
  const A = aLines.slice(pre, aLines.length - suf);
  const B = bLines.slice(pre, bLines.length - suf);
  const ops = [];
  for (let i = 0; i < pre; i++) ops.push({ type: "eq", a: i, b: i, line: aLines[i] });
  const n = A.length, m = B.length;
  const mid = myers(A, B, MAX_EDITS);
  if (!mid) {
    // 바뀐 줄이 아주 많으면 가운데를 통째로 바꾼 것으로 본다
    for (let i = 0; i < n; i++) ops.push({ type: "del", a: pre + i, b: -1, line: A[i] });
    for (let j = 0; j < m; j++) ops.push({ type: "add", a: -1, b: pre + j, line: B[j] });
  } else {
    for (const [t, i, j] of mid) {
      if (t === 0) ops.push({ type: "eq", a: pre + i, b: pre + j, line: A[i] });
      else if (t === 1) ops.push({ type: "del", a: pre + i, b: -1, line: A[i] });
      else ops.push({ type: "add", a: -1, b: pre + j, line: B[j] });
    }
  }
  for (let k = 0; k < suf; k++) {
    const ai = aLines.length - suf + k, bi = bLines.length - suf + k;
    ops.push({ type: "eq", a: ai, b: bi, line: aLines[ai] });
  }
  return ops;
}
