// 블록 모델(2차 A, 순수 함수 — DOM·CodeMirror 없음): md 글을 Notion 식 블록(제목·문단·목록 항목·펜스·인용/콜아웃·표·구분선)으로 나누고
// 옮기기·바꾸기·복제·지우기·접기, `/` 메뉴·@멘션이 넣을 md 를 만든다. 파일은 언제나 보통 md 그대로(SPEC 5절).

import { ymd } from "../datefmt.js";
import { core, coreLoadError } from "../core.js";

const LIST_RE = /^( *)([-*+]|\d{1,9}[.)])( +|$)(.*)$/;
const FENCE_RE = /^( {0,3})(`{3,}(?!.*`)|~{3,})[ \t]*(\S*).*$/; // 정보 문자열의 백틱 금지는 백틱 펜스만(CommonMark 4.5)
const HEADING_RE = /^ {0,3}#{1,6}(?:[ \t]|$)/;
const HR_RE = /^ {0,3}([-*_])(?:[ \t]*\1){2,}[ \t]*$/;
const QUOTE_RE = /^ {0,3}>/;
const CALLOUT_RE = /^( {0,3}> ?\[!([\w-]+)(?:\|[^\]\n]*)?\])([+-]?)[ \t]*(.*)$/; // [!종류|아이콘] (3차 B)
const TABLE_DELIM = /^ *\|? *:?-+:? *(\| *:?-+:? *)*\|? *$/;
const COL_SEP = /^\s*---col---\s*$/;

export const indentOf = (l) => /^ */.exec(l)[0].length;
// 닫는 펜스도 0~3칸만(4칸이면 코드 내용 — CommonMark 4.5)
const fenceClose = (fence) => new RegExp(`^ {0,3}${fence[0] === "`" ? "`" : "~"}{${fence.length},}[ \\t]*$`);

// 구분선이 목록보다 먼저(CommonMark 4.1)
const isHr = (l) => HR_RE.test(l);
const SETEXT_RE = /^ {0,3}(?:=+|-+)[ \t]*$/; // 문단 바로 뒤면 Setext 제목 밑줄(CommonMark 4.3)
function isBlockStart(l) {
  return HEADING_RE.test(l) || FENCE_RE.test(l) || QUOTE_RE.test(l) || isHr(l) || LIST_RE.test(l) || /^ {0,3}\$\$/.test(l);
}

// 게으른 이어 쓰기는 열린 문단 뒤에만(CommonMark 5.1·5.2). st = {lazy, fence}, c = 인용·목록 줄의 내용(> ·목록 표시는 아래에서 뗌)
const INNER_MARK_RE = /^(?: {0,3}(?:> ?|(?:[-*+]|\d{1,9}[.)])(?: +|$)))*/;
function paraNext(st, c) {
  c = c.replace(INNER_MARK_RE, "");
  if (st.fence) { if (st.fence.test(c)) st.fence = null; st.lazy = false; return; }
  const f = FENCE_RE.exec(c);
  if (f) { st.fence = fenceClose(f[2]); st.lazy = false; return; }
  st.lazy = !!c.trim() && !HEADING_RE.test(c) && !isHr(c) && !/^ {0,3}\$\$/.test(c) && !(st.lazy && SETEXT_RE.test(c)) && (st.lazy || !/^ {4}/.test(c));
}

function listKind(line) {
  const m = LIST_RE.exec(line);
  if (!m) return null;
  if (/^\[[ xX]\]([ \t]|$)/.test(m[4])) return "todo";
  return /\d/.test(m[2]) ? "number" : "bullet";
}

/**
 * md → 블록 나무. 블록 = {kind, sub, start, end(줄 번호, 끝 포함), indent, children, parent}.
 * kind: frontmatter·heading·paragraph·list·quote·callout·code·columns·db·math·hr·table
 */
