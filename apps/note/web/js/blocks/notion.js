// 3차 B 노션식 블록 모델(순수 함수 — DOM·CodeMirror 없음, node 시험에서 그대로 쓴다).
// 줄 끝 숨은 표시 {.red} {.bg-blue} {.page} {.w-50 .center} 읽기·쓰기, 넓힌 '바꾸기'(코드·토글 제목·페이지),
// 여러 블록 옮기기·복제·삭제·바꾸기·색, 콜아웃 아이콘(> [!note|💡]), 목차·할 일 진행도 계산.
// 파일은 언제나 보통 md — Obsidian 에서 열어도 본문이 읽히게 표시는 줄 끝 짧은 글자만 쓴다(SPEC 3차 7·20).
import { parseBlocks, blockStartingAt, turnInto, TURN_INTO, blockType } from "./model.js";

// ---------- 노션 10색 ----------
export const NC_COLORS = [
  { id: "default", ko: "기본" }, { id: "gray", ko: "회색" }, { id: "brown", ko: "갈색" }, { id: "orange", ko: "주황" }, { id: "yellow", ko: "노랑" },
  { id: "green", ko: "초록" }, { id: "blue", ko: "파랑" }, { id: "purple", ko: "보라" }, { id: "pink", ko: "분홍" }, { id: "red", ko: "빨강" },
];
const COLOR_IDS = new Set(NC_COLORS.map((c) => c.id).filter((c) => c !== "default"));
const KIND_TOKENS = new Set(["page", "bookmark", "file"]);
const ALIGN_TOKENS = new Set(["left", "center", "right"]);
const WIDTH_TOKENS = new Set(["w-25", "w-50", "w-75", "w-100"]);

/** 아는 표시 글자인가(모르는 {.x} 는 본문으로 둔다) */
export function knownToken(t) {
  if (COLOR_IDS.has(t)) return true;
  if (t.startsWith("bg-") && COLOR_IDS.has(t.slice(3))) return true;
  return KIND_TOKENS.has(t) || ALIGN_TOKENS.has(t) || WIDTH_TOKENS.has(t);
}

// 줄 끝 { .a .b } — 뒤에 블록 id(^id)가 있어도 된다
const MARK_RE = /(^|[ \t]+)\{(\.[a-z0-9-]+(?:[ \t]+\.[a-z0-9-]+)*)\}(?=[ \t]*(?:\^[A-Za-z0-9-]+)?[ \t]*$)/;

/**
 * 줄 끝 표시 읽기. 돌려줌 {from, to(줄 안 위치, 앞 공백 포함), tokens, fg, bg, kind, align, width} 또는 null.
 * 아는 글자가 하나라도 아니면 표시로 보지 않는다.
 */
export function parseMarks(line) {
  const s = String(line);
  const m = MARK_RE.exec(s);
  if (!m) return null;
  const tokens = m[2].split(/[ \t]+/).map((t) => t.slice(1));
  if (!tokens.every(knownToken)) return null;
  const out = { from: m.index, to: m.index + m[0].length, tokens, fg: null, bg: null, kind: null, align: null, width: null };
  for (const t of tokens) {
    if (COLOR_IDS.has(t)) out.fg = t;
    else if (t.startsWith("bg-")) out.bg = t.slice(3);
    else if (KIND_TOKENS.has(t)) out.kind = t;
    else if (ALIGN_TOKENS.has(t)) out.align = t;
    else if (WIDTH_TOKENS.has(t)) out.width = t;
  }
  return out;
}

/** 표시를 뺀 줄(읽기 화면·내보내기용). 돌려줌 {text, marks|null} */
export function stripMarks(line) {
  const s = String(line);
  const m = parseMarks(s);
  if (!m) return { text: s, marks: null };
  return { text: s.slice(0, m.from) + s.slice(m.to), marks: m };
}

const markText = (tokens) => "{" + tokens.map((t) => "." + t).join(" ") + "}";

