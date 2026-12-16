// 속성 종류(3차 C, 결정 14): 값은 노트 머리말(YAML)에 Obsidian 도 읽는 모양으로 둔다.
//   글·URL → "글" · 숫자 → 12 · 체크박스 → true · 선택·상태 → "이름" · 다중 선택 → ["가", "나"]
//   날짜 → "2026-10-24" 또는 범위 "2026-10-24/2026-10-30"(ISO 8601 구간) · 파일·관계 → ["[[이름]]", …]
//   만든 시각·고친 시각·롤업·수식 → 머리말에 쓰지 않고 계산(만든 시각은 머리말 created 가 있으면 그것)
import { compileFormula, evaluateFormula, utcDay } from './formula.js';
import { assertKey } from './yaml.js';
import { ymd, hm } from '../datefmt.js';

export const PROP_TYPES = Object.freeze([
  ['text', '글'], ['number', '숫자'], ['select', '선택'], ['multi', '다중 선택'], ['status', '상태'], ['date', '날짜'],
  ['checkbox', '체크박스'], ['url', 'URL'], ['file', '파일'], ['created', '만든 시각'], ['edited', '고친 시각'],
  ['relation', '관계'], ['rollup', '롤업'], ['formula', '수식'],
]);
export const TYPE_LABEL = new Map(PROP_TYPES);
export const COMPUTED = new Set(['created', 'edited', 'rollup', 'formula']);
export const COLORS = Object.freeze(['default', 'gray', 'brown', 'orange', 'yellow', 'green', 'blue', 'purple', 'pink', 'red']);
export const COLOR_LABEL = new Map([['default', '기본'], ['gray', '회색'], ['brown', '갈색'], ['orange', '주황'], ['yellow', '노랑'], ['green', '초록'], ['blue', '파랑'], ['purple', '보라'], ['pink', '분홍'], ['red', '빨강']]);
export const STATUS_GROUPS = Object.freeze([['todo', '할 일'], ['doing', '진행'], ['done', '완료']]);
export const ROLLUP_FNS = Object.freeze([['count', '개수'], ['show', '값 보이기'], ['sum', '합계'], ['average', '평균'], ['min', '최솟값'], ['max', '최댓값'], ['checked', '체크 비율(%)'], ['earliest', '가장 이른 날짜'], ['latest', '가장 늦은 날짜']]);
export const DEFAULT_STATUS = Object.freeze([
  { name: '시작 전', color: 'gray', group: 'todo' }, { name: '진행 중', color: 'blue', group: 'doing' }, { name: '완료', color: 'green', group: 'done' },
]);

const str = (v, max = 200) => typeof v === 'string' ? Array.from(v).slice(0, max).join('') : ''; // 코드 포인트 단위(서로게이트 쌍을 가르지 않음)
/** 옵션 색: 이름을 바탕으로 늘 같은 색(설정에 색이 없을 때) */
export function autoColor(name) {
  let h = 0;
  for (const ch of String(name)) h = (h * 31 + ch.codePointAt(0)) >>> 0;
  return COLORS[1 + h % (COLORS.length - 1)];
}
function normalizeOptions(list, status) {
  const out = [], seen = new Set();
  for (const o of Array.isArray(list) ? list.slice(0, 200) : []) {
    const name = str(typeof o === 'string' ? o : o?.name).trim();
    if (!name || seen.has(name) || /[\r\n]/u.test(name)) continue;
    seen.add(name);
    const color = COLORS.includes(o?.color) ? o.color : autoColor(name);
    const opt = { name, color };
    if (status) opt.group = STATUS_GROUPS.some(([g]) => g === o?.group) ? o.group : 'todo';
    out.push(opt);
  }
  return out;
}

