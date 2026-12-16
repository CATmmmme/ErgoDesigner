// 3차 C: 폴더 DB 전체 페이지·속성 칸·도구 줄 — DOM 대역(HTML 파싱하면 바로 실패)으로 동작과 XSS 를 본다.
import test from 'node:test';
import assert from 'node:assert/strict';
import { renderView } from '../../../web/js/db/views.js';
import { renderToolbar } from '../../../web/js/db/toolbar.js';
import { mountFolderPage, createFolderDb, folderRows, moveColumn, attachHeader } from '../../../web/js/db/folderpage.js';
import { normalizeConfig, schemaOf, parseConfig } from '../../../web/js/db/dbconfig.js';
import { parseDBSpec } from '../../../web/js/db/dbspec.js';
import { createVaultEditor, readFrontmatterKey } from '../../../web/js/db/frontmatter.js';
import { dom, byTag, byText, walk } from './dom.mjs';

const payload = '<script>alert("XSS")</script><img src=x onerror=alert(1)>';
const namePayload = "<img src=x onerror=alert(1)>"; // 파일 이름에는 / 가 못 들어감
const tick = async (n = 4) => { for (let i = 0; i < n; i++) await new Promise((r) => setImmediate(r)); };
const button = (root, text) => byTag(root, 'button').find((b) => b.textContent === text);
const noHtml = (root) => {
  assert.equal(byTag(root, 'script').length, 0);
  assert.equal(byTag(root, 'img').length, 0);
  assert.equal(walk(root).some((n) => [...n.attributes.keys()].some((k) => k.startsWith('on'))), false);
};

/** 가짜 앱 고리: 파일은 Map, 노트 인덱스는 path → {text} */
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
    writeText: async (p, t) => { log.push(['writeText', p]); store.set(p, t); },
    writeNote: async (p, t) => { log.push(['writeNote', p]); store.set(p, t); sync(); },
    createNote: async (dir, name, text) => { let p = `${dir}/${name}.md`, i = 1; while (store.has(p)) p = `${dir}/${name} ${i++}.md`; store.set(p, text); sync(); log.push(['createNote', p]); return p; },
    hasFile: (p) => store.has(p),
    fileMeta: () => ({ mtime: Date.UTC(2026, 9, 24) }),
    resolve: (t) => [...store.keys()].find((p) => p.endsWith(`/${t}.md`) || p === `${t}.md`) ?? null,
    folders: () => ['일', '사람'],
    mkdir: async (p) => { log.push(['mkdir', p]); },
    openFull: (p) => log.push(['openFull', p]),
    templates: { list: async () => [{ id: 'builtin:todo', name: '할 일' }], apply: async (p, tpl) => { log.push(['apply', p, tpl.id]); } },
  };
  host.onEdit = createVaultEditor({ read: host.readText, write: host.writeNote });
  return host;
}

test('folder page: no settings file → infers schema, writes _db.json, renders rows as literal text', async () => {
  const host = fakeHost({
    [`일/${namePayload}.md`]: `---\n상태: 진행\n점수: 1\n마감: 2026-10-24\n---\n본문`,
    '일/둘.md': '---\n상태: 완료\n점수: 2\n마감: 2026-10-25\n---\n',
    '일/셋.md': '---\n상태: 진행\n점수: 3\n마감: 2026-10-26\n---\n',
    '일/하위/깊음.md': '---\n상태: 진행\n---\n',
  });
  const { host: el } = dom();
  const page = mountFolderPage(el, '일', host);
  await tick();
  assert.ok(host.store.has('일/_db.json'), '설정 파일을 만든다');
  const cfg = parseConfig(host.store.get('일/_db.json'));
  assert.deepEqual(cfg.properties.map((p) => [p.name, p.type]), [['상태', 'status'], ['점수', 'number'], ['마감', 'date']]);
  assert.ok(el.textContent.includes(namePayload), "노트 이름은 글자 그대로");
  assert.ok(!el.textContent.includes('깊음'), '하위 폴더 노트는 행이 아님');
  assert.match(el.textContent, /3개 페이지/u);
  assert.ok(byTag(el, 'button').some((b) => b.getAttribute('role') === 'tab' && b.getAttribute('aria-selected') === 'true'));
  noHtml(el);
  page.destroy();
});

