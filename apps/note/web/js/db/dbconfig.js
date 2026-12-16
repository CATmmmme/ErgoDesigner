// 폴더 DB 설정(3차 C, 결정 13·16·19·20): 폴더 = DB 전체 페이지. 설정은 폴더 안 '_db.json' 한 파일
// (보기 탭·속성 정의·열 폭·순서·기본 틀). 값은 노트 머리말에만 있고, 이 파일은 보기 설정뿐이라 Obsidian 은 몰라도 된다.
import { VIEW_TYPES, FILTER_OPS, validateDBSpec, normalizeFolder } from './dbspec.js';
import { normalizeProperty, guessType, autoColor, DEFAULT_STATUS } from './props.js';
import { assertKey } from './yaml.js';
import { normalizeOrder } from './rows.js';

export const CONFIG_NAME = '_db.json';
export const CONFIG_VERSION = 1;
export const VIEW_LABEL = { table: '표', board: '보드', calendar: '달력', gallery: '갤러리', list: '목록' };
export const PEEK_MODES = Object.freeze(['side', 'center', 'full']);
const MAX = { props: 200, views: 50, name: 120, filter: 30, sort: 10, config: 512 * 1024 };

export const configPath = (folder) => (folder ? `${folder}/` : '') + CONFIG_NAME;
const str = (v, max = MAX.name) => typeof v === 'string' ? Array.from(v).slice(0, max).join('') : ''; // 코드 포인트 단위(서로게이트 쌍을 가르지 않음)
const okKey = (k) => { try { assertKey(k); return true; } catch { return false; } };
let seq = 0;
export const newViewId = () => `v${Date.now().toString(36)}${(seq++).toString(36)}`;

function normalizeView(raw, propNames) {
  if (!raw || typeof raw !== 'object') return null;
  const type = VIEW_TYPES.includes(raw.type) ? raw.type : 'table';
  const known = (p) => p === '@name' || p === '@path' || propNames.has(p);
  const columns = [...new Set((Array.isArray(raw.columns) ? raw.columns : []).filter((c) => typeof c === 'string' && known(c)))];
  if (!columns.includes('@name')) columns.unshift('@name');
  const widths = Object.create(null);
  if (raw.widths && typeof raw.widths === 'object') {
    for (const [k, w] of Object.entries(raw.widths)) if (known(k) && typeof w === 'number' && Number.isFinite(w)) widths[k] = Math.max(40, Math.min(2000, Math.round(w)));
  }
  const filter = (Array.isArray(raw.filter) ? raw.filter : []).slice(0, MAX.filter).filter((f) => f && known(f.prop) && FILTER_OPS.includes(f.op))
    .map((f) => ({ prop: f.prop, op: f.op, ...(f.op === 'empty' || f.op === 'not-empty' ? {} : { value: f.value === null || ['string', 'number', 'boolean'].includes(typeof f.value) ? f.value : '' }) }));
  const sort = (Array.isArray(raw.sort) ? raw.sort : []).slice(0, MAX.sort).filter((s) => s && known(s.prop)).map((s) => ({ prop: s.prop, dir: s.dir === 'desc' ? 'desc' : 'asc' }));
  const pick = (v) => typeof v === 'string' && propNames.has(v) ? v : undefined;
  return { id: /^[\w-]{1,40}$/u.test(raw.id ?? '') ? raw.id : newViewId(), name: str(raw.name).trim() || VIEW_LABEL[type], type, columns, widths, filter, sort,
    group: pick(raw.group), date: pick(raw.date), cover: pick(raw.cover),
    ...(Array.isArray(raw.order) && raw.order.length ? { order: normalizeOrder(raw.order) } : {}) }; // 행 직접 순서(2026-10-24, 없으면 안 씀 — version 1 그대로)
}

/** 설정 파일 내용(객체) → 안전한 설정. 잘못된 칸은 버리고 나머지는 살린다. */
export function normalizeConfig(raw) {
  const r = raw && typeof raw === 'object' && !Array.isArray(raw) ? raw : {};
  const properties = [], names = new Set();
  for (const p of (Array.isArray(r.properties) ? r.properties : []).slice(0, MAX.props)) {
    const n = normalizeProperty(p);
    if (n && !names.has(n.name)) { names.add(n.name); properties.push(n); }
  }
  const views = (Array.isArray(r.views) ? r.views : []).slice(0, MAX.views).map((v) => normalizeView(v, names)).filter(Boolean);
  const ids = new Set();
  for (const v of views) { while (ids.has(v.id)) v.id = newViewId(); ids.add(v.id); }
  if (!views.length) views.push(normalizeView({ type: 'table', name: '표', columns: ['@name', ...properties.slice(0, 8).map((p) => p.name)] }, names));
  return {
    version: CONFIG_VERSION,
    title: str(r.title, 200),
    properties,
    views,
    active: views.some((v) => v.id === r.active) ? r.active : views[0].id,
    template: typeof r.template === 'string' ? Array.from(r.template).slice(0, 300).join('') : null,
    peek: PEEK_MODES.includes(r.peek) ? r.peek : 'side',
  };
}