/** 설정 파일에서 읽은 속성 정의 하나 → 안전한 모양(모르는 칸은 버림). 이름이 잘못되면 null. */
export function normalizeProperty(raw) {
  if (!raw || typeof raw !== 'object') return null;
  let name;
  try { name = assertKey(str(raw.name).trim()); } catch { return null; }
  if (name.startsWith('@')) return null;
  const type = TYPE_LABEL.has(raw.type) ? raw.type : 'text';
  const p = { name, type };
  if (type === 'select' || type === 'multi') p.options = normalizeOptions(raw.options, false);
  if (type === 'status') { p.options = normalizeOptions(raw.options, true); if (!p.options.length) p.options = DEFAULT_STATUS.map((o) => ({ ...o })); }
  if (type === 'relation') p.folder = typeof raw.folder === 'string' ? raw.folder.replace(/\\/g, '/').replace(/^\/+|\/+$/gu, '').slice(0, 500) : '';
  if (type === 'rollup') p.rollup = { relation: str(raw.rollup?.relation), target: str(raw.rollup?.target), fn: ROLLUP_FNS.some(([f]) => f === raw.rollup?.fn) ? raw.rollup.fn : 'count' };
  if (type === 'formula') p.formula = str(raw.formula, 2000);
  if (type === 'date' && raw.range === true) p.range = true;
  return p;
}

