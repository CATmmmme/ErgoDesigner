// DB 행 직접 순서·끌어 옮기기·묶음 옮기기·행 메뉴(사용자 2026-10-24 "DB 표에도 행 우클릭 메뉴랑 끌어 옮기기").
import test from 'node:test';
import assert from 'node:assert/strict';
import { orderKey, normalizeOrder, applyOrder, moveKeys, baseKeys, planDrop, planStep, insertKey, newRowValues, frontmatterText, copyName } from '../../../web/js/db/rows.js';
import { parseDBSpec, stringifyDBSpec } from '../../../web/js/db/dbspec.js';
import { normalizeConfig, parseConfig, stringifyConfig, viewSpec, schemaOf } from '../../../web/js/db/dbconfig.js';
import { renderView } from '../../../web/js/db/views.js';
import { mountFolderPage } from '../../../web/js/db/folderpage.js';
import { createVaultEditor, readFrontmatter } from '../../../web/js/db/frontmatter.js';
import { dom, byTag, walk } from './dom.mjs';

const N = (path, fm = {}) => ({ path, frontmatter: fm, unsupported: {} });
const paths = (rows) => rows.map((n) => n.path);
const tick = async (n = 6) => { for (let i = 0; i < n; i++) await new Promise((r) => setImmediate(r)); };
const wait = (ms) => new Promise((r) => setTimeout(r, ms));

test('order keys: relative to source folder, .md dropped, junk removed', () => {
  assert.equal(orderKey('일/가.md', '일'), '가');
  assert.equal(orderKey('일/하위/나.md', '일'), '하위/나');
  assert.equal(orderKey('다.md', ''), '다');
  assert.deepEqual(normalizeOrder(['가', '가', '', '  ', 3, null, ' 나 ', 'x\u0000y', 'a'.repeat(501)]), ['가', ' 나 ']); // 앞뒤 공백도 노트 이름(loop45 1번)
  assert.deepEqual(normalizeOrder('가'), []);
});

test('applyOrder: listed notes first in order, the rest keep incoming order', () => {
  const rows = [N('일/가.md'), N('일/나.md'), N('일/다.md'), N('일/라.md')];
  assert.deepEqual(paths(applyOrder(rows, ['다', '가'], '일')), ['일/다.md', '일/가.md', '일/나.md', '일/라.md']);
  assert.equal(applyOrder(rows, [], '일'), rows, '순서가 없으면 그대로');
});

test('moveKeys / baseKeys / insertKey', () => {
  assert.deepEqual(moveKeys(['a', 'b', 'c', 'd'], ['d'], 'b'), ['a', 'd', 'b', 'c']);
  assert.deepEqual(moveKeys(['a', 'b', 'c', 'd'], ['a', 'c'], 'd', true), ['b', 'd', 'a', 'c'], '여러 개는 지금 순서 그대로 한 덩어리');
  assert.deepEqual(moveKeys(['a', 'b'], ['a'], null), ['b', 'a']);
  assert.deepEqual(moveKeys(['a', 'b'], ['a'], 'a'), ['a', 'b'], '자기 위에 놓으면 그대로');
  assert.deepEqual(moveKeys(['a', 'b'], ['new'], 'a', true), ['a', 'new', 'b'], '새 열쇠 끼우기');
  const rows = [N('가.md'), N('나.md')];
  assert.deepEqual(baseKeys(rows, ['숨음', '나', '가']), ['가', '나', '숨음'], '거르기로 숨은 행 열쇠는 뒤에 남는다');
  assert.deepEqual(insertKey(rows, [], '', '새.md', '가.md', false), ['새', '가', '나']);
  assert.deepEqual(insertKey(rows, [], '', '새.md', '가.md', true), ['가', '새', '나']);
});