export function parseBlocks(text) {
  const src = String(text);
  if (coreLoadError()) return parseBlocksJs(src); // WASM 을 못 올렸어도 편집기는 돌아야 해서(블록 나무가 없으면 편집 화면이 통째로 죽는다) 옛 JS 판으로 대신 읽는다
  const lines = splitLines(src);
  // 글을 UTF-16 코드 단위 배열로 Rust 에 넘긴다(짝 없는 서로게이트도 그대로). 되쓰는 칸은 끝나면 0 으로 지운다
  const n = src.length;
  if (n > u16buf.length) u16buf = new Uint16Array(Math.max(n, u16buf.length * 2));
  for (let i = 0; i < n; i++) u16buf[i] = src.charCodeAt(i);
  let rec;
  try { rec = core.blocks_parse(u16buf.subarray(0, n)); } finally { u16buf.fill(0, 0, n); }
  const blocks = [], all = new Array(rec.length / REC);
  for (let k = 0, o = 0; o < rec.length; k++, o += REC) {
    const kind = rec[o], start = rec[o + 1], par = rec[o + 4];
    const b = { kind: KINDS[kind], start, end: rec[o + 2], indent: rec[o + 3], children: [], parent: par < 0 ? null : all[par] };
    if (kind === 1) b.level = rec[o + 5];
    else if (kind === 6 || kind === 7 || kind === 8) { b.lang = lines[start].slice(rec[o + 8], rec[o + 9]).toLowerCase(); b.closed = rec[o + 6] === 1; }
    else if (kind === 5) { b.callout = lines[start].slice(rec[o + 10], rec[o + 11]).toLowerCase(); b.fold = FOLDS[rec[o + 12]]; }
    else if (kind === 3) b.sub = SUBS[rec[o + 7]];
    all[k] = b;
    if (par < 0) blocks.push(b); else all[par].children.push(b);
  }
  return { lines, blocks };
}
let u16buf = new Uint16Array(4096);
const REC = 13; // core/src/blocks.rs 의 REC
const KINDS = ["frontmatter", "heading", "paragraph", "list", "quote", "callout", "code", "columns", "db", "math", "hr", "table"];
const FOLDS = ["", "+", "-"];
const SUBS = [null, "todo", "number", "bullet"];
// 줄 나누기: 줄 끝 \r 하나를 뗀다. \r 이 글에 없으면 map 을 건너뛴다(결과는 같다)
const splitLines = (s) => (s.includes("\r") ? s.split("\n").map((l) => l.replace(/\r$/, "")) : s.split("\n"));

/** 옛 JS 판(WASM 을 못 올렸을 때의 대신 길이자 Rust 판과 맞는지 보는 시험의 비교 대상) */
export function parseBlocksJs(text) {
  const lines = String(text).split("\n").map((l) => l.replace(/\r$/, ""));
  const blocks = parseRange(lines, 0, lines.length - 1, null);
  return { lines, blocks };
}

