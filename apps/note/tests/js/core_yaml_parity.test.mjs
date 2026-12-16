// Rust 핵심(core/, WASM) ↔ 옛 JS 구현(tests/js/legacy/) 차이 시험 — R0625 3단계 둘째 묶음(db/yaml·db/frontmatter·props/propyaml).
// 같은 입력에 출력(값·모양·키 순서·-0·프로토타입)·던진 오류(종류·글·줄·머리말 자리)가 한 글자라도 다르면 실패다.
// 입력은 고정 씨앗 난수(한글·이모지·CRLF·탭·빈 값·따옴표 종류·여러 줄·목록·날짜·큰 수·짝 없는 서로게이트·U+FFFE) + 손으로 고른 경계 사례.
// 알려진 차이는 KNOWN 에 모아 센다(아래 '알려진 차이'): 홀로 있는 CR 이 머리말에 든 노트의 쓰기는 옛 판이 글을 깨뜨리고 새 판은 거절한다.
import assert from "node:assert/strict";
import { writeFileSync } from "node:fs";
import { test, run, web } from "./harness.mjs";

// PARITY_X=20 처럼 곱수를 주면 난수 사례를 그만큼 늘려 돌린다(씨앗도 바뀐다) — 평소 시험은 1
const X = Math.max(1, Number(process.env.PARITY_X) || 1);
const legacy = (m) => import(new URL(`./legacy/${m}`, import.meta.url).href);
const [NY, NF, NP] = await Promise.all(["db/yaml.js", "db/frontmatter.js", "props/propyaml.js"].map((m) => import(web(m))));
const [OY, OF, OP] = await Promise.all(["yaml.js", "frontmatter.js", "propyaml.js"].map(legacy));

// ---------- 난수(고정 씨앗) ----------
function rng(seed) {
  let a = (seed + (X - 1) * 7919) >>> 0;
  const next = () => { a = (a + 0x6d2b79f5) >>> 0; let t = a; t = Math.imul(t ^ (t >>> 15), t | 1); t ^= t + Math.imul(t ^ (t >>> 7), t | 61); return ((t ^ (t >>> 14)) >>> 0) / 4294967296; };
  const int = (n) => Math.floor(next() * n);
  return { next, int, pick: (xs) => xs[int(xs.length)], chance: (p) => next() < p };
}

// ---------- 값을 글로(비교용): -0·undefined·NaN·프로토타입·키 순서·짝 없는 서로게이트까지 가른다 ----------
function canon(v) {
  switch (typeof v) {
    case "string": return "s" + JSON.stringify(v);
    case "number": return Object.is(v, -0) ? "n-0" : "n" + String(v);
    case "boolean": return "b" + v;
    case "undefined": return "u";
    case "object": {
      if (v === null) return "null";
      if (Array.isArray(v)) return "[" + Array.from(v, canon).join(",") + "]";
      const p = Object.getPrototypeOf(v);
      return (p === null ? "N" : p === Object.prototype ? "O" : "X") + "{" + Object.keys(v).map((k) => JSON.stringify(k) + ":" + canon(v[k])).join(",") + "}";
    }
    default: return typeof v;
  }
}
const fmInfo = (f) => (f ? { present: f.present, end: f.end, closeStart: f.closeStart, openEnd: f.openEnd, eol: f.eol, bom: f.bom } : undefined);
/** 부른 결과 또는 던진 값을 한 글로 */
function outcome(fn) {
  try { return "ok:" + canon(fn()); }
  catch (e) {
    if (!(e instanceof Error)) return "thrown:" + canon(e);
    return "err:" + canon([e.constructor.name, e.name, e.message, e.line, fmInfo(e.frontmatter)]);
  }
}
const readView = (f) => ({ present: f.present, data: f.data, unsupported: f.unsupported, eol: f.eol, bom: f.bom, end: f.end, closeStart: f.closeStart, openEnd: f.openEnd });

// ---------- 차이 모으기 ----------
const stats = new Map();
const mismatches = [];
const KNOWN = new Map();
const okStats = new Map(); // 옛 판이 오류 없이 값을 낸 건수(입력이 거의 다 오류로 끝나 아무것도 안 견주는 시험을 막는다)
function count(cat) { stats.set(cat, (stats.get(cat) ?? 0) + 1); }
function compare(cat, input, oldFn, newFn) {
  count(cat);
  const a = outcome(oldFn), b = outcome(newFn);
  if (a.startsWith("ok:")) okStats.set(cat, (okStats.get(cat) ?? 0) + 1);
  if (a !== b) { mismatches.push({ cat, input: JSON.stringify(input), old: a.slice(0, 400), neu: b.slice(0, 400) }); return false; }
  return true;
}
/** 쓰기 비교: 홀로 있는 CR 때문에 새 판이 거절한 경우만 알려진 차이로 센다(옛 판은 글을 깨뜨렸나도 센다) */
const REFUSE = "머리말에 홀로 있는 줄바꿈 글자(CR)가 있어 안전하게 고칠 수 없어요";
function compareWrite(cat, input, oldFn, newFn, intended) {
  count(cat);
  const a = outcome(oldFn), b = outcome(newFn);
  if (a.startsWith("ok:")) okStats.set(cat, (okStats.get(cat) ?? 0) + 1);
  if (a === b) return;
  if (b.startsWith("err:") && b.includes(REFUSE)) {
    // 옛 판은 어긋난 자리에 써서 글을 깨뜨리거나(ok), 그 깨진 글을 다시 읽다 오류를 낸다(err) — 어느 쪽도 맞는 결과가 아니다
    const k = KNOWN.get(cat) ?? { refused: 0, oldWrong: 0, oldErr: 0 };
    k.refused++;
    if (a.startsWith("err:")) k.oldErr++;
    else if (intended) { let bad = true; try { bad = !intended(oldFn()); } catch { bad = true; } if (bad) k.oldWrong++; }
    KNOWN.set(cat, k);
    return;
  }
  mismatches.push({ cat, input: JSON.stringify(input), old: a.slice(0, 400), neu: b.slice(0, 400) });
}
let reported = 0;
function finish() {
  if (process.env.PARITY_DUMP) writeFileSync(process.env.PARITY_DUMP, JSON.stringify(mismatches)); // 고칠 때 전체 목록을 파일로 본다
  const fresh = mismatches.slice(reported);
  reported = mismatches.length;
  if (!fresh.length) return;
  const per = new Map();
  for (const m of fresh) { const l = per.get(m.cat) ?? []; if (l.length < 2) l.push(m); per.set(m.cat, l); }
  const show = [...per.values()].flat().slice(0, 12).map((m) => `[${m.cat}] 입력 ${m.input.slice(0, 300)}\n  옛 ${m.old}\n  새 ${m.neu}`).join("\n");
  const cats = [...new Set(fresh.map((m) => m.cat))].map((c) => `${c} ${fresh.filter((m) => m.cat === c).length}`).join(" · ");
  assert.fail(`옛 판과 다른 결과 ${fresh.length}건(${cats}):\n${show}`);
}