/** 표시 글자 목록을 줄에 다시 쓴다(빈 목록이면 표시를 지운다). ^id 앞에 둔다 */
export function writeMarks(line, tokens) {
  const s = String(line);
  const m = parseMarks(s);
  let head = m ? s.slice(0, m.from) : s, tail = m ? s.slice(m.to) : "";
  if (!m) {
    const id = /([ \t]+\^[A-Za-z0-9-]+[ \t]*)$/.exec(s);
    if (id) { head = s.slice(0, id.index); tail = id[1]; }
  }
  head = head.replace(/[ \t]+$/, "");
  const order = (t) => (COLOR_IDS.has(t) ? 0 : t.startsWith("bg-") ? 1 : KIND_TOKENS.has(t) ? 2 : WIDTH_TOKENS.has(t) ? 3 : 4);
  const uniq = [...new Set(tokens)].filter(knownToken).sort((a, b) => order(a) - order(b));
  if (!uniq.length) return head + tail;
  return head + (head ? " " : "") + markText(uniq) + tail;
}

/** 줄의 글자색·배경색 바꾸기. fg·bg: 색 id, "default" 는 지움, undefined 는 그대로 */
export function setLineColor(line, { fg, bg } = {}) {
  const m = parseMarks(line);
  let tokens = m ? m.tokens.slice() : [];
  if (fg !== undefined) { tokens = tokens.filter((t) => !COLOR_IDS.has(t)); if (fg && fg !== "default") tokens.push(fg); }
  if (bg !== undefined) { tokens = tokens.filter((t) => !t.startsWith("bg-")); if (bg && bg !== "default") tokens.push("bg-" + bg); }
  return writeMarks(line, tokens);
}

/** 블록(시작 줄들)의 색 바꾸기 → 새 글. 표시는 블록 첫 줄(펜스는 여는 줄) 끝에 단다 */
export function colorBlocks(text, starts, color) {
  const tree = parseBlocks(text);
  const lines = tree.lines.slice();
  for (const s of starts) {
    const b = blockStartingAt(tree, s);
    if (!b || b.kind === "frontmatter" || b.kind === "hr") continue;
    lines[b.start] = setLineColor(lines[b.start], color);
  }
  return lines.join("\n");
}

/** 줄의 지금 색(메뉴 ✓ 용) */
export function lineColor(line) { const m = parseMarks(line); return { fg: m ? m.fg : null, bg: m ? m.bg : null }; }

// ---------- 넓힌 바꾸기 ----------

export const TURN_INTO_EX = [
  { id: "text", ko: "본문", key: "0" },
  { id: "h1", ko: "제목 1", key: "1" },
  { id: "h2", ko: "제목 2", key: "2" },
  { id: "h3", ko: "제목 3", key: "3" },
  { id: "todo", ko: "할 일 목록", key: "4" },
  { id: "bullet", ko: "글머리 기호 목록", key: "5" },
  { id: "number", ko: "번호 매기기 목록", key: "6" },
  { id: "toggle", ko: "토글 목록", key: "7" },
  { id: "code", ko: "코드", key: "8" },
  { id: "page", ko: "페이지(카드 링크)", key: "9" },
  { id: "toggle-h1", ko: "토글 제목 1" },
  { id: "toggle-h2", ko: "토글 제목 2" },
  { id: "toggle-h3", ko: "토글 제목 3" },
  { id: "quote", ko: "인용" },
  { id: "callout", ko: "콜아웃" },
];
/** Ctrl+Alt+숫자 → 바꿀 블록 id (노션과 같은 자리) */
export const CTRL_ALT_DIGIT = Object.fromEntries(TURN_INTO_EX.filter((t) => t.key).map((t) => [t.key, t.id]));

export const TOGGLE_HEADINGS = { "toggle-h1": 1, "toggle-h2": 2, "toggle-h3": 3 };

/** 블록 종류(넓힌 메뉴의 ✓ 용) */
export function blockTypeEx(b, lines) {
  if (!b) return null;
  if (b.kind === "code") return "code";
  if (b.kind === "callout" && TOGGLE_HEADINGS[b.callout]) return b.callout;
  if (b.kind === "paragraph" && lines && b.start === b.end) { const mk = parseMarks(lines[b.start]); if (mk && mk.kind === "page") return "page"; }
  return blockType(b);
}
export const canTurnEx = (b) => !!b && ["heading", "list", "callout", "quote", "paragraph", "code"].includes(b.kind);

const LIST_HEAD = /^( *)(?:[-*+]|\d{1,9}[.)])[ \t]+(?:\[[ xX]\][ \t]+)?/;
const QUOTE_HEAD = /^ {0,3}> ?(?:\[![\w-]+(?:\|[^\]]*)?\][+-]?[ \t]*)?/;
const HEAD_HEAD = /^ {0,3}#{1,6}[ \t]+/;

