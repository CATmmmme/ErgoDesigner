// 열 나란히 놓기(사용자 2026-10-24 "끌어서 양옆으로도 배치") — 순수 함수(DOM·CodeMirror 없음, node 시험에서 그대로 쓴다).
// 저장은 2차 A 그대로 ```columns 펜스 + ---col--- 줄. 폭은 여는 줄 옵션 `w=30,70`(퍼센트, 5 단위) — 없거나 개수가 안 맞으면 같은 폭.
// 끌어 놓기 한 번 = 글 하나 바꿈(편집기는 한 거래 → Ctrl+Z 한 번). 손대지 않은 줄은 그대로 둔다.
import { parseBlocks, blockStartingAt, blockAtLine, moveBlock, colSeps } from "./model.js";

const OPEN_RE = /^( {0,3})(`{3,}|~{3,})[ \t]*columns(?=[ \t]|$)(.*)$/i;
const W_RE = /(^|[ \t]+)w=(\d{1,3}(?:\.\d+)?(?:,\d{1,3}(?:\.\d+)?)+)(?=[ \t]|$)/;
export const COL_SEP = "---col---";

const blank = (s) => !String(s).trim();

/** 여는 줄의 폭 옵션(없으면 null) */
export function parseWidths(openLine) {
  const m = OPEN_RE.exec(String(openLine));
  if (!m) return null;
  const w = W_RE.exec(m[3]);
  if (!w) return null;
  const ws = w[2].split(",").map(Number);
  return ws.every((n) => n > 0) ? ws : null;
}

/** 열 n 개에 맞는 폭(개수가 다르면 null = 같은 폭) */
export function widthsFor(openLine, n) {
  const ws = parseWidths(openLine);
  return ws && ws.length === n ? ws : null;
}

/** 폭 → 5 단위 정수(합 100). 거의 같으면 null(옵션 안 씀) */
export function normWidths(ws) {
  if (!ws || ws.length < 2) return null;
  const sum = ws.reduce((a, b) => a + b, 0);
  if (!(sum > 0)) return null;
  const pct = ws.map((w) => (w / sum) * 100);
  if (Math.max(...pct) - Math.min(...pct) < 2.5) return null;
  const out = pct.map((p) => Math.max(5, Math.round(p / 5) * 5));
  let diff = 100 - out.reduce((a, b) => a + b, 0);
  for (let guard = 0; diff !== 0 && guard < 100; guard++) {
    if (diff > 0) { out[out.indexOf(Math.min(...out))] += 5; diff -= 5; }
    else { const k = out.indexOf(Math.max(...out)); if (out[k] <= 5) break; out[k] -= 5; diff += 5; }
  }
  return out.every((x) => x === out[0]) ? null : out;
}

/** 여는 줄에 폭 쓰기(null 이면 옵션을 지운다). 다른 옵션·대소문자는 그대로 */
export function setOpenWidths(openLine, ws) {
  const s = String(openLine);
  const m = OPEN_RE.exec(s);
  if (!m) return s;
  const head = s.slice(0, s.length - m[3].length);
  const rest = m[3].replace(W_RE, "");
  const nw = normWidths(ws);
  return head + (nw ? " w=" + nw.join(",") : "") + rest;
}

export const isColumnsOpen = (line) => OPEN_RE.test(String(line));

/** 펜스(lines[start] 여는 줄 ~ lines[end] 닫는 줄) → {open, close, fence, cols: [[줄]], widths} */
export function readColumns(lines, start, end) {
  const open = lines[start];
  const m = OPEN_RE.exec(open) || [open, "", "```", ""];
  const cols = [[]];
  const body = lines.slice(start + 1, end), seps = colSeps(body);
  body.forEach((l, i) => { if (seps[i]) cols.push([]); else cols[cols.length - 1].push(l); });
  return { open, close: lines[end], fence: m[2], cols, widths: widthsFor(open, cols.length), widthsChanged: false };
}