// ---------- 글 만들기 ----------
const TOKENS = ["", " ", "  ", "\t", ":", ": ", " :", "#", " #", " # 주석", "- ", "-", "?", "'", '"', "''", "\\", '\\"', "[", "]", "{", "}", ",", ", ", "|", ">", "&", "*", "!", "%", "@", "`", "~", "---", "...", "\r", "\n", "\r\n", "\u2028", "\u2029", "\u00a0", "\ufeff", "\u0085", "\u000b", "\f", "\u3000", "\u180e", "\u200b", "\ufffe", "\ud800", "\udc00", "\ud83d", "😀", "한글", "가나다", "é", "ǅ", "٣", "²", "Ⅻ", "ß", "İ", "0", "1", "12", "-1", "+1", "1.5", ".5", "5.", "1e3", "1E+3", "0x1F", "0o7", "0b1", "null", "Null", "true", "False", "TRUE", ".inf", "-.INF", ".NaN", "9007199254740993", "9007199254740991", "1e400", "-0", "0.0", "1_000", "2026-11-21", "12:30", "a", "b", "A", "key", "tags", "title", "constructor", "__proto__", "<<", "prototype", "@name", "1", "2", "3"];
const WORDS = ["a", "b", "key", "tags", "title", "상태", "날짜", "이름", "x y", "한글 키", "k-1", "_u", "1", "12", "2026", "true", "null", "ǅ", "é", "😀", "a:b", "it's", "a b c", "has#hash", "q\"q", "constructor", "__proto__", "date", "created", "aliases", "tag", "@id", "", " "];
function str(r, max = 6) { let s = ""; for (let i = 0, n = 1 + r.int(max); i < n; i++) s += r.pick(TOKENS); return s; }
function word(r) { return r.chance(0.7) ? r.pick(WORDS) : str(r, 3); }
function mutate(r, s, n = 1 + r.int(3)) {
  for (let i = 0; i < n; i++) {
    const at = r.int(s.length + 1);
    const k = r.int(4);
    if (k === 0) s = s.slice(0, at) + r.pick(TOKENS) + s.slice(at);
    else if (k === 1) s = s.slice(0, at) + s.slice(at + 1 + r.int(3));
    else if (k === 2) s = s.slice(0, at) + s.slice(r.int(s.length + 1), r.int(s.length + 1) + 1 + r.int(5)) + s.slice(at);
    else s = s.slice(0, at) + r.pick(["'", '"', "[", "]", "{", "}", ":", "#", ",", "\r", "\n", "\ud800", "\ufffe", "\t"]) + s.slice(at);
  }
  return s;
}

/** 값 칸 글 하나 */
function scalarText(r, depth = 0) {
  switch (r.int(depth > 2 ? 10 : 16)) {
    case 0: return r.pick(["", "null", "~", "true", "false", "0", "-0", "1", "-1", "1.5", "0.1", "1e3", "1E-7", "12345678901234567890", "9007199254740993", "9007199254740991", "1e400", "-1e400", "+5", "5.", ".5", "0x1F", "0o7", "1_0", "2026-11-21", "12:30:45", "1:2", ".inf", ".nan", "yes", "no", "on", "Null"]);
    case 1: return str(r);
    case 2: return word(r);
    case 3: return `"${str(r, 3).replace(/["\\]/g, (c) => (r.chance(0.7) ? "\\" + c : c))}"`;
    case 4: return `'${str(r, 3).replace(/'/g, () => (r.chance(0.8) ? "''" : "'"))}'`;
    case 5: return `"${word(r)}"` + (r.chance(0.3) ? " # 주석" : "");
    case 6: return `'${word(r)}'` + (r.chance(0.3) ? " # 주석" : "");
    case 7: return word(r) + (r.chance(0.4) ? " # 주석" : "") + (r.chance(0.2) ? "#붙은" : "");
    case 8: return r.pick(["한글 문장입니다", "회의록 2026-11-21", "😀 이모지 값", "a, b, c", "a: b", "- x", "#tag", "[x]", "{y}", "a #b", "a#b", "'unclosed", '"unclosed', "  앞뒤 공백  ", "\t탭\t"]);
    case 9: return mutate(r, r.pick(["abc", "a b", "[1, 2]", "{a: 1}", '"q"', "'q'", "12", "true"]));
    case 10: case 11: return "[" + Array.from({ length: r.int(5) }, () => scalarText(r, depth + 1)).join(r.pick([", ", ",", " , ", ",\t"])) + (r.chance(0.15) ? "," : "") + "]";
    case 12: case 13: return "{" + Array.from({ length: r.int(4) }, () => `${r.chance(0.8) ? word(r) : `"${word(r)}"`}${r.pick([": ", ":", " : ", ": "])}${scalarText(r, depth + 1)}`).join(", ") + "}";
    case 14: return "[" + scalarText(r, depth + 1) + "," + "]".repeat(r.int(2) + 1);
    default: return mutate(r, "[" + scalarText(r, depth + 1) + "]");
  }
}

