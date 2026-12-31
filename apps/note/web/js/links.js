// 노트 글 읽기: 머리말(YAML frontmatter)·[[위키 링크]]·마크다운 링크·#태그·제목·글자 수.
// 화면과 무관한 순수 함수만 둔다(node 시험에서 그대로 쓴다).
// R0625 3단계 셋째 묶음: 여기서 Rust 핵심(core/src/notes.rs, WASM)으로 옮긴 것은 wordCount 하나뿐이다. 링크·태그·제목·가림·parseNote 도 이식해 옛 판과 같음을 450만 건으로 확인했지만
// 실측(bench/core_notes_bench.mjs)에서 노트 1만 개 색인이 옛 JS 보다 느려(정규식은 엔진 안쪽 코드라 이기기 어렵고 글을 경계로 넘기는 값이 듦) JS 에 남겼다 — 이식 전체는 커밋 aa4bf36, 이유는 docs/설계도.md.

import { parentOf as dirname } from "./vaultfs.js";
import { readFrontmatter } from "./db/frontmatter.js";
import { parseCanvas, serializeCanvas } from "./jsoncanvas.js";
import { core, coreLoadError } from "./core.js";

const FENCE_RE = /^ {0,3}(`{3,}|~{3,})/;

/** 머리말을 읽는다. 처음 줄이 --- 일 때만. {data, raw, end, error, present} — end 는 본문 시작 위치.
 *  읽기는 db/frontmatter 관대 모드 한 판(R0451) — 중복 키는 마지막 값, 못 읽는 값은 글 그대로. */
export function parseFrontmatter(text) {
  const none = { data: {}, raw: "", end: 0, error: null, present: false };
  text = String(text ?? "");
  if (text.startsWith("\uFEFF")) return none; // 옛 판처럼 BOM 앞 머리말은 본문으로(쓰기 쪽 setFrontmatterText 와 맞춤)
  let fm;
  try { fm = readFrontmatter(text, { lenient: true }); }
  catch (e) {
    const r = e && e.frontmatter;
    if (!r || !r.present) return none;
    return { data: {}, raw: rawOf(text, r), end: r.end, error: String(e.message || e), present: true };
  }
  if (!fm.present) return none;
  return { data: { ...fm.data }, raw: rawOf(text, fm), end: fm.end, error: null, present: true };
}
// 여는 줄과 닫는 줄 사이 글(닫는 줄 앞 줄바꿈 하나는 뺀다)
const rawOf = (text, fm) => text.slice(fm.openEnd, fm.closeStart).replace(/\r?\n$/, "");

/**
 * 줄 안 코드 묶음(CommonMark 6.1: 같은 길이 백틱 줄끼리 짝)을 fn(원문, 안쪽) 으로 바꾼 글.
 * 백틱 줄 목록을 한 번 훑어 짝을 찾는다 — 정규식 되짚기는 닫히지 않은 긴 백틱에서 제곱으로 느려진다.
 */
export function replaceCodeSpans(s, fn) {
  let out = "", pos = 0;
  for (const [at, end, L] of codeSpans(s)) {
    out += s.slice(pos, at) + fn(s.slice(at, end), s.slice(at + L, end - L));
    pos = end;
  }
  return out + s.slice(pos);
}

/** 줄 안 코드 묶음 자리 [[시작, 끝, 백틱 수]] (CommonMark 6.1, 선형 시간) */
export function codeSpans(s) {
  const runs = [...s.matchAll(/`+/g)].map((m) => [m.index, m[0].length]);
  const nextSame = new Array(runs.length).fill(-1);
  const seen = new Map();
  for (let i = runs.length - 1; i >= 0; i--) { const L = runs[i][1]; if (seen.has(L)) nextSame[i] = seen.get(L); seen.set(L, i); }
  const out = [];
  let pos = 0;
  for (let i = 0; i < runs.length; i++) {
    const [at, L] = runs[i];
    const j = nextSame[i];
    if (at < pos || j < 0) continue;
    pos = runs[j][0] + L;
    out.push([at, pos, L]);
  }
  return out;
}

