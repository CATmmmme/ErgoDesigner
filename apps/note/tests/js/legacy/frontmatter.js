// 옛 JS 구현 보관본(R0625 3단계 둘째 묶음 시작 때 web/js/db/frontmatter.js 그대로, import 경로만 이 폴더 기준) — Rust 판과 같은 입력에 같은 출력인지 견주는 데만 쓴다(tests/js/core_parity.test.mjs). 웹 판은 싣지 않는다. 3단계가 끝나 차이 시험을 접을 때 지운다.
import { parseYaml, parseScalar, stripComment, splitMapping, assertKey, keyText } from './yaml.js';

function linesOf(text) {
  const out = [];
  let offset = 0;
  for (const raw of text.match(/[^\r\n]*(?:\r\n|\n|$)/gu) ?? []) {
    if (!raw) continue;
    const content = raw.replace(/\r?\n$/u, '');
    out.push({ raw, content, start: offset, end: offset + raw.length });
    offset += raw.length;
  }
  return out;
}

/**
 * Unsupported values remain opaque; other keys can still be edited losslessly.
 * lenient: 읽기 전용(links.parseFrontmatter) — 중복 키는 마지막 값, 못 읽는 값은 원문 글로. 결과를 쓰기에 다시 쓰면 안 된다(R0451).
 */
export function readFrontmatter(text, { lenient = false } = {}) {
  if (typeof text !== 'string') throw new TypeError('노트 원문 문자열이 필요해요.');
  const bom = text.startsWith('\uFEFF') ? '\uFEFF' : '';
  // Split only the frontmatter part into lines (large note bodies stay fast; 10k-note table bench spent most time here).
  let head = text.slice(bom.length);
  const firstNl = head.indexOf('\n');
  if (firstNl >= 0) {
    if (/^---[ \t]*\r?$/u.test(head.slice(0, firstNl))) {
      const close = /\n(?:---|\.\.\.)[ \t]*\r?(?:\n|$)/gu;
      close.lastIndex = firstNl;
      const m = close.exec(head);
      if (m) head = head.slice(0, m.index + m[0].length);
    } else head = head.slice(0, firstNl + 1);
  }
  const lines = linesOf(head).map(l => ({ ...l, start: l.start + bom.length, end: l.end + bom.length }));
  const eol = text.includes('\r\n') ? '\r\n' : '\n';
  const result = { present: false, data: Object.create(null), unsupported: Object.create(null), entries: new Map(), eol, bom, end: 0 };
  if (!lines.length || !/^---[ \t]*$/u.test(lines[0].content)) return result;
  const closing = lines.findIndex((l, i) => i > 0 && /^(?:---|\.\.\.)[ \t]*$/u.test(l.content));
  if (closing < 0) throw new Error('frontmatter의 닫는 --- 줄이 없어요. 원문을 먼저 확인해 주세요.');
  result.present = true;
  result.end = lines[closing].end;
  result.closeStart = lines[closing].start;
  result.openEnd = lines[0].end;
  // 닫는 줄을 찾은 뒤의 오류에는 머리말 자리를 붙인다 — links.parseFrontmatter 가 본문 시작(end)을 알도록
  try { readEntries(lines, closing, result, lenient); } catch (error) { error.frontmatter = result; throw error; }
  return result;
}

function yamlOf(entry, pair) {
  const yaml = entry.lines.map(l => l.content).join('\n');
  // Obsidian permits indentless sequence values (tags:\n- one).
  if (!stripComment(pair[1]).trim() && entry.lines.slice(1).some(l => /^-(?:\s|$)/u.test(l.content))) {
    return [entry.lines[0].content, ...entry.lines.slice(1).map(l => `  ${l.content}`)].join('\n');
  }
  return yaml;
}