/** 블록 YAML 본문(들여쓰기 목록·중첩) */
function yamlText(r) {
  const eol = r.chance(0.15) ? "\r\n" : "\n";
  const lines = [];
  const ind = (d) => " ".repeat(d * (r.chance(0.9) ? 2 : r.pick([1, 3, 4])));
  const emit = (depth, budget) => {
    for (let i = 0, n = 1 + r.int(budget); i < n; i++) {
      const k = r.int(10);
      if (k < 4) lines.push(`${ind(depth)}${word(r)}: ${scalarText(r)}`);
      else if (k === 4 && depth < 4) { lines.push(`${ind(depth)}${word(r)}:`); emit(depth + 1, 3); }
      else if (k === 5) { lines.push(`${ind(depth)}${word(r)}:`); for (let j = 0, m = 1 + r.int(3); j < m; j++) lines.push(`${ind(depth + (r.chance(0.8) ? 1 : 0))}- ${scalarText(r)}`); }
      else if (k === 6) lines.push(`${ind(depth)}- ${scalarText(r)}`);
      else if (k === 7) lines.push(r.pick(["", "   ", "# 주석", "  # 주석", "\t"]));
      else if (k === 8) lines.push(`${ind(depth)}${str(r)}`);
      else lines.push(`${ind(depth)}"${word(r)}": ${scalarText(r)}`);
    }
  };
  emit(0, 6);
  let s = lines.join(eol) + (r.chance(0.7) ? eol : "");
  if (r.chance(0.4)) s = mutate(r, s);
  return s;
}

/** 머리말 한 줄(여러 줄 값·주석 달린 줄·들여쓴 목록 포함) */
function propLines(r, eol, keyPool) {
  const key = r.chance(0.85) ? r.pick(keyPool) : word(r);
  const k = r.chance(0.12) ? `"${key}"` : r.chance(0.04) ? `'${key}'` : key;
  switch (r.int(12)) {
    case 0: return [`${k}:`];
    case 1: return [`${k}:`, ...Array.from({ length: 1 + r.int(3) }, () => `${r.pick(["  ", "", "    ", "\t"])}- ${scalarText(r, 2)}`), ...(r.chance(0.2) ? ["  # 목록 주석"] : [])];
    case 2: return [`${k}: ${scalarText(r)}${r.chance(0.3) ? " # 줄 끝 주석" : ""}`];
    case 3: return [`${k}:   ${scalarText(r)}`];
    case 4: return [`${k}: ${scalarText(r)}`, `  ${r.pick(["# 안쪽 주석", "이어진 글", "- x"])}`];
    case 5: return [`# 주석 줄`, `${k}: ${scalarText(r)}`];
    case 6: return [`${k}:\t${scalarText(r)}`];
    default: return [`${k}: ${scalarText(r)}`];
  }
}
const SAFE_STR = ["값", "한글 문장입니다", "hello world", "x-y", "a.b", "2026-11-21", "12:30", "😀 이모지", "tab\tinside", "줄\n바꿈", "it's", 'q"q', "a, b", "[x]", "{y}", "# 해시", "- 대시", "a: b", " 앞공백", "뒤공백 ", "", "true", "null", "12", "1.5", "~", "\ud800", "\ufffe", "é", "ǅ", "٣", "Ⅻ"];
const PLAIN_OK = ["값", "한글 문장입니다", "hello world", "x-y", "a.b", "2026-11-21", "12:30", "😀 이모지", "it's", "true", "null", "12", "-3", "1.5", "1e3", "0.1", "~", "", "9007199254740991", "é", "ǅ", "Ⅻ", "a#b", "한글#붙음"];
/** 읽을 수 있는 값 글(관대하지 않은 읽기도 통과하는 것 위주) */
function cleanScalar(r, depth = 0) {
  switch (r.int(depth > 1 ? 5 : 8)) {
    case 0: case 1: return r.pick(PLAIN_OK);
    case 2: return JSON.stringify(r.pick(SAFE_STR));
    case 3: return `'${r.pick(SAFE_STR).replace(/[\r\n]/g, "").replace(/'/g, "''")}'`;
    case 4: return r.pick(["true", "false", "null", "0", "-0", "1", "-12", "3.14", "1e21".replace("e21", "e2"), "9007199254740991"]);
    case 5: return "[" + Array.from({ length: r.int(4) }, () => cleanScalar(r, depth + 1)).join(r.pick([", ", ","])) + "]";
    case 6: return "{" + Array.from({ length: r.int(3) }, (_, i) => `k${i}${r.pick([": ", ":"])}${cleanScalar(r, depth + 1)}`).join(", ") + "}";
    default: return r.pick(PLAIN_OK) + " # 주석";
  }
}
/** 읽히는 머리말 줄들: 키는 겹치지 않고 값은 읽히는 글 */
function cleanLines(r, nested = true) {
  const pool = [...new Set(Array.from({ length: 1 + r.int(7) }, () => r.pick(WORDS.filter((w) => w && w.trim() === w && !["__proto__", "constructor", "<<"].includes(w) && !w.startsWith("@")))))];
  const lines = [];
  for (const key of pool) {
    const k = r.chance(0.15) ? JSON.stringify(key) : r.chance(0.05) ? `'${key}'` : key;
    switch (r.int(9)) {
      case 0: lines.push(`${k}:`); break;
      case 1: case 2: lines.push(`${k}:`, ...Array.from({ length: 1 + r.int(3) }, () => `${r.pick(["  ", "", "    "])}- ${cleanScalar(r, 2)}`), ...(r.chance(0.2) ? ["  # 목록 주석"] : [])); break;
      case 3: lines.push(`${k}:${r.pick([" ", "   ", "\t"])}${cleanScalar(r)}`); break;
      case 4: lines.push(`# 위 주석`, `${k}: ${cleanScalar(r)}`); break;
      case 5: lines.push(`${k}: ${cleanScalar(r)}`, `  # 안쪽 주석`); break;
      case 6: if (nested) { lines.push(`${k}:`, ...Array.from({ length: 1 + r.int(3) }, (_, i) => `  s${i}: ${cleanScalar(r, 2)}`)); break; } // falls through
      default: lines.push(`${k}: ${cleanScalar(r)}`);
    }
    if (r.chance(0.08)) lines.push("");
  }
  return lines;
}
/** 거의 다 읽히는 노트(쓰기 시험이 오류만 견주지 않게) */
function cleanNote(r) {
  const eol = r.chance(0.2) ? "\r\n" : "\n";
  const lines = cleanLines(r);
  const body = Array.from({ length: r.int(4) }, () => r.pick(["# 제목", "본문 한 줄", "---", "- [ ] 할 일", "", "[[링크]]", "x: y", "😀"])).join(eol);
  let s = ["---", ...lines, r.chance(0.9) ? "---" : "..."].join(eol) + (r.chance(0.9) ? eol : "") + body;
  if (r.chance(0.1)) s = "\ufeff" + s;
  if (r.chance(0.1)) s = body ? body + eol + s : s; // 머리말이 맨 앞이 아님(머리말 없는 노트)
  return s;
}
function noteText(r) {
  if (r.chance(0.6)) return cleanNote(r);
  const crlf = r.chance(0.18);
  const eol = crlf ? "\r\n" : "\n";
  const pool = r.chance(0.5) ? WORDS.slice(0, 10) : WORDS;
  const body = Array.from({ length: r.int(4) }, () => r.pick(["# 제목", "본문 한 줄", "---", "...", "- [ ] 할 일", "", "[[링크]]", "x: y"])).join(eol);
  let s;
  const shape = r.int(20);
  if (shape === 0) s = body;
  else if (shape === 1) s = "---" + eol + body;
  else if (shape === 2) s = `---${eol}${eol}---${eol}${body}`;
  else if (shape === 3) s = `---${eol}---`;
  else if (shape === 4) s = `---${eol}${propLines(r, eol, pool)[0]}${eol}...${eol}${body}`;
  else {
    const lines = [];
    for (let i = 0, n = r.int(7); i < n; i++) lines.push(...propLines(r, eol, pool));
    const close = r.chance(0.9) ? r.pick(["---", "---", "---", "...", "--- ", "---\t"]) : r.pick(["--", "- - -", "", "----"]);
    s = ["---" + (r.chance(0.05) ? " " : ""), ...lines, close].join(eol) + (r.chance(0.85) ? eol : "") + body;
  }
  if (r.chance(0.12)) s = "\ufeff" + s;
  if (r.chance(0.3)) s = mutate(r, s);
  return s;
}