test('folder page: view tabs add/rename/delete and toolbar filter persist to _db.json', async () => {
  const host = fakeHost({ '일/_db.json': JSON.stringify(normalizeConfig({ title: '일', properties: [{ name: '상태', type: 'status' }, { name: '점수', type: 'number' }], views: [{ id: 'a', type: 'table', name: '표', columns: ['@name', '상태', '점수'] }] })),
    '일/가.md': '---\n상태: 할 일\n점수: 5\n---\n', '일/나.md': '---\n상태: 완료\n점수: 1\n---\n' });
  const { host: el } = dom();
  const page = mountFolderPage(el, '일', host);
  await tick();
  await button(el, '+ 보기').fire('click');
  await button(el, '보드').fire('click');
  await tick(20);
  let cfg = parseConfig(host.store.get('일/_db.json'));
  await new Promise((r) => setTimeout(r, 300)); // 설정 저장은 250ms 모아서
  cfg = parseConfig(host.store.get('일/_db.json'));
  assert.deepEqual(cfg.views.map((v) => v.type), ['table', 'board']);
  assert.equal(cfg.active, cfg.views[1].id);
  assert.match(el.textContent, /보드로 보고/u);
  // 보드 열은 상태 옵션 순서(빈 열도 보임)
  const heads = byTag(el, 'h3').map((h) => h.textContent);
  assert.ok(heads.some((h) => h.startsWith('할 일')) && heads.some((h) => h.startsWith('진행')) && heads.some((h) => h.startsWith('완료')), heads.join('|'));
  // 탭 이름 바꾸기(두 번 누르기)
  const tab = byTag(el, 'button').find((b) => b.getAttribute('role') === 'tab' && b.textContent === '보드');
  await tab.fire('dblclick');
  const nameInput = byTag(el, 'input').find((i) => i.getAttribute('aria-label') === '보기 이름');
  nameInput.value = payload;
  await button(el, '바꾸기').fire('click');
  await new Promise((r) => setTimeout(r, 300));
  cfg = parseConfig(host.store.get('일/_db.json'));
  assert.equal(cfg.views[1].name, payload.slice(0, 120));
  noHtml(el);
  // 지우기
  await byTag(el, 'button').find((b) => b.getAttribute('role') === 'tab' && b.textContent === payload.slice(0, 120)).fire('contextmenu');
  await button(el, '지우기').fire('click');
  await new Promise((r) => setTimeout(r, 300));
  cfg = parseConfig(host.store.get('일/_db.json'));
  assert.equal(cfg.views.length, 1);
  // 거르기: 도구 줄에서 조건 더하기 → 값 → 닫기
  await button(el, '거르기').fire('click');
  await button(el, '+ 조건 더하기').fire('click');
  const ps = byTag(el, 'select').find((s) => s.getAttribute('aria-label') === '조건 1 속성');
  ps.value = '점수'; await ps.fire('change');
  const os = byTag(el, 'select').find((s) => s.getAttribute('aria-label') === '조건 1 방식');
  os.value = '>'; await os.fire('change');
  const vi = byTag(el, 'input').find((s) => s.getAttribute('aria-label') === '조건 1 값');
  vi.value = '2'; await vi.fire('change');
  await button(el, '닫기').fire('click');
  await new Promise((r) => setTimeout(r, 300));
  cfg = parseConfig(host.store.get('일/_db.json'));
  assert.deepEqual(cfg.views[0].filter, [{ prop: '점수', op: '>', value: 2 }]);
  assert.match(el.textContent, /1개 노트를 표로/u);
  page.destroy();
});

