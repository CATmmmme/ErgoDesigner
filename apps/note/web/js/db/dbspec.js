import { parseYaml, assertKey, YamlError } from './yaml.js';

export const VIEW_TYPES = Object.freeze(['table', 'board', 'calendar', 'gallery', 'list']);
export const FILTER_OPS = Object.freeze(['=', '!=', '>', '<', 'contains', 'empty', 'not-empty']);
const fail = message => { throw new YamlError(message); };
const object = v => v !== null && typeof v === 'object' && !Array.isArray(v);
function keys(value, allowed, label) {
  if (!object(value)) fail(`${label}는 속성 묶음이어야 해요.`);
  for (const key of Object.keys(value)) if (!allowed.includes(key)) fail(`${label}에 알 수 없는 설정이 있어요: ${key}`);
}
function prop(v, label) {
  if (typeof v !== 'string' || !v.trim()) fail(`${label}에는 속성 이름을 써 주세요.`);
  return assertKey(v);
}
function propertyOption(v, label) {
  if (v === undefined) return undefined;
  if (object(v)) { keys(v, ['prop'], label); return prop(v.prop, label); }
  return prop(v, label);
}
export function normalizeFolder(path) {
  if (typeof path !== 'string') fail('source.folder는 폴더 경로 문자열이어야 해요.');
  const s = path.replace(/\\/g, '/').replace(/^\.\//u, '').replace(/\/+$/u, '');
  if (s === '' || s === '.') return '';
  if (s.startsWith('/') || /[:\u0000-\u001f]/u.test(s) || s.split('/').some(p => p === '..' || p === '.' || p === '')) fail('볼트 안의 상대 폴더 경로를 써 주세요(상위 경로 ..는 사용할 수 없어요).');
  return s;
}

export function validateDBSpec(value) {
  keys(value, ['source', 'view', 'columns', 'filter', 'sort', 'group', 'date', 'cover', 'widths', 'order'], 'odb');
  if (!VIEW_TYPES.includes(value.view)) fail(`view는 ${VIEW_TYPES.join(' / ')} 중 하나여야 해요.`);
  let source = value.source ?? {};
  if (typeof source === 'string') source = source.startsWith('#') ? { tag: source } : { folder: source };
  keys(source, ['folder', 'tag'], 'source');
  const folder = normalizeFolder(source.folder ?? '');
  const tags = source.tag === undefined ? [] : Array.isArray(source.tag) ? source.tag : [source.tag];
  if (tags.some(t => typeof t !== 'string' || !t.replace(/^#/u, '').trim() || /\s/u.test(t))) fail('source.tag에는 태그 이름을 써 주세요. #으로 시작하면 따옴표로 감싸 주세요.');
  const columns = value.columns ?? ['@name'];
  if (!Array.isArray(columns) || !columns.length) fail('columns는 속성 이름 목록이어야 해요.');
  columns.forEach(c => prop(c, 'columns'));
  if (new Set(columns).size !== columns.length) fail('columns에 같은 속성이 두 번 있어요.');
  const filter = value.filter ?? [];
  const sort = value.sort ?? [];
  if (!Array.isArray(filter)) fail('filter는 조건 목록이어야 해요.');
  if (!Array.isArray(sort)) fail('sort는 정렬 목록이어야 해요.');
  const conditions = filter.map(f => {
    keys(f, ['prop', 'op', 'value'], 'filter 항목');
    prop(f.prop, 'filter.prop');
    if (!FILTER_OPS.includes(f.op)) fail(`알 수 없는 필터 연산이에요: ${String(f.op)}`);
    if (!['empty', 'not-empty'].includes(f.op) && !Object.hasOwn(f, 'value')) fail(`${f.op} 조건에는 value가 필요해요.`);
    // NaN·Infinity 는 YAML 저장·재읽기에서 글자로 바뀐다 — 유한한 숫자만
    const v = f.value, t = typeof v;
    if (!(v == null || t === 'string' || t === 'boolean' || (t === 'number' && Number.isFinite(v)))) fail('filter.value에는 문자열·숫자·참/거짓·null을 써 주세요.');
    return { prop: f.prop, op: f.op, value: f.value };
  });
  const orderRules = sort.map(s => {
    keys(s, ['prop', 'dir'], 'sort 항목');
    prop(s.prop, 'sort.prop');
    if (s.dir !== undefined && !['asc', 'desc'].includes(s.dir)) fail('sort.dir는 asc 또는 desc여야 해요.');
    return { prop: s.prop, dir: s.dir ?? 'asc' };
  });
  const group = propertyOption(value.group, 'group');
  const date = propertyOption(value.date, 'date');
  const cover = propertyOption(value.cover, 'cover');
  const widths = Object.create(null);
  if (value.widths !== undefined) {
    if (!object(value.widths)) fail('widths는 {속성: 폭} 묶음이어야 해요.');
    for (const [k, w] of Object.entries(value.widths)) {
      prop(k, 'widths');
      if (typeof w !== 'number' || !Number.isFinite(w) || w < 40 || w > 2000) fail('widths 의 폭은 40~2000 사이 숫자여야 해요.');
      widths[k] = Math.round(w);
    }
  }
  // 행 직접 순서(사용자 2026-10-24): 원본 폴더 기준 노트 이름(.md 뺌) 목록
  const order = [];
  if (value.order !== undefined && value.order !== null) {
    if (!Array.isArray(value.order)) fail('order는 노트 이름 목록이어야 해요.');
    if (value.order.length > 10000) fail('order는 1만 개까지예요.');
    const seen = new Set();
    for (const k of value.order) {
      if (typeof k !== 'string' || !k.trim() || k.length > 500 || /[\u0000-\u001f]/u.test(k)) fail('order에는 노트 이름(글자)을 써 주세요.');
      if (!seen.has(k)) { seen.add(k); order.push(k); }
    }
  }
  if (value.view === 'board' && !group) fail('보드 보기에는 group 속성이 필요해요.');
  if (value.view === 'calendar' && !date) fail('달력 보기에는 date 속성이 필요해요.');
  for (const p of [...columns, ...conditions.map(f => f.prop), ...orderRules.map(s => s.prop), group, date, cover].filter(Boolean)) {
    if (p.startsWith('@') && !['@name', '@path'].includes(p)) fail(`예약 속성은 @name과 @path만 지원해요: ${p}`);
  }
  if (group?.startsWith('@') || date?.startsWith('@') || cover?.startsWith('@')) fail('group·date·cover에는 실제 frontmatter 속성을 지정해 주세요.');
  return { source: { folder, tag: tags.map(t => t.replace(/^#/u, '').normalize('NFC')) }, view: value.view,
    columns: [...columns], filter: conditions, sort: orderRules, group, date, cover, widths, order };
}

/** Receives only the body of an odb fence, never executable code. */
export function parseDBSpec(yaml) { return validateDBSpec(parseYaml(yaml)); }

/** Optional fallback extractor. Main renderer should dispatch its own fence tokens. */
export function extractOdbBlocks(markdown) {
  const lines = markdown.split(/\r?\n/u), blocks = [];
  let fence = null, start = 0, odb = false, body = [];
  for (let i = 0; i < lines.length; i++) {
    if (fence) {
      const close = new RegExp(`^ {0,3}${fence[0]}{${fence.length},}[ \\t]*$`, 'u');
      if (close.test(lines[i])) {
        if (odb) blocks.push({ yaml: body.join('\n'), line: start + 1, endLine: i + 1 });
        fence = null;
      } else if (odb) body.push(lines[i]);
      continue;
    }
    const m = /^ {0,3}(`{3,}|~{3,})(.*)$/u.exec(lines[i]);
    if (!m || m[1][0] === '`' && m[2].includes('`')) continue;
    fence = m[1]; start = i; odb = m[2].trim() === 'odb'; body = [];
  }
  if (fence && odb) throw new YamlError('odb 코드 블록의 닫는 울타리가 없어요.', start + 1);
  return blocks;
}

// 3차 C: 도구 줄로 바꾼 설정을 다시 ```odb 펜스 YAML 로 쓴다(손으로 쓴 것과 같은 모양, parseDBSpec 으로 되읽힘).
const RESERVED = /^(?:true|false|null|yes|no|on|off)$/iu;
export function yamlString(s) {
  s = String(s);
  if (/^[\p{L}_][\p{L}\p{N}_.\-]*(?: [\p{L}\p{N}_.\-]+)*$/u.test(s) && !RESERVED.test(s)) return s;
  return JSON.stringify(s);
}
function yamlScalar(v) {
  if (v === null || v === undefined) return 'null';
  if (typeof v === 'number' || typeof v === 'boolean') return String(v);
  return yamlString(v);
}
const flowMap = (o) => `{${Object.entries(o).map(([k, v]) => `${yamlString(k)}: ${yamlScalar(v)}`).join(', ')}}`;
/** 정규화된 spec → YAML 글(끝 줄바꿈 없음) */
export function stringifyDBSpec(spec) {
  const s = validateDBSpec(spec);
  const lines = [];
  if (!s.source.tag.length && !s.source.folder.startsWith('#')) lines.push(`source: ${JSON.stringify(s.source.folder)}`);
  else lines.push(`source: {folder: ${JSON.stringify(s.source.folder)}, tag: [${s.source.tag.map((t) => JSON.stringify(t)).join(', ')}]}`);
  lines.push(`view: ${s.view}`);
  lines.push(`columns: [${s.columns.map(yamlString).join(', ')}]`);
  if (s.filter.length) lines.push(`filter: [${s.filter.map((f) => flowMap(f.op === 'empty' || f.op === 'not-empty' ? { prop: f.prop, op: f.op } : { prop: f.prop, op: f.op, value: f.value })).join(', ')}]`);
  if (s.sort.length) lines.push(`sort: [${s.sort.map((r) => flowMap({ prop: r.prop, dir: r.dir })).join(', ')}]`);
  for (const k of ['group', 'date', 'cover']) if (s[k]) lines.push(`${k}: ${yamlString(s[k])}`);
  if (Object.keys(s.widths).length) lines.push(`widths: ${flowMap(s.widths)}`);
  if (s.order.length) lines.push(`order: [${s.order.map(yamlString).join(', ')}]`);
  return lines.join('\n');
}