/** 저장할 값: 글·수·참거짓·null·undefined·목록·객체·못 옮기는 값 */
function valueOf(r, depth = 0) {
  switch (r.int(depth > 1 ? 9 : 16)) {
    case 0: return r.pick([0, -0, 1, -1, 1.5, 0.1, 2 ** 53 - 1, 2 ** 53, 2 ** 53 + 2, 1e21, 1e-7, -1e-7, 123456789.125, NaN, Infinity, -Infinity, 5e-324, 1.7976931348623157e308, 12, 2026]);
    case 1: return r.pick([true, false]);
    case 2: return r.pick([null, undefined]);
    case 3: return r.pick(["", " ", "true", "null", "12", "1.5", "~", "a b", "a: b", "# x", "- x", "x #y", "한글", "😀", "it's", 'q"q', "a\nb", "a\tb", "\ud800", "\ufffe", "-", "?", "---", "[a]", "a,b", "1e3", "0x1F", " lead", "trail ", "'x'", '"x"']);
    case 4: case 5: case 6: return str(r, 4);
    case 7: return word(r);
    case 8: return r.chance(0.5) ? "" : str(r, 2);
    case 9: case 10: case 11: return Array.from({ length: r.int(5) }, () => valueOf(r, depth + 1));
    case 12: { const o = r.chance(0.5) ? {} : Object.create(null); for (let i = 0, n = r.int(3); i < n; i++) o[word(r) || "k"] = valueOf(r, depth + 1); return o; }
    case 13: return r.pick([() => {}, new Date(0), Symbol("s"), 10n, /x/]);
    case 14: { const a = Array.from({ length: 1 + r.int(4) }, () => r.pick(["a", "b c", "1", "'q'", 2, true, null, "x, y", "[z]"])); if (r.chance(0.15)) delete a[r.int(a.length)]; return a; } // 가끔 구멍 난 배열(옛 every·map 이 건너뜀)
    default: return [];
  }
}
const keyOf = (r, keys) => (r.chance(0.7) && keys.length ? r.pick(keys) : r.chance(0.7) ? r.pick(WORDS) : r.pick(["", "a\nb", "a\u0000b", "__proto__", "constructor", "prototype", "<<", "@x", "@", str(r, 3), 5, null, undefined, {}]));
const keysOfNote = (text) => { try { return [...OF.readFrontmatter(text, { lenient: true }).entries.keys()]; } catch { return []; } };

// ====================================================================
// 값 읽기(YAML)
// ====================================================================
test("parseScalar: 손으로 고른 경계 사례 + 난수 12000건이 옛 판과 같다(값·모양·-0·오류 글·줄 번호)", () => {
  const hand = ["", " ", "~", "null", "Null", "true", "false", "True", "-0", "0", "+1", "1e3", "1E-7", "9007199254740993", "9007199254740991", "1e400", "-1e400", "0.0", ".5", "5.", "0x1F", "2026-11-21", "12:30", "한글", "😀", "\ud800", "\ufffe", "\ud800\udc00", "a: b", "a:b", "'a'", "'it''s'", "'a'b'", "'unclosed", '"a\\nb"', '"\\u0041"', '"\\ud800"', '"\\x"', '"a"b', '"unclosed', "[]", "[ ]", "[,]", "[a,]", "[a,,b]", "[a, b]", "[[1],[2]]", "[a", "a]", "{}", "{ }", "{a: 1}", "{a: 1, a: 2}", "{a}", "{a: }", "{:}", "{__proto__: 1}", "{constructor: 1}", "{<<: 1}", "{'': 1}", "{\"a\": [1, {b: 2}]}", "&a x", "*a", "!t x", "|", ">", "@x", "`x", "%x", "---", "...", "a #b", "a#b", " # c", "a \t# c", "[a #b]", '"a" # c', "'a' # c", "a [b", "a {b}", "[".repeat(40) + "]".repeat(40), "[".repeat(33) + "]".repeat(33), "[".repeat(32) + "]".repeat(32), "{a: ".repeat(34) + "1" + "}".repeat(34)];
  for (const s of hand) {
    for (const [line, depth] of [[undefined, 0], [3, 0], [0, 0], [7, 31], [7, 32], [7, 33]]) compare("parseScalar", [s, line, depth], () => OY.parseScalar(s, line, depth), () => NY.parseScalar(s, line, depth));
    compare("parseScalar", [s], () => OY.parseScalar(s), () => NY.parseScalar(s));
  }
  const r = rng(101);
  for (let i = 0; i < 12000 * X; i++) {
    const s = scalarText(r);
    const line = r.chance(0.5) ? 1 + r.int(40) : undefined;
    compare("parseScalar", [s, line], () => OY.parseScalar(s, line), () => NY.parseScalar(s, line));
  }
  finish();
});