test('folder page: new row with template, side panel shows properties and saves only the body', async () => {
  const host = fakeHost({ '일/_db.json': JSON.stringify(normalizeConfig({ properties: [{ name: '상태', type: 'status' }], views: [{ id: 'a', type: 'table', columns: ['@name', '상태'], filter: [{ prop: '상태', op: '=', value: '진행' }] }], template: 'builtin:todo' })) });
  const { host: el } = dom();
  const page = mountFolderPage(el, '일', host);
  await tick();
  const path = await page.newRow();
  assert.equal(path, '일/제목 없음.md');
  const text = host.store.get(path);
  assert.match(text, /^---\ncreated: "\d{4}-\d{2}-\d{2}T\d{2}:\d{2}"\n"상태": "진행"\n---\n/u, '보기 거르기 값을 미리 넣는다');
  assert.deepEqual(host.log.find((l) => l[0] === 'apply'), ['apply', path, 'builtin:todo'], '기본 틀을 입힌다');
  await tick();
  const aside = walk(el).find((n) => n.tagName === 'ASIDE');
  assert.equal(aside.hidden, false);
  assert.match(aside.className, /odb-peek-side/u);
  assert.ok(byTag(aside, 'dl').length === 1, '속성 표');
  for (const label of ['옆 창', '가운데', '전체 페이지', '닫기']) assert.ok(button(aside, label), label);
  const ta = byTag(aside, 'textarea')[0];
  ta.value = `새 본문 ${payload}`;
  await ta.fire('input');
  host.store.set(path, host.store.get(path).replace('"상태": "진행"', '"상태": "완료"')); // 그사이 다른 곳에서 머리말이 바뀜
  await new Promise((r) => setTimeout(r, 600));
  const saved = host.store.get(path);
  assert.equal(readFrontmatterKey(saved, '상태'), '완료', '최신 머리말을 지킨다');
  assert.ok(saved.endsWith(`새 본문 ${payload}`));
  await button(aside, '전체 페이지').fire('click');
  assert.deepEqual(host.log.at(-1), ['openFull', path]);
  noHtml(el);
  page.destroy();
});

test('typed cells: tags, checkbox, url, relation, formula — XSS stays text, unsafe URL is not a link', async () => {
  const config = normalizeConfig({ properties: [
    { name: '상태', type: 'status' }, { name: '태그', type: 'multi', options: [{ name: payload, color: 'red' }] },
    { name: '끝', type: 'checkbox' }, { name: '주소', type: 'url' }, { name: '사람', type: 'relation', folder: '사람' },
    { name: '식', type: 'formula', formula: 'concat("점수: ", prop("점수") * 2)' }, { name: '점수', type: 'number' },
  ] });
  const schema = schemaOf(config);
  const rows = [
    { path: '일/가.md', frontmatter: { 상태: '진행', 태그: [payload], 끝: true, 주소: 'javascript:alert(1)', 사람: [`[[${payload}]]`, '[[철수]]'], 점수: 2 } },
    { path: '일/나.md', frontmatter: { 상태: payload, 주소: 'https://example.com/x', 점수: 'x' } },
  ];
  const { host } = dom();
  let opened = null;
  const { computeRows } = await import('../../../web/js/db/props.js');
  renderView(host, parseDBSpec("view: table\ncolumns: ['@name', 상태, 태그, 끝, 주소, 사람, 식]"), rows, {
    schema, onEdit: async () => {}, openNote: (p) => { opened = p; },
    resolveLink: (t) => (t === '철수' ? '사람/철수.md' : null),
    candidates: () => [{ path: '사람/철수.md', name: '철수' }, { path: `사람/${payload}.md`, name: payload }],
    prepare: (all) => computeRows(all, { schema }),
  });
  assert.ok(host.textContent.includes(payload));
  noHtml(host);
  const tags = walk(host).filter((n) => /\bodb-tag\b/u.test(n.className));
  assert.ok(tags.some((t) => t.textContent === payload && /odb-c-red/u.test(t.className)));
  assert.ok(byTag(host, 'input').some((i) => i.type === 'checkbox' && i.checked === true));
  const links = byTag(host, 'a');
  assert.equal(links.length, 1, 'https 만 링크');
  assert.equal(links[0].href, 'https://example.com/x');
  assert.equal(links[0].rel, 'noopener noreferrer');
  const missing = byTag(host, 'button').find((b) => b.textContent === payload && /odb-missing/u.test(b.className));
  assert.ok(missing, '없는 노트 관계는 흐리게, 글자 그대로');
  await byTag(host, 'button').find((b) => b.textContent === '철수').fire('click');
  assert.equal(opened, '사람/철수.md');
  assert.ok(host.textContent.includes('점수: 4'));
  assert.ok(walk(host).some((n) => n.textContent === '#오류' && n.title && /숫자/u.test(n.title)), '수식 오류는 #오류 + 까닭');
});

