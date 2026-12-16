import { readFrontmatter } from './frontmatter.js';
import { normalizeFolder } from './dbspec.js';
import { parseDateValue } from './props.js';

const collator = new Intl.Collator('ko', { numeric: true, sensitivity: 'variant' });
export const isEmpty = v => v === null || v === undefined || v === '' || Array.isArray(v) && v.length === 0;
export const displayValue = v => isEmpty(v) ? '' : Array.isArray(v) ? v.map(displayValue).join(', ') : typeof v === 'object' ? JSON.stringify(v) : String(v);
export function getProperty(note, prop) {
  if (note.computed && Object.hasOwn(note.computed, prop)) return note.computed[prop]; // 3차 C: 수식·롤업·만든/고친 시각
  if (prop === '@path') return note.path;
  if (prop === '@name') return note.path.split('/').at(-1).replace(/\.md$/iu, '');
  return Object.hasOwn(note.frontmatter, prop) ? note.frontmatter[prop] : undefined;
}

// 같은 노트 객체·같은 글이면 머리말을 다시 읽지 않는다(앱 색인은 노트가 바뀌면 새 객체를 넣는다)
const fmCache = new WeakMap();
function frontmatterOf(n, source) {
  if (typeof n.text !== 'string') return { data: n.frontmatter ?? n.parsed?.frontmatter?.data ?? Object.create(null), unsupported: Object.create(null) };
  const hit = source && fmCache.get(source);
  if (hit && hit.text === n.text) return hit.fm;
  let fm;
  try { fm = readFrontmatter(n.text); }
  catch (error) { fm = { data: Object.create(null), unsupported: Object.create(null), error: error.message }; }
  if (source) fmCache.set(source, { text: n.text, fm });
  return fm;
}