test("parseYaml: 블록·목록·중첩·주석·CRLF·중복 키·들여쓰기 난수 8000건 + 경계(크기 상한·깊이)가 옛 판과 같다", () => {
  const hand = ["", "a: 1", "a: 1\nb: 2", "a: 1\na: 2", "- 1\n- 2", "a:\n  - 1\n  - 2", "a:\n- 1\n- 2", "a:\n  b:\n    c: 1", "a: 1\n b: 2", "\ta: 1", "a: 1\r\nb: 2\r\n", "# c\na: 1 # d\n\nb: 2", "a: [1, 2\nb: 3", "a: 'x\ny'", "? a\n: b", "a: |\n  x", "a: &x 1", "__proto__: 1", "a: 1\n\n\n  \nb: 2", "한글: 값\n😀: 이모지", "a: 1\u2028b: 2", "a: 1\rb: 2", "a:\n  - b: 1\n    c: 2", "- a: 1\n  b: 2", "- - 1", "a: 1\n- b", "- a\nb: 1", "\ufeffa: 1", "\ud800: 1", "a: \ud800", "a: \ufffe", "a:\n" + "  b:\n".repeat(31) + "  ".repeat(32) + "c: 1", "a:\n" + "  ".repeat(1) + "b:\n".repeat(40)];
  for (const s of hand) compare("parseYaml", s, () => OY.parseYaml(s), () => NY.parseYaml(s));
  const big = (n) => "k: " + "x".repeat(n - 3);
  for (const n of [262143, 262144, 262145]) compare("parseYaml", `크기 ${n}`, () => OY.parseYaml(big(n)), () => NY.parseYaml(big(n)));
  for (const v of [1, null, undefined, {}, ["a"]]) compare("parseYaml", `글 아님 ${canon(v)}`, () => OY.parseYaml(v), () => NY.parseYaml(v));
  const r = rng(102);
  for (let i = 0; i < 8000 * X; i++) { const s = r.chance(0.5) ? cleanLines(r).join(r.chance(0.2) ? "\r\n" : "\n") + (r.chance(0.5) ? "\n" : "") : yamlText(r); compare("parseYaml", s, () => OY.parseYaml(s), () => NY.parseYaml(s)); }
  finish();
});

test("stripComment·splitMapping·assertKey·keyText·coreString: 난수 글 12000건이 옛 판과 같다", () => {
  const r = rng(103);
  const pool = () => (r.chance(0.5) ? str(r, 8) : mutate(r, scalarText(r) + (r.chance(0.5) ? ": " + scalarText(r) : "")));
  for (let i = 0; i < 12000 * X; i++) {
    const s = pool(), flow = r.chance(0.4);
    compare("stripComment", s, () => OY.stripComment(s), () => NY.stripComment(s));
    compare("splitMapping", [s, flow], () => OY.splitMapping(s, flow), () => NY.splitMapping(s, flow));
    compare("assertKey", s, () => OY.assertKey(s), () => NY.assertKey(s));
    compare("assertKey", [s, 4], () => OY.assertKey(s, 4), () => NY.assertKey(s, 4));
    compare("keyText", s, () => OY.keyText(s), () => NY.keyText(s));
    compare("coreString", s, () => OY.coreString(s), () => NY.coreString(s));
  }
  for (const k of ["", "a", "a b", "a-b", "a b ", "-a", "_a", "1", "１", "ǅ", "한글", "😀", "a\nb", "a\u0000b", "__proto__", "<<", 5, null, undefined, "\ud800", "\ufffe", "a\u2028b", "٣x", "x٣", "Ⅻ", "ⅻx", "x²"]) {
    compare("keyText", k, () => OY.keyText(k), () => NY.keyText(k));
    compare("assertKey", k, () => OY.assertKey(k), () => NY.assertKey(k));
    compare("coreString", k, () => OY.coreString(k), () => NY.coreString(k));
  }
  finish();
});

// ====================================================================
// 머리말 읽기·쓰기
// ====================================================================
test("readFrontmatter: 노트 난수 14000건(엄격·관대)이 옛 판과 같다 — 값·미지원 글·위치·오류와 오류에 붙는 머리말 자리", () => {
  const hand = ["", "본문", "---", "---\n", "---\n---", "---\n---\n", "---\r\n---\r\n본문", "---\na: 1\n---\n본문", "---\na: 1\n...\n본문", "\ufeff---\na: 1\n---", "---\na: 1", "---\na: 1\n--", "---\n\n\n---", "---\n# 주석\n---", "---\nx\n---", "---\na: 1\na: 2\n---", "---\na: 1\n  b: 2\n---", "---\na: [1\n---", "---\ntags:\n- a\n- b\n---", "---\ntags:\n  - a\n  - b # c\n---", "---\ntitle: 회의: 정리\n---", "---\ntags: #a\n---", "---\n__proto__: 1\n---", "---\n\"a\": 1\n---", "---\n---\n---", "---  \na: 1\n---  \n", "---\ta: 1\n---", "\n---\na: 1\n---", "---\r\na: 1\r\nb: 2\r\n---\r\n", "---\r\ra: 1\n---\n", "\r---\na: 1\n---\n", "---\na: 1\r\n---\n", "---\na: 1\rb: 2\n---\n", "---\na: \ud800\n---\n", "---\n\ud800: 1\n---\n", "---\na: \ufffe\n---\n", "---\n한글: 😀\n---\n본문 😀", "---\na: 1\n---\n---\nb: 2\n---", "---\na: 1\u2028b\n---"];
  for (const s of hand) for (const lenient of [false, true]) compare("readFrontmatter", [s, lenient], () => readView(OF.readFrontmatter(s, { lenient })), () => readView(NF.readFrontmatter(s, { lenient })));
  compare("readFrontmatter", "기본 인자", () => readView(OF.readFrontmatter("---\na: 1\n---")), () => readView(NF.readFrontmatter("---\na: 1\n---")));
  for (const v of [1, null, undefined, {}, ["---"]]) compare("readFrontmatter", `글 아님 ${canon(v)}`, () => OF.readFrontmatter(v), () => NF.readFrontmatter(v));
  const r = rng(201);
  for (let i = 0; i < 14000 * X; i++) {
    const s = noteText(r), lenient = r.chance(0.4);
    compare("readFrontmatter", [s, lenient], () => readView(OF.readFrontmatter(s, { lenient })), () => readView(NF.readFrontmatter(s, { lenient })));
  }
  finish();
});

