import test from 'node:test';
import assert from 'node:assert/strict';
import { parseDBSpec, extractOdbBlocks, validateDBSpec } from '../../../web/js/db/dbspec.js';
import { parseYaml } from '../../../web/js/db/yaml.js';

test('all odb fields: block lists and inline objects', () => {
  const spec = parseDBSpec(`source:\n  folder: 프로젝트\n  tag: ['#작업', 중요]\nview: table\ncolumns: ['@name', 상태, 점수]\nfilter:\n  - prop: 점수\n    op: '>'\n    value: 2\n  - {prop: 상태, op: '!=', value: 완료}\nsort:\n  - {prop: 점수, dir: desc}\ngroup: {prop: 상태}\ndate: 기한\ncover: 표지`);
  assert.deepEqual(spec.source, { folder: '프로젝트', tag: ['작업', '중요'] });
  assert.deepEqual(spec.filter, [{ prop: '점수', op: '>', value: 2 }, { prop: '상태', op: '!=', value: '완료' }]);
  assert.equal(spec.group, '상태'); assert.equal(spec.date, '기한'); assert.equal(spec.cover, '표지');
  assert.deepEqual(validateDBSpec(spec), spec); // Canonical object can be passed to renderer.
});
test('filter.value: non-finite numbers and non-scalar values are rejected (YAML round trip would turn NaN into a string)', () => {
  for (const value of [NaN, Infinity, -Infinity, () => 1, Symbol('s'), 1n]) {
    assert.throws(() => validateDBSpec({ view: 'table', filter: [{ prop: 'x', op: '=', value }] }), /filter\.value/u, String(typeof value));
  }
  assert.equal(validateDBSpec({ view: 'table', filter: [{ prop: 'x', op: '=', value: 1.5 }] }).filter[0].value, 1.5);
});
test('safe scalar subset preserves dates, Korean, # in quotes and apostrophes', () => {
  const y = parseYaml(`a: '한글 # 태그' # 설명\nb: 'it''s fine'\nc: "줄\\n바꿈"\nd: 2026-10-24\ne: true\nf: null\ng: [1, '02', false, null,]`);
  assert.equal(y.a, '한글 # 태그'); assert.equal(y.b, "it's fine"); assert.equal(y.c, '줄\n바꿈');
  assert.equal(y.d, '2026-10-24'); assert.equal(y.e, true); assert.equal(y.f, null); assert.deepEqual(y.g, [1, '02', false, null]);
});
test('quotes inside plain scalars do not suppress YAML comments', () => {
  const y = parseYaml(`a: it's fine # 설명\nb: said "hello # 주석\nc:\n  - '가 # 나'`);
  assert.equal(y.a, "it's fine"); assert.equal(y.b, 'said "hello'); assert.deepEqual(y.c, ['가 # 나']);
});
test('folder, tag and root shorthand', () => {
  assert.equal(parseDBSpec('view: list\nsource: 문서/').source.folder, '문서');
  assert.deepEqual(parseDBSpec("view: list\nsource: '#작업'").source.tag, ['작업']);
  assert.equal(parseDBSpec('view: list').source.folder, '');
  assert.deepEqual(parseDBSpec('view: table').columns, ['@name']);
});
test('all view types and optional gallery cover', () => {
  for (const view of ['table', 'board', 'calendar', 'gallery', 'list']) {
    const spec = parseDBSpec(`view: ${view}\ngroup: 상태\ndate: 날짜`); assert.equal(spec.view, view);
  }
});
for (const [name, yaml, error] of [
  ['unknown view', 'view: sql', /view는/u],
  ['unknown key', 'view: table\nscript: run', /알 수 없는/u],
  ['board group required', 'view: board', /group/u],
  ['calendar date required', 'view: calendar', /date/u],
  ['columns list required', 'view: table\ncolumns: 이름', /목록/u],
  ['duplicate columns', 'view: table\ncolumns: [상태, 상태]', /두 번/u],
  ['filter operator', 'view: table\nfilter: [{prop: a, op: sql, value: 1}]', /연산/u],
  ['filter value required', 'view: table\nfilter: [{prop: a, op: =}]', /value/u],
  ['filter object value rejected', 'view: table\nfilter: [{prop: a, op: =, value: {a: 1}}]', /filter.value/u],
  ['sort direction', 'view: table\nsort: [{prop: a, dir: down}]', /asc/u],
  ['parent folder', 'view: table\nsource: ../비밀', /상대/u],
  ['absolute folder', 'view: table\nsource: /비밀', /상대/u],
  ['reserved property', "view: table\ncolumns: ['@secret']", /예약/u],
  ['readonly group', "view: board\ngroup: '@name'", /실제/u],
  ['duplicate key', 'view: table\nview: list', /중복/u],
  ['prototype pollution', 'view: table\n__proto__: {}', /허용하지/u],
  ['flow prototype pollution', 'view: table\nsource: {constructor: true}', /허용하지/u],
  ['anchor', 'view: &anchor table', /앵커/u],
  ['alias', 'view: *anchor', /별칭/u],
  ['custom tag', 'view: !!js/function run', /태그/u],
  ['block scalar', 'view: |\n  table', /여러 줄/u],
  ['bad quotes', 'view: "table', /따옴표/u],
  ['bad collection', 'view: table\ncolumns: [이름, 상태', /닫히지/u],
  ['tab indent', 'view: table\nsource:\n\tfolder: x', /공백/u],
  ['bad indent', 'view: table\n  source: x', /들여쓰기/u],
  ['unsafe integer', 'view: table\ncolumns: [9007199254740993]', /안전/u],
]) test(`Korean diagnostic: ${name}`, () => assert.throws(() => parseDBSpec(yaml), error));
test('empty / not-empty conditions need no value', () => {
  assert.equal(parseDBSpec('view: list\nfilter: [{prop: a, op: empty}, {prop: b, op: not-empty}]').filter.length, 2);
});
test('extract only odb fences, not nested examples inside other fences', () => {
  const text = '````md\n```odb\nview: list\n```\n````\n\n~~~odb\nview: table\n~~~\n```odb\nview: gallery\n```';
  const blocks = extractOdbBlocks(text); assert.equal(blocks.length, 2); assert.equal(blocks[0].yaml, 'view: table'); assert.equal(blocks[0].line, 7);
});
test('unclosed odb reports opening line', () => assert.throws(() => extractOdbBlocks('노트\n```odb\nview: list'), /2행/u));
test('resource limits fail clearly', () => {
  assert.throws(() => parseYaml('a'.repeat(262145)), /너무 커/u);
  assert.throws(() => parseYaml('a: ' + '['.repeat(34) + '0' + ']'.repeat(34)), /중첩/u);
});
