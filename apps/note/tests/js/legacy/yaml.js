// 옛 JS 구현 보관본(R0625 3단계 둘째 묶음 시작 때 web/js/db/yaml.js 그대로, import 경로만 이 폴더 기준) — Rust 판과 같은 입력에 같은 출력인지 견주는 데만 쓴다(tests/js/core_parity.test.mjs). 웹 판은 싣지 않는다. 3단계가 끝나 차이 시험을 접을 때 지운다.
// Deliberately small data-only YAML subset shared by odb and frontmatter.
export class YamlError extends Error {
  constructor(message, line) {
    super(`${line ? `${line}행: ` : ''}${message}`);
    this.name = 'YamlError';
    this.line = line;
  }
}

export function assertKey(key, line) {
  if (typeof key !== 'string' || !key || /[\r\n\u0000]/u.test(key)) throw new YamlError('속성 이름은 비어 있지 않은 한 줄 문자열이어야 해요.', line);
  if (['__proto__', 'prototype', 'constructor', '<<'].includes(key)) throw new YamlError(`허용하지 않는 속성 이름이에요: ${key}`, line);
  return key;
}

// YAML 1.2 코어 스키마에서 글이 아닌 것(null·참거짓·정수·부동소수)으로 읽히는 무인용 낱말 — https://yaml.org/spec/1.2.2/#1032-tag-resolution
const CORE_NON_STRING = /^(?:null|Null|NULL|~|true|True|TRUE|false|False|FALSE|[-+]?[0-9]+|0o[0-7]+|0x[0-9a-fA-F]+|[-+]?(?:\.[0-9]+|[0-9]+(?:\.[0-9]*)?)(?:[eE][-+]?[0-9]+)?|[-+]?\.(?:inf|Inf|INF)|\.(?:nan|NaN|NAN))$/u;
export const coreString = s => !CORE_NON_STRING.test(s);
/** 머리말 키 글(무인용으로 다시 읽어도 같은 글일 때만 따옴표 없이) */
export const keyText = k => /^[\p{L}_][\p{L}\p{N}_ -]*$/u.test(k) && !/ $/u.test(k) && coreString(k) ? k : JSON.stringify(k);

// 빈칸 판정 — 글자마다 불리는 길목이라 흔한 ASCII 는 정규식 없이, 그 밖은 /\s/u 와 같게
const isSpace = ch => ch === ' ' || ch === '\t' || (ch > '\x7f' || ch === '\n' || ch === '\r' || ch === '\v' || ch === '\f') && /\s/u.test(ch);

// Quotes, escaped quotes and nested flow collections are recognized before #/:/,.
function scan(text, visit) {
  let quote = '', depth = 0, tokenStart = true, first = true;
  for (let i = 0; i < text.length; i++) {
    const ch = text[i];
    if (quote) {
      if (quote === '"' && ch === '\\') { i++; continue; }
      if (ch === quote) {
        if (quote === "'" && text[i + 1] === "'") { i++; continue; }
        quote = '';
      }
      continue;
    }
    if ((ch === '"' || ch === "'") && tokenStart) { quote = ch; tokenStart = false; first = false; continue; }
    if (visit(ch, i, depth) === false) return i;
    if (ch === '[' || ch === '{') depth++;
    if (ch === ']' || ch === '}') depth--;
    if (!isSpace(ch)) {
      tokenStart = ch === ':' || ch === '[' || ch === '{' || ch === ',' || ch === '-' && first;
      first = false;
    }
  }
  return -1;
}

export function stripComment(text) {
  if (!text.includes('#')) return text; // 주석 표지가 없으면 훑을 것 없음
  const i = scan(text, (ch, i) => ch === '#' && (i === 0 || isSpace(text[i - 1])) ? false : undefined);
  return i < 0 ? text : text.slice(0, i);
}

export function splitMapping(text, flow = false) {
  if (!text.includes(':')) return null;
  const i = scan(text, (ch, i, depth) => ch === ':' && depth === 0 && (flow || i + 1 === text.length || /\s/u.test(text[i + 1])) ? false : undefined);
  return i < 0 ? null : [text.slice(0, i).trim(), text.slice(i + 1).trim(), i];
}

function parts(text) {
  const out = [];
  let start = 0;
  scan(text, (ch, i, depth) => { if (ch === ',' && depth === 0) { out.push(text.slice(start, i).trim()); start = i + 1; } });
  out.push(text.slice(start).trim());
  return out;
}