// ---- 링크 목록(관계·파일) ----
const LINK_RE = /^\s*!?\[\[([^\[\]\r\n|#]{1,300})(?:#[^\[\]\r\n|]*)?(?:\|[^\[\]\r\n]*)?\]\]\s*$/u;
/** 머리말 값 → 링크 대상 이름 목록. "[[가]]"·["[[가]]", "나"] 를 받는다. 이상한 값은 빼고 돌려준다. */
export function parseLinkList(value) {
  const list = Array.isArray(value) ? value : value === null || value === undefined || value === '' ? [] : [value];
  const out = [];
  for (const v of list.slice(0, 500)) {
    if (typeof v !== 'string') continue;
    const m = LINK_RE.exec(v);
    const target = m ? m[1].trim() : v.trim();
    if (!target || target.length > 300 || /[\[\]\r\n\u0000-\u001f|]/u.test(target)) continue;
    out.push(target);
  }
  return out;
}
/** 대상 이름 목록 → 머리말에 쓸 값(["[[가]]", …]). 링크를 깨뜨리는 글자가 든 이름은 거절한다. */
export function formatLinkList(targets) {
  return targets.map((t) => {
    const s = String(t).trim();
    if (!s || /[\[\]\r\n\u0000-\u001f|#^]/u.test(s)) throw new Error(`링크로 쓸 수 없는 이름이에요: ${s.slice(0, 40)}`);
    return `[[${s}]]`;
  });
}

// ---- 날짜 ----
const DAY_RE = /^\d{4}-\d{2}-\d{2}$/u;
const isDay = (s) => DAY_RE.test(s) && !!utcDay(+s.slice(0, 4), +s.slice(5, 7), +s.slice(8, 10)); // 형식 + 달력(2월 30일 거절, RFC 3339 5.7)
// 구간의 값 하나: 날짜 또는 날짜+시각(props/proptypes.js DATETIME_RE 와 같은 모양) — 시 00–23·분 00–59·초 00–60(윤초)·오프셋 시 00–23 분 00–59(RFC 3339 5.6·5.7)
const DATE_PART_RE = /^\d{4}-\d{2}-\d{2}(?:[T ](?:[01]\d|2[0-3]):[0-5]\d(?::(?:[0-5]\d|60)(?:\.\d+)?)?(?:Z|[+-](?:[01]\d|2[0-3]):?[0-5]\d)?)?$/u;
export function parseDateValue(v) {
  if (typeof v !== 'string') return null;
  const parts = v.split('/'); // 시작 또는 시작/끝 — 그 밖의 개수는 값이 버려지므로 거절
  if (parts.length > 2 || !parts.every((p) => DATE_PART_RE.test(p) && isDay(p.slice(0, 10)))) return null;
  return { start: parts[0].slice(0, 10), end: parts[1] ? parts[1].slice(0, 10) : null };
}
/** orig: 지금 저장된 값 — 날짜를 바꾸지 않았으면 그 원문(시각·시간대 포함)을 그대로 돌려준다 */
export function formatDateValue(start, end, orig = null) {
  if (!start) { if (end) throw new Error('시작 날짜를 써 주세요.'); return null; } // 끝만 있는 구간으로 값을 지우지 않게
  if (end === '') throw new Error('끝 날짜를 써 주세요(하루만이면 끝 날짜 쓰기를 끄세요).'); // end: null = 끝 안 씀, '' = 켜고 비움
  if (!isDay(start) || end && !isDay(end)) throw new Error('날짜는 YYYY-MM-DD 로 써 주세요.');
  const was = parseDateValue(orig);
  if (was && was.start === start && was.end === (end || null)) return orig;
  return end && end !== start ? `${start}/${end}` : start;
}
export function localStamp(ms) {
  if (!Number.isFinite(ms)) return null;
  const d = new Date(ms);
  return `${ymd(d)} ${hm(d)}`;
}

// ---- 쓰기 전 값 맞추기 ----
/** 편집기에서 받은 값을 종류에 맞는 머리말 값으로. 잘못되면 Error(한국어). */
export function coerceValue(type, value) {
  switch (type) {
    case 'number': {
      if (value === null || value === undefined || String(value).trim() === '') return null; // 공백만 입력도 빈 값(Number('  ') 은 0)
      const n = typeof value === 'number' ? value : Number(String(value).trim());
      if (!Number.isFinite(n) || Number.isInteger(n) && !Number.isSafeInteger(n)) throw new Error('안전한 숫자를 입력해 주세요.');
      return n;
    }
    case 'checkbox': return value === true || value === 'true';
    case 'multi': {
      const list = Array.isArray(value) ? value : String(value ?? '').split(',');
      return [...new Set(list.map((v) => String(v).trim()).filter(Boolean))].map((v) => { if (/[\r\n]/u.test(v)) throw new Error('한 줄로 써 주세요.'); return v; });
    }
    case 'select': case 'status': case 'text': case 'url': {
      if (value === null || value === undefined || value === '') return null;
      const s = String(value);
      if (type !== 'text' && /[\r\n]/u.test(s)) throw new Error('한 줄로 써 주세요.');
      return s;
    }
    case 'date': return typeof value === 'string' ? (value ? (parseDateValue(value) ? value : (() => { throw new Error('날짜는 YYYY-MM-DD 로 써 주세요.'); })()) : null) : value ?? null;
    case 'relation': case 'file': return formatLinkList(Array.isArray(value) ? value : parseLinkList(value));
    default: throw new Error('이 속성은 계산 값이라 고칠 수 없어요.');
  }
}

/** URL 은 http(s)·mailto 만 링크로 보인다(javascript: 등은 글로만) */
export function safeUrl(v) {
  if (typeof v !== 'string') return null;
  const s = v.trim();
  return /^(?:https?:\/\/|mailto:)[^\s<>"]+$/iu.test(s) ? s : null;
}

// ---- 계산 속성 ----
/**
 * rows(정규화된 노트들)에 note.computed 를 붙인다(새 객체를 돌려줌, 원본은 그대로).
 * env: { schema: Map, resolve(target, fromPath) → path|null, lookup(path) → 정규화 노트|null, fileMeta(path) → {mtime, ctime}, now() }
 */
export function computeRows(rows, env) {
  const schema = env.schema;
  const computed = [...schema.values()].filter((p) => COMPUTED.has(p.type));
  if (!computed.length) return rows;
  return rows.map((note) => {
    const values = Object.create(null);
    const visiting = new Set();
    const raw = (name) => {
      const def = schema.get(name);
      if (def && COMPUTED.has(def.type)) {
        const v = calc(def);
        const err = values[`${name}\u0000error`];
        if (err) throw new Error(err); // 오류 난 계산 값을 부른 식도 같은 까닭으로 오류
        return v;
      }
      if (name === '@name') return note.path.split('/').at(-1).replace(/\.md$/iu, '');
      if (name === '@path') return note.path;
      const v = Object.hasOwn(note.frontmatter, name) ? note.frontmatter[name] : null;
      if (def?.type === 'relation' || def?.type === 'file') return parseLinkList(v);
      return v;
    };
    function calc(def) {
      if (Object.hasOwn(values, def.name)) return values[def.name];
      if (visiting.has(def.name)) throw new Error(`수식이 서로를 부르고 있어요: ${def.name}`);
      visiting.add(def.name);
      let v = null;
      try {
        if (def.type === 'created') {
          const c = note.frontmatter.created;
          v = typeof c === 'string' && /^\d{4}-\d{2}-\d{2}/u.test(c) ? c.replace('T', ' ').slice(0, 16) : localStamp(env.fileMeta?.(note.path)?.ctime ?? env.fileMeta?.(note.path)?.mtime);
        } else if (def.type === 'edited') v = localStamp(env.fileMeta?.(note.path)?.mtime);
        else if (def.type === 'formula') {
          const c = compileFormula(def.formula || '');
          if (c.error) v = { error: c.error };
          else {
            try { v = evaluateFormula(c.ast, { prop: raw, now: env.now }); }
            catch (e) { v = { error: e.message }; }
          }
        } else if (def.type === 'rollup') v = rollup(note, def, env);
      } finally { visiting.delete(def.name); }
      values[def.name] = v && typeof v === 'object' && !Array.isArray(v) ? '#오류' : v;
      if (v && typeof v === 'object' && !Array.isArray(v)) values[`${def.name}\u0000error`] = v.error;
      return values[def.name];
    }
    for (const def of computed) {
      try { calc(def); } catch (e) { values[def.name] = '#오류'; values[`${def.name}\u0000error`] = e.message; }
    }
    return { ...note, computed: values };
  });
}

function rollup(note, def, env) {
  const rel = env.schema.get(def.rollup?.relation);
  if (!rel || rel.type !== 'relation') return { error: '롤업할 관계 속성을 골라 주세요.' };
  const targets = parseLinkList(note.frontmatter[rel.name]).map((t) => env.resolve?.(t, note.path)).filter(Boolean);
  const linked = targets.map((p) => env.lookup?.(p)).filter(Boolean);
  const target = def.rollup.target;
  const vals = linked.flatMap((n) => {
    const v = target === '@name' || !target ? n.path.split('/').at(-1).replace(/\.md$/iu, '') : n.frontmatter[target];
    return Array.isArray(v) ? v : v === undefined || v === null || v === '' ? [] : [v];
  });
  const nums = vals.map((v) => typeof v === 'number' ? v : typeof v === 'string' && v.trim() !== '' && Number.isFinite(Number(v)) ? Number(v) : null).filter((v) => v !== null);
  const dates = vals.filter((v) => typeof v === 'string' && parseDateValue(v)).map((v) => parseDateValue(v).start).sort();
  switch (def.rollup.fn) {
    case 'count': return linked.length;
    case 'show': return vals.map(String).slice(0, 100);
    case 'sum': return nums.reduce((a, b) => a + b, 0);
    case 'average': return nums.length ? Math.round(nums.reduce((a, b) => a + b, 0) / nums.length * 100) / 100 : null;
    case 'min': return nums.length ? Math.min(...nums) : null;
    case 'max': return nums.length ? Math.max(...nums) : null;
    case 'checked': { const all = linked.length; return all ? Math.round(linked.filter((n) => n.frontmatter[target] === true).length / all * 100) : null; }
    case 'earliest': return dates[0] ?? null;
    case 'latest': return dates.at(-1) ?? null;
  }
  return null;
}
export const computedError = (note, name) => note.computed?.[`${name}\u0000error`] ?? null;

/** 머리말 값들로 속성 종류 짐작(설정 파일이 없을 때 첫 화면) */
export function guessType(values) {
  const vs = values.filter((v) => v !== null && v !== undefined && v !== '');
  if (!vs.length) return 'text';
  if (vs.every((v) => typeof v === 'boolean')) return 'checkbox';
  if (vs.every((v) => typeof v === 'number')) return 'number';
  if (vs.every((v) => typeof v === 'string' && parseDateValue(v))) return 'date';
  if (vs.every((v) => typeof v === 'string' && safeUrl(v))) return 'url';
  if (vs.every((v) => Array.isArray(v) && v.every((x) => typeof x === 'string' && /^\[\[.*\]\]$/u.test(x)))) return 'relation';
  if (vs.every((v) => Array.isArray(v))) return 'multi';
  const distinct = new Set(vs.map(String));
  if (vs.every((v) => typeof v === 'string' && v.length <= 40) && distinct.size <= Math.max(3, vs.length / 3) && distinct.size <= 30) return 'select';
  return 'text';
}
