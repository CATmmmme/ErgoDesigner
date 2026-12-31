// 계산기 팩의 계산 파일(R0768)의 순수 논리: 자동 저장 순서·빈 계산·충돌·복사·목록 글·되돌리기. 값은 모두 지어낸 것.
const test = require('node:test');
const assert = require('node:assert/strict');
const F = require('../web/calc/files.js');

/** 손으로 넘기는 시계. */
function clock() {
  let next = 1;
  const jobs = new Map();
  return {
    setTimeout: (fn, ms) => { jobs.set(next, { fn, ms }); return next++; },
    clearTimeout: (id) => jobs.delete(id),
    fire: async () => { const run = [...jobs.values()]; jobs.clear(); run.forEach((j) => j.fn()); await new Promise(setImmediate); },
    get size() { return jobs.size; },
    get delays() { return [...jobs.values()].map((j) => j.ms); },
  };
}
/** 손으로 풀어 주는 쓰기. */
function writer() {
  const calls = [];
  const write = (args) => new Promise((ok, bad) => calls.push({ args: structuredClone(args), ok, bad }));
  return { calls, write };
}
const tick = () => new Promise(setImmediate);
const BLANK = { a: '' };
const of = (a) => ({ a });
const LIST = [{ label: '넓이', text: '6' }];
const entry = (more = {}) => {
  const timers = clock(), w = writer();
  const e = F.createEntry({ write: w.write, tool: 'echo', format: 1, timers, ...more });
  if (e.data === null) e.seed(BLANK);
  return { timers, w, e };
};
const RECORD = { id: 'a', rev: 'r1', name: '가', data: of(1), list: LIST };
const opened = () => entry({ record: RECORD });
const edit = (e, a) => e.edit({ data: of(a), blank: a === '' });

test('바뀐 뒤 0.8초에 한 번 — 이어 고치면 미룬다. 봉투 칸을 모두 보낸다', async () => {
  const { e, w, timers } = entry();
  edit(e, 1);
  edit(e, 2);
  assert.equal(w.calls.length, 0);
  assert.deepEqual(timers.delays, [800]);
  await timers.fire();
  assert.equal(w.calls.length, 1);
  assert.deepEqual(w.calls[0].args, { id: null, tool: 'echo', format: 1, name: '새 계산', list: [], data: of(2), baseRev: null });
});

test('쓰는 중에 고치면 id·rev 를 받은 뒤 이어 쓴다 — 새 파일이 둘 생기지 않는다', async () => {
  const { e, w, timers } = entry();
  edit(e, 1);
  await timers.fire();
  edit(e, 2);
  await timers.fire();
  const done = e.flush();
  assert.equal(w.calls.length, 1);
  w.calls[0].ok({ id: 'a', rev: 'r1' });
  await tick();
  assert.equal(w.calls.length, 2);
  assert.deepEqual([w.calls[1].args.id, w.calls[1].args.baseRev], ['a', 'r1']);
  w.calls[1].ok({ id: 'a', rev: 'r2' });
  assert.equal(await done, true);
  assert.deepEqual([e.status, e.dirty], ['saved', false]);
});

test('이름을 정하는 사이 더 고치면 처음 것과 나중 것을 차례로 쓴다', async () => {
  let name;
  const { e, w } = entry({ freeName: () => new Promise((ok) => { name = ok; }) });
  edit(e, 1);
  const done = e.flush();
  edit(e, 2);
  name('새 계산 2');
  await tick();
  assert.deepEqual([w.calls[0].args.data, w.calls[0].args.name], [of(1), '새 계산 2']);
  w.calls[0].ok({ id: 'a', rev: 'r1' });
  await tick();
  assert.deepEqual(w.calls[1].args.data, of(2));
  w.calls[1].ok({ id: 'a', rev: 'r2' });
  assert.equal(await done, true);
});

test('닫을 때: 기다리지 않고 바로 쓴다', async () => {
  const { e, w, timers } = entry();
  edit(e, 1);
  const done = e.flush();
  await tick();
  assert.deepEqual([w.calls.length, timers.size], [1, 0]);
  w.calls[0].ok({ id: 'a', rev: 'r1' });
  assert.equal(await done, true);
});