export function parseScalar(raw, line, depth = 0) {
  if (depth > 32) throw new YamlError('값의 중첩이 너무 깊어요.', line);
  const s = stripComment(raw).trim();
  if (!s || s === '~' || s === 'null') return null;
  if (/^[&*!|>@`%]/u.test(s) || s === '---' || s === '...') throw new YamlError('앵커·별칭·태그·여러 줄 값은 지원하지 않아요.', line);
  if (s[0] === '"') {
    try { const v = JSON.parse(s); if (typeof v === 'string') return v; } catch { /* Korean diagnostic below */ }
    throw new YamlError('큰따옴표 문자열을 확인해 주세요(JSON 이스케이프를 사용해요).', line);
  }
  if (s[0] === "'") {
    if (!/^'(?:[^']|'')*'$/u.test(s)) throw new YamlError('작은따옴표 문자열을 확인해 주세요.', line);
    return s.slice(1, -1).replace(/''/g, "'");
  }
  if (s[0] === '[' || s[0] === '{') {
    const array = s[0] === '[';
    if (!s.endsWith(array ? ']' : '}')) throw new YamlError('대괄호 또는 중괄호가 닫히지 않았어요.', line);
    const body = s.slice(1, -1).trim();
    const values = body ? parts(body) : [];
    if (values.at(-1) === '') values.pop(); // YAML permits a trailing comma.
    if (values.some(v => !v)) throw new YamlError('쉼표 사이에 값이 빠졌어요.', line);
    if (array) return values.map(v => parseScalar(v, line, depth + 1));
    const obj = Object.create(null);
    for (const part of values) {
      const pair = splitMapping(part, true);
      if (!pair) throw new YamlError('객체는 이름: 값으로 써 주세요.', line);
      const key = assertKey(parseScalar(pair[0], line, depth + 1), line);
      if (Object.hasOwn(obj, key)) throw new YamlError(`속성 이름이 중복돼요: ${key}`, line);
      obj[key] = parseScalar(pair[1], line, depth + 1);
    }
    return obj;
  }
  if (/[\[\]{}]/u.test(s) || splitMapping(s)) throw new YamlError('특수 문자가 든 값은 따옴표로 감싸 주세요.', line);
  if (s === 'true' || s === 'false') return s === 'true';
  if (/^[+-]?(?:0|[1-9]\d*)(?:\.\d+)?(?:e[+-]?\d+)?$/iu.test(s)) {
    const n = Number(s);
    if (!Number.isFinite(n) || Number.isInteger(n) && !Number.isSafeInteger(n)) throw new YamlError('안전하게 표현할 수 없는 숫자예요. 따옴표로 감싸 주세요.', line);
    return n;
  }
  return s;
}

export function parseYaml(source) {
  if (typeof source !== 'string') throw new YamlError('YAML 문자열이 필요해요.');
  if (source.length > 262144) throw new YamlError('YAML이 너무 커요(최대 256 KiB 문자).');
  const tokens = [];
  for (const [i, raw] of source.replace(/^\uFEFF/u, '').split(/\r?\n/u).entries()) {
    if (/^ *\t/u.test(raw)) throw new YamlError('들여쓰기는 탭 대신 공백을 써 주세요.', i + 1);
    const text = stripComment(raw).trimEnd();
    if (!text.trim()) continue;
    const indent = /^ */u.exec(text)[0].length;
    tokens.push({ indent, text: text.slice(indent), line: i + 1 });
  }
  if (!tokens.length) return Object.create(null);
  if (tokens[0].indent !== 0) throw new YamlError('첫 속성은 들여쓰기 없이 써 주세요.', tokens[0].line);
  let pos = 0;
  const isList = t => /^-(?:\s|$)/u.test(t);
  function block(indent, depth) {
    if (depth > 32) throw new YamlError('들여쓰기 중첩이 너무 깊어요.', tokens[pos]?.line);
    const list = isList(tokens[pos].text);
    const out = list ? [] : Object.create(null);
    function entry(obj, text, line, entryIndent) {
      const pair = splitMapping(text);
      if (!pair) throw new YamlError('이름: 값 형식으로 써 주세요.', line);
      const key = assertKey(parseScalar(pair[0], line), line);
      if (Object.hasOwn(obj, key)) throw new YamlError(`속성 이름이 중복돼요: ${key}`, line);
      obj[key] = pair[1] ? parseScalar(pair[1], line) : pos < tokens.length && tokens[pos].indent > entryIndent ? block(tokens[pos].indent, depth + 1) : null;
    }
    while (pos < tokens.length && tokens[pos].indent === indent) {
      const t = tokens[pos++];
      if (isList(t.text) !== list) throw new YamlError('같은 깊이에서 목록과 속성을 섞을 수 없어요.', t.line);
      if (!list) entry(out, t.text, t.line, indent);
      else {
        const rest = t.text.slice(1).trim();
        if (!rest) out.push(pos < tokens.length && tokens[pos].indent > indent ? block(tokens[pos].indent, depth + 1) : null);
        else if (splitMapping(rest)) {
          const obj = Object.create(null);
          entry(obj, rest, t.line, indent + 2);
          if (pos < tokens.length && tokens[pos].indent === indent + 2) {
            const more = block(indent + 2, depth + 1);
            if (Array.isArray(more)) throw new YamlError('목록 항목의 속성을 확인해 주세요.', t.line);
            for (const key of Object.keys(more)) {
              if (Object.hasOwn(obj, key)) throw new YamlError(`속성 이름이 중복돼요: ${key}`, t.line);
              obj[key] = more[key];
            }
          }
          out.push(obj);
        } else out.push(parseScalar(rest, t.line));
      }
      if (pos < tokens.length && tokens[pos].indent > indent) throw new YamlError('들여쓰기 깊이가 맞지 않아요.', tokens[pos].line);
    }
    return out;
  }
  const result = block(0, 0);
  if (pos !== tokens.length) throw new YamlError('들여쓰기 깊이가 맞지 않아요.', tokens[pos].line);
  return result;
}
