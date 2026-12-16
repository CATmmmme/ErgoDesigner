// P2-X5: 동봉 ProseMirror로 링크 왕복·선택·undo와 목적지 경계를 검사한다.
const test = require('node:test');
const assert = require('node:assert/strict');
const { pathToFileURL } = require('node:url');
const path = require('node:path');
let m, TextSelection, history;
test.before(async () => {
  const load = (p) => import(pathToFileURL(path.join(__dirname, '../web', p)).href);
  m = await load('textmodel.js');
  ({ TextSelection } = await load('vendor/prosemirror/prosemirror-state/index.js'));
  history = await load('vendor/prosemirror/prosemirror-history/index.js');
});
const body = (href, extra = {}) => ({ type: 'doc', content: [{ type: 'paragraph', content: [
  { type: 'text', text: '설계 검토', marks: [{ type: 'link', attrs: { href, ...extra } }, { type: 'strong' }] },
] }] });
test('내부 링크는 href·title과 굵게를 잃지 않고 정규화·왕복한다', () => {
  const b = body('#r2', { title: '검토 위치' });
  const c = m.canon(b);
  assert.ok(c);
  assert.equal(m.canon(JSON.parse(c)), c);
  assert.deepEqual(JSON.parse(c).content[0].content[0].marks.find(x => x.type === 'link').attrs,
    { href: '#r2', title: '검토 위치' });
});
test('외부·실행 URL, 잘못된 내부 주소와 모르는 마크 속성은 계속 원문 보존한다', () => {
  for (const href of ['https://example.com', 'javascript:alert(1)', '#', '#r?heading=-1', '#%zz'])
    assert.equal(m.canon(body(href)), null, href);
  assert.equal(m.canon(body('#r2', { mystery: true })), null);
});
test('영역·제목 주소는 한글·특수 ID를 왕복하고 잘못된 경로를 거부한다', () => {
  const target = { region: '검토 /?#%"', path: [0, 1] };
  assert.deepEqual(m.parseLink(m.linkHref(target.region, target.path)), target);
  assert.deepEqual(m.parseLink('#r2'), { region: 'r2', path: null });
  for (const href of ['#r?heading=', '#r?heading=01', '#r?heading=1.2x', '#r?x=1', 'file:///x'])
    assert.equal(m.parseLink(href), null, href);
});
test('선택 글에 링크 달기·고치기·지우기 각각 한 undo이며 굵게는 남는다', () => {
  const original = { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: '설계 검토', marks: [{ type: 'strong' }] }] }] };
  const t = new m.TextDoc(m.canon(original));
  t.apply(t.state.tr.setSelection(TextSelection.create(t.state.doc, 1, 6)));
  t.apply(m.setLink(t.state, '#r2'));
  assert.equal(history.undoDepth(t.state), 1);
  assert.equal(m.linkAt(t.state), '#r2');
  t.apply(m.setLink(t.state, '#r3'));
  assert.equal(history.undoDepth(t.state), 2);
  t.apply(m.setLink(t.state, null));
  assert.equal(m.linkAt(t.state), null);
  assert.equal(history.undoDepth(t.state), 3);
  history.undo(t.state, tr => t.apply(tr));
  assert.equal(m.linkAt(t.state), '#r3');
  history.redo(t.state, tr => t.apply(tr));
  assert.deepEqual(JSON.parse(t.value), original);
});
test('링크 안 커서로 전체 링크 고치기·지우기, 빈 선택에 새 링크는 넣지 않는다', () => {
  const t = new m.TextDoc(m.canon(body('#r2')));
  t.apply(t.state.tr.setSelection(TextSelection.create(t.state.doc, 3)));
  t.apply(m.setLink(t.state, '#r3'));
  assert.equal(JSON.parse(t.value).content[0].content.length, 1);
  assert.equal(m.setLink(t.state, '#r3'), null);
  t.apply(m.setLink(t.state, null));
  assert.equal(m.setLink(t.state, '#r4'), null);
  assert.equal(m.setLink(t.state, 'javascript:alert(1)'), null);
});
test('링크 목적지 목록은 영역과 중첩 제목을 분리하고 원본을 바꾸지 않는다', () => {
  const regions = [{ id: 'r2', name: '검토', kind: 'text', body: { type: 'doc', content: [
    { type: 'heading', attrs: { level: 2 }, content: [{ type: 'text', text: '하중' }] },
  ] } }, { id: 'm1', kind: 'math' }];
  const before = JSON.stringify(regions);
  const list = m.linkTargets(regions);
  assert.deepEqual(list.map(x => x.href), ['#r2', '#r2?heading=0', '#m1']);
  assert.match(list[1].label, /하중/);
  assert.equal(JSON.stringify(regions), before);
});
test('혼합 선택의 링크 지우기는 링크만 지우고 링크 밖 커서는 옆 링크를 고치지 않는다', () => {
  const b = body('#r2');
  b.content[0].content.push({ type: 'text', text: ' 일반 글' });
  const t = new m.TextDoc(m.canon(b));
  t.apply(t.state.tr.setSelection(TextSelection.create(t.state.doc, 9)));
  assert.equal(m.linkAt(t.state), null, '링크 뒤 일반 글 안 커서');
  t.apply(t.state.tr.setSelection(TextSelection.create(t.state.doc, 1, 10)));
  const tr = m.setLink(t.state, null);
  assert.ok(tr, '혼합 선택에서도 링크는 지운다');
  t.apply(tr);
  assert.ok(!JSON.stringify(JSON.parse(t.value)).includes('"link"'));
});
test('인쇄도 같은 스키마를 쓰므로 검증 밖 URL을 DOM에 href로 내보내지 않는다', () => {
  const link = m.schema.marks.link;
  const spec = link.spec.toDOM(link.create({ href: 'javascript:alert(1)' }));
  assert.equal(spec[0], 'span');
  assert.equal(spec[1].href, undefined);
});
test('앱 사이 링크(R0726): ergo:// 주소는 링크 마크로 왕복하고, 이상한 주소는 계속 원문 보존한다', () => {
  const href = 'ergo://note/%EC%B6%95/a.md#h1';
  const b = body(href, { title: '노트 2026-12-04' });
  const c = m.canon(b);
  assert.ok(c);
  assert.equal(m.canon(JSON.parse(c)), c);
  for (const bad of ['ergo://', 'ergo://note/', 'ergo://viewer/x', 'ergo://note/a b', 'ergo:/note/a', 'ergo://note/a\u0001', 'ergo://hub/' + 'x'.repeat(2050)])
    assert.equal(m.canon(body(bad)), null, bad.slice(0, 30));
  assert.ok(m.isErgoLink('ERGO://PAD/a.odpad#r1'));
  assert.ok(!m.isErgoLink('#r2') && !m.isErgoLink(null));
});
test('앱 사이 링크: 선택 글에 달고 지울 수 있고 문서 안 링크는 그대로다', () => {
  const original = { type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: '설계 검토' }] }] };
  const t = new m.TextDoc(m.canon(original));
  t.apply(t.state.tr.setSelection(TextSelection.create(t.state.doc, 1, 6)));
  t.apply(m.setLink(t.state, 'ergo://hub/task/a-1'));
  assert.equal(m.linkAt(t.state), 'ergo://hub/task/a-1');
  assert.equal(m.setLink(t.state, 'ergo://hub/task/a-1'), null, '같은 값은 변경 없음');
  assert.equal(m.setLink(t.state, 'https://example.com'), null);
  t.apply(m.setLink(t.state, '#r2'));
  assert.equal(m.linkAt(t.state), '#r2');
});
test('앱 사이 링크: 복사한 [이름](링크 "제목") 한 줄만 붙여넣기로 읽는다', () => {
  assert.deepEqual(m.parseErgoPaste('[d = 42.3 mm](ergo://pad/a/b.odpad#r12 "패드 2026-12-04")'), { label: 'd = 42.3 mm', href: 'ergo://pad/a/b.odpad#r12', title: '패드 2026-12-04' });
  assert.deepEqual(m.parseErgoPaste(' [a \\] b](ergo://note/a.md)\n'), { label: 'a ] b', href: 'ergo://note/a.md', title: null });
  for (const bad of ['[x](https://example.com)', '[x](ergo://viewer/a)', 'x [x](ergo://note/a.md)', '[](ergo://note/a.md)', 'ergo://note/a.md', null, 42])
    assert.equal(m.parseErgoPaste(bad), null, String(bad));
  const t = new m.TextDoc(m.canon({ type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text: '앞' }] }] }));
  t.apply(t.state.tr.setSelection(TextSelection.atEnd(t.state.doc)));
  t.apply(m.pasteErgoLink(t.state, '[노트 a](ergo://note/a.md "노트")'));
  const out = JSON.parse(t.value ?? m.canon(t.state.doc.toJSON()));
  const link = out.content[0].content.find(n => n.marks?.some(k => k.type === 'link'));
  assert.equal(link.text, '노트 a');
  assert.deepEqual(link.marks.find(k => k.type === 'link').attrs, { href: 'ergo://note/a.md', title: '노트' });
  assert.equal(m.pasteErgoLink(t.state, '그냥 글'), null);
});