// base: 목록 항목 안이면 그 내용 열 — 펜스의 0~3칸은 이 열부터 센다(CommonMark 5.2)
function parseRange(lines, from, to, parent, base = 0) {
  const unindent = (s) => s.slice(Math.min(base, indentOf(s)));
  const out = [];
  let i = from;
  const add = (kind, start, end, extra = {}) => {
    const b = { kind, start, end, indent: indentOf(lines[start]), children: [], parent, ...extra };
    out.push(b);
    return b;
  };
  while (i <= to) {
    const l = lines[i];
    if (!l.trim()) { i++; continue; }
    // 머리말(맨 위 --- … ---)
    if (!parent && i === 0 && l === "---") {
      let j = 1;
      while (j <= to && lines[j] !== "---" && lines[j] !== "...") j++;
      if (j <= to) { add("frontmatter", 0, j); i = j + 1; continue; }
    }
    // 펜스(코드·열·DB 보기)
    let m = FENCE_RE.exec(unindent(l));
    if (m) {
      const close = fenceClose(m[2]);
      let j = i + 1;
      while (j <= to && !close.test(unindent(lines[j]))) j++;
      const lang = (m[3] || "").toLowerCase();
      add(lang === "columns" ? "columns" : lang === "odb" || lang === "odyssey-db" ? "db" : "code", i, Math.min(j, to), { lang, closed: j <= to }); // closed: 여는 펜스에 맞는 닫는 줄이 있나
      i = Math.min(j, to) + 1;
      continue;
    }
    if (/^ {0,3}\$\$/.test(l)) {
      let j = i;
      if (l.trim() === "$$" || !/\$\$\s*$/.test(l.trim().slice(2))) { j = i + 1; while (j <= to && !/\$\$\s*$/.test(lines[j])) j++; }
      add("math", i, Math.min(j, to));
      i = Math.min(j, to) + 1;
      continue;
    }
    if (HEADING_RE.test(l)) { add("heading", i, i, { level: /#+/.exec(l)[0].length }); i++; continue; }
    if (isHr(l)) { add("hr", i, i); i++; continue; }
    // 인용·콜아웃: 이어지는 > 줄(게으른 이어 쓰기 포함)
    if (QUOTE_RE.test(l)) {
      const st = { lazy: false, fence: null };
      let j = i;
      for (; j <= to && lines[j].trim(); j++) {
        if (QUOTE_RE.test(lines[j])) paraNext(st, lines[j]);
        else if (!st.lazy || isBlockStart(lines[j])) break;
      }
      const c = CALLOUT_RE.exec(l);
      add(c ? "callout" : "quote", i, j - 1, c ? { callout: c[2].toLowerCase(), fold: c[3] || "" } : {});
      i = j;
      continue;
    }
    // 목록 항목(+ 더 들여 쓴 줄 = 하위)
    m = LIST_RE.exec(l);
    if (m) {
      const n = m[1].length;
      let end = i, j = i + 1;
      const st = { lazy: false, fence: null };
      paraNext(st, m[4]);
      while (j <= to) {
        const lj = lines[j];
        if (!lj.trim()) {
          let k = j + 1;
          while (k <= to && !lines[k].trim()) k++;
          if (k <= to && indentOf(lines[k]) > n) { st.lazy = false; j = k; continue; }
          break;
        }
        if (indentOf(lj) > n) { paraNext(st, lj.trimStart()); end = j; j++; continue; }
        if (st.lazy && !isBlockStart(lj) && !LIST_RE.test(lj)) { end = j; j++; continue; } // 게으른 이어 쓰기(문단 뒤만)
        break;
      }
      const b = add("list", i, end, { sub: listKind(l) });
      if (end > i) b.children = parseRange(lines, i + 1, end, b, n + m[2].length + (m[3].length > 4 ? 1 : m[3].length || 1));
      i = end + 1;
      continue;
    }
    // 표
    if (l.includes("|") && i + 1 <= to && TABLE_DELIM.test(lines[i + 1]) && lines[i + 1].includes("-")) {
      let j = i + 2;
      while (j <= to && lines[j].trim() && lines[j].includes("|") && !isBlockStart(lines[j])) j++; // GFM: 다른 블록 시작이 표를 끝낸다
      add("table", i, j - 1);
      i = j;
      continue;
    }
    // 문단
    let j = i + 1;
    while (j <= to && lines[j].trim()) {
      if (SETEXT_RE.test(lines[j])) { j++; break; } // 밑줄까지가 제목, 뒤 본문은 다음 블록
      if (isBlockStart(lines[j])) break;
      if (lines[j].includes("|") && j + 1 <= to && TABLE_DELIM.test(lines[j + 1])) break;
      j++;
    }
    add("paragraph", i, j - 1);
    i = j;
  }
  return out;
}

/** 줄 번호를 품은 가장 안쪽 블록(빈 줄이면 null) */
export function blockAtLine(tree, line) {
  let list = tree.blocks, found = null;
  for (;;) {
    const b = list.find((x) => x.start <= line && line <= x.end);
    if (!b) return found;
    found = b;
    if (!b.children.length) return found;
    list = b.children;
  }
}

/** 그 줄에서 시작하는 블록(가장 바깥) */
export function blockStartingAt(tree, line) {
  const walk = (list) => {
    for (const b of list) {
      if (b.start === line) return b;
      if (b.start < line && line <= b.end) return walk(b.children);
    }
    return null;
  };
  return walk(tree.blocks);
}

export function siblingsOf(tree, b) { return b.parent ? b.parent.children : tree.blocks; }

/** 모든 블록을 앞에서부터(손잡이 표시용) */
export function flatBlocks(tree) {
  const out = [];
  const walk = (list) => { for (const b of list) { out.push(b); walk(b.children); } };
  walk(tree.blocks);
  return out;
}

const join = (lines) => lines.join("\n");
const isList = (lines, i) => i >= 0 && i < lines.length && LIST_RE.test(lines[i]);

function reindent(chunk, delta) {
  if (!delta) return chunk;
  return chunk.map((l) => (!l.trim() ? l : delta > 0 ? " ".repeat(delta) + l : l.slice(Math.min(-delta, indentOf(l)))));
}

/** 줄 덩어리를 뺀 자리의 빈 줄 겹침을 하나로(끝에 남은 빈 줄도). 돌려줌: 지운 줄 번호 또는 -1 */
function closeHole(rest, hole) {
  if (hole > 0 && rest[hole - 1] === "" && hole < rest.length && rest[hole] === "") { rest.splice(hole, 1); return hole; }
  if (hole > 1 && hole >= rest.length && rest[hole - 1] === "") { rest.splice(hole - 1, 1); return hole - 1; }
  if (hole === 0 && rest[0] === "" && rest.length > 1) { rest.splice(0, 1); return 0; }
  return -1;
}

/** 넣은 덩어리 앞뒤에 빈 줄이 필요하면 넣는다(목록 항목끼리는 붙인다). 돌려줌: 덩어리 시작이 밀린 줄 수 */
function ensureGaps(lines, at, len, chunkIsList) {
  let shift = 0;
  const prev = at - 1;
  if (prev >= 0 && lines[prev].trim() && !(chunkIsList && (isList(lines, prev) || indentOf(lines[prev]) > 0))) { lines.splice(at, 0, ""); shift = 1; }
  const next = at + shift + len;
  if (next < lines.length && lines[next].trim() && !(chunkIsList && isList(lines, next))) lines.splice(next, 0, "");
  return shift;
}

/**
 * 블록(시작 줄 start)을 target 블록 앞('before')·뒤('after')로 옮긴다. 들여쓰기는 target 에 맞춘다.
 * 돌려줌 {text, line(옮긴 블록의 새 시작 줄)} — 제자리면 text 그대로.
 */
export function moveBlock(text, start, targetLine, where = "before") {
  const tree = parseBlocks(text);
  const b = blockStartingAt(tree, start);
  const t = blockAtLine(tree, targetLine);
  if (!b || !t || b.kind === "frontmatter" || t.kind === "frontmatter" && where === "before") return { text, line: start };
  const insertBefore = where === "before" ? t.start : t.end + 1;
  if (insertBefore >= b.start && insertBefore <= b.end + 1) return { text, line: start };
  const lines = tree.lines.slice();
  const chunk = reindent(lines.slice(b.start, b.end + 1), t.indent - b.indent);
  lines.splice(b.start, chunk.length);
  let idx = insertBefore > b.end ? insertBefore - chunk.length : insertBefore;
  const removed = closeHole(lines, b.start);
  if (removed >= 0 && idx > removed) idx -= 1;
  lines.splice(idx, 0, ...chunk);
  idx += ensureGaps(lines, idx, chunk.length, b.kind === "list");
  return { text: join(lines), line: idx };
}

/** 같은 층의 앞(-1)·뒤(+1) 블록과 자리 바꾸기 */
export function moveBlockBy(text, start, dir) {
  const tree = parseBlocks(text);
  const b = blockStartingAt(tree, start);
  if (!b) return { text, line: start };
  const sib = siblingsOf(tree, b).filter((x) => x.kind !== "frontmatter");
  const k = sib.indexOf(b);
  const other = sib[k + dir];
  if (!other) return { text, line: start };
  // 아래로는 other.start 기준 — other.end 는 하위 항목 줄이라 그 하위 블록 뒤(한 층 안)로 들어간다
  return moveBlock(text, start, other.start, dir < 0 ? "before" : "after");
}

export function duplicateBlock(text, start) {
  const tree = parseBlocks(text);
  const b = blockStartingAt(tree, start);
  if (!b || b.kind === "frontmatter") return { text, line: start };
  const lines = tree.lines.slice();
  const chunk = lines.slice(b.start, b.end + 1);
  let at = b.end + 1;
  lines.splice(at, 0, ...chunk);
  at += ensureGaps(lines, at, chunk.length, b.kind === "list");
  return { text: join(lines), line: at };
}

export function deleteBlock(text, start) {
  const tree = parseBlocks(text);
  const b = blockStartingAt(tree, start);
  if (!b) return { text, line: start };
  const lines = tree.lines.slice();
  lines.splice(b.start, b.end - b.start + 1);
  closeHole(lines, b.start);
  if (!lines.length) lines.push("");
  return { text: join(lines), line: Math.min(b.start, lines.length - 1) };
}

// ---------- 다른 블록으로 바꾸기(접두어만) ----------

export const TURN_INTO = [
  { id: "text", ko: "본문", prefix: "" },
  { id: "h1", ko: "제목 1", prefix: "# " },
  { id: "h2", ko: "제목 2", prefix: "## " },
  { id: "h3", ko: "제목 3", prefix: "### " },
  { id: "todo", ko: "할 일 목록", prefix: "- [ ] " },
  { id: "bullet", ko: "글머리 기호 목록", prefix: "- " },
  { id: "number", ko: "번호 매기기 목록", prefix: "1. " },
  { id: "quote", ko: "인용", prefix: "> ", quote: true },
  { id: "callout", ko: "콜아웃", prefix: "> [!note] ", quote: true },
  { id: "toggle", ko: "토글", prefix: "> [!note]- ", quote: true },
];
const PREFIX_RE = /^( *)(#{1,6}[ \t]+|(?:[-*+]|\d{1,9}[.)])[ \t]+(?:\[[ xX]\][ \t]+)?|> ?(?:\[![\w-]+(?:\|[^\]\n]*)?\][+-]?[ \t]*)?)?(.*)$/;

/** 지금 블록이 무엇인지(바꾸기 메뉴의 ✓ 용) */
export function blockType(b) {
  if (!b) return null;
  if (b.kind === "heading") return b.level <= 3 ? "h" + b.level : "h3";
  if (b.kind === "list") return b.sub;
  if (b.kind === "callout") return b.fold === "-" || b.fold === "+" ? "toggle" : "callout";
  if (b.kind === "quote") return "quote";
  if (b.kind === "paragraph") return "text";
  return null;
}
export const canTurn = (b) => !!b && ["heading", "list", "callout", "quote", "paragraph"].includes(b.kind);

export function turnInto(text, start, id) {
  const tree = parseBlocks(text);
  const b = blockStartingAt(tree, start);
  const to = TURN_INTO.find((x) => x.id === id);
  if (!b || !to || !canTurn(b)) return { text, line: start };
  const lines = tree.lines.slice();
  const fromQuote = b.kind === "quote" || b.kind === "callout";
  const last = b.kind === "list" || b.kind === "heading" ? b.start : b.end;
  for (let i = b.start; i <= last; i++) {
    let l = lines[i];
    if (i === b.start) {
      const m = PREFIX_RE.exec(l);
      l = m[1] + to.prefix + m[3];
    } else {
      if (fromQuote) l = l.replace(/^ {0,3}> ?/, "");
      if (to.quote) l = "> " + l;
    }
    lines[i] = l;
  }
  return { text: join(lines), line: b.start };
}

// ---------- 토글·콜아웃 접기 ----------

/** 접기 표시(-/+)를 바꾼 줄. 접을 수 없는 줄이면 null */
export function toggleFoldLine(lineText) {
  const c = CALLOUT_RE.exec(lineText);
  if (!c || !c[3]) return null;
  return c[1] + (c[3] === "-" ? "+" : "-") + lineText.slice(c[1].length + 1);
}

// ---------- 열 ----------

/** 열 몸통 줄마다 열 경계(---col---)인지 — 안쪽 코드 펜스 안의 줄은 글 그대로(CommonMark 4.5) */
export function colSeps(lines) {
  let fence = null;
  return lines.map((l) => {
    const m = /^ {0,3}(`{3,}|~{3,})(.*)$/.exec(l);
    if (fence) {
      if (m && m[1][0] === fence[0] && m[1].length >= fence.length && !m[2].trim()) fence = null;
      return false;
    }
    if (m && !(m[1][0] === "`" && m[2].includes("`"))) { fence = m[1]; return false; }
    return COL_SEP.test(l);
  });
}

/** ```columns 펜스 안 글 → 열 글 배열 */
export function splitColumns(body) {
  const cols = [[]];
  const ls = String(body).split("\n"), seps = colSeps(ls);
  ls.forEach((l, i) => { if (seps[i]) cols.push([]); else cols[cols.length - 1].push(l); });
  return cols.map((c) => c.join("\n").replace(/^\n+|\n+$/g, ""));
}

// ---------- `/` 메뉴 ----------

// before + (커서) + after 를 넣는다. kind: line(줄 접두어) · block(여러 줄 덩어리, 위에 빈 줄 필요)
export const SLASH_ITEMS = [
  { id: "text", ko: "본문", en: "Text", keys: "text paragraph plain 문단 글", kind: "line", before: "", after: "", icon: "T" },
  { id: "h1", ko: "제목 1", en: "Heading 1", keys: "h1 heading1 title 큰 제목", kind: "line", before: "# ", after: "", icon: "H1" },
  { id: "h2", ko: "제목 2", en: "Heading 2", keys: "h2 heading2 subtitle 중간 제목", kind: "line", before: "## ", after: "", icon: "H2" },
  { id: "h3", ko: "제목 3", en: "Heading 3", keys: "h3 heading3 작은 제목", kind: "line", before: "### ", after: "", icon: "H3" },
  { id: "todo", ko: "할 일 목록", en: "To-do list", keys: "todo task checkbox check 체크 상자", kind: "line", before: "- [ ] ", after: "", icon: "☐", list: true },
  { id: "bullet", ko: "글머리 기호 목록", en: "Bulleted list", keys: "bullet ul list unordered 목록", kind: "line", before: "- ", after: "", icon: "•", list: true },
  { id: "number", ko: "번호 매기기 목록", en: "Numbered list", keys: "number numbered ol ordered 번호", kind: "line", before: "1. ", after: "", icon: "1.", list: true },
  { id: "quote", ko: "인용", en: "Quote", keys: "quote blockquote 인용문", kind: "line", before: "> ", after: "", icon: "❝" },
  { id: "callout", ko: "콜아웃", en: "Callout", keys: "callout note admonition 알림 메모", kind: "line", before: "> [!note] ", after: "", icon: "!" },
  { id: "toggle", ko: "토글", en: "Toggle", keys: "toggle collapse fold details 접기 펼치기", kind: "line", before: "> [!note]+ ", after: "\n> ", icon: "▸" },
  { id: "code", ko: "코드", en: "Code", keys: "code codeblock fence 코드 블록", kind: "block", before: "```\n", after: "\n```", icon: "</>" },
  { id: "divider", ko: "구분선", en: "Divider", keys: "divider hr line rule separator 줄", kind: "block", before: "---\n", after: "", icon: "—" },
  { id: "table", ko: "표", en: "Table", keys: "table grid 테이블", kind: "block", before: "| 열 1 | 열 2 |\n| --- | --- |\n| ", after: " |  |", icon: "▦" },
  { id: "columns", ko: "열", en: "Columns", keys: "columns column layout 단 나란히", kind: "block", before: "```columns\n", after: "\n---col---\n\n```", icon: "▥" },
  { id: "db", ko: "DB 보기", en: "Database view", keys: "database db table board calendar gallery 데이터베이스 보드 달력", kind: "block", before: "```odb\nsource: '", after: "'\nview: table\ncolumns: ['@name']\n```", icon: "▤" },
];

const CHO = "ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ";
export function chosung(s) {
  let out = "";
  for (const ch of String(s)) {
    const c = ch.charCodeAt(0);
    out += c >= 0xac00 && c <= 0xd7a3 ? CHO[Math.floor((c - 0xac00) / 588)] : ch;
  }
  return out;
}
const norm = (s) => String(s).toLowerCase().replace(/\s+/g, "");

/** 한글 이름·영문 이름·별칭·초성으로 고른다. 앞에서 맞는 것 먼저 */
export function filterSlash(query, items = SLASH_ITEMS) {
  const q = norm(query);
  if (!q) return items.slice();
  const scored = [];
  items.forEach((it, k) => {
    const names = [it.ko, it.en, ...it.keys.split(" ")].map(norm);
    let score = -1;
    if (names.some((n) => n.startsWith(q))) score = 0;
    else if (names.some((n) => n.includes(q))) score = 1;
    else if (/^[ㄱ-ㅎ]+$/.test(q) && norm(chosung(it.ko)).includes(q)) score = 2;
    if (score >= 0) scored.push([score, k, it]);
  });
  return scored.sort((a, b) => a[0] - b[0] || a[1] - b[1]).map((x) => x[2]);
}

/** 커서 앞 글에서 `/검색어` 찾기(줄 처음 또는 공백 뒤). 돌려줌 {col(/ 자리), query} 또는 null */
export function slashQuery(beforeCursor) {
  const m = /(^|\s)\/([^\s/]{0,24})$/.exec(beforeCursor);
  return m ? { col: m.index + m[1].length, query: m[2] } : null;
}

/**
 * `/검색어` 를 고른 블록 md 로 바꾸는 변경 하나.
 * line: {text, from(줄 시작 위치)}, prevText: 윗줄 글(없으면 ""), col·endCol: `/` 와 검색어 끝(줄 안 위치)
 * 돌려줌 {from, to, insert, cursor}(문서 위치)
 */
export function slashEdit(line, prevText, col, endCol, item) {
  const rest = line.text.slice(0, col) + line.text.slice(endCol);
  const indent = /^ */.exec(line.text)[0];
  const body = rest.trim();
  if (!body) {
    // 빈 줄: 그 줄을 블록으로
    const gap = item.kind === "block" && prevText.trim() ? "\n" : "";
    const ins = indent + gap + item.before;
    const insert = ins + item.after.replace(/\n/g, "\n" + indent);
    return { from: line.from, to: line.from + line.text.length, insert, cursor: line.from + ins.length };
  }
  // 글이 있는 줄: 지우고 바로 아래에 새 블록(목록 줄 아래 목록이면 붙여서, 그 밖은 빈 줄 하나 띄워)
  const keepRest = rest.replace(/[ \t]+$/, "");
  const sameList = item.list && LIST_RE.test(line.text);
  const gap = sameList ? "\n" : "\n\n";
  const ind = sameList ? indent : "";
  const head = keepRest + gap + ind + item.before;
  return { from: line.from, to: line.from + line.text.length, insert: head + item.after.replace(/\n/g, "\n" + ind), cursor: line.from + head.length };
}

// ---------- @멘션 ----------

export function mentionQuery(beforeCursor) {
  const m = /(^|[\s(])@([^\s@\[\]]{0,40})$/.exec(beforeCursor);
  return m ? { col: m.index + m[1].length, query: m[2] } : null;
}

/** 날짜 고르기: 오늘·내일(·어제). now 는 시험용 */
export function mentionDates(query, now = new Date()) {
  const day = (n) => ymd(new Date(now.getFullYear(), now.getMonth(), now.getDate() + n));
  const all = [
    { label: "오늘", en: "today", date: day(0) },
    { label: "내일", en: "tomorrow", date: day(1) },
    { label: "어제", en: "yesterday", date: day(-1) },
  ];
  const q = norm(query);
  return all.filter((d) => !q || norm(d.label).startsWith(q) || d.en.startsWith(q) || d.date.startsWith(q) || norm(chosung(d.label)).startsWith(q));
}

/** `@검색어` 를 [[대상]] 로 바꾸는 변경 */
export function mentionEdit(lineFrom, col, endCol, target) {
  const insert = `[[${target}]]`;
  return { from: lineFrom + col, to: lineFrom + endCol, insert, cursor: lineFrom + col + insert.length };
}

/** 두 글의 다른 곳만 바꾸는 변경 하나(되돌리기 단위를 작게) */
export function minimalChange(a, b) {
  let s = 0;
  const n = Math.min(a.length, b.length);
  while (s < n && a.charCodeAt(s) === b.charCodeAt(s)) s++;
  let e = 0;
  while (e < n - s && a.charCodeAt(a.length - 1 - e) === b.charCodeAt(b.length - 1 - e)) e++;
  return { from: s, to: a.length - e, insert: b.slice(s, b.length - e) };
}
