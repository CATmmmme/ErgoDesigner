// 머리말(frontmatter) 읽기·고치기. 읽기와 쓰기 논리는 Rust 크레이트(core/, WASM)가 하고 옛 판과 출력·오류 글이 같다(R0625 3단계 둘째 묶음). 옛 JS 구현은 tests/js/legacy/frontmatter.js.
// 여기 남은 것: 머리 글 잘라내기(노트 본문 전체를 경계 너머로 보내지 않으려고), 값 넘기기·오류 되살리기, 순수 값 비교(equalValue·isEditableValue — 표·셀이 경계 없이 쓴다), 볼트 편집 줄 세우기.
import { assertKey } from './yaml.js';
import { core, wtfIn, wtfOut, fromJson, revive, valueJson, rethrow, guardKeys } from './yamlcore.js';

const needText = () => new TypeError('노트 원문 문자열이 필요해요.');

/** 머리 글만 잘라 낸다(옛 판과 같은 규칙): 첫 줄이 `---` 이면 닫는 줄까지, 아니면 첫 줄만. 큰 본문은 경계를 건너지 않는다 */
function headOf(rest) {
  let head = rest;
  const firstNl = head.indexOf('\n');
  if (firstNl >= 0) {
    if (/^---[ \t]*\r?$/u.test(head.slice(0, firstNl))) {
      const close = /\n(?:---|\.\.\.)[ \t]*\r?(?:\n|$)/gu;
      close.lastIndex = firstNl;
      const m = close.exec(head);
      if (m) head = head.slice(0, m.index + m[0].length);
    } else head = head.slice(0, firstNl + 1);
  }
  return head;
}

/**
 * Unsupported values remain opaque; other keys can still be edited losslessly.
 * lenient: 읽기 전용(links.parseFrontmatter) — 중복 키는 마지막 값, 못 읽는 값은 원문 글로. 결과를 쓰기에 다시 쓰면 안 된다(R0451).
 * 결과의 `entries`(키마다 원문 줄 범위)는 Rust 안에서만 쓰고 내보내지 않는다 — 밖 호출처가 없다.
 */
export function readFrontmatter(text, { lenient = false } = {}) {
  if (typeof text !== 'string') throw needText();
  const bom = text.startsWith('\uFEFF') ? '\uFEFF' : '';
  const head = headOf(bom ? text.slice(bom.length) : text);
  const eol = text.includes('\r\n') ? '\r\n' : '\n';
  const result = { present: false, data: Object.create(null), unsupported: Object.create(null), eol, bom, end: 0 };
  if (!head.includes('---')) return result; // 머리말 여는 줄이 있을 수 없으면 경계를 건너지 않는다(노트 대부분)
  let raw;
  try { raw = core.fm_read(wtfIn(head), eol === '\r\n', !!lenient); } catch (e) { rethrow(e, { bom, eol }); }
  const r = JSON.parse(wtfOut(raw));
  if (!r.p) return result;
  const n = bom.length;
  result.present = true;
  result.data = r.m ? revive(r.d) : Object.assign(Object.create(null), r.d);
  result.unsupported = Object.assign(Object.create(null), r.u);
  result.end = r.e + n;
  result.closeStart = r.c + n;
  result.openEnd = r.o + n;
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

/** 글이 아닌 text 는 옛 판처럼 키 검사 뒤 TypeError — Rust 로 보내기 전에 같은 차례로 던진다 */
function textGuard(text, key, ...more) {
  if (typeof text === 'string') return;
  for (const k of [key, ...more]) assertKey(k);
  if ([key, ...more].some(k => k.startsWith('@'))) throw new Error('@로 시작하는 속성은 읽기 전용이에요.');
  throw needText();
}

/** Replaces one value only; no-op returns the exact original string, including BOM/EOL. */
export function updateFrontmatter(text, key, value) {
  textGuard(text, key);
  guardKeys(assertKey, key);
  try { return wtfOut(core.fm_update(wtfIn(text), wtfIn(key), wtfIn(valueJson(value)))); } catch (e) { return rethrow(e); }
}

/** 3차 C: 속성 이름 바꾸기 — 머리말의 키 이름만 바꾸고 값·주석·줄 모양은 그대로. 키가 없으면 원문 그대로. */
export function renameFrontmatterKey(text, from, to) {
  textGuard(text, from, to);
  guardKeys(assertKey, from, to);
  try { return wtfOut(core.fm_rename(wtfIn(text), wtfIn(from), wtfIn(to))); } catch (e) { return rethrow(e); }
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
