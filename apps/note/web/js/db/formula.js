// 수식 속성(3차 C, 결정 14): 작은 식 언어. eval·Function 을 쓰지 않고 직접 토큰·구문 분석·계산한다.
// 문법: 숫자·"글"·'글'·true·false·null, prop("이름"), 함수 호출 f(a, b), 연산 + - * / % == != < <= > >= && || ! and or not,
//       a ? b : c, 괄호. 함수는 아래 FUNCS 표에 있는 것만(Map 으로 찾으므로 constructor·__proto__ 같은 이름은 없음).
// 한도: 식 2,000자 · 토큰 600개 · 깊이 40 · 계산 걸음 20,000 · 글 결과 10,000자.

import { ymd as localYmd, hm, pad2 } from '../datefmt.js';
import { parseDateValue } from './props.js'; // 서로 가져오기(props.js → formula.js)지만 둘 다 부를 때만 쓰므로 안전

export class FormulaError extends Error {
  constructor(message, at) { super(at === undefined ? message : `${at + 1}번째 글자: ${message}`); this.name = 'FormulaError'; this.at = at; }
}

export const LIMITS = Object.freeze({ source: 2000, tokens: 600, depth: 40, steps: 20000, text: 10000 });

const KEYWORDS = new Map([['true', true], ['false', false], ['null', null]]);
const WORD_OPS = new Map([['and', '&&'], ['or', '||'], ['not', '!']]);