test('화면이 손대지 않았다고 한 새 계산은 파일을 만들지 않는다 — 이름을 고치면 만든다', async () => {
  const { e, w } = entry();
  assert.equal(await e.flush(), true);
  edit(e, 1);
  edit(e, '');
  assert.equal(await e.flush(), true);
  assert.equal(w.calls.length, 0);
  e.edit({ name: '갠트리' });
  e.flush();
  await tick();
  assert.equal(w.calls[0].args.name, '갠트리');
});

test('목록 글: 파일과 같으면 안 쓴다. 고친 뒤 늦게 오면 한 번 더 쓰고, 옛 내용의 것은 버린다', async () => {
  const { e, w, timers } = opened();
  e.result(of(1), LIST);
  assert.equal(timers.size, 0);
  edit(e, 2);
  assert.equal(e.current, null);
  await timers.fire();
  assert.deepEqual(w.calls[0].args.list, [], '답을 못 받은 내용의 목록 글은 비운다');
  w.calls[0].ok({ id: 'a', rev: 'r2' });
  await tick();
  e.result(of(1), [{ label: '넓이', text: '옛' }]);
  assert.equal(timers.size, 0);
  e.result(of(2), [{ label: '넓이', text: '9', tone: 'ok' }]);
  await timers.fire();
  assert.deepEqual(w.calls[1].args.list, [{ label: '넓이', text: '9', tone: 'ok' }]);
});

test('목록 글은 4칸·200자까지, 모양이 틀린 칸과 모르는 색은 뺀다', () => {
  const cell = (text, more) => ({ label: 'x', text, ...more });
  assert.deepEqual(F.cleanList([cell('1', { tone: 'pink', html: '<b>' }), { label: 1, text: '' }, null, cell('2', { tone: 'warn' }), cell('3'), cell('4'), cell('5')]),
    [cell('1'), cell('2', { tone: 'warn' }), cell('3'), cell('4')]);
  assert.equal(F.cleanList([cell('가'.repeat(300))])[0].text.length, 200);
  assert.deepEqual(F.cleanList('x'), []);
});

test('충돌("changed:")이면 더 쓰지 않는다. 사본으로 저장은 새 파일', async () => {
  const { e, w, timers } = opened();
  edit(e, 2);
  await timers.fire();
  w.calls[0].bad('changed: 다른 곳에서 바뀌었습니다');
  await tick();
  assert.equal(e.status, 'conflict');
  edit(e, 3);
  assert.equal(timers.size, 0);
  assert.equal(await e.flush(), false);
  assert.equal(w.calls.length, 1);
  e.saveCopy();
  await tick();
  assert.deepEqual([w.calls[1].args.id, w.calls[1].args.baseRev, w.calls[1].args.name, w.calls[1].args.data], [null, null, '가 사본', of(3)]);
});

test('다른 오류는 남겨 두고 다음 flush 에 다시', async () => {
  const { e, w } = entry();
  edit(e, 1);
  const first = e.flush();
  await tick();
  w.calls[0].bad(new Error('디스크가 찼습니다'));
  assert.equal(await first, false);
  assert.deepEqual([e.status, e.error], ['error', '디스크가 찼습니다']);
  e.flush();
  await tick();
  assert.equal(w.calls.length, 2);
});

test('버리면 쓰는 중인 것이 끝난 뒤 풀리고 더 쓰지 않는다', async () => {
  const { e, w, timers } = entry();
  edit(e, 1);
  await timers.fire();
  edit(e, 2);
  let gone = false;
  const done = e.discard().then(() => { gone = true; });
  await tick();
  assert.equal(gone, false);
  w.calls[0].ok({ id: 'a', rev: 'r1' });
  await done;
  await timers.fire();
  assert.equal(w.calls.length, 1);
});

test('이름을 안 고친 새 계산은 저장할 때 겹치지 않는 이름, 고친 이름은 그대로', async () => {
  const freeName = async (base) => `${base} 2`;
  const a = entry({ freeName });
  edit(a.e, 1);
  a.e.flush();
  await tick();
  assert.equal(a.w.calls[0].args.name, '새 계산 2');
  const b = entry({ freeName });
  b.e.edit({ name: '내 계산' });
  b.e.flush();
  await tick();
  assert.equal(b.w.calls[0].args.name, '내 계산');
});

