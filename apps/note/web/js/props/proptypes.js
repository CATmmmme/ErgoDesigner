// 노트 속성 종류(사용자 2026-10-24): 볼트 공용 기록 .odyssey/types.json 에 이름 → 종류.
// 생각은 Obsidian 의 types.json 과 같다(속성 이름마다 볼트에서 한 종류) — 코드·파일은 우리 것. 종류 이름은 그쪽과 같게 둬
// 사용자가 옮겨 써도 읽히게 했다(text·multitext·number·checkbox·date·datetime·tags + 우리만 link).
// 순수 함수(종류 짐작·값 바꾸기·기록 읽고 쓰기 글) — tests/js/props.test.mjs.

import { parseDateValue } from "../db/props.js";

export const TYPES_PATH = ".odyssey/types.json";
/** [종류, 이름, 표시 글자] */
export const PROP_TYPES = Object.freeze([
  ["text", "텍스트", "T"], ["multitext", "목록", "≡"], ["number", "숫자", "#"], ["checkbox", "체크", "☑"],
  ["date", "날짜", "▦"], ["datetime", "날짜시각", "◷"], ["tags", "태그", "⌗"], ["link", "링크", "↗"],
]);
export const TYPE_IDS = new Set(PROP_TYPES.map((t) => t[0]));
export const typeLabel = (t) => PROP_TYPES.find((x) => x[0] === t)?.[1] ?? "텍스트";
export const typeGlyph = (t) => PROP_TYPES.find((x) => x[0] === t)?.[2] ?? "T";
/** 페이지 설정 키(아이콘·표지·글꼴…) — 속성 칸에 안 보인다(blocks/livepreview.js PAGE_KEYS 와 같은 목록) */
export const PAGE_KEYS = new Set(["icon", "cover", "font", "small", "full", "wide", "banner", "cssclasses"]);

const DATE_RE = /^\d{4}-\d{2}-\d{2}$/u;
const DATETIME_RE = /^\d{4}-\d{2}-\d{2}[T ]\d{2}:\d{2}(?::\d{2}(?:\.\d+)?)?(?:Z|[+-]\d{2}:?\d{2})?$/u;
const LINK_RE = /^!?\[\[[^\[\]\n]+\]\]$/u;
// 모양 + 달력·시각 범위(2월 30일·25시 거절) — db/props.js parseDateValue 의 RFC 3339 5.6·5.7 검사를 같이 쓴다
const isDate = (s) => DATE_RE.test(s) && !!parseDateValue(s);
const isDateTime = (s) => DATETIME_RE.test(s) && !!parseDateValue(s);

/** 값 모양으로 종류 짐작(기록에 없을 때). 이름 tags·aliases 는 이름으로. */
export function inferType(key, value) {
  const k = String(key).toLowerCase();
  if (k === "tags" || k === "tag") return "tags";
  if (k === "aliases" || k === "alias") return "multitext";
  if (typeof value === "boolean") return "checkbox";
  if (typeof value === "number") return "number";
  if (Array.isArray(value)) return "multitext";
  if (typeof value === "string") {
    const s = value.trim();
    if (isDate(s)) return "date";
    if (isDateTime(s)) return "datetime";
    if (LINK_RE.test(s)) return "link";
  }
  return "text";
}

/** 기록에 있으면 그 종류, 없으면 짐작 */
export function typeOf(key, value, types) {
  const t = types && Object.hasOwn(types, key) ? types[key] : null;
  return TYPE_IDS.has(t) ? t : inferType(key, value);
}

/** 볼트 노트들에서 속성 이름 → {count, type(가장 많은 짐작)} — 이름 자동 완성용 */
export function vaultPropNames(fmList, types = {}) {
  const seen = new Map();
  for (const data of fmList) {
    for (const [k, v] of Object.entries(data || {})) {
      if (PAGE_KEYS.has(k)) continue;
      const s = seen.get(k) || { name: k, count: 0, guesses: new Map() };
      s.count++;
      if (v !== null && v !== undefined && !(Array.isArray(v) && !v.length)) { const g = inferType(k, v); s.guesses.set(g, (s.guesses.get(g) || 0) + 1); }
      seen.set(k, s);
    }
  }
  for (const k of Object.keys(types || {})) if (!seen.has(k) && TYPE_IDS.has(types[k])) seen.set(k, { name: k, count: 0, guesses: new Map() });
  return [...seen.values()].map((s) => {
    const best = [...s.guesses].sort((a, b) => b[1] - a[1])[0];
    return { name: s.name, count: s.count, type: TYPE_IDS.has(types?.[s.name]) ? types[s.name] : best ? best[0] : inferType(s.name, null) };
  }).sort((a, b) => b.count - a.count || a.name.localeCompare(b.name, "ko"));
}

/** 새 속성의 빈 값 */
export function emptyValue(type) {
  if (type === "checkbox") return false;
  if (type === "multitext" || type === "tags") return [];
  return null;
}