/** 설정 파일 글 → 설정. JSON 이 깨졌으면 Error(한국어). */
export function parseConfig(text) {
  if (typeof text !== 'string') throw new Error('설정 파일을 읽지 못했어요.');
  if (text.length > MAX.config) throw new Error('설정 파일이 너무 커요(최대 512 KiB).');
  let raw;
  try { raw = JSON.parse(text); } catch { throw new Error(`${CONFIG_NAME} 이 올바른 JSON 이 아니에요. 원문을 확인해 주세요.`); }
  return normalizeConfig(raw);
}
export function stringifyConfig(config) { return JSON.stringify(normalizeConfig(config), null, 2) + '\n'; }

/** 설정 파일이 없을 때: 폴더 노트들의 머리말에서 속성·종류를 짐작해 첫 설정을 만든다(파일은 아직 쓰지 않음). */
export function inferConfig(notes) {
  const sample = notes.slice(0, 2000);
  const values = new Map();
  for (const n of sample) {
    for (const [k, v] of Object.entries(n.frontmatter ?? {})) {
      if (!okKey(k) || k.startsWith('@') || k === 'tags' || k === 'aliases' || k === 'cssclasses') continue;
      if (!values.has(k)) values.set(k, []);
      values.get(k).push(v);
    }
  }
  const properties = [...values].slice(0, 30).map(([name, vs]) => {
    let type = guessType(vs);
    if (/^(?:status|상태)$/iu.test(name) && type === 'select') type = 'status';
    const p = { name, type };
    if (type === 'select' || type === 'multi' || type === 'status') {
      const seen = [...new Set(vs.flat().filter((v) => typeof v === 'string' && v.trim()).map((v) => v.trim()))].slice(0, 50);
      p.options = type === 'status'
        ? seen.map((s) => ({ name: s, color: autoColor(s), group: /완료|끝|done|closed/iu.test(s) ? 'done' : /진행|하는 중|doing|progress/iu.test(s) ? 'doing' : 'todo' }))
        : seen.map((s) => ({ name: s, color: autoColor(s) }));
      if (type === 'status' && !p.options.length) p.options = DEFAULT_STATUS.map((o) => ({ ...o }));
    }
    return p;
  });
  return normalizeConfig({ properties, views: [{ type: 'table', name: '표', columns: ['@name', ...properties.slice(0, 8).map((p) => p.name)] }] });
}

/** 보기 하나 → views.js 가 받는 odb spec(소스는 이 폴더). 보드·달력에 필요한 속성이 없으면 알맞은 것을 고른다. */
export function viewSpec(config, view, folder) {
  const byType = (types) => config.properties.find((p) => types.includes(p.type))?.name;
  let group = view.group, date = view.date;
  if (view.type === 'board' && !group) group = byType(['status', 'select', 'checkbox']) ?? byType(['multi', 'text']);
  if (view.type === 'calendar' && !date) date = byType(['date']);
  const spec = { source: { folder: normalizeFolder(folder) }, view: view.type, columns: view.columns, filter: view.filter, sort: view.sort, widths: view.widths, order: view.order ?? [] };
  if (group) spec.group = group;
  if (date) spec.date = date;
  if (view.cover) spec.cover = view.cover;
  return validateDBSpec(spec);
}

export function schemaOf(config) { return new Map(config.properties.map((p) => [p.name, p])); }

/** 새 DB 의 첫 설정(빈 폴더): 상태·날짜·태그 세 속성과 표·보드 보기 */
export function starterConfig(title = '') {
  return normalizeConfig({
    title,
    properties: [
      { name: '상태', type: 'status', options: DEFAULT_STATUS },
      { name: '날짜', type: 'date' },
      { name: '태그', type: 'multi', options: [] },
    ],
    views: [
      { type: 'table', name: '표', columns: ['@name', '상태', '날짜', '태그'] },
      { type: 'board', name: '보드', columns: ['@name', '날짜'], group: '상태' },
    ],
  });
}