/** 블록 본문 줄(접두어·펜스를 뺀 글) */
function bodyLines(b, lines) {
  if (b.kind === "code") {
    return lines.slice(b.start + 1, b.closed ? b.end : b.end + 1);
  }
  const out = [];
  for (let i = b.start; i <= (b.kind === "list" || b.kind === "heading" ? b.start : b.end); i++) {
    let l = lines[i];
    if (b.kind === "quote" || b.kind === "callout") l = l.replace(i === b.start ? QUOTE_HEAD : /^ {0,3}> ?/, "");
    else if (i === b.start) l = l.replace(LIST_HEAD, "$1").replace(HEAD_HEAD, "");
    out.push(l);
  }
  return out;
}

/**
 * 블록 하나 바꾸기(넓힌 범위). 모델의 접두어 바꾸기에 코드·토글 제목·페이지를 더한다. 색 표시는 첫 줄 끝에 그대로 둔다.
 * 돌려줌 {text, line}
 */
export function turnIntoEx(text, start, id) {
  const tree = parseBlocks(text);
  const b = blockStartingAt(tree, start);
  if (!b || !canTurnEx(b)) return { text, line: start };
  const lines = tree.lines.slice();
  const ind = " ".repeat(b.indent);
  const lastLine = b.kind === "list" || b.kind === "heading" ? b.start : b.end;
  // 코드 → 다른 것: 펜스를 벗겨 문단으로 만든 뒤 다시 바꾼다
  if (b.kind === "code") {
    if (id === "code") return { text, line: start };
    const mk = parseMarks(lines[b.start]);
    const body = bodyLines(b, lines).map((l) => l.trim()).filter(Boolean);
    const rep = [ind + (body[0] || "글") + (mk ? " " + markText(mk.tokens) : ""), ...body.slice(1).map((l) => ind + l)];
    lines.splice(b.start, b.end - b.start + 1, ...rep);
    const t2 = lines.join("\n");
    return id === "text" ? { text: t2, line: b.start } : turnIntoEx(t2, b.start, id);
  }
  if (id === "code") {
    const raw = bodyLines(b, lines);
    const mk = parseMarks(raw[0]);
    if (mk) raw[0] = raw[0].slice(0, mk.from) + raw[0].slice(mk.to);
    // 펜스는 안의 가장 긴 백틱 줄보다 길게(CommonMark 4.5) — 같은 길이면 안의 ``` 가 코드를 닫는다
    const fence = "`".repeat(Math.max(3, ...raw.flatMap((l) => (l.match(/`+/g) || []).map((x) => x.length + 1))));
    const rep = [ind + fence + (mk ? " " + markText(mk.tokens) : ""), ...raw.map((l) => ind + l.trim()), ind + fence];
    lines.splice(b.start, lastLine - b.start + 1, ...rep);
    return { text: lines.join("\n"), line: b.start };
  }
  if (id === "page") {
    const raw = bodyLines(b, lines).join(" ").trim();
    const mk = parseMarks(raw);
    const title = (mk ? raw.slice(0, mk.from) + raw.slice(mk.to) : raw).replace(/^\[\[|\]\]$/g, "").replace(/[\[\]|#^]/g, "").trim() || "새 페이지";
    lines.splice(b.start, lastLine - b.start + 1, writeMarks(ind + `[[${title}]]`, [...(mk ? mk.tokens.filter((t) => t !== "page") : []), "page"]));
    return { text: lines.join("\n"), line: b.start };
  }
  // 아이콘·토글 제목 콜아웃: 모델 정규식이 [!x|y] 를 모르므로 머리를 먼저 다룬다
  if (b.kind === "callout") {
    const l = lines[b.start];
    const m = /^( {0,3}> ?\[!)([\w-]+)(\|[^\]]*)?\]([+-]?)/.exec(l);
    if (m && (m[3] || TOGGLE_HEADINGS[m[2]] || TOGGLE_HEADINGS[id])) {
      const rest = l.slice(m[0].length);
      const plainKind = TOGGLE_HEADINGS[m[2]] ? "note" : m[2];
      if (TOGGLE_HEADINGS[id]) { lines[b.start] = m[1] + id + (m[3] || "") + "]" + (m[4] || "+") + rest; return { text: lines.join("\n"), line: b.start }; }
      if (id === "toggle") { lines[b.start] = m[1] + plainKind + (m[3] || "") + "]" + (m[4] || "+") + rest; return { text: lines.join("\n"), line: b.start }; }
      if (id === "callout") { lines[b.start] = m[1] + plainKind + (m[3] || "") + "]" + rest; return { text: lines.join("\n"), line: b.start }; }
      lines[b.start] = m[1] + "note]" + m[4] + rest;
      return turnInto(lines.join("\n"), start, id);
    }
  }
  if (TOGGLE_HEADINGS[id]) {
    // 토글 제목 = 콜아웃 > [!toggle-hN]+ 제목 (Obsidian 에서는 접히는 알림으로 읽힌다)
    const r = turnInto(text, start, "toggle");
    const l2 = r.text.split("\n");
    const fold = /^( {0,3}> ?\[!)[\w-]+((?:\|[^\]]*)?\])([+-]?)/.exec(l2[r.line]);
    if (fold) l2[r.line] = fold[1] + id + fold[2] + (fold[3] || "+") + l2[r.line].slice(fold[0].length);
    return { text: l2.join("\n"), line: r.line };
  }
  if (!TURN_INTO.some((t) => t.id === id)) return { text, line: start };
  return turnInto(text, start, id);
}

// ---------- 여러 블록(맨 위 층) ----------

/** 줄 범위 [a, b] 와 겹치는 맨 위 층 블록들(머리말 뺌) */
export function topBlocksIn(text, a, b) {
  const tree = parseBlocks(text);
  const lo = Math.min(a, b), hi = Math.max(a, b);
  return tree.blocks.filter((x) => x.kind !== "frontmatter" && x.end >= lo && x.start <= hi);
}

function pickIdx(blocks, starts) {
  return [...new Set(starts.map((s) => blocks.findIndex((x) => x.start === s)).filter((k) => k >= 0))].sort((a, b) => a - b);
}

/**
 * 맨 위 층 블록들을 order(블록 번호 배열) 순서로 다시 늘어놓는다. 블록 사이는 빈 줄 하나(목록끼리는 붙임).
 * 머리말·첫 블록 앞·마지막 블록 뒤 줄은 그대로. 돌려줌 {lines, starts(order 자리마다 새 시작 줄)}
 */
function relayout(tree, blocks, order, span = blocks) {
  const first = span[0].start, last = span[span.length - 1].end;
  const out = tree.lines.slice(0, first);
  const starts = [];
  order.forEach((k, i) => {
    if (i > 0 && !(blocks[k].kind === "list" && blocks[order[i - 1]].kind === "list")) out.push("");
    starts.push(out.length);
    // push(...큰 배열) 은 인자 수 한도(스택)를 넘으므로 하나씩 넣는다
    for (let j = blocks[k].start; j <= blocks[k].end; j++) out.push(tree.lines[j]);
  });
  for (let j = last + 1; j < tree.lines.length; j++) out.push(tree.lines[j]);
  return { lines: out, starts };
}

/** 고른 맨 위 층 블록들(이어진 것)을 위(-1)·아래(+1)로 한 칸. 돌려줌 {text, starts(새 시작 줄)} */
export function moveBlocks(text, starts, dir) {
  const tree = parseBlocks(text);
  const blocks = tree.blocks.filter((x) => x.kind !== "frontmatter");
  const idx = pickIdx(blocks, starts);
  if (!idx.length) return { text, starts };
  const lo = idx[0], hi = idx[idx.length - 1];
  if ((dir < 0 && lo === 0) || (dir > 0 && hi === blocks.length - 1)) return { text, starts };
  const order = blocks.map((_, k) => k);
  if (dir < 0) { const [x] = order.splice(lo - 1, 1); order.splice(hi, 0, x); }
  else { const [x] = order.splice(hi + 1, 1); order.splice(lo, 0, x); }
  const r = relayout(tree, blocks, order);
  const picked = new Set(idx);
  return { text: r.lines.join("\n"), starts: order.map((k, i) => (picked.has(k) ? r.starts[i] : -1)).filter((x) => x >= 0) };
}

/** 고른 블록들을 그 아래에 한 벌 더. 돌려줌 {text, starts(복제본 시작 줄)} */
export function duplicateBlocks(text, starts) {
  const tree = parseBlocks(text);
  const blocks = tree.blocks.filter((x) => x.kind !== "frontmatter");
  const idx = pickIdx(blocks, starts);
  if (!idx.length) return { text, starts };
  const order = [];
  blocks.forEach((_, k) => { order.push(k); if (k === idx[idx.length - 1]) for (const j of idx) order.push(-1 - j); });
  const ext = blocks.slice();
  const ord = order.map((k) => (k >= 0 ? k : ext.push(blocks[-1 - k]) - 1));
  const r = relayout(tree, ext, ord, blocks);
  return { text: r.lines.join("\n"), starts: ord.map((k, i) => (k >= blocks.length ? r.starts[i] : -1)).filter((x) => x >= 0) };
}

/** 고른 블록들 지우기. 돌려줌 {text, line(지운 자리)} */
export function deleteBlocks(text, starts) {
  const tree = parseBlocks(text);
  const blocks = tree.blocks.filter((x) => x.kind !== "frontmatter");
  const idx = pickIdx(blocks, starts);
  if (!idx.length) return { text, line: 0 };
  const keep = blocks.map((_, k) => k).filter((k) => !idx.includes(k));
  if (!keep.length) {
    const lines = tree.lines.slice(0, blocks[0].start);
    if (!lines.length || lines[lines.length - 1] !== "") lines.push("");
    return { text: lines.join("\n"), line: lines.length - 1 };
  }
  const r = relayout(tree, blocks, keep);
  const after = keep.findIndex((k) => k > idx[0]);
  return { text: r.lines.join("\n"), line: after >= 0 ? r.starts[after] : r.starts[r.starts.length - 1] };
}

/** 고른 블록들 모두 바꾸기(아래부터). 돌려줌 {text, starts} — 바꿀 수 없는 블록은 건너뛴다 */
export function turnBlocks(text, starts, id) {
  let lines = String(text).split("\n");
  const sorted = [...new Set(starts)].sort((a, b) => b - a);
  let out = []; // 아래 것부터 바뀐 시작 줄(위에서 줄 수가 바뀌면 함께 민다)
  for (const s of sorted) {
    const before = lines.join("\n");
    const b = blockStartingAt(parseBlocks(before), s);
    if (!b) continue;
    const r = turnIntoEx(before, s, id);
    const next = r.text.split("\n");
    const delta = next.length - lines.length;
    lines = next;
    let at = r.line;
    const end = b.end + delta;
    out = out.map((x) => x + delta);
    // 목록 항목끼리는 붙어 있어 목록이 아닌 것으로 바꾸면 이웃과 한 블록(문단·인용 이어 쓰기)이 된다 — 앞뒤에 빈 줄
    if (r.text !== before && blockStartingAt(parseBlocks(r.text), at)?.kind !== "list") {
      if (end + 1 < lines.length && lines[end + 1].trim()) { lines.splice(end + 1, 0, ""); out = out.map((x) => x + 1); }
      if (at > 0 && lines[at - 1].trim()) { lines.splice(at, 0, ""); at++; out = out.map((x) => x + 1); }
    }
    out.push(at);
  }
  return { text: lines.join("\n"), starts: out.sort((a, b) => a - b) };
}

// ---------- 콜아웃 아이콘 ----------

const CALLOUT_ICON_RE = /^( {0,3}> ?\[!)([\w-]+)(?:\|([^\]]*))?(\][+-]?)/;

/** 콜아웃 머리 줄의 아이콘(없으면 null) */
export function calloutIcon(line) {
  const m = CALLOUT_ICON_RE.exec(String(line));
  return m && m[3] ? m[3] : null;
}

/** 콜아웃 머리 줄에 아이콘 달기(빈 글이면 뗀다). 머리가 아니면 null */
export function setCalloutIcon(line, icon) {
  const s = String(line);
  const m = CALLOUT_ICON_RE.exec(s);
  if (!m) return null;
  const clean = Array.from(String(icon || "").replace(/[\]\[|\n\r]/g, "").trim()).slice(0, 16).join(""); // 코드 포인트 단위(서로게이트 쌍을 가르지 않음)
  return m[1] + m[2] + (clean ? "|" + clean : "") + m[4] + s.slice(m[0].length);
}

// ---------- 목차·진행도 ----------

const cleanTitle = (s) => stripMarks(s).text.replace(/[ \t]+\^[A-Za-z0-9-]+[ \t]*$/, "").replace(/[ \t]+#+[ \t]*$/, "").trim();

/** 목차: 펜스·머리말 밖 # 제목(1~3) + 토글 제목. [{level, text, line}] — 표시({.red})·^id 는 뺀다 */
export function tocEntries(text) {
  const tree = parseBlocks(text);
  const out = [];
  const walk = (list) => {
    for (const b of list) {
      if (b.kind === "heading" && b.level <= 3) out.push({ level: b.level, text: cleanTitle(tree.lines[b.start].replace(/^ {0,3}#{1,6}[ \t]*/, "")), line: b.start });
      else if (b.kind === "callout" && TOGGLE_HEADINGS[b.callout]) {
        const t = tree.lines[b.start].replace(/^ {0,3}> ?\[![\w-]+(?:\|[^\]]*)?\][+-]?[ \t]*/, "");
        out.push({ level: TOGGLE_HEADINGS[b.callout], text: cleanTitle(t), line: b.start });
      }
      if (b.children.length) walk(b.children);
    }
  };
  walk(tree.blocks);
  return out;
}

/** 할 일 진행도: 펜스 밖 - [ ] / - [x] 수 (인용·콜아웃 안 포함). {done, total} */
export function taskProgress(text) {
  const tree = parseBlocks(text);
  const skip = new Array(tree.lines.length).fill(false);
  const walk = (list) => { for (const b of list) { if (["code", "db", "columns", "frontmatter", "math"].includes(b.kind)) for (let i = b.start; i <= b.end; i++) skip[i] = true; walk(b.children); } };
  walk(tree.blocks);
  let done = 0, total = 0;
  tree.lines.forEach((l, i) => {
    if (skip[i]) return;
    const m = /^ *(?:> ?)*[ \t]*(?:[-*+]|\d{1,9}[.)])[ \t]+\[([ xX])\]/.exec(l);
    if (m) { total++; if (m[1] !== " ") done++; }
  });
  return { done, total };
}

// ---------- 카드 줄 ----------

const IMG_RE = /\.(png|jpe?g|gif|webp|svg|bmp|avif)$/i;

/**
 * 한 줄 카드(끼움·그림·파일·페이지 링크·북마크) 읽기. 줄 전체가 링크 하나(+ 표시)일 때만.
 * 돌려줌 {type:'embed'|'image'|'file'|'page'|'bookmark', target, sub, title, url, marks} 또는 null
 */
export function cardOf(line) {
  const { text, marks } = stripMarks(line);
  const t = text.trim();
  let m;
  if ((m = /^!\[\[([^\[\]\n|#]+)(?:#([^\[\]\n|]*))?(?:\|([^\[\]\n]*))?\]\]$/.exec(t))) {
    const target = m[1].trim();
    if (marks && marks.kind === "file") return { type: "file", target, title: target.split("/").pop(), marks };
    if (IMG_RE.test(target)) return { type: "image", target, title: m[3] || "", marks };
    if (/\.[a-z0-9]{1,5}$/i.test(target) && !/\.(md|canvas)$/i.test(target)) return { type: "file", target, sub: m[2] || "", title: target.split("/").pop(), marks };
    return { type: "embed", target, sub: m[2] || "", marks };
  }
  if (!marks) return null;
  if (marks.kind === "page" && (m = /^\[\[([^\[\]\n|#]+)(?:#[^\[\]\n|]*)?(?:\|([^\[\]\n]*))?\]\]$/.exec(t))) return { type: "page", target: m[1].trim(), title: (m[2] || m[1]).trim(), marks };
  if (marks.kind === "bookmark") {
    if ((m = /^\[([^\[\]\n]*)\]\((\S+?)\)$/.exec(t))) return { type: "bookmark", title: m[1].trim(), url: m[2], marks };
    if ((m = /^<?(https?:\/\/[^\s<>]+?)>?$/.exec(t))) return { type: "bookmark", title: "", url: m[1], marks };
  }
  return null;
}

/** 북마크 카드에 보일 주소 조각(바깥에 접속하지 않는다). http·https 만 */
export function bookmarkParts(url) {
  const m = /^(https?):\/\/([^/?#\s]+)([^\s]*)$/i.exec(String(url || ""));
  if (!m) return null;
  return { scheme: m[1].toLowerCase(), host: m[2].toLowerCase(), path: m[3] || "/" };
}

// ---------- 새 블록(/ 메뉴 더하기) ----------

export const SLASH_ITEMS_3 = [
  { id: "toggle-h1", ko: "토글 제목 1", en: "Toggle heading 1", keys: "toggle heading h1 접기 제목", kind: "line", before: "> [!toggle-h1]+ ", after: "\n> ", icon: "▸1" },
  { id: "toggle-h2", ko: "토글 제목 2", en: "Toggle heading 2", keys: "toggle heading h2 접기 제목", kind: "line", before: "> [!toggle-h2]+ ", after: "\n> ", icon: "▸2" },
  { id: "toggle-h3", ko: "토글 제목 3", en: "Toggle heading 3", keys: "toggle heading h3 접기 제목", kind: "line", before: "> [!toggle-h3]+ ", after: "\n> ", icon: "▸3" },
  { id: "toc", ko: "목차", en: "Table of contents", keys: "toc contents outline 차례", kind: "block", before: "```toc\n", after: "```", icon: "≡" },
  { id: "page", ko: "페이지 링크", en: "Link to page", keys: "page link card 페이지 카드 연결", kind: "line", before: "[[", after: "]] {.page}", icon: "📄" },
  { id: "bookmark", ko: "북마크", en: "Web bookmark", keys: "bookmark url web link 웹 주소", kind: "line", before: "[제목](https://", after: ") {.bookmark}", icon: "🔖" },
  { id: "image", ko: "그림", en: "Image", keys: "image picture photo 사진 이미지", kind: "line", before: "![[", after: "]] {.w-50 .center}", icon: "🖼" },
  { id: "file", ko: "파일", en: "File", keys: "file attachment pdf 첨부", kind: "line", before: "![[", after: "]] {.file}", icon: "📎" },
  { id: "math", ko: "수식 블록", en: "Block equation", keys: "math equation tex latex 수학 수식", kind: "block", before: "$$\n", after: "\n$$", icon: "∑" },
  { id: "calc", ko: "계산식", en: "Calculation", keys: "calc calculation unit 계산 단위 공학", kind: "block", before: "```calc\n", after: "\n```", icon: "🧮" }, // 4차 ②
  { id: "mermaid", ko: "도식(Mermaid)", en: "Mermaid diagram", keys: "mermaid diagram flowchart chart sequence 순서도 다이어그램", kind: "block", before: "```mermaid\ngraph TD\n  A[시작] --> B[", after: "끝]\n```", icon: "⧉" },
  { id: "diagram", ko: "도식", en: "Diagram", pick: true, keys: "diagram 도식 흐름도 순서도 상태도 타임라인 조직도 트리 레이어 사분면 스윔레인 er 원 막대 chart", kind: "block", before: "```diagram\n흐름도\n시작(시작) --> 일[할 일", after: "]\n일 --> 끝(끝)\n```", icon: "⧉" },
  { id: "button", ko: "버튼", en: "Button", keys: "button template 단추 틀", kind: "block", before: "```odyssey-button\nlabel: ", after: "새 노트\ntemplate: 틀\n```", icon: "⏺" },
  { id: "progress", ko: "할 일 진행도", en: "To-do progress", keys: "progress bar todo 진행 막대", kind: "block", before: "```progress\n", after: "```", icon: "▰" },
];

// ---------- 고른 글 서식(도구막대·Ctrl+U 등) ----------

const WRAPS = { bold: ["**", "**"], italic: ["*", "*"], underline: ["<u>", "</u>"], strike: ["~~", "~~"], code: ["`", "`"] };

/** 고른 글 감싸기·풀기(이미 감싸져 있으면 푼다). 순수: (text, from, to, kind) → {from, to, insert, selFrom, selTo} */
export function wrapEdit(text, from, to, kind) {
  if (kind === "link") {
    const t = text.slice(from, to);
    const isUrl = /^https?:\/\/\S+$/.test(t);
    const insert = isUrl ? `[](${t})` : `[${t}]()`;
    const cur = isUrl ? from + 1 : from + insert.length - 1;
    return { from, to, insert, selFrom: cur, selTo: cur };
  }
  const [a, b] = WRAPS[kind];
  const inner = text.slice(from, to);
  if (text.slice(from - a.length, from) === a && text.slice(to, to + b.length) === b) {
    return { from: from - a.length, to: to + b.length, insert: inner, selFrom: from - a.length, selTo: to - a.length };
  }
  if (inner.startsWith(a) && inner.endsWith(b) && inner.length >= a.length + b.length) {
    const un = inner.slice(a.length, inner.length - b.length);
    return { from, to, insert: un, selFrom: from, selTo: from + un.length };
  }
  return { from, to, insert: a + inner + b, selFrom: from + a.length, selTo: to + a.length };
}