export function normalizeNotes(notes) {
  const entries = notes instanceof Map ? [...notes].map(([path, n]) => ({ ...n, path, _src: n })) : [...notes].map(n => ({ ...n, _src: n }));
  return entries.filter(n => typeof n.path === 'string' && /\.md$/iu.test(n.path)).map(({ _src, ...n }) => {
    const fm = frontmatterOf(n, _src && typeof _src === 'object' ? _src : null);
    const rawTags = fm.data.tags ?? fm.data.tag ?? [];
    const tags = (Array.isArray(rawTags) ? rawTags : String(rawTags ?? '').split(/[ ,]+/u)).filter(t => typeof t === 'string');
    const indexedTags = (n.tags ?? n.parsed?.tags ?? []).map(t => typeof t === 'string' ? t : t.tag).filter(t => typeof t === 'string');
    return { ...n, path: n.path.replace(/\\/g, '/'), frontmatter: fm.data, unsupported: fm.unsupported, error: fm.error,
      tags: [...new Set([...tags, ...indexedTags].map(t => t.replace(/^#/u, '').normalize('NFC').toLocaleLowerCase('ko')))] };
  });
}

/** Source folder includes descendants but not similarly named sibling folders. Tags AND. */
export function selectNotes(notes, source = {}) {
  if (typeof source === 'string') source = source.startsWith('#') ? { tag: source } : { folder: source };
  const folder = normalizeFolder(source.folder ?? '');
  const tags = source.tag === undefined ? [] : Array.isArray(source.tag) ? source.tag : [source.tag];
  return normalizeNotes(notes).filter(n => (!folder || n.path.startsWith(folder + '/')) && tags.every(raw => {
    const tag = raw.replace(/^#/u, '').normalize('NFC').toLocaleLowerCase('ko');
    return n.tags.some(t => t === tag || t.startsWith(tag + '/'));
  }));
}

/** Strict calendar date; preserve written date of timestamp instead of UTC shifting. */
export function dateKey(value) {
  if (typeof value !== 'string' || !/^\d{4}-\d{2}-\d{2}(?:$|T)/u.test(value)) return null;
  const key = value.slice(0, 10), [y, m, d] = key.split('-').map(Number);
  const days = [31, y % 4 === 0 && (y % 100 !== 0 || y % 400 === 0) ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
  if (m < 1 || m > 12 || d < 1 || d > days[m - 1]) return null;
  if (value.length > 10 && (Number(value.slice(11, 13)) > 23 || Number(value.slice(14, 16)) > 59 || Number(value.slice(17, 19)) > 59)) return null;
  if (value.length > 10 && (!/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(?::\d{2}(?:\.\d{1,3})?)?(?:Z|[+-]\d{2}:\d{2})$/u.test(value) || !Number.isFinite(Date.parse(value)))) return null;
  return key;
}
function numeric(v) {
  return typeof v === 'number' && Number.isFinite(v) ? v : typeof v === 'string' && /^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/iu.test(v.trim()) && Number.isFinite(Number(v)) ? Number(v) : null;
}
export function compareValues(a, b) {
  const na = numeric(a), nb = numeric(b);
  // 전순서(정렬 추이성): 종류 순위 숫자 < 날짜 < 참거짓 < 나머지 글, 같은 종류 안에서만 값 비교
  // 날짜 인식은 편집기·달력과 같은 parseDateValue(시간대 없는 날짜시각·구간 포함)
  const rank = (n, v) => n !== null ? 0 : dateKey(v) || parseDateValue(v) ? 1 : typeof v === 'boolean' ? 2 : 3;
  const ra = rank(na, a), rb = rank(nb, b);
  if (ra !== rb) return Math.sign(ra - rb);
  if (ra === 0) return Math.sign(na - nb);
  // 날짜 비교 기준은 늘 하나: 적힌 (시작) 날짜 → 같으면 원문 순(숫자 자리는 값으로). 상대에 따라 순간 비교로 바꾸면 추이성이 깨진다
  if (ra === 1) {
    const da = dateKey(a) ?? parseDateValue(a).start, db = dateKey(b) ?? parseDateValue(b).start;
    return da < db ? -1 : da > db ? 1 : collator.compare(a, b);
  }
  if (ra === 2) return Number(a) - Number(b);
  return collator.compare(displayValue(a).normalize('NFC'), displayValue(b).normalize('NFC'));
}
function equals(a, b) {
  if (isEmpty(a) || isEmpty(b)) return isEmpty(a) && isEmpty(b);
  if (Array.isArray(a)) return a.some(v => equals(v, b));
  if (typeof a === 'boolean' || typeof b === 'boolean') return a === b;
  return typeof a !== 'object' && typeof b !== 'object' && compareValues(a, b) === 0;
}
export function matchesFilter(note, condition) {
  const a = getProperty(note, condition.prop), b = condition.value;
  switch (condition.op) {
    case 'empty': return isEmpty(a);
    case 'not-empty': return !isEmpty(a);
    case '=': return equals(a, b);
    case '!=': return !equals(a, b);
    case '>': return !isEmpty(a) && !isEmpty(b) && !Array.isArray(a) && compareValues(a, b) > 0;
    case '<': return !isEmpty(a) && !isEmpty(b) && !Array.isArray(a) && compareValues(a, b) < 0;
    case 'contains': return Array.isArray(a) ? a.some(v => equals(v, b)) : typeof a === 'string' && a.normalize('NFC').toLocaleLowerCase('ko').includes(displayValue(b).normalize('NFC').toLocaleLowerCase('ko'));
    default: throw new Error(`알 수 없는 필터 연산이에요: ${condition.op}`);
  }
}
export function filterNotes(notes, conditions = []) { return notes.filter(n => conditions.every(f => matchesFilter(n, f))); }
export function sortNotes(notes, sort = []) {
  return [...notes].sort((a, b) => {
    for (const rule of sort) {
      const av = getProperty(a, rule.prop), bv = getProperty(b, rule.prop);
      if (isEmpty(av) !== isEmpty(bv)) return isEmpty(av) ? 1 : -1; // Always put missing values last.
      const c = compareValues(av, bv);
      if (c) return c * (rule.dir === 'desc' ? -1 : 1);
    }
    return 0; // Stable: preserve incoming order on a tie.
  });
}
export function groupNotes(notes, prop, { includeEmpty = false } = {}) {
  const groups = new Map();
  const add = value => {
    const v = isEmpty(value) ? null : value, key = JSON.stringify(v);
    if (!groups.has(key)) groups.set(key, { key, value: v, label: v === null ? '값 없음' : displayValue(v), notes: [] });
    return groups.get(key);
  };
  for (const n of notes) add(getProperty(n, prop)).notes.push(n);
  if (includeEmpty) add(null);
  return [...groups.values()].sort((a, b) => a.value === null ? b.value === null ? 0 : 1 : b.value === null ? -1 : compareValues(a.value, b.value));
}
export function queryNotes(notes, spec) { return sortNotes(filterNotes(selectNotes(notes, spec.source), spec.filter), spec.sort); }