function readEntries(lines, closing, result, lenient) {
  const starts = [];
  for (let i = 1; i < closing; i++) {
    const line = lines[i].content;
    if (!line.trim() || line.trimStart().startsWith('#') || /^\s/u.test(line) || /^-(?:\s|$)/u.test(line)) continue;
    const pair = splitMapping(stripComment(line));
    if (!pair) throw new Error(`${i + 1}행: frontmatter의 속성 이름을 확인해 주세요.`);
    const key = assertKey(parseScalar(pair[0], i + 1));
    // 관대 읽기는 중복 키를 그대로 두고 아래에서 마지막 값이 덮는다
    if (!lenient && starts.some(s => s.key === key)) throw new Error(`frontmatter에 중복 속성이 있어요: ${key}`);
    starts.push({ i, key, pair });
  }
  // Reject orphan content before the first key instead of silently changing it.
  if (lines.slice(1, starts[0]?.i ?? closing).some(l => stripComment(l.content).trim())) throw new Error('frontmatter는 이름: 값 형식이어야 해요.');
  for (let n = 0; n < starts.length; n++) {
    const { i, key, pair } = starts[n];
    let last = (starts[n + 1]?.i ?? closing) - 1;
    while (last > i && !stripComment(lines[last].content).trim()) last--;
    const entry = { start: lines[i].start, end: lines[last].end, header: lines[i].content, lines: lines.slice(i, last + 1), pair };
    result.entries.set(key, entry);
    // 관대 읽기: `title: 회의: 정리`·닫히지 않은 따옴표·`tags: #a` 는 옛 links 파서처럼 값 글 그대로(빈칸 뒤 # 만 주석)
    const loose = () => (splitMapping(lines[i].content)?.[1] ?? '').replace(/\s+#.*$/u, '').trim() || null;
    try {
      // 한 줄짜리 `키: 값` 은 parseYaml 이 줄을 다시 쪼개 같은 값을 내므로 값만 바로 읽는다(시작 때 노트마다 불리는 길, 2.5배 느려진 원인)
      const v = entry.lines.length === 1 && pair[1] && entry.header.length <= 262144 ? parseScalar(pair[1], 1) : parseYaml(yamlOf(entry, pair))[key];
      result.data[key] = lenient && v === null && loose()?.startsWith('#') ? loose() : v;
    } catch (error) {
      if (lenient) result.data[key] = loose();
      else result.unsupported[key] = error.message;
    }
  }
  return result;
}

export function readFrontmatterKey(text, key) {
  const fm = readFrontmatter(text);
  if (Object.hasOwn(fm.unsupported, key)) throw new Error(`${key}: ${fm.unsupported[key]}`);
  return fm.data[key];
}

export function equalValue(a, b) {
  if (Object.is(a, b)) return true;
  if (Array.isArray(a) && Array.isArray(b)) return a.length === b.length && a.every((v, i) => equalValue(v, b[i]));
  if (a && b && typeof a === 'object' && typeof b === 'object' && !Array.isArray(a) && !Array.isArray(b)) {
    const keys = Object.keys(a);
    return keys.length === Object.keys(b).length && keys.every(k => Object.hasOwn(b, k) && equalValue(a[k], b[k]));
  }
  return false;
}

export function isEditableValue(value) {
  return value === undefined || value === null || ['string', 'boolean'].includes(typeof value) ||
    typeof value === 'number' && Number.isFinite(value) && (!Number.isInteger(value) || Number.isSafeInteger(value)) ||
    Array.isArray(value) && value.every(v => v === null || ['string', 'boolean', 'number'].includes(typeof v) && isEditableValue(v));
}

function encode(value, previous = '') {
  if (!isEditableValue(value) || value === undefined) throw new Error('저장할 값은 문자열·안전한 숫자·참/거짓·null 또는 그 목록이어야 해요.');
  if (typeof value === 'string' && previous.trim().startsWith("'") && !/[\r\n\u0000-\u001f]/u.test(value)) return `'${value.replace(/'/g, "''")}'`;
  return JSON.stringify(value);
}

/** Replaces one value only; no-op returns the exact original string, including BOM/EOL. */
export function updateFrontmatter(text, key, value) {
  assertKey(key);
  if (key.startsWith('@')) throw new Error('@로 시작하는 속성은 읽기 전용이에요.');
  const fm = readFrontmatter(text);
  if (Object.hasOwn(fm.unsupported, key)) throw new Error(`${key} 속성은 지원하지 않는 YAML이에요. 원문에서 수정해 주세요.`);
  if (Object.hasOwn(fm.data, key) && equalValue(fm.data[key], value)) return text;
  const entry = fm.entries.get(key);
  const serialized = encode(value, entry?.pair[1]);
  if (!fm.present) return `${fm.bom}---${fm.eol}${keyText(key)}: ${serialized}${fm.eol}---${fm.eol}${text.slice(fm.bom.length)}`;
  if (!entry) return `${text.slice(0, fm.closeStart)}${keyText(key)}: ${serialized}${fm.eol}${text.slice(fm.closeStart)}`;
  const bare = stripComment(entry.header);
  const comment = entry.header.slice(bare.length);
  const pairColon = splitMapping(entry.header)[2];
  // Preserve the original spelling of the key and its space after the colon.
  const prefix = entry.header.slice(0, pairColon + 1) + (/^[ \t]+/u.exec(entry.header.slice(pairColon + 1))?.[0] ?? ' ');
  const comments = entry.lines.slice(1).flatMap(l => {
    const code = stripComment(l.content), c = l.content.slice(code.length);
    return c ? [c] : [];
  });
  const tail = entry.lines.at(-1).raw.endsWith('\n') ? fm.eol : '';
  const replacement = `${prefix}${serialized}${comment ? ` ${comment}` : ''}${comments.length ? fm.eol + comments.join(fm.eol) : ''}${tail}`;
  return text.slice(0, entry.start) + replacement + text.slice(entry.end);
}

/** 3차 C: 속성 이름 바꾸기 — 머리말의 키 이름만 바꾸고 값·주석·줄 모양은 그대로. 키가 없으면 원문 그대로. */
export function renameFrontmatterKey(text, from, to) {
  assertKey(from); assertKey(to);
  if (from.startsWith('@') || to.startsWith('@')) throw new Error('@로 시작하는 속성은 읽기 전용이에요.');
  const fm = readFrontmatter(text);
  const entry = fm.entries.get(from);
  if (!entry || from === to) return text;
  if (fm.entries.has(to)) throw new Error(`이미 '${to}' 속성이 있어요.`);
  const colon = entry.pair[2];
  return text.slice(0, entry.start) + keyText(to) + text.slice(entry.start + colon);
}

/** Serialize edits per note, reread latest text, detect target-key conflicts. */
export function createVaultEditor({ read, write }, { onSaved } = {}) {
  if (typeof read !== 'function' || typeof write !== 'function') throw new TypeError('볼트 read(path), write(path, text) 함수가 필요해요.');
  const queues = new Map();
  return function edit(path, key, value, expected) {
    const check = arguments.length >= 4;
    if (typeof path !== 'string' || !/\.md$/iu.test(path) || /^[\\/]/u.test(path) || /[:\u0000-\u001f]/u.test(path) || path.replace(/\\/g, '/').split('/').includes('..')) return Promise.reject(new Error('볼트 안의 Markdown 경로만 수정할 수 있어요.'));
    path = path.replace(/\\/g, '/').split('/').filter(p => p && p !== '.').join('/');
    const task = (queues.get(path) ?? Promise.resolve()).catch(() => {}).then(async () => {
      const current = await read(path);
      if (check && !equalValue(readFrontmatterKey(current, key), expected)) throw new Error('다른 편집에서 이 속성이 바뀌었어요. 새로 읽은 뒤 다시 수정해 주세요.');
      const next = updateFrontmatter(current, key, value);
      if (next !== current) await write(path, next);
      await onSaved?.(path, next);
      return next;
    });
    queues.set(path, task);
    const clear = () => { if (queues.get(path) === task) queues.delete(path); };
    task.then(clear, clear);
    return task;
  };
}