/** 코드·주석·머리말을 같은 길이의 공백으로 가린다(줄바꿈은 남긴다). 링크·태그 찾기 전에 쓴다. */
export function maskCode(text, fm = parseFrontmatter(text)) {
  const spans = []; // 공백으로 가릴 [시작, 끝) 자리 — 글자 배열로 쪼개 쓰지 않는다(시작 때 노트마다 불리는 길)
  const blank = (a, b) => { spans.push(a, b); };
  if (fm.present) blank(0, fm.end);
  // 울타리 코드 블록
  let pos = fm.present ? fm.end : 0;
  let open = null;
  const mayFence = text.includes("```") || text.includes("~~~"); // 울타리 표지가 없으면 줄마다 볼 것 없음
  while (mayFence && pos < text.length) {
    let nl = text.indexOf("\n", pos);
    if (nl < 0) nl = text.length;
    const line = text.slice(pos, nl);
    const f = FENCE_RE.exec(line);
    if (open) {
      blank(pos, nl);
      const c = /^ {0,3}(`{3,}|~{3,})[ \t]*\r?$/.exec(line);
      if (c && c[1][0] === open[0] && c[1].length >= open.length) open = null;
    } else if (f) {
      open = f[1];
      blank(pos, nl);
    }
    pos = nl + 1;
  }
  let masked = text, last = 0;
  if (spans.length) {
    masked = "";
    for (let k = 0; k < spans.length; k += 2) {
      masked += text.slice(last, spans[k]) + text.slice(spans[k], spans[k + 1]).replace(/[^\n\r]/g, " ");
      last = spans[k + 1];
    }
    masked += text.slice(last);
  }
  // 줄 안 코드
  masked = replaceCodeSpans(masked, (m) => (/\n[ \t]*\r?\n/.test(m) ? m : m.replace(/[^\n\r]/g, " ")));
  // 주석 %% … %% 과 <!-- … -->
  masked = masked.replace(/%%[\s\S]*?%%/g, (m) => m.replace(/[^\n\r]/g, " "));
  // <!-- 는 한 번 훑기 — 정규식 되짚기는 닫히지 않은 여는 표지가 반복되면 제곱으로 느려진다
  let out = "", at = 0;
  for (let i; (i = masked.indexOf("<!--", at)) >= 0;) {
    const e = masked.indexOf("-->", i + 4);
    if (e < 0) break;
    out += masked.slice(at, i) + masked.slice(i, e + 3).replace(/[^\n\r]/g, " ");
    at = e + 3;
  }
  return out + masked.slice(at);
}

/** [[대상#제목|별칭]] 의 안쪽을 나눈다. 표 안에서 쓰는 \| 도 받는다. */
export function splitWikiInner(inner) {
  let bar = -1;
  for (let i = 0; i < inner.length; i++) {
    if (inner[i] === "|" ) { bar = i; break; }
  }
  let targetPart = bar >= 0 ? inner.slice(0, bar) : inner;
  const alias = bar >= 0 ? inner.slice(bar + 1).trim() : null;
  let escapedBar = false;
  if (targetPart.endsWith("\\")) { targetPart = targetPart.slice(0, -1); escapedBar = true; }
  const hash = targetPart.indexOf("#");
  const target = (hash >= 0 ? targetPart.slice(0, hash) : targetPart).trim();
  const subpath = hash >= 0 ? targetPart.slice(hash + 1).trim() : null;
  return { target, subpath: subpath || null, alias: alias || null, escapedBar };
}

const WIKI_RE = /(!?)\[\[([^\[\]\n]+?)\]\]/g;
// 마크다운 링크 [라벨](목적지 "제목") — 추출·이름 바꾸기(이 파일)와 렌더링(markdown.js inline)이 같이 쓴다.
// 라벨은 [] 한 겹까지(백슬래시 이스케이프 쌍 `\[` `\]` 은 괄호로 세지 않는다 — 한 덩어리로 넘긴다), 목적지는 <…> 이거나 짝 맞는 괄호·\ 이스케이프를 센 공백 없는 글(CommonMark §6.3).
const MD_OPEN_RE = /(!?)\[((?:\\[^\n]|[^\[\]\\\n])*(?:\[(?:\\[^\n]|[^\[\]\\\n])*\](?:\\[^\n]|[^\[\]\\\n])*)*)\]\(/g;
const MD_TAIL_RE = /(?:\s+"([^"\n]*)")?\s*\)/y;

/** 글 안 마크다운 링크 [{start, end, bang, label, href, title, destStart, destEnd}] — href 는 <> 를 벗긴 원문 */
export function scanMdLinks(s) {
  const out = [];
  let m;
  MD_OPEN_RE.lastIndex = 0;
  while ((m = MD_OPEN_RE.exec(s))) {
    let p = m.index + m[0].length;
    while (p < s.length && /\s/.test(s[p])) p++;
    const destStart = p;
    let ok = true;
    if (s[p] === "<") {
      const e = s.indexOf(">", p);
      ok = e > p + 1 && !s.slice(p, e).includes("\n");
      p = e + 1;
    } else {
      let depth = 0;
      for (; p < s.length && !/\s/.test(s[p]); p++) {
        if (s[p] === "\\" && p + 1 < s.length && !/\s/.test(s[p + 1])) p++;
        else if (s[p] === "(") depth++;
        else if (s[p] === ")") { if (!depth) break; depth--; }
      }
      ok = p > destStart && !depth;
    }
    MD_TAIL_RE.lastIndex = p;
    const t = ok && MD_TAIL_RE.exec(s);
    if (!t) { MD_OPEN_RE.lastIndex = m.index + 1; continue; }
    const raw = s.slice(destStart, p);
    out.push({ start: m.index, end: MD_TAIL_RE.lastIndex, bang: m[1], label: m[2], href: raw.startsWith("<") ? raw.slice(1, -1) : raw,
      title: t[1] ?? null, destStart, destEnd: p });
    MD_OPEN_RE.lastIndex = MD_TAIL_RE.lastIndex;
  }
  return out;
}

/** 목적지 → {target, subpath}: 앵커(#)를 먼저 나누고 조각마다 푼다(%26·%23 도 글자로, decodeURI 는 못 푼다) */
export function splitMdHref(href) {
  href = href.replace(/\\([!-/:-@\[-`{-~])/g, "$1");
  const dec = (x) => { try { return decodeURIComponent(x); } catch { return x; } };
  const hash = href.indexOf("#");
  return { target: dec(hash >= 0 ? href.slice(0, hash) : href), subpath: hash >= 0 ? dec(href.slice(hash + 1)) : null };
}

export function isExternalUrl(href) {
  return /^[a-z][a-z0-9+.-]*:/i.test(href);
}

/** 노트 안의 모든 링크: [{kind:'wiki'|'md', embed, target, subpath, alias, start, end, raw}] */
export function extractLinks(text, masked = maskCode(text)) {
  const out = [];
  let m;
  WIKI_RE.lastIndex = 0;
  while ((m = WIKI_RE.exec(masked))) {
    const raw = text.slice(m.index, m.index + m[0].length);
    const inner = raw.slice(m[1].length + 2, -2);
    const p = splitWikiInner(inner);
    out.push({ kind: "wiki", embed: !!m[1], ...p, start: m.index, end: m.index + m[0].length, raw });
  }
  // 위키 링크를 가리고 찾는다 — 렌더러도 위키 링크를 먼저 바꾼 뒤 마크다운 링크를 본다([[A]](b) 는 md 링크 아님)
  const mdSource = !masked.includes("](") ? "" : masked.includes("[[") ? masked.replace(WIKI_RE, (w) => " ".repeat(w.length)) : masked; // "](" 이 없으면 마크다운 링크 없음
  for (const l of scanMdLinks(mdSource)) {
    // \[ 는 글자 [ (CommonMark 2.4): 앞 백슬래시가 홀수 개면 링크가 아니다 — 렌더러와 같게
    let bs = 0;
    for (let k = l.start - 1; k >= 0 && text[k] === "\\"; k--) bs++;
    if (bs % 2) continue;
    let href = text.slice(l.destStart, l.destEnd);
    if (href.startsWith("<")) href = href.slice(1, -1);
    if (isExternalUrl(href) || href.startsWith("#") && href.length === 1) continue;
    const { target, subpath } = splitMdHref(href);
    out.push({ kind: "md", embed: !!l.bang, target, subpath: subpath || null, alias: l.label || null,
      start: l.start, end: l.end, raw: text.slice(l.start, l.end), href, destStart: l.destStart, destEnd: l.destEnd });
  }
  out.sort((a, b) => a.start - b.start);
  return out;
}

/** `ergo://note/<경로>[?vault=이름][#제목]` 마크다운 링크(R0746 가8) — 앱 사이 링크라 `links` 에는 안 넣고(나가는 링크·그래프·이름 바꾸기 고쳐쓰기가 건드리지 않게) 백링크 계산만 따로 쓴다.
 *  경로는 껍데기 규칙(조각마다 UTF-8 퍼센트 부호화·NFC, `ergo_link_of`)대로 풀어 돌려준다. 볼트 이름은 안 본다 — 그 경로가 이 볼트에 있으면 열리는 것과 같은 규칙(연동.md §11).
 *  [{kind:"ergo", target(볼트 기준 경로), subpath, start, end, raw}] */
export function extractErgoNoteLinks(text, masked = maskCode(text)) {
  if (!masked.includes("](") || !/ergo:\/\/note\//i.test(masked)) return [];
  const mdSource = masked.includes("[[") ? masked.replace(WIKI_RE, (w) => " ".repeat(w.length)) : masked;
  const dec = (x) => { try { return decodeURIComponent(x); } catch { return x; } };
  const out = [];
  for (const l of scanMdLinks(mdSource)) {
    if (l.bang) continue;
    let bs = 0;
    for (let k = l.start - 1; k >= 0 && text[k] === "\\"; k--) bs++;
    if (bs % 2) continue;
    let href = text.slice(l.destStart, l.destEnd);
    if (href.startsWith("<")) href = href.slice(1, -1);
    const m = /^ergo:\/\/note\/([^?#]+)(?:\?[^#]*)?(?:#(.*))?$/i.exec(href);
    if (!m) continue;
    out.push({ kind: "ergo", target: m[1].split("/").map(dec).join("/").normalize("NFC"), subpath: m[2] ? dec(m[2]) : null, start: l.start, end: l.end, raw: text.slice(l.start, l.end) });
  }
  return out;
}

const TAG_RE = /(^|[\s(,;:'"“‘\[])#([\p{L}\p{N}_\-/]+)/gu;

export function normalizeTag(t) {
  return String(t).trim().replace(/^#/, "").replace(/\/+$/, "");
}

function validTag(t) {
  return t.length > 0 && /[^\p{N}_\-/]/u.test(t) || /[\p{L}_]/u.test(t) && !/^\p{N}+$/u.test(t);
}

/** #태그(본문)와 머리말 tags 를 모은다. 대소문자는 첫 모양을 남긴다. [{tag, start, end, fromFrontmatter}] */
export function extractTags(text, masked = maskCode(text), fm = parseFrontmatter(text)) {
  const out = [];
  let m;
  TAG_RE.lastIndex = 0;
  while ((m = TAG_RE.exec(masked))) {
    const tag = normalizeTag(m[2]);
    if (!tag || /^\p{N}+$/u.test(tag) || !validTag(tag)) continue;
    const start = m.index + m[1].length;
    out.push({ tag, start, end: start + 1 + m[2].length, fromFrontmatter: false });
  }
  const t = fm.data.tags ?? fm.data.tag;
  const list = Array.isArray(t) ? t : typeof t === "string" ? t.split(/[,\s]+/) : [];
  for (const x of list) {
    if (x === null || x === undefined) continue;
    const tag = normalizeTag(x);
    if (tag) out.push({ tag, start: -1, end: -1, fromFrontmatter: true });
  }
  return out;
}

export function extractAliases(fm) {
  const a = fm.data.aliases ?? fm.data.alias;
  const list = Array.isArray(a) ? a : typeof a === "string" ? a.split(",") : [];
  return list.map((x) => String(x ?? "").trim()).filter(Boolean);
}

/** 제목 목록 [{level, text, line, offset}] */
export function extractHeadings(text, masked = maskCode(text)) {
  const out = [];
  let offset = 0, line = 0;
  for (const ln of masked.split("\n")) {
    const m = /^ {0,3}(#{1,6})[ \t]+(.+?)[ \t]*#*[ \t]*\r?$/.exec(ln);
    if (m) {
      const real = text.slice(offset, offset + ln.length);
      const r = /^ {0,3}(#{1,6})[ \t]+(.+?)(?:[ \t]+#+)?[ \t]*\r?$/.exec(real);
      out.push({ level: m[1].length, text: (r ? r[2] : m[2]).trim(), line, offset });
    }
    offset += ln.length + 1;
    line++;
  }
  return out;
}

/** 단어·글자 수(머리말 제외). 글자는 공백 포함, 줄바꿈 제외. 글은 UTF-16 코드 단위 배열로 Rust 에 넘긴다(짝 없는 서로게이트도 그대로).
 *  WASM 을 못 올렸으면 옛 JS 셈으로 대신 센다(상태 표시줄·개요가 안 죽게 — 낱말 수일 뿐이라 두 벌이어도 안전하다). */
export function wordCount(text) {
  if (text instanceof String) text = String(text); // 옛 판은 String 객체도 셌다
  if (typeof text !== "string") throw new TypeError("노트 원문 문자열이 필요해요.");
  const fm = parseFrontmatter(text);
  if (coreLoadError()) {
    const body = text.slice(fm.end);
    return { words: (body.match(/[\p{L}\p{N}]+(?:['’_\-.][\p{L}\p{N}]+)*/gu) || []).length, chars: body.replace(/\r?\n/g, "").length };
  }
  const n = text.length;
  if (n > u16buf.length) u16buf = new Uint16Array(Math.max(n, u16buf.length * 2));
  for (let i = 0; i < n; i++) u16buf[i] = text.charCodeAt(i);
  try {
    const [words, chars] = core.note_word_count(u16buf.subarray(0, n), fm.end);
    return { words, chars };
  } finally {
    u16buf.fill(0, 0, n); // 센 노트 글을 칸에 남기지 않는다
  }
}
let u16buf = new Uint16Array(4096); // 호출마다 새로 만들지 않고 되쓰는 칸(셈이 끝나면 0 으로 지운다)

/** 노트 한 개를 한 번에 읽는다. */
export function parseNote(text) {
  const fm = parseFrontmatter(text);
  const masked = maskCode(text, fm);
  return {
    frontmatter: fm,
    links: extractLinks(text, masked),
    ergoLinks: extractErgoNoteLinks(text, masked),
    tags: extractTags(text, masked, fm),
    headings: extractHeadings(text, masked),
    aliases: extractAliases(fm),
  };
}

// ---------- 경로·링크 해석 ----------

export { dirname };
export function basename(p) { return p.slice(p.lastIndexOf("/") + 1); }
export function extname(p) { const b = basename(p); const i = b.lastIndexOf("."); return i <= 0 ? "" : b.slice(i + 1).toLowerCase(); }
export function stripMd(p) { return extname(p) === "md" ? p.slice(0, -3) : p; }
export function noteName(p) { return stripMd(basename(p)); }

export function joinPath(dir, rel) {
  const parts = (dir ? dir.split("/") : []);
  for (const seg of rel.split("/")) {
    if (seg === "" || seg === ".") continue;
    if (seg === "..") parts.pop(); else parts.push(seg);
  }
  return parts.join("/");
}

// 색인·조회 키: NFC + 소문자(맥 NFD 파일명·링크도 같은 이름으로). 돌려주는 경로는 원래 표기
const fold = (s) => s.normalize("NFC").toLowerCase();
/** 볼트 경로 목록으로 링크 해석기를 만든다. 대소문자는 가리지 않는다. */
export function makeResolver(paths) {
  const exact = new Map();
  const byName = new Map();
  for (const p of paths) {
    const low = fold(p);
    exact.set(low, p);
    if (extname(p) === "md") exact.set(low.slice(0, -3), exact.get(low.slice(0, -3)) || p);
    for (const key of new Set([basename(low), stripMd(basename(low))])) {
      if (!byName.has(key)) byName.set(key, []);
      byName.get(key).push(p);
    }
  }
  const pick = (cands, from) => {
    if (!cands || !cands.length) return null;
    if (cands.length === 1) return cands[0];    const fromDir = dirname(from || "");
    const same = cands.filter((c) => dirname(c) === fromDir);
    const pool = same.length ? same : cands;
    return [...pool].sort((a, b) => a.split("/").length - b.split("/").length || a.length - b.length || a.localeCompare(b))[0];
  };
  return {
    resolve(target, from) {
      let t = String(target || "").trim().replace(/\\/g, "/");
      if (!t) return from || null;
      if (t.startsWith("./") || t.startsWith("../")) t = joinPath(dirname(from || ""), t);
      t = t.replace(/^\/+/, "");
      const low = fold(t);
      if (exact.has(low)) return exact.get(low);
      if (exact.has(low + ".md")) return exact.get(low + ".md");
      if (t.includes("/")) {
        // 끝 경로 링크(a/b): 마지막 이름으로 후보를 바로 찾고 그 안에서만 뒤쪽 경로를 맞춘다
        const pool = byName.get(basename(low));
        if (!pool) return null;
        const cands = pool.filter((p) => { const pl = fold(p); return pl.endsWith("/" + low) || pl.endsWith("/" + low + ".md"); });
        return pick(cands, from);
      }
      return pick(byName.get(low), from);
    },
    /** 이 경로를 가리키는 가장 짧은 링크 글 */
    linkText(path) {
      const name = extname(path) === "md" ? noteName(path) : basename(path);
      const same = byName.get(fold(name)) || [];
      return same.length <= 1 ? name : stripMd(path);
    },
  };
}

function encodeMdHref(path) {
  return path.split("/").map((s) => encodeURIComponent(s).replace(/%2F/g, "/")).join("/");
}

function mdHrefFor(oldHref, fromPath, target) {
  // ./ 나 ../ 로 쓴 링크는 상대 경로로, 그 밖은 볼트 기준 경로로 다시 쓴다
  const rel = oldHref.startsWith("./") || oldHref.startsWith("../");
  const r = rel && relativePath(dirname(fromPath), target);
  return encodeMdHref(!rel ? target : r.startsWith("../") ? r : "./" + r); // ./ 없으면 볼트 기준으로 풀린다
}

function mdLinkWith(l, href) {
  // 목적지만 바꾸고 뒤의 제목·공백은 그대로(CommonMark 링크: 목적지와 제목은 따로)
  return l.raw.slice(0, l.destStart - l.start) + href + (l.subpath ? "#" + encodeURI(l.subpath) : "") + l.raw.slice(l.destEnd - l.start);
}

function relativePath(fromDir, to) {
  const a = fromDir ? fromDir.split("/") : [];
  const b = to.split("/");
  let i = 0;
  while (i < a.length && i < b.length - 1 && a[i] === b[i]) i++;
  return [...Array(a.length - i).fill(".."), ...b.slice(i)].join("/");
}

/**
 * 이름 바꾸기에 따른 링크 고치기.
 * oldPaths: 바꾸기 전 볼트 경로 목록, renames: Map(옛 경로 → 새 경로), newPaths: 바꾼 뒤 목록.
 * 바뀐 글과 고친 링크 수를 돌려준다.
 */
export function rewriteLinks(text, fromPath, oldPaths, renames, newPaths, newFromPath = fromPath) {
  if (extname(fromPath) === "canvas") return rewriteCanvas(text, fromPath, oldPaths, renames, newPaths, newFromPath);
  const oldR = makeResolver(oldPaths);
  const newR = makeResolver(newPaths);
  const links = extractLinks(text);
  let out = text, count = 0;
  for (let i = links.length - 1; i >= 0; i--) {
    const l = links[i];
    const resolved = l.target ? oldR.resolve(l.target, fromPath) : null;
    const moved = resolved && renames.get(resolved);
    let replacement = null;
    if (moved) {
      if (l.kind === "wiki") {
        const usedPath = l.target.includes("/");
        let t = usedPath ? stripMd(moved) : newR.linkText(moved);
        if (usedPath && extname(moved) !== "md") t = moved;
        replacement = (l.embed ? "!" : "") + "[[" + t + (l.subpath ? "#" + l.subpath : "") + (l.alias ? (l.escapedBar ? "\\|" : "|") + l.alias : "") + "]]";
      } else {
        replacement = mdLinkWith(l, mdHrefFor(l.href, newFromPath, moved));
      }
    } else if (l.kind === "md" && fromPath !== newFromPath && resolved && !l.target.includes("://")) {
      // 이 노트 자체가 옮겨졌을 때 상대 경로 md 링크를 새 자리에 맞춘다
      if (l.href.startsWith("./") || l.href.startsWith("../")) {
        replacement = mdLinkWith(l, mdHrefFor(l.href, newFromPath, resolved));
      }
    } else if (l.kind === "wiki" && fromPath !== newFromPath && resolved && /^\.\.?\//.test(l.target)) {
      // 위키 링크도 같다: [[./A]] 를 새 자리에서 원래 대상을 가리키는 상대 경로로
      const r = relativePath(dirname(newFromPath), extname(resolved) === "md" ? stripMd(resolved) : resolved);
      replacement = (l.embed ? "!" : "") + "[[" + (r.startsWith("../") ? r : "./" + r) + (l.subpath ? "#" + l.subpath : "") + (l.alias ? (l.escapedBar ? "\\|" : "|") + l.alias : "") + "]]";
    }
    if (replacement !== null && replacement !== l.raw) {
      out = out.slice(0, l.start) + replacement + out.slice(l.end);
      count++;
    }
  }
  return { text: out, count };
}

// 캔버스(JSON): 파일 노드 file 과 텍스트 노드 글 속 링크를 고친다. 그 밖의 필드는 그대로, 망가진 캔버스는 손대지 않는다
function rewriteCanvas(text, fromPath, oldPaths, renames, newPaths, newFromPath) {
  let doc;
  try { doc = parseCanvas(text); } catch { return { text, count: 0 }; }
  const oldR = makeResolver(oldPaths);
  let count = 0;
  for (const n of doc.nodes) {
    if (n.type === "file" && n.file) {
      const moved = renames.get(oldR.resolve(n.file, fromPath));
      if (moved) { n.file = moved; count++; }
    } else if (n.type === "text") {
      // 글은 같은 폴더의 .md 로 보고 고친다(.canvas 로 넘기면 이 함수로 되돌아온다)
      const r =rewriteLinks(n.text, fromPath.replace(/\.canvas$/i, ".md"), oldPaths, renames, newPaths, newFromPath.replace(/\.canvas$/i, ".md"));
      n.text = r.text; count += r.count;
    }
  }
  return count ? { text: serializeCanvas(doc), count } : { text, count: 0 };
}

/** 링크 없이 이름만 나온 곳(언급) 찾기 — [{start, end, line}] */
export function findMentions(text, names) { return mentionFinder(text)(names); }
/** 한 글에서 여러 노트의 이름을 찾을 때 — 가리기·소문자로 바꾸기를 한 번만 한다. names → [{start, end, line}] */
export function mentionFinder(text) {
  const masked = maskCode(text);
  let m2 = masked.split("");
  for (const l of extractLinks(text, masked)) for (let i = l.start; i < l.end; i++) m2[i] = " ";
  // 마크다운 외부 링크·주소도 가린다
  const plain = m2.join("").replace(/\]\([^)\n]*\)/g, (s) => " ".repeat(s.length)).replace(/https?:\/\/\S+/g, (s) => " ".repeat(s.length));
  // 길이가 바뀌는 소문자(İ → i̇)는 그대로 둬 원문 위치와 어긋나지 않게
  const lower = (s) => Array.from(s, (c) => { const l = c.toLowerCase(); return l.length === c.length ? l : c; }).join("");
  const low = lower(plain);
  return (names) => {
    const out = [];
    for (const name of names) {
      const n = lower(String(name));
      if (n.length < 2) continue;
      let i = 0;
      while ((i = low.indexOf(n, i)) >= 0) {
        const before = i === 0 ? "" : low[i - 1];
        if (!before || !/[\p{L}\p{N}_]/u.test(before)) out.push({ start: i, end: i + n.length, line: 0 });
        i += n.length;
      }
    }
    out.sort((a, b) => a.start - b.start);
    // 줄 번호는 정렬한 자리를 따라 누적(언급마다 처음부터 세면 제곱 시간)
    let line = 0, nl = text.indexOf("\n");
    for (const h of out) {
      for (; nl >= 0 && nl < h.start; nl = text.indexOf("\n", nl + 1)) line++;
      h.line = line;
    }
    return out;
  };
}