export function tokenize(src) {
  if (typeof src !== 'string') throw new FormulaError('식은 글이어야 해요.');
  if (src.length > LIMITS.source) throw new FormulaError(`식이 너무 길어요(최대 ${LIMITS.source}자).`);
  const out = [];
  let i = 0;
  while (i < src.length) {
    const ch = src[i];
    if (/\s/u.test(ch)) { i++; continue; }
    const start = i;
    if (/[0-9]/u.test(ch) || ch === '.' && /[0-9]/u.test(src[i + 1] ?? '')) {
      const m = /^(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?/u.exec(src.slice(i));
      const n = Number(m[0]);
      if (!Number.isFinite(n)) throw new FormulaError('숫자가 너무 커요.', start);
      out.push({ t: 'num', v: n, at: start }); i += m[0].length;
    } else if (ch === '"' || ch === "'") {
      let s = ''; i++;
      for (;;) {
        if (i >= src.length) throw new FormulaError('따옴표가 닫히지 않았어요.', start);
        const c = src[i];
        if (c === ch) { i++; break; }
        if (c === '\\') {
          const e = src[i + 1];
          if (e === undefined) throw new FormulaError('따옴표가 닫히지 않았어요.', start);
          s += e === 'n' ? '\n' : e === 't' ? '\t' : e; i += 2; continue;
        }
        s += c; i++;
      }
      out.push({ t: 'str', v: s, at: start });
    } else if (/[\p{L}_]/u.test(ch)) {
      const m = /^[\p{L}_][\p{L}\p{N}_]*/u.exec(src.slice(i));
      const w = m[0]; i += w.length;
      if (KEYWORDS.has(w)) out.push({ t: 'lit', v: KEYWORDS.get(w), at: start });
      else if (WORD_OPS.has(w)) out.push({ t: 'op', v: WORD_OPS.get(w), at: start });
      else out.push({ t: 'id', v: w, at: start });
    } else {
      const two = src.slice(i, i + 2);
      if (['==', '!=', '<=', '>=', '&&', '||'].includes(two)) { out.push({ t: 'op', v: two, at: start }); i += 2; }
      else if ('+-*/%<>!?:(),'.includes(ch)) { out.push({ t: 'op', v: ch, at: start }); i++; }
      else if (ch === '=') { out.push({ t: 'op', v: '==', at: start }); i++; }
      else throw new FormulaError(`알 수 없는 글자예요: ${JSON.stringify(ch)}`, start);
    }
    if (out.length > LIMITS.tokens) throw new FormulaError(`식이 너무 복잡해요(토큰 ${LIMITS.tokens}개까지).`);
  }
  return out;
}

const BINARY = [['||'], ['&&'], ['==', '!='], ['<', '<=', '>', '>='], ['+', '-'], ['*', '/', '%']];

/** 식 → 구문 나무(평범한 객체). 잘못된 식은 FormulaError. */
export function parseFormula(src) {
  const tokens = tokenize(src);
  if (!tokens.length) throw new FormulaError('식이 비어 있어요.');
  let pos = 0;
  const peek = () => tokens[pos];
  const isOp = (v) => peek()?.t === 'op' && peek().v === v;
  const deep = (depth) => { if (depth > LIMITS.depth) throw new FormulaError(`식이 너무 깊어요(깊이 ${LIMITS.depth}까지).`, peek()?.at); };
  const expect = (v) => {
    if (!isOp(v)) throw new FormulaError(`'${v}' 가 필요해요.`, peek()?.at ?? src.length);
    pos++;
  };
  function ternary(depth) {
    deep(depth);
    const cond = binary(0, depth);
    if (!isOp('?')) return cond;
    pos++;
    const a = ternary(depth + 1);
    expect(':');
    const b = ternary(depth + 1);
    return { k: 'if', c: cond, a, b };
  }
  function binary(level, depth) {
    deep(depth);
    if (level >= BINARY.length) return unary(depth);
    let left = binary(level + 1, depth);
    while (peek()?.t === 'op' && BINARY[level].includes(peek().v)) {
      const op = tokens[pos++].v;
      left = { k: 'bin', op, l: left, r: binary(level + 1, depth) };
    }
    return left;
  }
  function unary(depth) {
    deep(depth);
    if (isOp('!') || isOp('-') || isOp('+')) { const op = tokens[pos++].v; return { k: 'un', op, e: unary(depth + 1) }; }
    return primary(depth);
  }
  function primary(depth) {
    const t = peek();
    if (!t) throw new FormulaError('식이 중간에 끝났어요.', src.length);
    if (t.t === 'num' || t.t === 'str' || t.t === 'lit') { pos++; return { k: 'lit', v: t.v }; }
    if (isOp('(')) { pos++; const e = ternary(depth + 1); expect(')'); return e; }
    if (t.t === 'id') {
      pos++;
      if (!isOp('(')) throw new FormulaError(`'${t.v}' 다음에 ( 가 필요해요. 속성은 prop("이름") 으로 써요.`, t.at);
      if (!FUNCS.has(t.v)) throw new FormulaError(`모르는 함수예요: ${t.v}`, t.at);
      pos++;
      const args = [];
      if (!isOp(')')) {
        for (;;) { args.push(ternary(depth + 1)); if (isOp(',')) { pos++; continue; } break; }
      }
      expect(')');
      const f = FUNCS.get(t.v);
      if (args.length < f.min || args.length > f.max) throw new FormulaError(`${t.v} 에는 값 ${f.min === f.max ? f.min : `${f.min}~${f.max}`}개가 필요해요.`, t.at);
      if (t.v === 'prop' && (args[0].k !== 'lit' || typeof args[0].v !== 'string')) throw new FormulaError('prop 에는 "속성 이름" 글을 바로 써 주세요.', t.at);
      return { k: 'call', f: t.v, args };
    }
    throw new FormulaError(`여기에 '${t.v}' 는 올 수 없어요.`, t.at);
  }
  const ast = ternary(0);
  if (pos < tokens.length) throw new FormulaError(`'${tokens[pos].v}' 앞에서 식이 끝나야 해요.`, tokens[pos].at);
  return ast;
}

/** 식이 부르는 속성 이름들(순환 확인·설정 화면용) */
export function referencedProps(ast, out = new Set()) {
  if (!ast || typeof ast !== 'object') return out;
  if (ast.k === 'call' && ast.f === 'prop') out.add(ast.args[0].v);
  for (const v of [ast.l, ast.r, ast.e, ast.c, ast.a, ast.b, ...(ast.args ?? [])]) if (v) referencedProps(v, out);
  return out;
}

// ---- 계산 ----
const isList = Array.isArray;
function num(v) {
  if (typeof v === 'number') return v;
  if (typeof v === 'boolean') return v ? 1 : 0;
  if (v === null || v === undefined || v === '') return 0;
  if (typeof v === 'string' && /^\s*[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?\s*$/iu.test(v)) return Number(v);
  if (isList(v)) return v.length;
  throw new FormulaError(`숫자가 아닌 값이에요: ${text(v).slice(0, 40)}`);
}
function text(v) {
  if (v === null || v === undefined) return '';
  if (isList(v)) return v.map(text).join(', ');
  if (typeof v === 'number') return Number.isInteger(v) ? String(v) : String(Math.round(v * 1e10) / 1e10);
  return String(v);
}
function truthy(v) { return !(v === null || v === undefined || v === false || v === 0 || v === '' || isList(v) && !v.length || Number.isNaN(v)); }
const isBlank = (v) => v === null || v === undefined || v === '' || isList(v) && !v.length;
function cap(s) { if (typeof s === 'string' && s.length > LIMITS.text) throw new FormulaError(`글 결과가 너무 길어요(최대 ${LIMITS.text}자).`); return s; }
function eq(a, b) {
  if (isBlank(a) || isBlank(b)) return isBlank(a) && isBlank(b);
  if (isList(a) || isList(b)) return text(a) === text(b);
  if (typeof a === 'number' || typeof b === 'number') { try { return num(a) === num(b); } catch { return false; } }
  if (typeof a === 'boolean' || typeof b === 'boolean') return a === b;
  return text(a) === text(b);
}
function cmp(a, b) {
  if (typeof a === 'number' || typeof b === 'number') return num(a) - num(b);
  const x = text(a), y = text(b);
  return x < y ? -1 : x > y ? 1 : 0;
}
const DATE_RE = /^(\d{4})-(\d{2})-(\d{2})/u;
/** 날짜·구간 값 → UTC 자정 Date. 검사는 편집기·정렬과 같은 parseDateValue(시각 범위·구간 경계 둘까지). end: 구간 끝(없으면 시작) */
function toDate(v, name, end = false) {
  const s = text(isList(v) ? v[0] : v);
  if (!DATE_RE.test(s)) throw new FormulaError(`${name} 에는 날짜(YYYY-MM-DD)가 필요해요.`);
  const p = parseDateValue(s);
  if (!p) throw new FormulaError(`${name}: 잘못된 날짜예요.`);
  const k = end && p.end ? p.end : p.start;
  return utcDay(+k.slice(0, 4), +k.slice(5, 7), +k.slice(8, 10));
}
/** 달력에 있는 날이면 UTC 자정 Date, 없으면(2월 30일 등) null. Date.UTC 의 0~99년→1900년대 보정을 피해 setUTCFullYear 로(MDN Date.UTC) */
export function utcDay(y, mo, d) {
  const r = new Date(0);
  r.setUTCFullYear(y, mo - 1, d);
  return r.getUTCFullYear() === y && r.getUTCMonth() === mo - 1 && r.getUTCDate() === d ? r : null;
}
/** 속성 이름 바꾸기: 식 안 prop("from") 의 인자 글만 to 로. 읽지 못하는 식은 그대로 */
export function renameFormulaProp(src, from, to) {
  let t;
  try { t = tokenize(src); } catch { return src; }
  let out = src;
  for (let i = t.length - 4; i >= 0; i--) { // 뒤에서부터 바꿔야 앞 토큰 위치(at)가 그대로
    if (t[i].t === 'id' && t[i].v === 'prop' && t[i + 1].v === '(' && t[i + 2].t === 'str' && t[i + 2].v === from && t[i + 3].v === ')') {
      out = out.slice(0, t[i + 2].at) + '"' + to.replace(/[\\"]/gu, '\\$&') + '"' + out.slice(t[i + 3].at);
    }
  }
  return out;
}
const ymd = (d) => d.toISOString().slice(0, 10);
/** 현지 시각 + 오프셋(2026-10-24T00:30:00+09:00) — 앞 10글자가 today() 와 같은 현지 날짜 */
function localIso(d) {
  const o = -d.getTimezoneOffset(), a = Math.abs(o);
  return `${localYmd(d)}T${hm(d)}:${pad2(d.getSeconds())}${o < 0 ? '-' : '+'}${pad2(Math.trunc(a / 60))}:${pad2(a % 60)}`;
}
const DAY_UNITS = new Map([['days', 864e5], ['day', 864e5], ['일', 864e5], ['weeks', 6048e5], ['week', 6048e5], ['주', 6048e5]]);
const MONTHS = ['months', 'month', '달', '개월'], YEARS = ['years', 'year', '년'];
function addUnits(d, n, unit) {
  const r = new Date(d.getTime());
  if (MONTHS.includes(unit) || YEARS.includes(unit)) { // 없는 날(1월 31일 + 1달)은 그 달 말일로
    const day = r.getUTCDate();
    r.setUTCDate(1);
    if (MONTHS.includes(unit)) r.setUTCMonth(r.getUTCMonth() + n); else r.setUTCFullYear(r.getUTCFullYear() + n);
    const last = new Date(r.getTime());
    last.setUTCMonth(last.getUTCMonth() + 1, 0);
    r.setUTCDate(Math.min(day, last.getUTCDate()));
  } else if (DAY_UNITS.has(unit)) r.setTime(r.getTime() + n * DAY_UNITS.get(unit));
  else throw new FormulaError(`모르는 단위예요: ${unit} (days·weeks·months·years)`);
  if (Number.isNaN(r.getTime())) throw new FormulaError('날짜 범위를 벗어났어요.');
  return r;
}

const F = (min, max, fn) => ({ min, max, fn });
const FUNCS = new Map([
  ['prop', F(1, 1, () => null)],
  ['if', F(2, 3, () => null)],
  ['empty', F(1, 1, ([v]) => isBlank(v))],
  ['length', F(1, 1, ([v]) => isList(v) ? v.length : text(v).length)],
  ['concat', F(1, 20, (a) => cap(a.map(text).join('')))],
  ['join', F(1, 2, ([v, s]) => cap((isList(v) ? v : [v]).map(text).join(s === undefined ? ', ' : text(s))))],
  ['contains', F(2, 2, ([a, b]) => isList(a) ? a.some((x) => eq(x, b)) : text(a).includes(text(b)))],
  ['lower', F(1, 1, ([v]) => text(v).toLocaleLowerCase('ko'))],
  ['upper', F(1, 1, ([v]) => text(v).toLocaleUpperCase('ko'))],
  ['trim', F(1, 1, ([v]) => text(v).trim())],
  ['replace', F(3, 3, ([s, a, b]) => {
    const src = text(s), find = text(a), to = text(b);
    if (!find) return cap(src);
    const parts = src.split(find);
    if (src.length + (parts.length - 1) * (to.length - find.length) > LIMITS.text) throw new FormulaError(`글 결과가 너무 길어요(최대 ${LIMITS.text}자).`); // 만들기 전에 길이를 잰다
    return parts.join(to);
  })],
  ['slice', F(2, 3, ([s, a, b]) => text(s).slice(num(a), b === undefined ? undefined : num(b)))],
  ['format', F(1, 1, ([v]) => text(v))],
  ['toNumber', F(1, 1, ([v]) => { try { return num(v); } catch { return null; } })],
  ['round', F(1, 2, ([v, d]) => {
    const x = num(v), k = Math.max(0, Math.min(10, Math.trunc(num(d ?? 0))));
    if (!Number.isFinite(x)) return x;
    // 1.005*100 = 100.49999… 가 되지 않게 지수 글로 자리를 옮긴다(MDN Math.round 의 소수 반올림 예)
    const shift = (y, e) => { const [m, p = 0] = String(y).split('e'); return Number(`${m}e${+p + e}`); };
    return shift(Math.round(shift(x, k)), -k);
  })],
  ['floor', F(1, 1, ([v]) => Math.floor(num(v)))],
  ['ceil', F(1, 1, ([v]) => Math.ceil(num(v)))],
  ['abs', F(1, 1, ([v]) => Math.abs(num(v)))],
  ['sqrt', F(1, 1, ([v]) => Math.sqrt(num(v)))],
  ['min', F(1, 50, (a) => { const l = a.flat(); return l.length ? Math.min(...l.map(num)) : null; })],
  ['max', F(1, 50, (a) => { const l = a.flat(); return l.length ? Math.max(...l.map(num)) : null; })],
  ['sum', F(1, 50, (a) => a.flat().reduce((s, v) => s + num(v), 0))],
  ['average', F(1, 50, (a) => { const l = a.flat(); return l.length ? l.reduce((s, v) => s + num(v), 0) / l.length : null; })],
  ['now', F(0, 0, (_a, env) => localIso(env.now()))],
  ['today', F(0, 0, (_a, env) => localYmd(env.now()))],
  ['dateAdd', F(3, 3, ([d, n, u]) => ymd(addUnits(toDate(d, 'dateAdd'), Math.trunc(num(n)), text(u))))],
  ['dateBetween', F(3, 3, ([a, b, u]) => {
    const x = toDate(a, 'dateBetween'), y = toDate(b, 'dateBetween'), unit = text(u);
    if (MONTHS.includes(unit) || YEARS.includes(unit)) { // 온 달만: y 에 n 달을 더해 x 를 넘으면 하나 덜(dateAdd 와 같은 말일 규칙)
      let n = (x.getUTCFullYear() - y.getUTCFullYear()) * 12 + x.getUTCMonth() - y.getUTCMonth();
      if (n > 0 && addUnits(y, n, 'months') > x) n--;
      else if (n < 0 && addUnits(y, n, 'months') < x) n++;
      return YEARS.includes(unit) ? (n - n % 12) / 12 : n; // trunc 의 -0 을 피한다
    }
    if (!DAY_UNITS.has(unit)) throw new FormulaError(`모르는 단위예요: ${unit}`);
    return Math.trunc((x - y) / DAY_UNITS.get(unit));
  })],
  ['year', F(1, 1, ([d]) => toDate(d, 'year').getUTCFullYear())],
  ['month', F(1, 1, ([d]) => toDate(d, 'month').getUTCMonth() + 1)],
  ['day', F(1, 1, ([d]) => toDate(d, 'day').getUTCDate())],
  ['dateStart', F(1, 1, ([d]) => ymd(toDate(d, 'dateStart')))],
  ['dateEnd', F(1, 1, ([d]) => ymd(toDate(d, 'dateEnd', true)))],
]);
export const FUNCTION_NAMES = Object.freeze([...FUNCS.keys()]);

/**
 * 구문 나무를 계산한다. env.prop(name) → 값, env.now() → Date.
 * 돌려줌: 숫자·글·참거짓·null·목록. 잘못되면 FormulaError.
 */
export function evaluateFormula(ast, env = {}) {
  const e = { prop: env.prop ?? (() => null), now: env.now ?? (() => new Date()) };
  let steps = 0;
  // 중간 값마다 유한성 검사 — NaN·무한이 비교·분기에 숨어 정상 값으로 확정되지 않게
  function run(n) {
    const v = step(n);
    if (typeof v === 'number' && !Number.isFinite(v)) throw new FormulaError('계산 결과가 숫자 범위를 벗어났어요.');
    return v;
  }
  function step(n) {
    if (++steps > LIMITS.steps) throw new FormulaError('계산이 너무 길어요.');
    switch (n.k) {
      case 'lit': return n.v;
      case 'if': return truthy(run(n.c)) ? run(n.a) : run(n.b);
      case 'un': {
        const v = run(n.e);
        return n.op === '!' ? !truthy(v) : n.op === '-' ? -num(v) : num(v);
      }
      case 'bin': {
        if (n.op === '&&') { const l = run(n.l); return truthy(l) ? run(n.r) : l; }
        if (n.op === '||') { const l = run(n.l); return truthy(l) ? l : run(n.r); }
        const a = run(n.l), b = run(n.r);
        switch (n.op) {
          case '+': return typeof a === 'string' || typeof b === 'string' || isList(a) || isList(b) ? cap(text(a) + text(b)) : num(a) + num(b);
          case '-': return num(a) - num(b);
          case '*': return num(a) * num(b);
          case '/': { const d = num(b); if (d === 0) throw new FormulaError('0으로 나눌 수 없어요.'); return num(a) / d; }
          case '%': { const d = num(b); if (d === 0) throw new FormulaError('0으로 나눌 수 없어요.'); return num(a) % d; }
          case '==': return eq(a, b);
          case '!=': return !eq(a, b);
          case '<': return cmp(a, b) < 0;
          case '<=': return cmp(a, b) <= 0;
          case '>': return cmp(a, b) > 0;
          case '>=': return cmp(a, b) >= 0;
        }
        throw new FormulaError(`모르는 연산이에요: ${n.op}`);
      }
      case 'call': {
        if (n.f === 'prop') { const v = e.prop(n.args[0].v); return v === undefined ? null : v; }
        if (n.f === 'if') return truthy(run(n.args[0])) ? run(n.args[1]) : n.args.length > 2 ? run(n.args[2]) : null;
        const f = FUNCS.get(n.f);
        if (!f) throw new FormulaError(`모르는 함수예요: ${n.f}`);
        return f.fn(n.args.map(run), e);
      }
    }
    throw new FormulaError('잘못된 식 나무예요.');
  }
  const out = run(ast);
  if (typeof out === 'number' && !Number.isFinite(out)) throw new FormulaError('계산 결과가 숫자 범위를 벗어났어요.');
  if (out !== null && typeof out === 'object' && !isList(out)) throw new FormulaError('계산 결과가 올바르지 않아요.');
  return out;
}

const cache = new Map();
/** 식 글 → {ast} 또는 {error}. 같은 글은 한 번만 분석한다(최근 200개). */
export function compileFormula(src) {
  if (cache.has(src)) return cache.get(src);
  let r;
  try { r = { ast: parseFormula(src) }; } catch (err) { r = { error: err instanceof FormulaError ? err.message : '식을 읽지 못했어요.' }; }
  if (cache.size > 200) cache.delete(cache.keys().next().value);
  cache.set(src, r);
  return r;
}