test("readFrontmatterKey·listProps: 난수 6000건이 옛 판과 같다(키 순서·못 읽은 키·값 없음 구별)", () => {
  const r = rng(202);
  for (let i = 0; i < 6000 * X; i++) {
    const s = noteText(r), keys = keysOfNote(s), key = keyOf(r, keys);
    compare("readFrontmatterKey", [s, key], () => OF.readFrontmatterKey(s, key), () => NF.readFrontmatterKey(s, key));
    compare("listProps", s, () => OP.listProps(s), () => NP.listProps(s));
  }
  for (const v of [1, null, undefined, {}]) compare("listProps", `글 아님 ${canon(v)}`, () => OP.listProps(v), () => NP.listProps(v));
  finish();
});

test("updateFrontmatter: 난수 8000건이 옛 판과 바이트까지 같다(홀로 있는 CR 머리말은 알려진 차이)", () => {
  const r = rng(203);
  for (let i = 0; i < 8000 * X; i++) {
    const s = noteText(r), keys = keysOfNote(s), key = keyOf(r, keys), v = valueOf(r);
    compareWrite("updateFrontmatter", [s, key, canon(v)], () => OF.updateFrontmatter(s, key, v), () => NF.updateFrontmatter(s, key, v), (out) => canon(OF.readFrontmatter(out).data[key]) === canon(v) || (v === undefined));
  }
  for (const [s, key, v] of [[1, "a", 1], [null, "", 1], [undefined, "@a", 1], [{}, "a", 1], ["---\na: 1\n---", "a", 1], ["---\na: 1\n---", "a", "1"], ["---\na: 1\n---", "b", undefined]]) {
    compare("updateFrontmatter", [s, key], () => OF.updateFrontmatter(s, key, v), () => NF.updateFrontmatter(s, key, v));
  }
  finish();
});

test("renameFrontmatterKey: 난수 4000건이 옛 판과 같다", () => {
  const r = rng(204);
  for (let i = 0; i < 4000 * X; i++) {
    const s = noteText(r), keys = keysOfNote(s), from = keyOf(r, keys), to = r.chance(0.3) ? from : keyOf(r, keys);
    compareWrite("renameFrontmatterKey", [s, from, to], () => OF.renameFrontmatterKey(s, from, to), () => NF.renameFrontmatterKey(s, from, to), (out) => { const d = OF.readFrontmatter(out).data; return Object.hasOwn(d, to) || from === to; });
  }
  for (const [s, a, b] of [[1, "a", "b"], [1, "", "b"], [1, "a", "@b"], [1, "@a", ""], [null, "a", "b"]]) compare("renameFrontmatterKey", [s, a, b], () => OF.renameFrontmatterKey(s, a, b), () => NF.renameFrontmatterKey(s, a, b));
  finish();
});

// ====================================================================
// 속성 고치기
// ====================================================================
test("encodeScalar: 난수 값 5000건 × 이전 글·흐름이 옛 판과 같다", () => {
  const r = rng(301);
  for (let i = 0; i < 5000 * X; i++) {
    const v = valueOf(r), prev = r.chance(0.3) ? undefined : r.pick(["", "'a'", '"a"', " 'a'", " \"a\"", "x", "[a]", "'", str(r, 2)]), flow = r.chance(0.4);
    compare("encodeScalar", [canon(v), prev, flow], () => OP.encodeScalar(v, prev, flow), () => NP.encodeScalar(v, prev, flow));
  }
  compare("encodeScalar", "기본 인자", () => OP.encodeScalar("a"), () => NP.encodeScalar("a"));
  compare("encodeScalar", "toString 바꾼 객체", () => OP.encodeScalar({ toString: () => "ts" }), () => NP.encodeScalar({ toString: () => "ts" }));
  compare("encodeScalar", "null 원형", () => OP.encodeScalar(Object.create(null)), () => NP.encodeScalar(Object.create(null)));
  finish();
});

test("setProp: 난수 9000건이 옛 판과 바이트까지 같다(홀로 있는 CR 머리말은 알려진 차이)", () => {
  const r = rng(302);
  for (let i = 0; i < 9000 * X; i++) {
    const s = noteText(r), keys = keysOfNote(s), key = keyOf(r, keys), v = valueOf(r);
    compareWrite("setProp", [s, key, canon(v)], () => OP.setProp(s, key, v), () => NP.setProp(s, key, v), (out) => canon(OF.readFrontmatter(out).data[key]) === canon(v === undefined ? null : v) || Array.isArray(v));
  }
  for (const [s, key, v] of [[1, "a", 1], [1, "", 1], [1, "@a", 1], [1, "a", undefined], [1, "a", { x: 1 }], [null, "a", NaN], [{}, "a", [1, Infinity]]]) compare("setProp", [s, key], () => OP.setProp(s, key, v), () => NP.setProp(s, key, v));
  finish();
});

test("removeProp·moveProp·renameProp: 난수 9000건이 옛 판과 같다", () => {
  const r = rng(303);
  for (let i = 0; i < 3000 * X; i++) {
    const s = noteText(r), keys = keysOfNote(s), key = keyOf(r, keys);
    compareWrite("removeProp", [s, key], () => OP.removeProp(s, key), () => NP.removeProp(s, key), (out) => !Object.hasOwn(OF.readFrontmatter(out).data, key));
  }
  for (let i = 0; i < 3000 * X; i++) {
    const s = noteText(r), keys = keysOfNote(s), key = keyOf(r, keys), target = r.chance(0.1) ? key : keyOf(r, keys), after = r.chance(0.5) ? r.pick([true, false, 1, 0, "x", undefined]) : undefined;
    compareWrite("moveProp", [s, key, target, after], () => OP.moveProp(s, key, target, after), () => NP.moveProp(s, key, target, after), null);
  }
  for (let i = 0; i < 3000 * X; i++) {
    const s = noteText(r), keys = keysOfNote(s), from = keyOf(r, keys), to = keyOf(r, keys);
    compareWrite("renameProp", [s, from, to], () => OP.renameProp(s, from, to), () => NP.renameProp(s, from, to), null);
  }
  for (const [s, k, t] of [[1, "a", "b"], [1, "a", "a"], [null, 1, 2], ["---\na: 1\n---", 1, 2], ["---\na: 1\n---", 1, "a"], ["---\na: [\n---", 1, 2], [1, "a", 1]]) {
    compare("removeProp", [s, k], () => OP.removeProp(s, k), () => NP.removeProp(s, k));
    compare("moveProp", [s, k, t], () => OP.moveProp(s, k, t), () => NP.moveProp(s, k, t));
  }
  finish();
});

