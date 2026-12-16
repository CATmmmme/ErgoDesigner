import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { parseDBSpec } from '../../../web/js/db/dbspec.js';
import { renderView, mountOdb, parseCellInput } from '../../../web/js/db/views.js';
import { createVaultEditor, readFrontmatterKey } from '../../../web/js/db/frontmatter.js';
import { dom, byTag, walk } from './dom.mjs';

const payload = '<script>alert("XSS")</script><img src=x onerror=alert(1)>';
function definition(view = 'table') { return parseDBSpec(`view: ${view}\ncolumns: ['@name', 상태, 점수, 날짜, 주제]\ngroup: 상태\ndate: 날짜\ncover: 표지`); }
const example = { path: '가을.md', text: '---\n상태: 진행\n점수: 2\n날짜: 2026-10-24\n주제: 샘플\n---\n본문' };
function editorButton(host, prop = '상태', path = example.path) { return walk(host).find(n => n.tagName === 'BUTTON' && n.dataset.path === path && n.dataset.prop === prop); }
function namedButton(host, name) { return byTag(host, 'button').find(n => n.textContent === name); }

for (const view of ['table', 'board', 'calendar', 'gallery', 'list']) {
  test(`XSS remains literal text in ${view} (no HTML parsing sinks)`, () => {
    const { host } = dom();
    renderView(host, definition(view), [{ path: `${payload}.md`, frontmatter: { 상태: payload, 점수: 1, 날짜: '2026-10-24', 주제: payload, 표지: payload } }], { onEdit: async () => {} });
    assert.ok(host.textContent.includes(payload));
    assert.equal(byTag(host, 'script').length, 0); assert.equal(byTag(host, 'img').length, 0);
    assert.equal(walk(host).some(n => n.attributes.has('onerror')), false);
  });
}
test('gallery blocks remote/data/javascript cover URLs; only host blob allowed', () => {
  for (const resolved of ['https://tracker.example/a.png', 'data:image/svg+xml,<svg>', 'javascript:alert(1)', 'blob:http://localhost/cover']) {
    const { host } = dom();
    renderView(host, definition('gallery'), [{ path: 'a.md', frontmatter: { 표지: payload } }], { resolveCover: () => resolved });
    assert.equal(byTag(host, 'img').length, resolved.startsWith('blob:') ? 1 : 0);
    if (resolved.startsWith('blob:')) assert.equal(byTag(host, 'img')[0].alt, payload);
  }
});
test('inline Enter persists latest frontmatter through vault adapter and restores focus', async () => {
  const { document, host } = dom(); let text = example.text;
  const edit = createVaultEditor({ read: async () => text, write: async (_, next) => { text = next; } });
  renderView(host, definition(), [example], { onEdit: edit });
  await editorButton(host).fire('click');
  const input = byTag(host, 'input')[0]; input.value = payload;
  await input.fire('keydown', { key: 'Enter' });
  assert.equal(readFrontmatterKey(text, '상태'), payload); assert.equal(editorButton(host).textContent, payload);
  assert.equal(document.activeElement, editorButton(host)); assert.equal(byTag(host, 'script').length, 0);
});
test('Escape cancels without writing; IME Enter does not save', async () => {
  const { document, host } = dom(); let edits = 0;
  renderView(host, definition(), [example], { onEdit: async () => { edits++; } });
  const b = editorButton(host); await b.fire('click'); const input = byTag(host, 'input')[0]; input.value = '완료';
  await input.fire('keydown', { key: 'Enter', isComposing: true }); assert.equal(edits, 0);
  await input.fire('keydown', { key: 'Enter', keyCode: 229 }); assert.equal(edits, 0);
  await input.fire('keydown', { key: 'Escape' }); assert.equal(edits, 0); assert.equal(document.activeElement, b);
});
test('invalid numeric edit stays open with Korean error', async () => {
  const { host } = dom(); let edits = 0;
  renderView(host, definition(), [example], { onEdit: async () => { edits++; } });
  await editorButton(host, '점수').fire('click'); const input = byTag(host, 'input')[0]; input.value = '숫자 아님';
  await input.fire('keydown', { key: 'Enter' }); assert.equal(edits, 0); assert.match(host.textContent, /숫자/u);
  assert.equal(byTag(host, 'input')[0], input); assert.equal(input.disabled, false);
});
test('failed save preserves draft, announces error, re-enables input and retry', async () => {
  const { host } = dom(); let attempts = 0;
  renderView(host, definition(), [example], { onEdit: async () => { if (++attempts === 1) throw new Error('저장 공간 없음'); } });
  await editorButton(host).fire('click'); const input = byTag(host, 'input')[0]; input.value = '완료';
  await namedButton(host, '저장').fire('click'); assert.match(host.textContent, /저장하지 못했어요/u); assert.equal(input.value, '완료'); assert.equal(input.disabled, false);
  await input.fire('keydown', { key: 'Enter' }); assert.equal(attempts, 2); assert.equal(editorButton(host).textContent, '완료');
});
test('duplicate Enter cannot issue duplicate pending write', async () => {
  const { host } = dom(); let resolve, writes = 0;
  renderView(host, definition(), [example], { onEdit: () => { writes++; return new Promise(r => { resolve = r; }); } });
  await editorButton(host).fire('click'); const input = byTag(host, 'input')[0]; input.value = '완료';
  await input.fire('keydown', { key: 'Enter' }); await input.fire('keydown', { key: 'Enter' }); assert.equal(writes, 1);
  resolve(); await new Promise(r => setImmediate(r)); assert.equal(editorButton(host).textContent, '완료');
});
test('board select provides keyboard alternative and preserves group property type', async () => {
  const { host } = dom(); const calls = [];
  const notes = [{ path: 'a.md', frontmatter: { 상태: 1 } }, { path: 'b.md', frontmatter: { 상태: 2 } }];
  renderView(host, definition('board'), notes, { onEdit: async (...args) => calls.push(args) });
  const select = byTag(host, 'select').find(n => n.dataset.path === 'a.md');
  assert.match(select.getAttribute('aria-label'), /열 이동/u);
  select.value = '2'; await select.fire('change');
  assert.deepEqual(calls[0], ['a.md', '상태', 2, 1]);
  const moved = byTag(host, 'select').find(n => n.dataset.path === 'a.md'); assert.equal(moved.value, '2');
});
test('board drag writes group once; rejects outside drag payload', async () => {
  const { host } = dom(); const calls = [];
  const notes = [{ path: 'a.md', frontmatter: { 상태: '할 일' } }, { path: 'b.md', frontmatter: { 상태: '완료' } }];
  renderView(host, definition('board'), notes, { onEdit: async (...args) => calls.push(args) });
  const target = byTag(host, 'section').find(n => n.getAttribute('aria-label') === '완료');
  const dataTransfer = { setData() {}, getData: () => 'outside.md' };
  await target.fire('drop', { dataTransfer }); assert.equal(calls.length, 0);
  const card = byTag(host, 'article').find(n => n.textContent.startsWith('a'));
  await card.fire('dragstart', { dataTransfer }); await target.fire('dragover', { dataTransfer });
  assert.equal(dataTransfer.dropEffect, 'move'); await target.fire('drop', { dataTransfer });
  assert.deepEqual(calls[0], ['a.md', '상태', '완료', '할 일']);
});
test('board failed move keeps old group and announces failure', async () => {
  const { host } = dom();
  renderView(host, definition('board'), [example], { onEdit: async () => { throw new Error('실패'); } });
  const select = byTag(host, 'select')[0]; const previous = select.value; select.value = 'null'; await select.fire('change');
  assert.equal(select.value, previous); assert.equal(select.disabled, false); assert.match(host.textContent, /이동하지 못했어요/u);
});
test('malformed YAML and complex objects are read-only, not overwritten', () => {
  const { host } = dom();
  renderView(host, parseDBSpec('view: table\ncolumns: [설명, 객체]'), [{ path: 'a.md', text: '---\n설명: |\n  그대로\n객체: {a: 1}\n---' }], { onEdit: async () => assert.fail('readonly') });
  assert.equal(byTag(host, 'button').length, 0); assert.match(host.textContent, /원문 확인/u);
});
test('calendar renders dates in semantic 7-day month table, undated section, navigation', async () => {
  const { host } = dom();
  renderView(host, definition('calendar'), [example, { path: '날짜 없음.md', frontmatter: {} }], { onEdit: async () => {} });
  assert.equal(byTag(host, 'th').length, 7); assert.ok(byTag(host, 'time').some(n => n.dateTime === '2026-10-24'));
  assert.match(host.textContent, /날짜 없음·잘못된 날짜/u); await namedButton(host, '다음 달').fire('click');
  assert.ok(byTag(host, 'caption').some(n => n.textContent.startsWith('2026-11')));
});
test('mountOdb shows safe Korean diagnostic and handles malicious config as text', () => {
  const { host } = dom(); const handle = mountOdb(host, `view: "${payload.replaceAll('"', '\\"')}"`, { getNotes: () => [] });
  assert.match(host.textContent, /설정을 확인/u); assert.equal(byTag(host, 'script').length, 0); handle.destroy(); assert.equal(host.children.length, 0);
});
test('destroyed/remounted view ignores an old asynchronous save result', async () => {
  const { host } = dom(); let resolve;
  const a = renderView(host, definition(), [example], { onEdit: () => new Promise(r => { resolve = r; }) });
  await editorButton(host).fire('click'); const input = byTag(host, 'input')[0]; input.value = '완료'; await input.fire('keydown', { key: 'Enter' });
  a.destroy(); renderView(host, definition('list'), []); resolve(); await new Promise(r => setImmediate(r));
  assert.match(host.textContent, /0개/u); assert.doesNotMatch(host.textContent, /완료/u);
});
test('input coercion: arrays, numbers, booleans; new fields stay strings', () => {
  assert.deepEqual(parseCellInput('["가", "나"]', []), ['가', '나']);
  assert.equal(parseCellInput('3', 1), 3); assert.equal(parseCellInput('', 1), null);
  assert.equal(parseCellInput('false', true), false); assert.equal(parseCellInput('003', undefined), '003');
  assert.throws(() => parseCellInput('yes', false)); assert.throws(() => parseCellInput('{a: 1}', []));
});
test('saving one cell preserves another draft; refresh waits for that draft', async () => {
  const { host, document } = dom();
  const handle = renderView(host, definition(), [example], { onEdit: async () => {} });
  await editorButton(host, '상태').fire('click');
  const stateInput = byTag(host, 'input')[0]; stateInput.value = '완료';
  await editorButton(host, '주제').fire('click');
  const subjectInput = byTag(host, 'input').find(n => n !== stateInput); subjectInput.value = '작성 중 초안';
  subjectInput.focus();
  await stateInput.fire('keydown', { key: 'Enter' });
  assert.ok(host.contains(subjectInput)); assert.equal(subjectInput.value, '작성 중 초안');
  assert.equal(document.activeElement, subjectInput);
  handle.refresh(); assert.ok(host.contains(subjectInput));
  await subjectInput.fire('keydown', { key: 'Enter' });
  assert.equal(editorButton(host, '상태').textContent, '완료');
  assert.equal(editorButton(host, '주제').textContent, '작성 중 초안');
});
test('앱 css/db.css: 색·길이 숫자 없이 theme.css 변수만 쓴다', async () => {
  const css = await readFile(new URL('../../../web/css/db.css', import.meta.url), 'utf8');
  const body = css.replace(/\/\*[\s\S]*?\*\//gu, '');
  assert.doesNotMatch(body, /#[0-9a-f]{3,8}\b|rgba?\(|\b\d+(?:\.\d+)?(?:px|rem|em|vh|vw)\b/iu);
  assert.match(body, /var\(--fs-ui\)/u);
});
test('table draws 100 rows at a time and "더 보기" appends the next page', async () => {
  const { host } = dom();
  const notes = Array.from({ length: 250 }, (_, i) => ({ path: `n${i}.md`, frontmatter: { 상태: '진행', 점수: i } }));
  renderView(host, definition(), notes, {});
  const rows = () => byTag(host, 'tbody')[0].children.length;
  const more = () => byTag(host, 'button').find(n => n.textContent.startsWith('더 보기'));
  assert.equal(rows(), 100); assert.equal(more().textContent, '더 보기 (100/250)');
  await more().fire('click'); assert.equal(rows(), 200);
  await more().fire('click'); assert.equal(rows(), 250); assert.equal(more(), undefined);
});
