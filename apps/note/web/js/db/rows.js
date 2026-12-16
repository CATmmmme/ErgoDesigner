// DB 행 직접 순서·끌어 옮기기·새 행 값(사용자 2026-10-24 "DB 표에도 행 우클릭 메뉴랑 끌어 옮기기").
// 순수 함수만 — DOM 은 rowui.js. 순서는 보기 설정에 '열쇠' 목록으로 둔다:
// 열쇠 = 원본 폴더 기준 상대 경로에서 .md 를 뺀 것(인라인 ```odb 는 펜스 안 order, 폴더 DB 는 _db.json 보기의 order).
import { getProperty, isEmpty } from './query.js';

export const ORDER_MAX = 10000;
const KEY_MAX = 500;

/** 노트 경로 → 순서 열쇠 */
export function orderKey(path, folder = '') {
  let p = String(path ?? '').replace(/\\/g, '/');
  if (folder && p.startsWith(folder + '/')) p = p.slice(folder.length + 1);
  return p.replace(/\.md$/iu, '');
}

/** 설정에서 읽은 order 를 안전한 열쇠 목록으로(문자열만, 겹침·빈 값 뺌, 길이 제한) */
export function normalizeOrder(raw) {
  if (!Array.isArray(raw)) return [];
  const out = [], seen = new Set();
  for (const k of raw) {
    if (typeof k !== 'string') continue;
    const s = k; // 앞뒤 공백도 실제 노트 이름이라 다듬지 않는다
    if (!s.trim() || s.length > KEY_MAX || /[\u0000-\u001f]/u.test(s) || seen.has(s)) continue;
    seen.add(s); out.push(s);
    if (out.length >= ORDER_MAX) break;
  }
  return out;
}

/** 직접 순서 적용: order 에 있는 노트는 그 순서로 앞에, 없는 노트는 들어온 순서 그대로 뒤에 */
export function applyOrder(notes, order, folder = '') {
  if (!order?.length) return notes;
  const pos = new Map(order.map((k, i) => [k, i]));
  const at = (n) => pos.get(orderKey(n.path, folder)) ?? Infinity;
  return notes.map((n, i) => [n, at(n), i]).sort((a, b) => (a[1] - b[1]) || (a[2] - b[2])).map((x) => x[0]);
}

/**
 * keys 에서 moving 열쇠들을(지금 순서 그대로 한 덩어리로) 빼서 target 앞(after=false)·뒤(after=true)에 넣는다.
 * target 이 null 이면 맨 뒤. target 이 moving 안에 있으면 그대로 돌려준다.
 */
export function moveKeys(keys, moving, target, after = false) {
  const set = new Set(moving);
  if (target !== null && set.has(target)) return [...keys];
  const block = keys.filter((k) => set.has(k));
  for (const k of moving) if (!block.includes(k)) block.push(k); // 아직 목록에 없던 열쇠(새 행)
  const rest = keys.filter((k) => !set.has(k));
  if (target === null) return [...rest, ...block];
  const i = rest.indexOf(target);
  if (i < 0) return [...rest, ...block];
  rest.splice(after ? i + 1 : i, 0, ...block);
  return rest;
}

/** 지금 보이는 행 순서 + 옛 order 에만 있는 열쇠(거르기로 숨은 행)를 뒤에 — 숨은 행 자리를 잃지 않는다 */
export function baseKeys(rows, order, folder = '') {
  const keys = rows.map((n) => orderKey(n.path, folder));
  const seen = new Set(keys);
  for (const k of order ?? []) if (!seen.has(k)) { seen.add(k); keys.push(k); }
  return keys;
}

const groupKeyOf = (v) => JSON.stringify(isEmpty(v) ? null : v);
/** 묶음 값으로 옮길 수 있나(보드와 같은 규칙: 빈 값·글·숫자·참거짓, 목록 값은 안 됨) */
export const writableGroupValue = (v) => v === null || ['string', 'number', 'boolean'].includes(typeof v);

/**
 * 끌어 놓기 계획.
 * rows: 지금 보이는 순서의 노트들 · order: 지금 저장된 직접 순서 · moving: 옮길 노트 경로들 · target: 놓은 행 경로(null = 묶음 끝/맨 뒤)
 * group: { prop, value } — 묶기 보기에서 놓은 묶음. 다른 묶음이면 그 속성 값을 바꾼다.
 * 돌려줌: { order: 새 열쇠 목록, changes: [{ path, prop, value, previous }], blocked: [경로] }
 */