test("왕복: 읽은 값을 그대로 setProp 하면 원문이 글자 하나 안 바뀐다(옛·새 같음) — 난수 노트 4000건", () => {
  const r = rng(304);
  for (let i = 0; i < 4000 * X; i++) {
    const s = noteText(r);
    let o; try { o = OF.readFrontmatter(s); } catch { continue; }
    for (const key of o.entries.keys()) {
      if (Object.hasOwn(o.unsupported, key)) continue;
      const v = o.data[key];
      compareWrite("왕복 setProp", [s, key], () => OP.setProp(s, key, v), () => NP.setProp(s, key, v), null);
    }
  }
  finish();
});

// ====================================================================
// 알려진 차이·경계 확인
// ====================================================================
test("알려진 차이 1: 머리말에 홀로 있는 CR — 읽기는 옛 판과 같고, 쓰기는 옛 판이 글을 깨뜨리는 자리를 새 판이 거절한다", () => {
  // 옛 linesOf 는 홀로 있는 CR 줄을 건너뛰면서 위치를 '맞은 글 길이'만큼만 더해 뒤 줄의 위치가 줄마다 어긋난다
  const text = "---\nx: 1\rb: 2\nc: 3\n---\n본문 줄입니다\n";
  compare("CR 읽기", text, () => readView(OF.readFrontmatter(text)), () => readView(NF.readFrontmatter(text)));
  const broken = OP.setProp(text, "c", "고침");
  assert.notEqual(broken, text.replace("c: 3", "c: 고침"), "옛 판은 엉뚱한 자리를 덮어 글이 깨진다(재현)");
  assert.throws(() => NP.setProp(text, "c", "고침"), /홀로 있는 줄바꿈/);
  assert.throws(() => NF.updateFrontmatter(text, "c", "고침"), /홀로 있는 줄바꿈/);
  assert.throws(() => NF.renameFrontmatterKey(text, "c", "d"), /홀로 있는 줄바꿈/);
  // 본문(머리말 밖)의 CR 은 영향이 없다
  const ok = "---\na: 1\n---\n본문\rCR 있음\n";
  compare("CR 본문 쓰기", ok, () => OP.setProp(ok, "a", 2), () => NP.setProp(ok, "a", 2));
});

test("머리말 없는 노트의 홀로 있는 CR: 머리말을 맨 앞에 붙이는 쓰기는 거절하지 않고 옛 판과 바이트까지 같다(결함 찾기 1회차)", () => {
  const notes = ["제목\r부제\n본문", "a\rb\r", "\r", "본문\r", "\r---\r", "\uFEFF제목\r부제\n본문", "a\r\nb\rc\r\n", "---\rx: 1\r---\r", "- x\r"];
  for (const t of notes) {
    for (const [k, v] of [["a", 1], ["k", "v"], ["tags", ["x", "y"]], ["n", null], ["a", true]]) {
      compare("CR 머리말 없음 updateFrontmatter", [t, k, v], () => OF.updateFrontmatter(t, k, v), () => NF.updateFrontmatter(t, k, v));
      compare("CR 머리말 없음 setProp", [t, k, v], () => OP.setProp(t, k, v), () => NP.setProp(t, k, v));
    }
    compare("CR 머리말 없음 removeProp", t, () => OP.removeProp(t, "a"), () => NP.removeProp(t, "a"));
    compare("CR 머리말 없음 moveProp", t, () => OP.moveProp(t, "a", "b", true), () => NP.moveProp(t, "a", "b", true));
    compare("CR 머리말 없음 renameProp", t, () => OP.renameProp(t, "a", "b"), () => NP.renameProp(t, "a", "b"));
    compare("CR 머리말 없음 renameFrontmatterKey", t, () => OF.renameFrontmatterKey(t, "a", "b"), () => NF.renameFrontmatterKey(t, "a", "b"));
  }
  assert.equal(NF.updateFrontmatter("제목\r부제\n본문", "a", 1), "---\na: 1\n---\n제목\r부제\n본문");
  assert.equal(NP.setProp("a\rb\r", "k", "v"), "---\nk: v\n---\na\rb\r");
});

test("듬성한 배열(구멍) 값: 옛 every·map 처럼 검사를 통과하고 updateFrontmatter 는 null, setProp 는 빈 칸·빈 줄로 쓴다(결함 찾기 1회차)", () => {
  const sparse = [, "a"]; // eslint-disable-line no-sparse-arrays
  const trailing = ["a", ,]; // eslint-disable-line no-sparse-arrays
  const onlyHole = [,]; // eslint-disable-line no-sparse-arrays
  const undefEl = [undefined, "a"]; // 명시한 undefined 는 옛 판도 거절
  const texts = ["", "---\nt: 1\n---\n", "---\nt: [x, y]\n---\n", "---\nt:\n  - x\n  - y\n---\n", "---\nt: [null, a]\n---\n", "---\nt:\n  - a\n---\n", "---\r\nt: [a]\r\n---\r\n본문", "---\nt: [[1], [2]]\n---\n"];
  for (const v of [sparse, trailing, onlyHole, undefEl, ["a", , "b", , "c"], [, , ,]]) { // eslint-disable-line no-sparse-arrays
    for (const t of texts) {
      compare("구멍 updateFrontmatter", [t, v.length], () => OF.updateFrontmatter(t, "t", v), () => NF.updateFrontmatter(t, "t", v));
      compare("구멍 setProp", [t, v.length], () => OP.setProp(t, "t", v), () => NP.setProp(t, "t", v));
    }
  }
  assert.equal(NF.updateFrontmatter("---\nt: 1\n---\n", "t", sparse), "---\nt: [null,\"a\"]\n---\n");
  assert.equal(outcome(() => NF.updateFrontmatter("---\nt: 1\n---\n", "t", undefEl)), outcome(() => OF.updateFrontmatter("---\nt: 1\n---\n", "t", undefEl)));
});

