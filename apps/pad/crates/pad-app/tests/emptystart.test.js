// R0746 가6: 열린 판이 없을 때의 안내 카드(emptystart.js) — 단추 셋, 최근 판 목록(껍데기 ergo_pad_recent, 판 5단계부터 .odboard 만), 항목 누르면 ergo_open.
const test = require('node:test');
const assert = require('node:assert/strict');
const E = require('../web/emptystart.js');

class El {
  constructor(tag) { this.tag = tag; this.children = []; this.className = ''; this.textContent = ''; this.attrs = {}; this.hidden = false; this.title = ''; }
  setAttribute(k, v) { this.attrs[k] = v; }
  append(...c) { this.children.push(...c); }
  replaceChildren(...c) { this.children = c; }
  find(pred, out = []) { if (pred(this)) out.push(this); for (const c of this.children) c.find(pred, out); return out; }
}
const makeDoc = () => ({ createElement: (t) => new El(t), body: { attrs: {}, toggleAttribute(k, on) { this.attrs[k] = on; } } });
const flush = () => new Promise((r) => setImmediate(r));
const DOCS = [
  { name: 'a.odboard', rel: 'a.odboard', uri: 'ergo://pad/a.odboard', modified: Date.now(), kind: 'odboard' },
  { name: '볼트.odboard', rel: '축/볼트.odboard', uri: 'ergo://pad/%EC%B6%95/%EB%B3%BC%ED%8A%B8.odboard', modified: Date.UTC(2026, 10, 2, 12), kind: 'odboard' },
];
function setup({ recent = async () => ({ folder_set: true, docs: DOCS, total: 2 }) } = {}) {
  const document = makeDoc();
  const calls = [];
  const said = [];
  const log = [];
  const ctx = {
    document,
    invoke: async (cmd, args) => { calls.push([cmd, args]); if (cmd === 'ergo_pad_recent') return recent(); return null; },
    newBoard: () => log.push('new'), open: () => log.push('open'), book: () => log.push('book'),
    say: (t, l) => said.push([t, l]),
  };
  const host = new El('div');
  const es = E.create(ctx, host);
  const buttons = () => es.card.find((e) => e.tag === 'button');
  return { es, host, calls, said, log, document, buttons };
}

test('단추 셋: [새 판] [열기…] [설계북 열기] 가 각자 맞는 일을 부른다', () => {
  const t = setup();
  const labels = t.buttons().filter((b) => b.className.startsWith('es-btn')).map((b) => b.textContent);
  assert.deepEqual(labels, ['새 판', '열기…', '설계북 열기']);
  for (const b of t.buttons().filter((b) => b.className.startsWith('es-btn'))) b.onclick();
  assert.deepEqual(t.log, ['new', 'open', 'book']);
});
test('빈 화면일 때만 보이고 body 표지가 따라 바뀐다', async () => {
  const t = setup();
  assert.equal(t.host.hidden, true);
  await t.es.sync(true);
  assert.equal(t.host.hidden, false);
  assert.equal(t.document.body.attrs['data-empty'], true);
  await t.es.sync(false);
  assert.equal(t.host.hidden, true);
  assert.equal(t.document.body.attrs['data-empty'], false);
});
test('탭 안: 켜질 때마다 최근 목록을 새로 읽고, 항목을 누르면 ergo_open 으로 연다', async () => {
  const t = setup();
  await t.es.sync(true);
  assert.deepEqual(t.calls[0], ['ergo_pad_recent', { limit: 30 }], '껍데기 상한(30)까지 받아 판만 거른다');
  const items = t.es.list.find((e) => e.className === 'es-doc');
  assert.equal(items.length, 2);
  assert.equal(items[1].title, '축/볼트.odboard');
  assert.match(items[1].children[1].textContent, /^축 · 2026-11-02$/);
  assert.equal(t.es.note.textContent, '');
  items[1].onclick();
  await flush();
  assert.deepEqual(t.calls.at(-1), ['ergo_open', { uri: DOCS[1].uri }]);
  await t.es.sync(false);
  await t.es.sync(true);
  assert.equal(t.calls.filter((c) => c[0] === 'ergo_pad_recent').length, 2);
});
test('패드 폴더가 없거나 비었거나 읽기 실패면 목록 대신 이유를 보인다', async () => {
  let t = setup({ recent: async () => ({ folder_set: false, docs: [], total: 0 }) });
  await t.es.sync(true);
  assert.equal(t.es.note.textContent, E.FOLDER_UNSET_MSG);
  t = setup({ recent: async () => ({ folder_set: true, docs: [], total: 0 }) });
  await t.es.sync(true);
  assert.equal(t.es.note.textContent, E.NONE_MSG);
  t = setup({ recent: async () => { throw '패드 폴더가 없어요'; } });
  await t.es.sync(true);
  assert.equal(t.es.note.textContent, '패드 폴더가 없어요');
  t = setup({ recent: async () => ({ folder_set: true, docs: DOCS.slice(0, 1), total: 12 }) });
  await t.es.sync(true);
  assert.match(t.es.note.textContent, /최근 1개만 보여요 — 나머지는 \[열기…\] 로/);
});
test('항목을 못 열면 알림으로 이유를 말한다', async () => {
  const said = [];
  const es = E.create({ document: makeDoc(), invoke: async (c) => { if (c === 'ergo_open') throw new Error('없어요'); return { folder_set: true, docs: DOCS, total: 2 }; }, newBoard() {}, open() {}, book() {}, say: (x, l) => said.push([x, l]) }, new El('div'));
  await es.sync(true);
  es.list.find((e) => e.className === 'es-doc')[0].onclick();
  await flush();
  assert.deepEqual(said, [['열지 못했어요: 없어요', true]]);
});
test('늦게 온 옛 답은 버린다(그 사이 문서가 열려 카드가 숨었을 때)', async () => {
  let release;
  const t = setup({ recent: () => new Promise((r) => { release = r; }) });
  const p = t.es.sync(true);
  await t.es.sync(false);
  release({ folder_set: true, docs: DOCS, total: 2 });
  await p;
  assert.equal(t.es.list.find((e) => e.className === 'es-doc').length, 0);
});
test('날짜 글: 오늘은 "오늘", 아니면 YYYY-MM-DD', () => {
  const now = new Date(2026, 11, 10, 9);
  assert.equal(E.dateText(new Date(2026, 11, 10, 1).getTime(), now), '오늘');
  assert.equal(E.dateText(new Date(2026, 10, 2, 1).getTime(), now), '2026-11-02');
  assert.equal(E.dateText(NaN, now), '');
});