test('relation picker writes a [[link]] list; select picker adds options', async () => {
  const schema = schemaOf(normalizeConfig({ properties: [{ name: '사람', type: 'relation', folder: '사람' }, { name: '분류', type: 'select', options: [{ name: '가', color: 'blue' }] }] }));
  const edits = [];
  const { host } = dom();
  const added = [];
  renderView(host, parseDBSpec("view: table\ncolumns: ['@name', 사람, 분류]"), [{ path: '가.md', frontmatter: {} }], {
    schema, onEdit: async (p, prop, next) => { edits.push([prop, next]); },
    candidates: () => [{ path: '사람/철수.md', name: '철수' }, { path: '사람/영희.md', name: '영희' }],
    addOption: (prop, name) => added.push([prop, name]),
  });
  await byTag(host, 'button').find((b) => b.textContent === '+ 연결').fire('click');
  await byTag(host, 'button').find((b) => b.getAttribute('aria-label') === '영희').fire('click');
  await byTag(host, 'button').find((b) => b.textContent === '적용').fire('click');
  assert.deepEqual(edits.at(-1), ['사람', ['[[영희]]']]);
  await byTag(host, 'button').find((b) => b.textContent === '비어 있음').fire('click');
  const input = byTag(host, 'input').find((i) => i.getAttribute('aria-label') === '옵션 찾기·새로 만들기');
  input.value = '새것'; await input.fire('input');
  await byTag(host, 'button').find((b) => b.textContent === "+ 새 옵션 '새것'").fire('click');
  assert.deepEqual(added, [['분류', '새것']]);
  assert.deepEqual(edits.at(-1), ['분류', '새것']);
});

test('toolbar: sort/group/new-with-template menus call back without YAML', async () => {
  const { document, host } = dom();
  const calls = [];
  const bar = renderToolbar(document, { spec: parseDBSpec("view: table\ncolumns: ['@name', 상태]"), props: ['상태'], schema: new Map(), onSpec: (s) => calls.push(['spec', s]), onSearch: (q) => calls.push(['q', q]), onNew: (t) => calls.push(['new', t]),
    templates: async () => [{ id: 't1', name: payload }], defaultTemplate: null, onDefault: (id) => calls.push(['default', id]) });
  host.append(bar);
  await button(bar, '정렬').fire('click');
  await button(bar, '+ 정렬 더하기').fire('click');
  assert.deepEqual(calls.at(-1)[1].sort, [{ prop: '@name', dir: 'asc' }]);
  await button(bar, '묶기').fire('click');
  const gs = byTag(bar, 'select').find((s) => s.getAttribute('aria-label') === '묶을 속성');
  gs.value = '상태'; await gs.fire('change');
  assert.equal(calls.at(-1)[1].group, '상태');
  await button(bar, '▾').fire('click');
  await tick();
  assert.ok(bar.textContent.includes(payload));
  noHtml(bar);
  await byTag(bar, 'button').find((b) => b.getAttribute('aria-label') === `${payload} 틀로 새로`).fire('click');
  assert.deepEqual(calls.at(-1), ['new', 't1']);
  await button(bar, '새로').fire('click');
  assert.deepEqual(calls.at(-1), ['new', null]);
});

test('helpers: folderRows, moveColumn, attachHeader, createFolderDb name checks', async () => {
  const notes = new Map([['a/x.md', {}], ['a/b/y.md', {}], ['a/_db.json', {}], ['z.md', {}]]);
  assert.deepEqual([...folderRows(notes, 'a').keys()], ['a/x.md']);
  assert.deepEqual([...folderRows(notes, '').keys()], ['z.md']);
  assert.deepEqual(moveColumn(['@name', 'a', 'b', 'c'], 'c', 'a'), ['@name', 'c', 'a', 'b']);
  assert.deepEqual(moveColumn(['@name', 'a', 'b', 'c'], 'a', 'c'), ['@name', 'b', 'c', 'a']);
  assert.deepEqual(moveColumn(['a'], 'x', 'a'), ['a']);
  const { document } = dom();
  const th = document.createElement('th'); th.textContent = payload;
  const moved = [];
  attachHeader(th, '상태', { onMenu: () => moved.push('menu'), onMove: (f, t) => moved.push([f, t]) });
  assert.equal(th.children[0].textContent, payload);
  await th.fire('drop', { dataTransfer: { getData: () => '점수', types: ['application/x-odb-col'] } });
  assert.deepEqual(moved, [['점수', '상태']]);
  const host = fakeHost({});
  for (const bad of ['', '..', 'a/b', 'a:b', '<x>', 'a#b', '[[x]]']) await assert.rejects(createFolderDb(host, '', bad), /쓸 수 없어요/u, bad);
  assert.equal(await createFolderDb(host, '프로젝트', '할 일'), '프로젝트/할 일');
  const cfg = parseConfig(host.store.get('프로젝트/할 일/_db.json'));
  assert.equal(cfg.title, '할 일');
  assert.deepEqual(cfg.views.map((v) => v.type), ['table', 'board']);
});
