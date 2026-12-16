// 옛 JS 구현 보관본(R0625 3단계 둘째 묶음 시작 때 web/js/props/propyaml.js 그대로, import 경로만 이 폴더 기준) — Rust 판과 같은 입력에 같은 출력인지 견주는 데만 쓴다(tests/js/core_parity.test.mjs). 웹 판은 싣지 않는다. 3단계가 끝나 차이 시험을 접을 때 지운다.
// 노트 속성(머리말 YAML) 왕복 보존 고치기(사용자 2026-10-24 "노트 속성도 간편하게 추가할 수 있게").
// 읽기는 db/frontmatter.js(readFrontmatter: 키마다 원문 줄 범위)를 쓰고, 여기서는 바꾼 키의 줄만 다시 쓴다.
// 지키는 것: 다른 키·주석·빈 줄·순서·줄바꿈(CRLF)·BOM·모르는 형식(앵커·여러 줄 값 등)은 글자 하나 안 바뀜.
// 바꾼 키도 원래 모양을 따른다: 따옴표 종류, 목록의 블록(- 가)/흐름([가, 나]) 모양, 들여쓰기, 줄 끝 주석, 안 바뀐 항목 줄.
// 순수 함수만(DOM 없음) — tests/js/props.test.mjs.
import { readFrontmatter, equalValue } from "./frontmatter.js";
import { parseScalar, stripComment, assertKey, keyText, coreString } from "./yaml.js";

/** 머리말 속성 목록(파일 순서). 읽지 못하면 error. */
export function listProps(text) {
  let fm;
  try { fm = readFrontmatter(text); }
  catch (e) { return { present: /^﻿?---[ \t]*\r?\n/u.test(text), error: e.message, items: [] }; }
  const items = [...fm.entries.keys()].map((key) => ({
    key,
    value: Object.hasOwn(fm.data, key) ? fm.data[key] : undefined,
    unsupported: Object.hasOwn(fm.unsupported, key) ? fm.unsupported[key] : null,
  }));
  return { present: fm.present, error: null, items };
}

/** 따옴표 없이 써도 같은 글로 읽히나(다른 YAML 읽개에서도 헷갈리지 않게 앞 글자도 본다) */
function plainOk(s, flow) {
  if (!s || s !== s.trim() || /[\r\n\u0000-\u001f]/u.test(s)) return false;
  if (/^[-?:,%@`!&*|>'"#[\]{}]/u.test(s)) return false;
  if (flow && /[,[\]{}]/u.test(s)) return false;
  if (!coreString(s)) return false; // 다른 YAML 읽개(코어 스키마)에서 숫자·참거짓으로 바뀌는 글
  try { return parseScalar(s) === s; } catch { return false; }
}
/** 값 하나 → YAML 글(prev = 원래 값 글: 따옴표 종류를 따른다) */
export function encodeScalar(v, prev = "", flow = false) {
  if (v === null || v === undefined) return flow ? "null" : "";
  if (typeof v === "boolean") return String(v);
  if (typeof v === "number") { if (!Number.isFinite(v) || Number.isInteger(v) && !Number.isSafeInteger(v)) throw new Error("정확히 저장할 수 없는 숫자예요."); return String(v); }
  const s = String(v);
  const p = String(prev).trim();
  if (p.startsWith("'") && !/[\r\n\u0000-\u001f]/u.test(s)) return `'${s.replace(/'/g, "''")}'`;
  if (p.startsWith('"')) return JSON.stringify(s);
  return plainOk(s, flow) ? s : JSON.stringify(s);
}
const isItemLine = (c) => /^\s*-(?:\s|$)/u.test(c);
const isCommentLine = (c) => !stripComment(c).trim() && c.trim() !== "";

function checkValue(v) {
  const ok = (x) => x === null || ["string", "boolean"].includes(typeof x) || (typeof x === "number" && Number.isFinite(x));
  if (v === undefined || !(ok(v) || (Array.isArray(v) && v.every(ok)))) throw new Error("속성 값은 글·숫자·참/거짓·빈 값 또는 그 목록이어야 해요.");
}

