import test from 'node:test';
import assert from 'node:assert/strict';
import { parseDBSpec } from '../../../web/js/db/dbspec.js';
import { normalizeNotes, selectNotes, filterNotes, sortNotes, groupNotes, queryNotes, dateKey, getProperty } from '../../../web/js/db/query.js';

const make = (path, frontmatter, tags = []) => ({ path, frontmatter, tags });
const notes = [make('일/다람쥐.md', { 점수: 10, 상태: '진행', 기한: '2026-10-25', tags: ['일/중요'] }), make('일/가방.md', { 점수: 2, 상태: '할 일', 기한: '2026-10-24', tags: ['일'] }), make('일/나무.md', { 점수: '3', 상태: '', tags: ['일'] }), make('일2/별.md', { 점수: 1 }), make('일/하위/사과.md', { 상태: null }, ['외부태그'])];
const rows = normalizeNotes(notes);
test('source: folder boundary, descendants and .md only', () => {
  assert.equal(selectNotes([...notes, { path: '일/a.canvas' }], { folder: '일' }).length, 4);
  assert.equal(selectNotes(notes, '일2').length, 1);
  assert.equal(selectNotes(notes, { folder: '일\\하위' })[0].path, '일/하위/사과.md');
});
test('hierarchical tags, case and AND combination', () => {
  assert.equal(selectNotes(notes, { tag: '#일' }).length, 3);
  assert.equal(selectNotes(notes, { tag: ['일', '일/중요'] }).length, 1);
  assert.equal(selectNotes(notes, { folder: '일', tag: '외부태그' }).length, 1);
  assert.equal(selectNotes([make('a.md', { tags: ['PROJECT/하위'] })], { tag: 'project' }).length, 1);
});
test('VaultIndex.notes Map adapts actual source and parsed body tags', () => {
  const map = new Map([['폴더/가.md', { text: '---\n상태: 원문\ntags: [a]\n---\n내용', parsed: { frontmatter: { data: { 상태: '오래된 값' } }, tags: [{ tag: '본문' }] } }]]);
  const result = selectNotes(map, { tag: '본문' });
  assert.equal(result[0].frontmatter.상태, '원문'); assert.equal(getProperty(result[0], '@name'), '가');
  assert.equal(getProperty(result[0], '@path'), '폴더/가.md');
});
test('filters AND, numeric comparisons and equality', () => {
  assert.equal(filterNotes(rows, [{ prop: '점수', op: '>', value: 2 }, { prop: '상태', op: 'not-empty' }]).length, 1);
  assert.equal(filterNotes(rows, [{ prop: '점수', op: '=', value: 3 }])[0].path, '일/나무.md');
  assert.equal(filterNotes(rows, [{ prop: '점수', op: '<', value: 3 }]).length, 2);
  assert.equal(filterNotes(rows, [{ prop: '상태', op: '!=', value: '진행' }]).length, 4);
});
test('empty includes null, missing, empty string, empty array; zero/false nonempty', () => {
  const rs = normalizeNotes([null, undefined, '', [], 0, false].map((v, i) => make(`${i}.md`, { a: v })));
  assert.equal(filterNotes(rs, [{ prop: 'a', op: 'empty' }]).length, 4);
  assert.equal(filterNotes(rs, [{ prop: 'a', op: 'not-empty' }]).length, 2);
});
test('contains: string case-insensitive; arrays use membership, not substring', () => {
  const rs = normalizeNotes([make('a.md', { a: '한글 ABC', list: ['완료', '진행'] })]);
  assert.equal(filterNotes(rs, [{ prop: 'a', op: 'contains', value: 'abc' }]).length, 1);
  assert.equal(filterNotes(rs, [{ prop: 'list', op: 'contains', value: '완료' }]).length, 1);
  assert.equal(filterNotes(rs, [{ prop: 'list', op: 'contains', value: '완' }]).length, 0);
});
test('Korean collation and natural numbering', () => {
  const rs = normalizeNotes(['다람쥐', '가방10', '나무', '가방2', '가방1'].map(v => make(`${v}.md`, { 이름: v })));
  assert.deepEqual(sortNotes(rs, [{ prop: '이름' }]).map(n => n.frontmatter.이름), ['가방1', '가방2', '가방10', '나무', '다람쥐']);
});
test('sort numeric strings as numbers; missing last also descending; immutable', () => {
  const original = [...rows];
  assert.deepEqual(sortNotes(rows, [{ prop: '점수' }]).map(n => n.frontmatter.점수), [1, 2, '3', 10, undefined]);
  assert.deepEqual(sortNotes(rows, [{ prop: '점수', dir: 'desc' }]).map(n => n.frontmatter.점수), [10, '3', 2, 1, undefined]);
  assert.deepEqual(rows, original);
});
test('sort dates by instant, including offsets', () => {
  const rs = normalizeNotes(['2026-10-24T10:00:00+09:00', '2026-10-24T00:00:00Z', '2026-10-23'].map(v => make(v + '.md', { 날짜: v })));
  assert.deepEqual(sortNotes(rs, [{ prop: '날짜' }]).map(n => n.frontmatter.날짜), ['2026-10-23', '2026-10-24T00:00:00Z', '2026-10-24T10:00:00+09:00']);
});
test('multi-sort is stable for equal values', () => {
  const rs = normalizeNotes([make('a.md', { a: 1, b: 2 }), make('b.md', { a: 1, b: 1 }), make('c.md', { a: 1, b: 1 })]);
  assert.deepEqual(sortNotes(rs, [{ prop: 'a' }, { prop: 'b' }]).map(n => n.path), ['b.md', 'c.md', 'a.md']);
});
test('typed group keys avoid collisions with labels and empty bucket', () => {
  const rs = normalizeNotes([1, '1', null, '값 없음', false, 'false'].map((v, i) => make(`${i}.md`, { 상태: v })));
  const grouped = groupNotes(rs, '상태', { includeEmpty: true });
  assert.equal(grouped.length, 6); assert.equal(grouped.at(-1).value, null);
  assert.equal(grouped.reduce((sum, g) => sum + g.notes.length, 0), 6);
  assert.equal(groupNotes([], '상태', { includeEmpty: true }).length, 1);
});
test('strict dates reject rollover, invalid time and timezone-free timestamps', () => {
  assert.equal(dateKey('2024-02-29'), '2024-02-29'); assert.equal(dateKey('2026-02-29'), null);
  for (const v of ['2026-13-01', '2026-04-31', '2026-10-24T99:00Z', '2026-10-24T24:00:00Z', '2026-10-24T10:00', 'tomorrow', 123]) assert.equal(dateKey(v), null);
  assert.equal(dateKey('2026-10-24T23:00:00-09:00'), '2026-10-24');
});
test('full query pipeline and source preservation', () => {
  const spec = parseDBSpec("source: {folder: 일, tag: '#일'}\nview: table\nfilter: [{prop: 점수, op: '>', value: 2}]\nsort: [{prop: 점수, dir: asc}]");
  const copy = structuredClone(notes);
  assert.deepEqual(queryNotes(notes, spec).map(n => n.frontmatter.점수), ['3', 10]); assert.deepEqual(notes, copy);
});
test('unreadable frontmatter stays visible as read-only diagnostic', () => {
  const [row] = queryNotes([{ path: 'a.md', text: '---\na: 1\nbody' }], parseDBSpec('view: table'));
  assert.match(row.error, /닫는/u);
});
test('boolean equality does not match a string that spells true/false', () => {
  const rs = normalizeNotes([make('a.md', { a: true }), make('b.md', { a: 'true' })]);
  assert.deepEqual(filterNotes(rs, [{ prop: 'a', op: '=', value: true }]).map(n => n.path), ['a.md']);
});