const NEXT = [{ label: '넓이', text: '새' }];
for (const why of ['쓸 수 없는 폴더입니다', 'changed: 계산 파일이 없습니다']) {
  test(`열고 목록 글만 고쳐 쓰다 실패(${why}) — 저장 실패·충돌이 아니고 떠나기를 막지 않는다`, async () => {
    const { e, w, timers } = opened();
    e.result(of(1), NEXT);
    await timers.fire();
    w.calls[0].bad(why);
    await tick();
    assert.deepEqual([e.status, e.error, e.dirty, timers.size], ['saved', '', false, 0]);
    assert.equal(await e.flush(), true);
    assert.equal(w.calls.length, 1, '되풀이해 쓰지 않는다');
  });
}

test('목록 글만 쓰다 실패한 뒤의 편집은 옛 rev 로 쓴다', async () => {
  const { e, w, timers } = opened();
  e.result(of(1), NEXT);
  await timers.fire();
  w.calls[0].bad('잠김');
  await tick();
  edit(e, 2);
  await timers.fire();
  assert.deepEqual([w.calls[1].args.baseRev, w.calls[1].args.data], ['r1', of(2)]);
  w.calls[1].bad('잠김');
  await tick();
  assert.deepEqual([e.status, e.dirty], ['error', true], '내용을 못 쓰면 저장 실패');
});

test('목록 글만 쓰는 중에 고치면 이어 쓰고, 그 실패는 저장 실패다', async () => {
  const { e, w, timers } = opened();
  e.result(of(1), NEXT);
  await timers.fire();
  edit(e, 2);
  w.calls[0].bad('잠김');
  await tick();
  assert.equal(w.calls.length, 2);
  w.calls[1].bad('잠김');
  await tick();
  assert.equal(e.status, 'error');
});

test('없어진 파일은 지금 이름 그대로 새로 저장할 수 있다', async () => {
  const { e, w, timers } = opened();
  edit(e, 2);
  await timers.fire();
  w.calls[0].bad('changed: 계산 파일이 없습니다');
  await tick();
  assert.deepEqual([e.status, e.missing], ['conflict', true]);
  e.saveCopy('');
  await tick();
  assert.deepEqual([w.calls[1].args.id, w.calls[1].args.baseRev, w.calls[1].args.name], [null, null, '가']);
});

test('regression: 옛 자료 판의 파일은 내용을 고칠 때만 화면의 판이 된다', async () => {
  const { w, e } = entry({ record: { ...RECORD, format: 1 }, format: 2 });
  e.edit({ name: '이름만', format: 2 });
  const first = e.flush();
  assert.equal(w.calls[0].args.format, 1, '옛 모양에 새 번호를 붙이지 않는다');
  w.calls[0].ok({ id: 'a', rev: 'r2' });
  await first;
  e.edit({ data: { b: 1 }, format: 2 });
  const second = e.flush();
  assert.equal(w.calls[1].args.format, 2);
  w.calls[1].ok({ id: 'a', rev: 'r3' });
  await second;
  e.edit({ data: of(1), format: 1 }); // 되돌리기는 그때의 판과 함께
  e.flush();
  assert.equal(w.calls[2].args.format, 1);
});

test('칸 순서만 다른 내용은 같은 내용이다', async () => {
  assert.ok(F.same({ a: 1, b: { c: 1, d: [1, { e: 1, f: 2 }] } }, { b: { d: [1, { f: 2, e: 1 }], c: 1 }, a: 1 }));
  assert.ok(!F.same([1, 2], [2, 1]));
  const { e } = entry({ record: { ...RECORD, data: { a: 1, b: 2 } } });
  e.edit({ data: { b: 2, a: 1 } });
  assert.equal(e.dirty, false);
});

test('되돌리기: 같은 묶음은 한 단계, 단계를 닫으면 나뉜다, 제자리로 오면 단계가 없다', () => {
  const h = F.createHistory(of(0));
  h.record(of(1), 'drag');
  h.record(of(2), 'drag');
  h.end();
  h.record(of(3), 'drag');
  h.record(of(4));
  h.record(of(4));
  assert.deepEqual([h.step(true), h.step(true), h.step(true), h.step(true)], [of(3), of(2), of(0), undefined]);
  assert.deepEqual([h.step(false), h.step(false)], [of(2), of(3)]);
  h.record(of(9));
  assert.equal(h.step(false), undefined, '새로 고치면 앞으로 갈 것이 없다');
  const back = F.createHistory(of(0));
  back.record(of(1), 'type');
  back.record(of(0), 'type');
  assert.equal(back.step(true), undefined);
});