/** 한 키의 새 줄들(맨 끝 줄바꿈 없음). entry = 원래 자리(없으면 새 키), old = 원래 값 */
function entryText(key, value, entry, old, eol) {
  const prefix = entry ? entry.header.slice(0, entry.pair[2] + 1) : keyText(key) + ":";
  const afterColon = entry ? entry.header.slice(entry.pair[2] + 1) : "";
  const gap = /^[ \t]+/u.exec(afterColon)?.[0] ?? " ";
  const bare = entry ? stripComment(entry.header) : "";
  const headComment = entry ? entry.header.slice(bare.length).trim() : "";
  const oldRawVal = entry ? stripComment(entry.pair[1]).trim() : "";
  const sub = entry ? entry.lines.slice(1).map((l) => l.content) : [];
  const keepComments = sub.filter(isCommentLine);
  const withComment = (line) => (headComment ? `${line} ${headComment}` : line);
  if (Array.isArray(value)) {
    const wasFlow = oldRawVal.startsWith("[") && !/^\[\s*\]$/u.test(oldRawVal); // 빈 [] 에 항목을 넣으면 블록 목록(- 가)
    const wasBlock = !!entry && !oldRawVal && sub.some(isItemLine);
    if (!value.length) return [withComment(`${prefix}${gap}[]`), ...keepComments].join(eol);
    if (wasFlow) {
      const q = /\[\s*'/u.test(oldRawVal) ? "'" : /\[\s*"/u.test(oldRawVal) ? '"' : "";
      return [withComment(`${prefix}${gap}[${value.map((x) => encodeScalar(x, q, true)).join(", ")}]`), ...keepComments].join(eol);
    }
    // 블록 목록: 들여쓰기·대시 뒤 칸은 원래 첫 항목을 따르고, 같은 자리 같은 값 항목은 원래 줄 그대로
    const itemLines = wasBlock ? sub.filter(isItemLine) : [];
    const m = itemLines.length ? /^(\s*)-(\s+)/u.exec(itemLines[0]) : null;
    const indent = m ? m[1] : "  ", sp = m ? m[2] : " ";
    const oldItems = wasBlock && Array.isArray(old) && old.length === itemLines.length ? old : null;
    const firstRaw = (itemLines[0] ?? "").replace(/^\s*-\s*/u, "");
    const used = new Set();
    const lines = value.map((x, i) => {
      // 같은 값 항목은 원래 줄(따옴표·주석) 그대로 — 자리가 바뀌어도
      const j = oldItems ? oldItems.findIndex((o, k) => !used.has(k) && equalValue(o, x)) : -1;
      if (j >= 0) { used.add(j); return itemLines[j]; }
      const prevRaw = oldItems && i < itemLines.length ? itemLines[i].replace(/^\s*-\s*/u, "") : firstRaw;
      return `${indent}-${sp}${encodeScalar(x, /^['"]/u.test(prevRaw) ? prevRaw : "")}`;
    });
    return [withComment(prefix), ...lines, ...keepComments].join(eol);
  }
  const enc = encodeScalar(value, Array.isArray(old) ? "" : oldRawVal);
  return [withComment(enc === "" ? prefix : `${prefix}${gap}${enc}`), ...keepComments].join(eol);
}

/** 키 하나 넣기·바꾸기. 값이 같으면 원문 그대로 돌려준다(BOM·줄바꿈 포함). */
export function setProp(text, key, value) {
  assertKey(key);
  if (key.startsWith("@")) throw new Error("@ 로 시작하는 이름은 쓸 수 없어요.");
  checkValue(value);
  const fm = readFrontmatter(text);
  const entry = fm.entries.get(key);
  const old = Object.hasOwn(fm.data, key) ? fm.data[key] : undefined;
  if (entry && !Object.hasOwn(fm.unsupported, key) && equalValue(old, value)) return text;
  const eol = fm.eol;
  const body = entryText(key, value, entry, old, eol);
  if (!fm.present) return `${fm.bom}---${eol}${body}${eol}---${eol}${text.slice(fm.bom.length)}`;
  if (!entry) return text.slice(0, fm.closeStart) + body + eol + text.slice(fm.closeStart);
  const tail = entry.lines.at(-1).raw.endsWith("\n") ? eol : "";
  return text.slice(0, entry.start) + body + tail + text.slice(entry.end);
}

/** 키 하나 빼기. 마지막 키를 빼서 머리말이 비면(주석도 없으면) 머리말째 뺀다. */
export function removeProp(text, key) {
  const fm = readFrontmatter(text);
  const entry = fm.entries.get(key);
  if (!entry) return text;
  const out = text.slice(0, entry.start) + text.slice(entry.end);
  if (fm.entries.size === 1) {
    const after = readFrontmatter(out);
    if (after.present && !out.slice(after.openEnd, after.closeStart).trim()) return out.slice(0, after.bom.length) + out.slice(after.end);
  }
  return out;
}

/** 키 하나를 target 키 앞(after=false)·뒤(after=true)로 옮긴다. 줄은 글자 그대로. */
export function moveProp(text, key, target, after = false) {
  if (key === target) return text;
  const fm = readFrontmatter(text);
  const e = fm.entries.get(key);
  if (!e || !fm.entries.has(target)) return text;
  let seg = text.slice(e.start, e.end);
  if (!seg.endsWith("\n")) seg += fm.eol; // 머리말 안 키는 늘 닫는 줄 앞이라 줄바꿈이 있지만 혹시 몰라
  const cut = text.slice(0, e.start) + text.slice(e.end);
  const t = readFrontmatter(cut).entries.get(target);
  const at = after ? t.end : t.start;
  return cut.slice(0, at) + seg + cut.slice(at);
}

/** 키 이름 바꾸기(값·주석·줄 모양 그대로) — db/frontmatter.js 와 같은 규칙 */
export { renameFrontmatterKey as renameProp } from "./frontmatter.js";