export function planDrop({ rows, order = [], folder = '', moving, target = null, after = false, group = null }) {
  const byPath = new Map(rows.map((n) => [n.path, n]));
  const paths = moving.filter((p) => byPath.has(p));
  const changes = [], blocked = [];
  if (group && group.prop) {
    for (const p of paths) {
      const n = byPath.get(p);
      const prev = getProperty(n, group.prop);
      if (groupKeyOf(prev) === groupKeyOf(group.value)) continue;
      if (Array.isArray(prev) || !writableGroupValue(group.value) || n.error || n.unsupported?.[group.prop]) { blocked.push(p); continue; }
      changes.push({ path: p, prop: group.prop, value: group.value, previous: prev });
    }
  }
  let targetKey = target === null ? null : orderKey(target, folder);
  let toEnd = false;
  if (target === null && group && group.prop) {
    // 묶음 끝: 그 묶음의 마지막 행 뒤(없으면 맨 뒤)
    const last = [...rows].reverse().find((n) => groupKeyOf(getProperty(n, group.prop)) === groupKeyOf(group.value) && !paths.includes(n.path));
    if (last) { targetKey = orderKey(last.path, folder); after = true; } else toEnd = true;
  }
  const keys = moveKeys(baseKeys(rows, order, folder), paths.filter((p) => !blocked.includes(p)).map((p) => orderKey(p, folder)), toEnd ? null : targetKey, after);
  return { order: keys.slice(0, ORDER_MAX), changes, blocked };
}

/**
 * Alt+↑/↓ 한 칸 옮기기. 묶기 보기면 같은 묶음 안에서만.
 * 돌려줌: 새 열쇠 목록, 더 옮길 수 없으면 null
 */
export function planStep({ rows, order = [], folder = '', moving, dir, groupProp = null }) {
  const set = new Set(moving);
  const first = rows.find((n) => set.has(n.path));
  if (!first) return null;
  const gk = groupProp ? groupKeyOf(getProperty(first, groupProp)) : null;
  const lane = groupProp ? rows.filter((n) => groupKeyOf(getProperty(n, groupProp)) === gk) : rows;
  const idx = lane.map((n, i) => (set.has(n.path) ? i : -1)).filter((i) => i >= 0);
  if (!idx.length) return null;
  const neighbor = dir === 'up' ? [...lane.slice(0, idx[0])].reverse().find((n) => !set.has(n.path)) : lane.slice(idx.at(-1) + 1).find((n) => !set.has(n.path));
  if (!neighbor) return null;
  const inLane = lane.filter((n) => set.has(n.path)).map((n) => orderKey(n.path, folder));
  return moveKeys(baseKeys(rows, order, folder), inLane, orderKey(neighbor.path, folder), dir !== 'up').slice(0, ORDER_MAX);
}

/** 새 행 열쇠를 anchor 위/아래에 넣은 순서 */
export function insertKey(rows, order, folder, newPath, anchorPath, after) {
  return moveKeys(baseKeys(rows, order, folder), [orderKey(newPath, folder)], anchorPath ? orderKey(anchorPath, folder) : null, after).slice(0, ORDER_MAX);
}

/** 새 행에 미리 넣을 값: 지금 '같음' 거르기 값 + 묶음 값(계산 속성·@ 속성은 뺌) */
export function newRowValues(spec, schema, extra = {}) {
  const out = {};
  const computed = (p) => ['formula', 'rollup', 'created', 'edited'].includes(schema?.get?.(p)?.type);
  for (const f of spec.filter ?? []) {
    if (f.op === '=' && f.prop && !f.prop.startsWith('@') && !computed(f.prop) && f.value !== null && f.value !== '' && f.value !== undefined) out[f.prop] = f.value;
  }
  for (const [k, v] of Object.entries(extra)) if (k && !k.startsWith('@') && !computed(k) && v !== null && v !== undefined && v !== '') out[k] = v;
  return out;
}

/** 새 노트 머리말 글(created + 값). 키·값은 JSON 따옴표로 — YAML 로 그대로 읽힌다 */
export function frontmatterText(values, created) {
  const lines = ['---', `created: ${JSON.stringify(created)}`];
  for (const [k, v] of Object.entries(values)) if (k !== 'created') lines.push(`${JSON.stringify(k)}: ${JSON.stringify(v)}`);
  lines.push('---', '');
  return lines.join('\n');
}

export const copyName = (name) => `${name} 복사본`;
