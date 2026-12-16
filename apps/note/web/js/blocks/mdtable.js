// 마크다운 | 표 | 모형(순수 함수, 사용자 2026-10-24 표 편집 강화): 읽기 → 고치기 → 다시 쓰기.
// 칸 글의 | 는 \| 로 지킨다. 줄 앞뒤 | 는 늘 붙여 쓴다.

/** 한 줄을 칸으로(\| 와 `코드`·[[링크]] 안 | 는 칸 안 글자) — 읽기 화면 markdown.js splitRow 와 같은 규칙(어긋나면 위젯이 칸을 다르게 잘라 다시 쓴다) */
export function splitRow(line) {
  let s = String(line).trim();
  if (s.startsWith("|")) s = s.slice(1);
  if (s.endsWith("|") && !s.endsWith("\\|")) s = s.slice(0, -1);
  const out = [];
  let cur = "", tick = false, wiki = 0;
  for (let i = 0; i < s.length; i++) {
    const c = s[i];
    if (c === "`") tick = !tick;
    if (!tick && s.startsWith("[[", i)) wiki++;
    if (!tick && s.startsWith("]]", i) && wiki) wiki--;
    if (c === "|" && !tick && s[i - 1] !== "\\" && !wiki) { out.push(cur.trim()); cur = ""; continue; }
    cur += c;
  }
  out.push(cur.trim());
  return out;
}

const alignOf = (d) => { const t = d.trim(); const l = t.startsWith(":"), r = t.endsWith(":"); return l && r ? "center" : r ? "right" : l ? "left" : ""; };
const delimOf = (a) => (a === "center" ? ":---:" : a === "right" ? "---:" : a === "left" ? ":---" : "---");

/** 표 글 → {head: [], align: [], rows: [[]]} (모자란 칸은 채움, 머리보다 넘친 칸은 보이지 않아도 지우지 않고 남김) */
export function parseTable(text) {
  const lines = String(text).split("\n").filter((l) => l.trim());
  const head = splitRow(lines[0] || "");
  const n = head.length;
  const align = splitRow(lines[1] || "").map(alignOf).slice(0, n);
  const fit = (r) => { while (r.length < n) r.push(""); return r; };
  return { head, align: fit(align), rows: lines.slice(2).map((l) => fit(splitRow(l))) };
}

/** 사용자가 친 보통 글 → 칸 원문: 줄바꿈은 <br>, | 는 모두 \| (모형의 칸은 늘 원문 — 친 \| 를 이스케이프된 원문으로 오인하지 않게) */
export const cellText = (s) => String(s ?? "").replace(/\r?\n/g, "<br>").replace(/\|/g, "\\|");
/** 보일 글(\| → |) */
export const cellShow = (s) => String(s ?? "").replace(/\\\|/g, "|").replace(/<br\s*\/?>/gi, "\n");

/** 모형(칸은 원문) → 표 글 */
export function writeTable(t) {
  const row = (cells) => "| " + cells.join(" | ") + " |";
  return [row(t.head), "| " + t.align.map(delimOf).join(" | ") + " |", ...t.rows.map(row)].join("\n");
}

const clone = (t) => ({ head: t.head.slice(), align: t.align.slice(), rows: t.rows.map((r) => r.slice()) });

/** r = -1 은 머리 줄, v 는 사용자가 친 보통 글 */
export function setCell(t, r, c, v) { const x = clone(t); if (r < 0) x.head[c] = cellText(v); else x.rows[r][c] = cellText(v); return x; }
export function addRow(t, at = t.rows.length, cells) { const x = clone(t); x.rows.splice(at, 0, cells ? cells.slice() : x.head.map(() => "")); return x; }
export function addCol(t, at = t.head.length, name = "") {
  const x = clone(t);
  x.head.splice(at, 0, cellText(name)); x.align.splice(at, 0, "");
  for (const r of x.rows) r.splice(at, 0, "");
  return x;
}
export function deleteRow(t, r) { const x = clone(t); x.rows.splice(r, 1); return x; }
export function deleteCol(t, c) {
  if (t.head.length <= 1) return clone(t);
  const x = clone(t);
  x.head.splice(c, 1); x.align.splice(c, 1);
  for (const r of x.rows) r.splice(c, 1);
  return x;
}
export function duplicateRow(t, r) { return addRow(t, r + 1, t.rows[r]); }
const move = (arr, from, to) => { const [v] = arr.splice(from, 1); arr.splice(to, 0, v); };
export function moveRow(t, from, to) { const x = clone(t); move(x.rows, from, to); return x; }
export function moveCol(t, from, to) {
  const x = clone(t);
  move(x.head, from, to); move(x.align, from, to);
  for (const r of x.rows) move(r, from, to);
  return x;
}