/** readColumns 결과 → 줄들. 안쪽 펜스가 바깥보다 길면 바깥을 늘린다(안 바뀐 펜스는 원래 줄 그대로) */
export function writeColumns(c) {
  let open = c.open, close = c.close;
  const ch = c.fence[0];
  let need = 0;
  for (const col of c.cols) for (const l of col) {
    const m = /^ {0,3}(`{3,}|~{3,})/.exec(l);
    if (m && m[1][0] === ch) need = Math.max(need, m[1].length + 1);
  }
  if (need > c.fence.length) {
    const f = ch.repeat(need);
    open = open.replace(c.fence, f);
    close = close.replace(c.fence, f);
  }
  if (c.widthsChanged) open = setOpenWidths(open, c.widths);
  return [open, ...c.cols.flatMap((col, k) => (k ? [COL_SEP, ...col] : col)), close];
}

/** 새 열 펜스 줄들 */
export function newColumns(cols) {
  return writeColumns({ open: "```columns", close: "```", fence: "```", cols, widths: null, widthsChanged: false });
}

/** 열 한 칸의 블록들 → [{start, end}] (열 안 줄 번호). 빈 줄 없이 붙은 목록 항목은 한 덩어리(번호 목록이 1부터 다시 서지 않게) */
export function colItems(colLines) {
  const out = [];
  for (const b of parseBlocks(colLines.join("\n")).blocks) {
    const last = out[out.length - 1];
    if (b.kind === "list" && last && last.kind === "list" && b.start === last.end + 1) last.end = b.end;
    else out.push({ start: b.start, end: b.end, kind: b.kind });
  }
  return out;
}

function dedent(lines) {
  let n = Infinity;
  for (const l of lines) if (!blank(l)) n = Math.min(n, /^ */.exec(l)[0].length);
  if (!n || n === Infinity) return lines.slice();
  return lines.map((l) => (blank(l) ? l : l.slice(n)));
}
function trimBlank(lines) {
  let a = 0, b = lines.length;
  while (a < b && blank(lines[a])) a++;
  while (b > a && blank(lines[b - 1])) b--;
  return lines.slice(a, b);
}

/** 줄을 뺀 자리에 빈 줄이 겹치면 하나로(배열 arr, 값 얻기 get) */
function closeHole(arr, i, get = (x) => x) {
  const bl = (k) => k >= 0 && k < arr.length && blank(get(arr[k]));
  if (i > 0 && bl(i - 1) && bl(i)) arr.splice(i, 1);
  else if (i > 0 && i >= arr.length && bl(i - 1)) arr.splice(i - 1, 1);
  else if (i === 0 && bl(0) && arr.length > 1) arr.splice(0, 1);
}
/** 넣은 덩어리 [i, i+n) 앞뒤가 글이면 빈 줄 하나씩 */
function ensureGaps(E, i, n) {
  if (i > 0 && !blank(E[i - 1].t)) { E.splice(i, 0, { t: "", o: -1 }); i++; }
  if (i + n < E.length && !blank(E[i + n].t)) E.splice(i + n, 0, { t: "", o: -1 });
}

/**
 * 블록 하나를 끌어 놓는다.
 * src: {type:'block', start(블록 첫 줄)} | {type:'col', fence(열 펜스 첫 줄), col, item}
 * dst: {type:'flow', line, where:'before'|'after'}   — 블록 사이(열 밖으로 꺼내기도 이것)
 *    | {type:'side', line, side:'left'|'right'}      — 다른 블록 옆 → 둘을 새 ```columns 로
 *    | {type:'newcol', fence, index}                 — 있는 열 묶음에 새 열
 *    | {type:'incol', fence, col, index}             — 있는 열 안 index 번째 블록 앞(끝이면 맨 아래)
 *    | {type:'delete'}                               — 빼기만(열 안 블록 지우기)
 * 끝에 빈 열은 지우고, 열이 하나 남으면 펜스를 풀고, 하나도 없으면 펜스를 지운다.
 * 돌려줌 {text, line(옮긴 블록 또는 열 펜스의 새 첫 줄)} — 할 수 없으면 text 그대로.
 */
export function dropBlock(text, src, dst) {
  const tree = parseBlocks(text);
  const L = tree.lines;
  const same = { text, line: src.type === "block" ? src.start : src.fence };
  if (src.type === "block" && dst.type === "flow") return moveBlock(text, src.start, dst.line, dst.where);
  const E = L.map((t, o) => ({ t, o }));
  const at = (o) => E.findIndex((e) => e.o === o);
  const fenceCache = new Map();
  const fenceOf = (start) => {
    if (fenceCache.has(start)) return fenceCache.get(start);
    const b = blockStartingAt(tree, start);
    const f = b && b.kind === "columns" && !b.parent && b.closed && isColumnsOpen(L[b.start]) ? { b, openE: E[b.start], closeE: E[b.end] } : null;
    fenceCache.set(start, f);
    return f;
  };
  const readF = (f) => {
    const i = E.indexOf(f.openE), j = E.indexOf(f.closeE);
    return { i, j, c: readColumns(E.slice(i, j + 1).map((e) => e.t), 0, j - i) };
  };
  const writeF = (f, c) => {
    const { i, j } = readF(f);
    const lines = writeColumns(c);
    f.openE.t = lines[0];
    f.closeE.t = lines[lines.length - 1];
    E.splice(i + 1, j - i - 1, ...lines.slice(1, -1).map((t) => ({ t, o: -1 })));
  };

  // 1) 옮길 덩어리
  let chunk, srcB = null, srcF = null;
  if (src.type === "block") {
    srcB = blockStartingAt(tree, src.start);
    if (!srcB || srcB.kind === "frontmatter") return same;
    chunk = dedent(L.slice(srcB.start, srcB.end + 1));
  } else if (src.type === "col") {
    srcF = fenceOf(src.fence);
    if (!srcF) return same;
    const c = readColumns(L, srcF.b.start, srcF.b.end);
    const col = c.cols[src.col];
    const it = col && colItems(col)[src.item];
    if (!it) return same;
    chunk = dedent(col.slice(it.start, it.end + 1));
  } else return same;

  // 2) 놓을 곳 확인
  let dstB = null, dstF = null;
  if (dst.type === "newcol" || dst.type === "incol") {
    dstF = fenceOf(dst.fence);
    if (!dstF) return same;
    if (srcB && (srcB === dstF.b || srcB.kind === "columns")) return same;
    if (dst.type === "incol" && !readColumns(L, dstF.b.start, dstF.b.end).cols[dst.col]) return same;
  } else if (dst.type === "flow" || dst.type === "side") {
    dstB = blockAtLine(tree, dst.line);
    while (dstB && dstB.parent) dstB = dstB.parent;
    if (!dstB || dstB.kind === "frontmatter") return same;
    if (srcB && srcB.start <= dstB.end && dstB.start <= srcB.end) return same; // 자기 자신·제 안·저를 품은 블록
    if (dst.type === "side" && (dstB.kind === "columns" || (srcB && srcB.kind === "columns"))) return same; // 열 안에 열은 만들지 않는다
  } else if (dst.type !== "delete") return same;

  // 3) 빼기
  if (srcB) {
    const i = at(srcB.start);
    E.splice(i, srcB.end - srcB.start + 1);
    closeHole(E, i, (e) => e.t);
  } else {
    const r = readF(srcF);
    const col = r.c.cols[src.col];
    const it = colItems(col)[src.item];
    col.splice(it.start, it.end - it.start + 1);
    closeHole(col, it.start);
    writeF(srcF, r.c);
  }

  // 4) 넣기
  let mark = null;
  const touched = [];
  if (srcF) touched.push(srcF);
  if (dst.type === "flow") {
    const ind = " ".repeat(dstB.indent);
    const i = dst.where === "before" ? at(dstB.start) : at(dstB.end) + 1;
    const ents = chunk.map((t) => ({ t: blank(t) ? t : ind + t, o: -1 }));
    E.splice(i, 0, ...ents);
    ensureGaps(E, i, ents.length);
    mark = ents[0];
  } else if (dst.type === "side") {
    const i = at(dstB.start), n = dstB.end - dstB.start + 1;
    const mine = dedent(E.slice(i, i + n).map((e) => e.t));
    const ents = newColumns(dst.side === "left" ? [chunk, mine] : [mine, chunk]).map((t) => ({ t, o: -1 }));
    E.splice(i, n, ...ents);
    ensureGaps(E, i, ents.length);
    mark = ents[0];
  } else if (dst.type === "newcol" || dst.type === "incol") {
    const { c } = readF(dstF);
    if (dst.type === "newcol") {
      const k = Math.max(0, Math.min(dst.index, c.cols.length));
      c.cols.splice(k, 0, chunk.slice());
      if (c.widths) { c.widths.splice(k, 0, 100 / c.widths.length); c.widthsChanged = true; }
    } else {
      const col = c.cols[dst.col];
      let k = dst.index;
      if (srcF && srcF.b === dstF.b && src.col === dst.col && src.item < k) k--;
      const items = colItems(col);
      if (k < items.length) col.splice(items[Math.max(0, k)].start, 0, ...chunk, "");
      else if (col.some((l) => !blank(l))) {
        let z = col.length - 1;
        while (z >= 0 && blank(col[z])) z--;
        col.splice(z + 1, 0, "", ...chunk);
      } else col.splice(0, col.length, ...chunk);
    }
    writeF(dstF, c);
    if (!touched.includes(dstF)) touched.push(dstF);
    mark = dstF.openE;
  }

  // 5) 빈 열 지우기·하나 남으면 풀기
  for (const f of touched) {
    if (E.indexOf(f.openE) < 0) continue;
    const r = readF(f);
    const c = r.c;
    const keep = c.cols.map((_, k) => k).filter((k) => c.cols[k].some((l) => !blank(l)));
    if (keep.length === c.cols.length) continue;
    if (keep.length >= 2) {
      const had = !!c.widths || !!parseWidths(c.open);
      c.widths = c.widths ? keep.map((k) => c.widths[k]) : null;
      c.cols = keep.map((k) => c.cols[k]);
      c.widthsChanged = had;
      writeF(f, c);
      continue;
    }
    const lines = keep.length ? trimBlank(c.cols[keep[0]]) : [];
    const ents = lines.map((t) => ({ t, o: -1 }));
    E.splice(r.i, r.j - r.i + 1, ...ents);
    if (ents.length) { ensureGaps(E, r.i, ents.length); if (mark === f.openE) mark = ents[0]; }
    else { closeHole(E, r.i, (e) => e.t); if (mark === f.openE) mark = E[Math.min(r.i, E.length - 1)] || null; }
  }
  if (!E.length) E.push({ t: "", o: -1 });
  const out = E.map((e) => e.t).join("\n");
  const line = mark ? Math.max(0, E.indexOf(mark)) : 0;
  return { text: out, line };
}

/**
 * 양옆 배치 한 번에 풀기(사용자 2026-10-25): fence(열 펜스 첫 줄)의 열 내용을 왼쪽 열부터 차례로 위→아래로 펼쳐 펜스 자리에 놓는다.
 * 열 사이는 빈 줄 하나, 앞뒤가 글이면 빈 줄 하나씩. 빈 열은 건너뛴다. 편집기는 이 결과를 한 거래로 넣는다(Ctrl+Z 한 번).
 * 돌려줌 {text, line(펼친 첫 줄)} — 열 펜스가 아니면 text 그대로.
 */
export function unfoldColumns(text, fence) {
  const tree = parseBlocks(text);
  const L = tree.lines;
  const same = { text, line: fence };
  const b = blockStartingAt(tree, fence);
  if (!b || b.kind !== "columns" || b.parent || !b.closed || !isColumnsOpen(L[b.start])) return same;
  const c = readColumns(L, b.start, b.end);
  const parts = c.cols.map((col) => trimBlank(dedent(col))).filter((col) => col.length);
  const flat = parts.flatMap((col, k) => (k ? ["", ...col] : col));
  const E = L.map((t) => ({ t, o: 0 }));
  const ents = flat.map((t) => ({ t, o: -1 }));
  E.splice(b.start, b.end - b.start + 1, ...ents);
  let line = b.start;
  if (ents.length) { ensureGaps(E, b.start, ents.length); line = E.indexOf(ents[0]); }
  else closeHole(E, b.start, (e) => e.t);
  if (!E.length) E.push({ t: "", o: -1 });
  return { text: E.map((e) => e.t).join("\n"), line: Math.max(0, Math.min(line, E.length - 1)) };
}