const asText = (v) => (v === null || v === undefined ? "" : Array.isArray(v) ? v.map(asText).filter(Boolean).join(", ") : String(v));
const stripLink = (s) => s.replace(/^!?\[\[/u, "").replace(/\]\]$/u, "");
/** 종류를 바꿀 때 값 옮기기(못 옮기면 빈 값) */
export function coerce(value, type) {
  switch (type) {
    case "text": return value === null || value === undefined ? null : asText(value) || null;
    case "multitext": return value === null || value === undefined || value === "" ? [] : Array.isArray(value) ? value.map((x) => (typeof x === "string" ? x : asText(x))).filter((x) => x !== "") : typeof value === "string" ? value.split(/\s*,\s*/u).filter(Boolean) : [asText(value)];
    case "tags": return coerce(value, "multitext").map((x) => x.replace(/^#/u, "").replace(/\s+/gu, "-")).filter(Boolean);
    case "number": { const n = typeof value === "number" ? value : Number(String(asText(value)).trim()); return asText(value).trim() !== "" && Number.isFinite(n) ? n : null; }
    case "checkbox": return value === true || (typeof value === "string" && /^(true|yes|y|1|예|네|o)$/iu.test(value.trim())) || value === 1;
    case "date": { const s = asText(value).trim(); return isDate(s.slice(0, 10)) ? s.slice(0, 10) : null; }
    case "datetime": { const s = asText(value).trim(); return isDateTime(s) ? s.replace(" ", "T").slice(0, 16) : isDate(s) ? `${s}T00:00` : null; }
    case "link": { const s = asText(Array.isArray(value) ? value[0] ?? "" : value).trim(); return s ? `[[${stripLink(s)}]]` : null; }
    default: return value;
  }
}

/** .odyssey/types.json 글 → {types: {이름: 종류}, rest(모르는 칸 보존)} */
export function parseTypes(text) {
  let o = null;
  try { o = text ? JSON.parse(text) : null; } catch { o = null; }
  const types = Object.create(null);
  const src = o && typeof o === "object" && o.types && typeof o.types === "object" ? o.types : {};
  for (const [k, v] of Object.entries(src)) if (typeof v === "string" && TYPE_IDS.has(v) && k && k.length < 200 && !["__proto__", "constructor", "prototype"].includes(k)) types[k] = v;
  const rest = o && typeof o === "object" && !Array.isArray(o) ? o : {};
  return { types, rest };
}
const BAD_KEYS = new Set(["__proto__", "constructor", "prototype"]);
const ownTypes = (parsed) => Object.fromEntries(Object.entries(parsed.rest.types && typeof parsed.rest.types === "object" && !Array.isArray(parsed.rest.types) ? parsed.rest.types : {}).filter(([k]) => !BAD_KEYS.has(k)));
/** 이름 하나의 종류를 바꾼(또는 지운 — type=null) 새 글. 모르는 칸·다른 이름은 그대로. */
export function typesText(parsed, name, type) {
  const types = ownTypes(parsed);
  if (type) types[name] = type; else delete types[name];
  return JSON.stringify({ ...parsed.rest, types }, null, 2) + "\n";
}
/** 이름 바꾸기: 종류 기록도 옮긴다(새 이름에 기록이 없을 때만) */
export function renameTypeText(parsed, from, to) {
  const types = ownTypes(parsed);
  if (Object.hasOwn(types, from) && !Object.hasOwn(types, to)) types[to] = types[from];
  delete types[from];
  return JSON.stringify({ ...parsed.rest, types }, null, 2) + "\n";
}

/** 날짜 고르기 칸 값(input type=date/datetime-local) ↔ 머리말 값 */
export function toInputValue(type, v) {
  const s = v === null || v === undefined ? "" : String(v);
  if (type === "date") return /^\d{4}-\d{2}-\d{2}/u.test(s) ? s.slice(0, 10) : "";
  if (type === "datetime") return isDateTime(s) ? s.replace(" ", "T").slice(0, 16) : isDate(s) ? `${s}T00:00` : "";
  return s;
}
/** 숫자 칸 글 → 값(빈 칸 = null, 잘못되면 throw) */
export function parseNumber(s) {
  const raw = String(s).trim();
  // 쉼표는 천 단위 묶음(1,234.5)일 때만 뺀다
  if (raw.includes(",") && !/^[+-]?\d{1,3}(?:,\d{3})+(?:\.\d*)?$/u.test(raw)) throw new Error("숫자를 넣어 주세요.");
  const t = raw.replace(/,/gu, "");
  if (!t) return null;
  const n = Number(t);
  if (!Number.isFinite(n) || Number.isInteger(n) && !Number.isSafeInteger(n) ||!/^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/iu.test(t)) throw new Error("숫자를 넣어 주세요.");
  return n;
}
/**
 * 값 모양이 종류와 다른가 — 종류를 바꿔도 노트 값은 그대로 두므로(Obsidian 처럼) 칸에 경고만 띄운다.
 * 빈 값은 늘 맞음. 텍스트·링크·날짜에 숫자·참거짓, 목록 종류에 단일 값(또는 그 반대)도 다름.
 */
export function mismatch(type, v) {
  if (v === null || v === undefined || v === "") return false;
  const list = type === "multitext" || type === "tags";
  if (Array.isArray(v) !== list) return true;
  if (list) return v.some((x) => x !== null && typeof x === "object");
  if (type === "checkbox") return typeof v !== "boolean";
  if (type === "number") return typeof v !== "number";
  if (typeof v !== "string") return true;
  if (type === "date") return !/^\d{4}-\d{2}-\d{2}(?:$|[T ])/u.test(v) || !isDate(v.slice(0, 10));
  if (type === "datetime") return !isDateTime(v) && !isDate(v);
  if (type === "link") return !LINK_RE.test(v.trim()) && !/^[a-z][a-z0-9+.-]*:\/\//iu.test(v.trim());
  return false;
}
/** 태그 글 정리(# 빼고 빈칸은 -) */
export const cleanTag = (s) => String(s).trim().replace(/^#+/u, "").replace(/\s+/gu, "-");