test('껍데기가 없으면(invoke 없음) 최근 목록 칸 없이 단추 셋만 보이고 영문 오류가 새지 않는다(결함 찾기 1회차 6번)', async () => {
  const document = makeDoc();
  const host = new El('div');
  const es = E.create({ document, invoke: null, newBoard() {}, open() {}, book() {}, say() {} }, host);
  await es.sync(true);
  assert.equal(host.hidden, false);
  assert.equal(es.note.textContent, '');
  assert.equal(es.list.children.length, 0);
  assert.equal(es.card.find((e) => e.className === 'es-sub')[0].hidden, true, '최근 판 소제목은 숨김');
  assert.equal(es.card.find((e) => e.className.startsWith('es-btn')).length, 3);
});

test('옛 .odpad·.mdproj 는 목록에서 빠진다(열 길이 없다) — 판만 보이고 안내는 판 기준', async () => {
  const mixed = [
    { name: 'old.odpad', rel: 'old.odpad', uri: 'ergo://pad/old.odpad', modified: Date.now(), kind: 'odpad' },
    { name: 'flow.mdproj', rel: 'flow.mdproj', uri: 'ergo://pad/flow.mdproj', modified: Date.now(), kind: 'mdproj' },
    { name: '보드.odboard', rel: '보드.odboard', uri: 'ergo://pad/보드.odboard', modified: Date.now(), kind: 'odboard' },
  ];
  const t = setup({ recent: async () => ({ folder_set: true, docs: mixed, total: 3 }) });
  await t.es.sync(true);
  const items = t.es.list.find((e) => e.className === 'es-doc');
  assert.equal(items.length, 1);
  assert.equal(items[0].title, '보드.odboard');
  assert.equal(t.es.note.textContent, '');
  const none = setup({ recent: async () => ({ folder_set: true, docs: mixed.slice(0, 2), total: 2 }) });
  await none.es.sync(true);
  assert.equal(none.es.list.find((e) => e.className === 'es-doc').length, 0);
  assert.equal(none.es.note.textContent, E.NONE_MSG);
});

test('옛 .odpad 가 최근순 앞을 채워도 판 8개를 보인다(8개만 받아 거르면 줄어 보인다)', async () => {
  const mk = (n, ext, i) => ({ name: `${n}${i}.${ext}`, rel: `${n}${i}.${ext}`, uri: `ergo://pad/${n}${i}.${ext}`, modified: Date.now() - i, kind: ext });
  const docs = [...Array.from({ length: 12 }, (_, i) => mk('옛', 'odpad', i)), ...Array.from({ length: 14 }, (_, i) => mk('판', 'odboard', i))];
  const t = setup({ recent: async () => ({ folder_set: true, docs, total: 26 }) });
  await t.es.sync(true);
  const items = t.es.list.find((e) => e.className === 'es-doc');
  assert.equal(items.length, 8);
  assert.ok(items.every((b) => /\.odboard$/.test(b.title)));
  assert.match(t.es.note.textContent, /최근 8개만 보여요/);
});

test('폰이면 [새 판] 을 숨기고 열기·설계북은 그대로 둔다(폰은 판을 보기만 한다)', async () => {
  const t = setup();
  await t.es.sync(true);
  assert.notEqual(t.es.card.find((e) => e.id === 'es-new')[0].hidden, true, '데스크톱은 보인다');
  const es2 = E.create({ document: makeDoc(), invoke: async () => null, newBoard() {}, open() {}, book() {}, say() {}, phone: () => true }, new El('div'));
  await es2.sync(true);
  assert.equal(es2.card.find((e) => e.id === 'es-new')[0].hidden, true);
  assert.equal(es2.card.attrs['data-phone'], 'true', '폰이면 누를 곳 44px 이상 규칙(emptystart.css)이 붙는다');
  assert.equal(t.es.card.attrs['data-phone'], 'false');
});