test('planDrop: plain reorder and group move changes the group property', () => {
  const rows = [N('일/가.md', { 상태: '할 일' }), N('일/나.md', { 상태: '완료' }), N('일/다.md', { 상태: '할 일' }), N('일/라.md', { 상태: ['a', 'b'] })];
  const plain = planDrop({ rows, folder: '일', moving: ['일/다.md'], target: '일/가.md' });
  assert.deepEqual(plain.order, ['다', '가', '나', '라']);
  assert.deepEqual(plain.changes, []);
  const g = planDrop({ rows, folder: '일', moving: ['일/가.md', '일/라.md'], target: '일/나.md', after: true, group: { prop: '상태', value: '완료' } });
  assert.deepEqual(g.changes, [{ path: '일/가.md', prop: '상태', value: '완료', previous: '할 일' }]);
  assert.deepEqual(g.blocked, ['일/라.md'], '목록 값은 묶음을 바꿀 수 없다');
  assert.deepEqual(g.order, ['나', '가', '다', '라']);
  // 묶음 끝(빈 곳)에 놓기: 그 묶음 마지막 행 뒤
  const end = planDrop({ rows, folder: '일', moving: ['일/나.md'], target: null, group: { prop: '상태', value: '할 일' } });
  assert.deepEqual(end.changes.map((c) => c.value), ['할 일']);
  assert.deepEqual(end.order, ['가', '다', '나', '라']);
  // 빈 묶음(행 없음)에 놓으면 값 = null 도 된다
  const none = planDrop({ rows, folder: '일', moving: ['일/가.md'], target: null, group: { prop: '상태', value: null } });
  assert.deepEqual(none.changes.map((c) => c.value), [null]);
});

test('planStep: Alt+arrow moves one step, stays inside its group, null at the edge', () => {
  const rows = [N('가.md', { s: 1 }), N('나.md', { s: 2 }), N('다.md', { s: 1 }), N('라.md', { s: 1 })];
  assert.deepEqual(planStep({ rows, moving: ['다.md'], dir: 'up' }), ['가', '다', '나', '라']);
  assert.deepEqual(planStep({ rows, moving: ['가.md'], dir: 'down' }), ['나', '가', '다', '라']);
  assert.equal(planStep({ rows, moving: ['가.md'], dir: 'up' }), null);
  assert.deepEqual(planStep({ rows, moving: ['가.md'], dir: 'down', groupProp: 's' }), ['나', '다', '가', '라'], '묶음 1 안에서 다 뒤로');
  assert.deepEqual(planStep({ rows, moving: ['가.md', '다.md'], dir: 'down', groupProp: 's' }), ['나', '라', '가', '다']);
  assert.equal(planStep({ rows, moving: ['나.md'], dir: 'down', groupProp: 's' }), null);
});

test('new row values from "=" filters + group, computed props skipped; frontmatter text', () => {
  const schema = new Map([['수식', { type: 'formula' }]]);
  const spec = { filter: [{ prop: '상태', op: '=', value: '진행' }, { prop: '수식', op: '=', value: 1 }, { prop: '점수', op: '>', value: 1 }, { prop: '@name', op: '=', value: 'x' }] };
  assert.deepEqual(newRowValues(spec, schema, { 묶음: '가' }), { 상태: '진행', 묶음: '가' });
  const text = frontmatterText({ 상태: '진행', 'a: b': 'x"y' }, '2026-10-24T10:00');
  const fm = readFrontmatter(text);
  assert.equal(fm.data.상태, '진행');
  assert.equal(fm.data['a: b'], 'x"y');
  assert.equal(copyName('회의'), '회의 복사본');
});

