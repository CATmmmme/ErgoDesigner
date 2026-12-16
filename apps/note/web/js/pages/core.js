// 3차 A(노션식 페이지) 순수 함수 — node 시험 대상. 화면(DOM)은 views.js.
// 저장 형식(SPEC 3차 1·3·17·20): 하위 페이지는 폴더('가.md' 의 하위는 '가/'), 페이지 스타일은 머리말 font·small·full.
import { dirname, basename, extname, noteName, stripMd, parseFrontmatter } from "../links.js";
import { applyOrder } from "./order.js";
import { ymd } from "../datefmt.js";
import { stripMarks } from "../blocks/notion.js"; // 발췌 글에서 줄 끝 앱 속성({.pink .bg-pink}) 빼기(사용자 2026-10-25)

const BAD_NAME = /[\\/:*?"<>|#^[\]]/g;

/** 폴더 DB 설정 파일 이름(묶음 C db/dbconfig.js CONFIG_NAME 과 같아야 한다 — 시험이 맞춰 본다). 나무·찾기에서 숨긴다 */
export const DB_CONFIG_NAME = "_db.json";
export function isDbConfig(path) { return basename(String(path || "")) === DB_CONFIG_NAME; }

/** '제목 없음', '제목 없음 3' 처럼 아직 제목을 안 친 노트 이름인지 */
export function isUntitledName(name) { return /^제목 없음( \d+)?$/.test(String(name || "")); }

/** 친 제목 → 파일 이름(못 쓰는 글자는 빈칸, 앞 점·양끝 빈칸 빼기, 120자까지). 남는 게 없으면 "" */
export function titleToFileName(title) {
  const s = String(title ?? "").replace(BAD_NAME, " ").replace(/\s+/g, " ").trim().replace(/^\.+/, "");
  return Array.from(s).slice(0, 120).join("").trim(); // 코드 포인트 단위(서로게이트 쌍을 가르지 않음)
}

/** 페이지('가.md' 또는 '폴더/가.md')의 하위 페이지 폴더 경로. md 가 아니면 null */
export function subFolderOf(path) { return extname(path) === "md" ? stripMd(path) : null; }

/** 이 경로의 상위 페이지('가/나.md' → '가.md', 있을 때만) */
export function parentPageOf(path, has) {
  const d = dirname(path);
  if (!d) return null;
  return has(d + ".md") ? d + ".md" : null;
}

/** 빵부스러기: 폴더 조각마다 같은 이름의 페이지가 있으면 그 경로 */
export function crumbParts(path, has) {
  const out = [];
  let acc = "";
  for (const part of dirname(path) ? dirname(path).split("/") : []) {
    acc = acc ? acc + "/" + part : part;
    out.push({ name: part, folder: acc, page: has(acc + ".md") ? acc + ".md" : null });
  }
  return out;
}

/**
 * 볼트 파일·폴더 목록 → 노션식 페이지 나무.
 * 같은 자리에 '가.md' 와 '가/' 가 있으면 폴더는 따로 보이지 않고 '가' 페이지의 하위가 된다.
 * 마디: {kind: "page"|"file"|"folder", path, name, sub(하위 폴더 경로|null), children: [마디]}
 */
export function buildPageTree(files, folders = [], { hidden = () => false, sortFiles = (a) => [...a].sort((x, y) => basename(x).localeCompare(basename(y))), folderDesc = false, orderOf = null } = {}) {
  const dirs = new Map(); // 폴더 경로 → {folders:Set(이름), files:[경로]}
  const dirOf = (d) => { let e = dirs.get(d); if (!e) { e = { folders: new Set(), files: [] }; dirs.set(d, e); } return e; };
  const addFolder = (p) => {
    let acc = "";
    for (const part of p.split("/")) {
      dirOf(acc).folders.add(part);
      acc = acc ? acc + "/" + part : part;
      dirOf(acc);
    }
  };
  for (const f of folders) if (f && !hidden(f)) addFolder(f);
  for (const p of files) {
    if (hidden(p) || isDbConfig(p)) continue;
    const d = dirname(p);
    if (d) addFolder(d);
    dirOf(d).files.push(p);
  }
  const kids = (dir) => {
    const e = dirs.get(dir) || { folders: new Set(), files: [] };
    const pageNames = new Set(e.files.filter((p) => extname(p) === "md").map((p) => noteName(p)));
    const out = [];
    const fnames = [...e.folders].sort((a, b) => (folderDesc ? b.localeCompare(a) : a.localeCompare(b)));
    for (const name of fnames) {
      if (pageNames.has(name)) continue; // 페이지의 하위 폴더 — 페이지 밑에 보인다
      const path = dir ? dir + "/" + name : name;
      out.push({ kind: "folder", path, name, sub: path, children: kids(path) });
    }
    for (const p of sortFiles(e.files)) {
      const md = extname(p) === "md";
      const sub = md ? stripMd(p) : null;
      out.push({ kind: md ? "page" : "file", path: p, name: md ? noteName(p) : basename(p), sub, children: md && e.folders.has(noteName(p)) ? kids(sub) : [] });
    }
    // 직접 순서(pages/order.js): orderOf(폴더) = 이름 목록 — 있는 것 먼저 그 순서로, 없는 것은 위 이름순 그대로 뒤에
    const list = orderOf ? orderOf(dir) : null;
    return list && list.length ? applyOrder(out, list, (n) => basename(n.path)) : out;
  };
  return kids("");
}

// ---------- 페이지 스타일(머리말 font·small·full) ----------
export const PAGE_FONTS = [["default", "기본"], ["serif", "세리프"], ["mono", "고정폭"], ["geist", "Geist"]];
const truthy = (v) => v === true || v === "true" || v === "yes";

/** 머리말 값 → {font, small, full}. 머리말에 full 이 없으면 옛 '넓게 보기'(workspace.json wide) 값 legacyWide 를 대신 쓴다 — 파일은 고치지 않는다 */
export function pageStyle(data = {}, legacyWide = false) {
  const font = PAGE_FONTS.some(([k]) => k === data.font) ? data.font : "default";
  const full = data.full === undefined || data.full === null || data.full === "" ? !!legacyWide : truthy(data.full);
  return { font, small: truthy(data.small), full };
}

/** .page 의 class 문자열(전체 폭은 옛 '넓게 보기'의 .wide 를 그대로 쓴다) */
export function pageClassName(data = {}, legacyWide = false) {
  const st = pageStyle(data, legacyWide);
  return ["page", st.font !== "default" ? "font-" + st.font : "", st.small ? "small" : "", st.full ? "wide" : ""].filter(Boolean).join(" ");
}

/** 머리말 키 바꿀 값: 기본값이면 null(키 빼기) — 파일에 쓸데없는 줄을 남기지 않는다 */
export function styleValue(key, value) {
  if (key === "font") return value && value !== "default" ? String(value) : null;
  return value ? "true" : null;
}

// ---------- 홈·찾기 도움 ----------
/** 본문 첫 글 한 줄(머리말·md 기호 빼고), 최대 n 자 */
export function snippetOf(text, n = 90) {
  const fm = parseFrontmatter(String(text || ""));
  for (let line of String(text || "").slice(fm.end).split(/\r?\n/)) {
    if (/^\s*(```|---+\s*$|\|)/.test(line)) continue;
    line = stripMarks(line).text.replace(/^\s*(#{1,6}\s+|>\s*(\[![^\]]*\][+-]?\s*)?|[-*+]\s+(\[[ xX]\]\s+)?|\d+[.)]\s+)/, "")
      .replace(/!?\[\[([^\]|#]*)(#[^\]|]*)?(\|([^\]]*))?\]\]/g, (_m, a, _b, _c, alias) => alias || a)
      .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1").replace(/[*_~`=]+/g, "").replace(/\s\^[\w-]+$/, "").trim();
    if (!line) continue;
    return line.length > n ? line.slice(0, n - 1) + "…" : line;
  }
  return "";
}

/** 오늘 날짜 페이지 이름(일일 노트 — @멘션 날짜 [[YYYY-MM-DD]] 와 같은 이름) */
export function todayName(now = new Date()) {
  return ymd(now);
}

/**
 * Ctrl+P 찾기 항목. q 가 비면 최근, '>' 로 시작하면 명령, 아니면 제목 맞춤 + 본문 맞춤 + 새 페이지.
 * src: {recent:[경로], suggest(q,n)→[{path,name,alias}], search(q,n)→[{path,matches}], commands()→[{label,key,run}], fuzzy(q,s)→점수, exists(p),
 *       sense(q)→[{path,title,snippet,line}] 또는 null}
 * sense(R0747): 뜻 찾기 결과(이미 받아 둔 것). 배열이면(없어도) 글자 줄에 `tag`('글자'·'글자·뜻')를 달고 뜻만 맞은 노트를 '뜻' 줄로 새 페이지 앞에 덧붙인다. null(단독판·모델 없음·아직 안 옴)이면 이전 그대로 — 줄에 표시를 달지 않는다.
 */
export function finderItems(q, src) {
  const t = String(q || "").trim();
  if (t.startsWith(">")) {
    const cq = t.slice(1).trim();
    return (src.commands ? src.commands() : []).map((c) => ({ kind: "command", label: c.label, sub: c.key || "", icon: c.icon || "command", run: c.run, score: cq ? src.fuzzy(cq, c.label) : 0 }))
      .filter((c) => c.score >= 0).sort((a, b) => b.score - a.score).slice(0, 50);
  }
  if (!t) {
    const list = (src.recent || []).filter((p) => !isDbConfig(p) && (!src.exists || src.exists(p))).slice(0, 12);
    return list.map((p, i) => ({ kind: "page", path: p, label: extname(p) === "md" ? noteName(p) : basename(p), sub: dirname(p), group: i === 0 ? "최근" : null }));
  }
  const out = [];
  const seen = new Set();
  for (const s of src.suggest(t, 20)) {
    if (seen.has(s.path) || isDbConfig(s.path)) continue;
    seen.add(s.path);
    out.push({ kind: "page", path: s.path, label: s.alias ? `${s.alias} → ${s.name}` : s.name, sub: dirname(s.path), group: out.length === 0 ? "제목" : null });
  }
  let first = true;
  for (const r of src.search ? src.search(t, 30) : []) {
    if (seen.has(r.path) || isDbConfig(r.path)) continue;
    seen.add(r.path);
    const m = r.matches && r.matches[0];
    out.push({ kind: "page", path: r.path, label: noteName(r.path), sub: m ? stripMarks(m.text).text.trim().slice(0, 80) : dirname(r.path), line: m ? m.line : undefined, group: first ? "본문" : null });
    first = false;
    if (out.length >= 40) break;
  }
  const sense = src.sense ? src.sense(t) : null;
  if (Array.isArray(sense)) {
    const byPath = new Set(sense.map((x) => x.path));
    for (const it of out) it.tag = byPath.has(it.path) ? "글자·뜻" : "글자";
    let firstSense = true;
    for (const x of sense) {
      if (seen.has(x.path) || isDbConfig(x.path) || (src.exists && !src.exists(x.path))) continue;
      seen.add(x.path);
      out.push({ kind: "page", path: x.path, label: extname(x.path) === "md" ? noteName(x.path) : basename(x.path), sub: String(x.snippet || dirname(x.path)).slice(0, 80), line: Number.isInteger(x.line) ? x.line : undefined, sense: true, tag: "뜻", group: firstSense ? "뜻" : null });
      firstSense = false;
    }
  }
  const name = titleToFileName(t);
  if (name && !out.some((x) => x.label.toLowerCase() === t.toLowerCase())) out.push({ kind: "create", label: `'${t}' 새 페이지 만들기`, create: name, icon: "plus", group: null });
  return out;
}