test("알려진 차이 2: 글이 아닌 입력의 TypeError 글", () => {
  // 글이 아닌 값을 YAML 읽개에 직접 넘기면 옛 판은 JS 엔진의 TypeError 글(Cannot read properties…)을 던지고 새 판은 한국어 글을 던진다
  assert.throws(() => NY.parseScalar(5), TypeError);
  assert.throws(() => OY.parseScalar(5), TypeError);
  assert.notEqual(outcome(() => NY.parseScalar(5)), outcome(() => OY.parseScalar(5)));
});

test("글 경계: 짝 없는 서로게이트·U+FFFE·U+E000대(부호화 표지와 같은 글자)가 든 머리말을 그대로 읽고 쓴다", () => {
  const cases = ["\ud800", "a\udc00b", "\ud83d", "\ufffe", "\ufffe\ud800", "\ue000", "\ufffe\ue000", "😀\ud800😀", "\uffff"];
  for (const v of cases) {
    const text = `---\nk: ${JSON.stringify(v)}\nm: ${v.replace(/[\r\n:#'"\\[\]{},]/g, "")}\n---\n본문`;
    compare("경계 읽기", v, () => readView(OF.readFrontmatter(text)), () => readView(NF.readFrontmatter(text)));
    compare("경계 쓰기", v, () => OP.setProp(text, "k", v), () => NP.setProp(text, "k", v));
    compare("경계 쓰기", v, () => OF.updateFrontmatter(text, "z" + v, v), () => NF.updateFrontmatter(text, "z" + v, v));
    compare("경계 목록", v, () => OP.listProps(text), () => NP.listProps(text));
    compare("경계 키", v, () => OP.setProp(text, v, "x"), () => NP.setProp(text, v, "x"));
  }
  finish();
});

test("깊은 중첩: 흐름 목록 40단·블록 40단과 큰 머리말(4 MiB)에서 WASM 이 죽지 않고 옛 판과 같은 오류를 던진다", () => {
  const deep = `---\na: ${"[".repeat(60)}${"]".repeat(60)}\nb: 1\n---\n`;
  compare("깊이", "흐름 60", () => readView(OF.readFrontmatter(deep)), () => readView(NF.readFrontmatter(deep)));
  compare("깊이", "흐름 60 관대", () => readView(OF.readFrontmatter(deep, { lenient: true })), () => readView(NF.readFrontmatter(deep, { lenient: true })));
  const blocks = "a:\n" + Array.from({ length: 60 }, (_, i) => `${"  ".repeat(i + 1)}k${i}:`).join("\n") + "\n" + "  ".repeat(61) + "z: 1";
  compare("깊이", "블록 60", () => OY.parseYaml(blocks), () => NY.parseYaml(blocks));
  const huge = `---\n${Array.from({ length: 60000 }, (_, i) => `키${i}: 값${i}`).join("\n")}\n---\n본문`;
  assert.ok(huge.length > 700000);
  compare("큰 머리말", "6만 줄", () => readView(OF.readFrontmatter(huge)), () => readView(NF.readFrontmatter(huge)));
  // 깊은 값(저장할 값)·긴 목록·긴 글: 옛 판은 목록 안 목록이 이미 저장 불가라 깊이 재귀 없이 오류를 낸다 — 새 판도 같은 오류(깊이 상한 오류가 아님)
  const nest = (n, leaf) => { let v = leaf; for (let i = 0; i < n; i++) v = [v]; return v; };
  const nestObj = (n) => { let v = {}; for (let i = 0; i < n; i++) v = { k: v }; return v; };
  const base = "---\na: 1\nb: [x, y]\n---\n";
  for (const n of [1, 2, 3, 59, 60, 61, 64, 65, 200, 20000, 300000]) {
    for (const [name, v] of [["목록", nest(n, 1)], ["객체", nestObj(n)]]) {
      compare("깊은 값", [name, n], () => OF.updateFrontmatter(base, "a", v), () => NF.updateFrontmatter(base, "a", v));
      compare("깊은 값", [name, n], () => OF.updateFrontmatter(base, "c", v), () => NF.updateFrontmatter(base, "c", v));
      compare("깊은 값", [name, n], () => OP.setProp(base, "b", v), () => NP.setProp(base, "b", v));
    }
  }
  for (const n of [33, 100, 100000]) {
    const t = "[".repeat(n) + "]".repeat(n), o = "{a: ".repeat(n) + "1" + "}".repeat(n);
    compare("깊은 입력", ["[", n], () => OY.parseScalar(t), () => NY.parseScalar(t));
    compare("깊은 입력", ["{", n], () => OY.parseScalar(o), () => NY.parseScalar(o));
    compare("깊은 입력", ["머리말", n], () => readView(OF.readFrontmatter(`---\na: ${t}\n---\n`)), () => readView(NF.readFrontmatter(`---\na: ${t}\n---\n`)));
  }
  const longList = Array.from({ length: 100000 }, (_, i) => "항목 " + i);
  compare("긴 목록", "10만", () => OP.setProp(base, "b", longList), () => NP.setProp(base, "b", longList));
  const longStr = "가".repeat(3_000_000);
  compare("긴 글", "300만 자", () => OF.updateFrontmatter(base, "a", longStr).length, () => NF.updateFrontmatter(base, "a", longStr).length);
  // 큰 머리말을 읽은 뒤에도 WASM 이 멀쩡하다(패닉으로 인스턴스가 깨졌다면 다음 호출이 실패한다)
  assert.equal(NF.readFrontmatterKey("---\na: 1\n---", "a"), 1);
  finish();
});

test("시험이 센 사례 수를 보고한다", () => {
  let total = 0;
  for (const n of stats.values()) total += n;
  const rows = [...stats].map(([k, n]) => `${k} ${n}(값 ${okStats.get(k) ?? 0})`).join(" · ");
  const known = [...KNOWN].map(([k, v]) => `${k}: 거절 ${v.refused}건(옛 판이 깨뜨림 ${v.oldWrong}건·깨진 글을 읽다 오류 ${v.oldErr}건)`).join(" · ") || "없음";
  console.log(`비교 ${total}건, 어긋남 ${mismatches.length}건 — ${rows}\n알려진 차이: ${known}`);
  assert.equal(mismatches.length, 0);
  assert.ok(total >= 50000 * X, `비교 건수 ${total}`);
});

await run();