test('inline odb: order round-trips in the fence; bad order is a Korean error', () => {
  const spec = parseDBSpec("source: '일'\nview: table\ncolumns: ['@name']\norder: [다, '가 나', \"true\"]");
  assert.deepEqual(spec.order, ['다', '가 나', 'true']);
  const yaml = stringifyDBSpec(spec);
  assert.match(yaml, /^order: \[/mu);
  assert.deepEqual(parseDBSpec(yaml).order, ['다', '가 나', 'true']);
  assert.equal(stringifyDBSpec(parseDBSpec("source: '일'\nview: table")).includes('order'), false, '순서가 없으면 쓰지 않는다');
  assert.throws(() => parseDBSpec("view: table\norder: 가"), /order/u);
  assert.throws(() => parseDBSpec("view: table\norder: [1]"), /order/u);
});

test('folder _db.json: view.order kept (version 1), absent when unused, passed to viewSpec', () => {
  const cfg = normalizeConfig({ properties: [{ name: '상태', type: 'status' }], views: [{ id: 'a', type: 'table', columns: ['@name'], order: ['나', '가', '나', 7] }, { id: 'b', type: 'board', columns: ['@name'] }] });
  assert.equal(cfg.version, 1);
  assert.deepEqual(cfg.views[0].order, ['나', '가']);
  assert.equal('order' in cfg.views[1], false);
  const again = parseConfig(stringifyConfig(cfg));
  assert.deepEqual(again.views[0].order, ['나', '가']);
  assert.deepEqual(viewSpec(again, again.views[0], '일').order, ['나', '가']);
  assert.deepEqual(viewSpec(again, again.views[1], '일').order, []);
});

test('renderView: manual order applies without sort; sort wins over order', () => {
  const notes = new Map([['일/가.md', { text: '---\n점수: 1\n---\n' }], ['일/나.md', { text: '---\n점수: 3\n---\n' }], ['일/다.md', { text: '---\n점수: 2\n---\n' }]]);
  const names = (el) => byTag(el, 'tbody').flatMap((b) => byTag(b, 'tr')).map((tr) => byTag(tr, 'td')[0].textContent);
  const a = dom();
  renderView(a.host, { source: { folder: '일' }, view: 'table', columns: ['@name'], order: ['다', '가'] }, notes);
  assert.deepEqual(names(a.host), ['다', '가', '나']);
  const b = dom();
  renderView(b.host, { source: { folder: '일' }, view: 'table', columns: ['@name'], order: ['다', '가'], sort: [{ prop: '점수', dir: 'desc' }] }, notes);
  assert.deepEqual(names(b.host), ['나', '다', '가']);
});

/** 가짜 앱 고리(folderdb.test 와 같은 모양) */
function fakeHost(files) {
  const store = new Map(Object.entries(files));
  const notes = new Map();
  const sync = () => { notes.clear(); for (const [p, t] of store) if (p.endsWith('.md')) notes.set(p, { text: t }); };
  sync();
  const log = [];
  const host = {
    store, log,
    getNotes: () => notes,
    readText: async (p) => { if (!store.has(p)) throw new Error('없음'); return store.get(p); },
    writeText: async (p, t) => { store.set(p, t); },
    writeNote: async (p, t) => { store.set(p, t); sync(); },
    createNote: async (dir, name, text) => { let p = `${dir}/${name}.md`, i = 1; while (store.has(p)) p = `${dir}/${name} ${i++}.md`; store.set(p, text); sync(); log.push(['createNote', p]); return p; },
    hasFile: (p) => store.has(p),
    fileMeta: () => null,
    trashNotes: async (ps) => { log.push(['trash', ...ps]); for (const p of ps) store.delete(p); sync(); },
    openBeside: (ps) => log.push(['beside', ...ps]),
    openTab: (p) => log.push(['tab', p]),
  };
  host.onEdit = createVaultEditor({ read: host.readText, write: host.writeNote });
  return host;
}
const cfgOf = (host) => parseConfig(host.store.get('일/_db.json'));
const tableNames = (el) => byTag(el, 'tr').filter((tr) => tr.dataset.path).map((tr) => tr.dataset.path.split('/').at(-1).replace(/\.md$/u, ''));
const gripOf = (el, name) => byTag(el, 'button').find((b) => b.getAttribute('aria-label') === `${name} 행 손잡이`);
const menuItem = (el, label) => byTag(el, 'button').find((b) => b.getAttribute('role') === 'menuitem' && b.textContent === label);
const rowOf = (el, name) => byTag(el, 'tr').find((tr) => tr.dataset.path?.endsWith(`/${name}.md`));
const dt = () => ({ setData() {}, types: [] });

test('folder page row menu: insert below, duplicate, trash; order saved to _db.json', async () => {
  const host = fakeHost({
    '일/_db.json': JSON.stringify(normalizeConfig({ properties: [{ name: '상태', type: 'status', options: [{ name: '할 일' }, { name: '완료' }] }], views: [{ id: 'a', type: 'table', columns: ['@name', '상태'], filter: [{ prop: '상태', op: '=', value: '할 일' }] }] })),
    '일/가.md': '---\n상태: 할 일\n---\n', '일/나.md': '---\n상태: 할 일\n---\n본문 나\n', '일/다.md': '---\n상태: 할 일\n---\n',
  });
  const { host: el } = dom();
  const page = mountFolderPage(el, '일', host);
  await tick();
  assert.deepEqual(tableNames(el), ['가', '나', '다']);
  await gripOf(el, '가').fire('click');
  await menuItem(el, '아래에 새 행').fire('click');
  await tick(10); await wait(300);
  assert.equal(readFrontmatter(host.store.get('일/제목 없음.md')).data.상태, '할 일', '거르기 값을 채운 새 노트');
  assert.deepEqual(cfgOf(host).views[0].order, ['가', '제목 없음', '나', '다']);
  assert.deepEqual(tableNames(el), ['가', '제목 없음', '나', '다']);
  await gripOf(el, '나').fire('click');
  await menuItem(el, '복제').fire('click');
  await tick(10); await wait(300);
  assert.equal(host.store.get('일/나 복사본.md'), '---\n상태: 할 일\n---\n본문 나\n', '노트 파일 그대로 복사');
  assert.deepEqual(tableNames(el), ['가', '제목 없음', '나', '나 복사본', '다']);
  // 체크로 둘 고르면 메뉴가 함께
  for (const name of ['가', '다']) { const box = byTag(rowOf(el, name), 'input')[0]; box.checked = true; await box.fire('change'); }
  await gripOf(el, '다').fire('click');
  assert.ok(menuItem(el, '옆 창에서 열기 (2개)'));
  assert.ok(byTag(el, 'div').some((d) => d.textContent === '상태 바꾸기'), '선택 속성 빠르게 바꾸기');
  await menuItem(el, '완료').fire('click');
  await tick(10);
  assert.equal(readFrontmatter(host.store.get('일/가.md')).data.상태, '완료');
  assert.equal(readFrontmatter(host.store.get('일/다.md')).data.상태, '완료');
  await gripOf(el, '나').fire('click');
  await menuItem(el, '휴지통으로').fire('click');
  await tick();
  assert.deepEqual(host.log.find((x) => x[0] === 'trash'), ['trash', '일/나.md']);
  page.destroy();
});

test('folder page drag: reorder by handle, sort is cleared, group drop changes the value', async () => {
  const host = fakeHost({
    '일/_db.json': JSON.stringify(normalizeConfig({ properties: [{ name: '상태', type: 'status', options: [{ name: '할 일' }, { name: '완료' }] }, { name: '점수', type: 'number' }],
      views: [{ id: 'a', type: 'table', columns: ['@name', '상태'], sort: [{ prop: '점수', dir: 'asc' }] }, { id: 'g', type: 'table', columns: ['@name'], group: '상태' }] })),
    '일/가.md': '---\n상태: 할 일\n점수: 1\n---\n', '일/나.md': '---\n상태: 완료\n점수: 2\n---\n', '일/다.md': '---\n상태: 할 일\n점수: 3\n---\n',
  });
  const { host: el } = dom();
  const page = mountFolderPage(el, '일', host);
  await tick();
  assert.deepEqual(tableNames(el), ['가', '나', '다']);
  await gripOf(el, '다').fire('dragstart', { dataTransfer: dt() });
  await rowOf(el, '가').fire('drop', { dataTransfer: dt(), clientY: 0 });
  await tick(10); await wait(300);
  let v = cfgOf(host).views[0];
  assert.deepEqual(v.sort, [], '정렬을 풀고');
  assert.deepEqual(v.order, ['다', '가', '나'], '직접 순서');
  assert.deepEqual(tableNames(el), ['다', '가', '나']);
  // 묶기 보기: 다른 묶음 행 위에 놓으면 그 값으로
  const c = cfgOf(host); c.active = 'g'; host.store.set('일/_db.json', stringifyConfig(c));
  await page.reload(); await tick();
  assert.equal(page.config().active, 'g');
  await gripOf(el, '가').fire('dragstart', { dataTransfer: dt() });
  await rowOf(el, '나').fire('drop', { dataTransfer: dt(), clientY: 0 });
  await tick(12); await wait(300);
  assert.equal(readFrontmatter(host.store.get('일/가.md')).data.상태, '완료', '묶음 값이 바뀐다');
  v = cfgOf(host).views.find((x) => x.id === 'g');
  assert.deepEqual(v.order.slice(0, 2), ['가', '나']);
  assert.equal(walk(el).some((n) => [...n.attributes.keys()].some((k) => k.startsWith('on'))), false);
  page.destroy();
});
