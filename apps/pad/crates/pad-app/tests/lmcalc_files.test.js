// LM 계산 파일(R0762)의 순수 논리: 자동 저장 순서·빈 계산·충돌·복사, 입력 왕복, 비교 줄.
const test = require('node:test');
const assert = require('node:assert/strict');
const F = require('../web/lmcalc/files.js');
const G = require('../web/lmcalc/logic.js');
const fromInput = require('../web/lmcalc/from_input.js');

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
const BLANK = G.toInput(G.newState());
const inputOf = (stroke) => ({ ...BLANK, motion: { stroke_mm: stroke } });
const entry = (more = {}) => {
  const timers = clock(), w = writer();
  return { timers, w, e: F.createEntry({ write: w.write, blankInput: BLANK, input: BLANK, timers, ...more }) };
};

test('바뀐 뒤 0.8초에 한 번 — 이어 고치면 미룬다', async () => {
  const { e, w, timers } = entry();
  e.edit({ input: inputOf(1) });
  e.edit({ input: inputOf(2) });
  assert.equal(w.calls.length, 0);
  assert.deepEqual(timers.delays, [800]);
  await timers.fire();
  assert.equal(w.calls.length, 1);
  assert.deepEqual(w.calls[0].args, { id: null, name: '새 계산', data: { version: 1, input: inputOf(2), summary: { model: '', verdict: '', order: '', complete: false } }, baseRev: null });
});

test('쓰는 중에 고치면 id·rev 를 받은 뒤 이어 쓴다 — 새 파일이 둘 생기지 않는다', async () => {
  const { e, w, timers } = entry();
  e.edit({ input: inputOf(1) });
  await timers.fire();
  e.edit({ input: inputOf(2) });
  await timers.fire();
  const done = e.flush();
  assert.equal(w.calls.length, 1);
  w.calls[0].ok({ id: 'a', rev: 'r1' });
  await tick();
  assert.equal(w.calls.length, 2);
  assert.equal(w.calls[1].args.id, 'a');
  assert.equal(w.calls[1].args.baseRev, 'r1');
  w.calls[1].ok({ id: 'a', rev: 'r2' });
  assert.equal(await done, true);
  assert.equal(e.status, 'saved');
  assert.equal(e.dirty, false);
});

test('닫을 때: 기다리지 않고 바로 쓴다', async () => {
  const { e, w, timers } = entry();
  e.edit({ input: inputOf(1) });
  const done = e.flush();
  await tick();
  assert.equal(w.calls.length, 1);
  assert.equal(timers.size, 0);
  w.calls[0].ok({ id: 'a', rev: 'r1' });
  assert.equal(await done, true);
});

test('손대지 않은(또는 다시 비운) 새 계산은 파일을 만들지 않는다 — 이름을 고치면 만든다', async () => {
  const { e, w } = entry();
  assert.equal(await e.flush(), true);
  e.edit({ input: inputOf(1) });
  e.edit({ input: BLANK });
  assert.equal(await e.flush(), true);
  assert.equal(w.calls.length, 0);
  e.edit({ name: '갠트리' });
  e.flush();
  await tick();
  assert.equal(w.calls[0].args.name, '갠트리');
});

test('열고 온 답이 파일의 요약과 같으면 안 쓴다. 고친 계산은 요약이 늦게 오면 한 번 더 쓴다', async () => {
  const record = { id: 'a', rev: 'r1', name: '가', data: { version: 1, input: inputOf(1), summary: { model: 'X', verdict: '', order: '' } } };
  const { e, w, timers } = entry({ record, input: inputOf(1) });
  e.result(inputOf(1), { model: 'X', verdict: '', order: '' });
  assert.equal(timers.size, 0);
  e.edit({ input: inputOf(2) });
  assert.equal(e.summaryStale, true);
  await timers.fire();
  w.calls[0].ok({ id: 'a', rev: 'r2' });
  await tick();
  e.result(inputOf(1), { model: '옛', verdict: '', order: '' });
  assert.equal(timers.size, 0);
  e.result(inputOf(2), { model: 'Z', verdict: '', order: '' });
  assert.equal(e.summaryStale, false);
  await timers.fire();
  assert.equal(w.calls[1].args.data.summary.model, 'Z');
});

test('충돌("changed:")이면 더 쓰지 않는다. 사본으로 저장은 새 파일', async () => {
  const record = { id: 'a', rev: 'r1', name: '가', data: { version: 1, input: inputOf(1) } };
  const { e, w, timers } = entry({ record, input: inputOf(1) });
  e.edit({ input: inputOf(2) });
  await timers.fire();
  w.calls[0].bad('changed: 다른 곳에서 바뀌었습니다');
  await tick();
  assert.equal(e.status, 'conflict');
  e.edit({ input: inputOf(3) });
  assert.equal(timers.size, 0);
  assert.equal(await e.flush(), false);
  assert.equal(w.calls.length, 1);
  e.saveCopy();
  await tick();
  assert.deepEqual([w.calls[1].args.id, w.calls[1].args.baseRev, w.calls[1].args.name, w.calls[1].args.data.input], [null, null, '가 사본', inputOf(3)]);
});

test('다른 오류는 남겨 두고 다음 flush 에 다시', async () => {
  const { e, w } = entry();
  e.edit({ input: inputOf(1) });
  const first = e.flush();
  await tick();
  w.calls[0].bad(new Error('디스크가 찼습니다'));
  assert.equal(await first, false);
  assert.equal(e.status, 'error');
  assert.equal(e.error, '디스크가 찼습니다');
  e.flush();
  await tick();
  assert.equal(w.calls.length, 2);
});

test('버리면 쓰는 중인 것이 끝난 뒤 풀리고 더 쓰지 않는다', async () => {
  const { e, w, timers } = entry();
  e.edit({ input: inputOf(1) });
  await timers.fire();
  e.edit({ input: inputOf(2) });
  let gone = false;
  const done = e.discard().then(() => { gone = true; });
  await tick();
  assert.equal(gone, false);
  w.calls[0].ok({ id: 'a', rev: 'r1' });
  await done;
  await timers.fire();
  assert.equal(w.calls.length, 1);
});

test('저장한 입력 → 화면 상태 → 입력이 같다', () => {
  const s = G.newState();
  Object.assign(s, {
    layout: { rail_span_mm: '300', block_span_mm: '200' }, posture: { kind: 'slant_lateral', angle_deg: '-30' },
    motion: { stroke_mm: '600', speed_m_s: '1.5', accel_time_s: '0.2', decel_time_s: '0.3' }, usage: { per: 'day', count: '1,200' },
    masses: [{ ...G.newMass(), name: '테이블', mass_kg: '25', x_mm: '10' }, { ...G.newMass(), mode: 'size', size: ['200', '150', '80'], material: '알루미늄', carried: 'go' },
      { ...G.newMass(), mode: 'size', size: ['1', '2', '3'], material: '직접', density: '7850' }, G.newMass()],
    forces: [{ ...G.newForce(), fz_N: '-100', phase: 'accel' }], drive: { y_mm: '0', z_mm: '20' }, space: { max_height_mm: '40', max_block_width_mm: '', max_rail_width_mm: '' },
    series_priority: ['SHS', 'HSR'], machine: '반송장치', criteria: { fS_min: '3', fS_reason: '시험', life_h: '20000' }, fW: '1.5', vibration_or_impact: true,
    rail: { end_margin_mm: '20', length_mm: '1000', tapped: true }, selected: { model: 'SHS 25C', series: 'SHS', preload: 'C1', preload_reason: '까닭', accuracy: 'H', accuracy_reason: '' },
  });
  const input = G.toInput(s);
  assert.deepEqual(G.toInput(fromInput(input)), input);
  assert.deepEqual(G.toInput(fromInput(BLANK)), BLANK);
});

test('비교: 다른 입력만', () => {
  const a = { layout: { rail_span_mm: 300 }, masses: [{ name: '가', mass_kg: 1, carried: 'go' }], series_priority: ['SHS'], machine: '' };
  const b = { layout: { rail_span_mm: 300 }, masses: [{ name: '가', mass_kg: 2, carried: 'back' }, { mass_kg: 5 }], series_priority: ['SHS'], fW: 1.5 };
  assert.deepEqual(F.diffInputs(a, b, { go: '갈 때만', back: '올 때만' }), [
    { label: '질량 1 · 무게 (kg)', a: '1', b: '2' },
    { label: '질량 1 · 실리는 때', a: '갈 때만', b: '올 때만' },
    { label: '기계 종류', a: '', b: '–' },
    { label: '질량 2 · 무게 (kg)', a: '–', b: '5' },
    { label: '하중계수 fW', a: '–', b: '1.5' },
  ]);
});

test('비교: 결과 줄 — 예압 출처, 미완성, 가장 큰 블록 하중', () => {
  const out = {
    focus: { model: 'M1', verdict: { fS: 12.345, life_h: 200000, life_over_100k: true } }, preload: { chosen: 'C1', chosen_source: 'user' }, accuracy: { chosen: null },
    rail: { length_mm: 1000 }, order: { text: 'X', complete: false }, report: { load_table: [{ block: '①', phase_label: '등속', radial_N: 1, reverse_radial_N: 9, transverse_N: 2 }] }, errors: [],
  };
  assert.deepEqual(F.resultRows(out, { errors: [{ message: '칸 오류' }] }).map((r) => [r.label, r.a, r.b]), [
    ['형번', 'M1', '–'], ['판정', '판정 안 함', '–'], ['까닭', '–', '–'], ['수명 기준', '–', '–'], ['정적안전계수', '12.35', '–'], ['수명', '10만 h 넘음', '–'], ['예압', 'C1 확정', '–'], ['정도', '–', '–'], ['레일 길이', '1,000 mm', '–'],
    ['주문 형번', 'X (미완성)', '–'], ['가장 큰 블록 하중', '9 N (① 등속 역레이디얼)', '–'], ['입력 오류', '–', '칸 오류'],
  ]);
});

test('미완성 칸(draft): 일부만 적은 크기·값 없는 크기+재질·하한 없는 사유가 파일을 거쳐 되살아난다', () => {
  const state = G.newState();
  state.masses = [
    { ...G.newMass(), name: '일부', mode: 'size', size: ['100', '', '40'], material: '직접', density: '2700' },
    { ...G.newMass(), mode: 'size' },
    { ...G.newMass(), mode: 'size', size: ['10', '20', '30'], material: '직접' },
    { ...G.newMass(), mass_kg: '5' },
  ];
  state.criteria.fS_reason = '까닭';
  const draft = G.toDraft(state);
  assert.deepEqual(draft.masses.map((m) => m.index), [0, 1, 2]);
  const back = fromInput(JSON.parse(JSON.stringify(G.toInput(state))), JSON.parse(JSON.stringify(draft)));
  assert.deepEqual(back.masses, state.masses);
  assert.equal(back.criteria.fS_reason, '까닭');
  assert.equal(G.toDraft(G.newState()), undefined);
  assert.equal(fromInput(G.toInput(state)).masses[1].mode, 'mass', 'draft 가 없으면 방식은 안 남는다');
});

test('draft 만 바뀌어도 저장하고 data.draft 에 싣는다. 다 채우면 뺀다', async () => {
  const w = writer();
  const timers = clock();
  const e = F.createEntry({ write: w.write, blankInput: {}, input: { masses: [{}] }, timers });
  e.edit({ draft: { masses: [{ index: 0 }] } });
  await timers.fire();
  assert.deepEqual(w.calls[0].args.data.draft, { masses: [{ index: 0 }] });
  w.calls[0].ok({ id: 'lm-1', rev: 'a' });
  await tick();
  e.edit({ input: { masses: [{ size_mm: [1, 2, 3] }] }, draft: undefined });
  await timers.fire();
  assert.equal('draft' in w.calls[1].args.data, false);
  w.calls[1].ok({ id: 'lm-1', rev: 'b' });
});

test('이름을 안 고친 새 계산은 저장할 때 겹치지 않는 이름, 고친 이름은 그대로', async () => {
  const w = writer();
  const freeName = async (base) => `${base} 2`;
  const a = F.createEntry({ write: w.write, blankInput: {}, input: {}, freeName, timers: clock() });
  a.edit({ input: { fW: 1 } });
  const first = a.flush();
  await tick();
  assert.equal(w.calls[0].args.name, '새 계산 2');
  w.calls[0].ok({ id: 'lm-1', rev: 'a' });
  await first;
  const b = F.createEntry({ write: w.write, blankInput: {}, input: {}, freeName, timers: clock() });
  b.edit({ name: '내 계산' });
  const second = b.flush();
  await tick();
  assert.equal(w.calls[1].args.name, '내 계산');
  w.calls[1].ok({ id: 'lm-2', rev: 'a' });
  await second;
});

const opened = () => {
  const record = { id: 'a', rev: 'r1', name: '가', data: { version: 1, input: inputOf(1), summary: { model: '옛', verdict: '', order: '' } } };
  return entry({ record, input: inputOf(1) });
};
const NEXT = { model: '새', verdict: '', order: '' };

for (const why of ['쓸 수 없는 폴더입니다', 'changed: 계산 파일이 없습니다']) {
  test(`열고 요약만 고쳐 쓰다 실패(${why}) — 저장 실패·충돌이 아니고 떠나기를 막지 않는다`, async () => {
    const { e, w, timers } = opened();
    e.result(inputOf(1), NEXT);
    await timers.fire();
    w.calls[0].bad(why);
    await tick();
    assert.deepEqual([e.status, e.error, e.dirty, timers.size], ['saved', '', false, 0]);
    assert.equal(await e.flush(), true);
    assert.equal(w.calls.length, 1, '되풀이해 쓰지 않는다');
  });
}

test('요약만 쓰다 실패한 뒤의 편집은 옛 rev 로 새 요약과 함께 쓴다', async () => {
  const { e, w, timers } = opened();
  e.result(inputOf(1), NEXT);
  await timers.fire();
  w.calls[0].bad('잠김');
  await tick();
  e.edit({ input: inputOf(2) });
  await timers.fire();
  assert.deepEqual([w.calls[1].args.baseRev, w.calls[1].args.data.input], ['r1', inputOf(2)]);
  w.calls[1].bad('잠김');
  await tick();
  assert.deepEqual([e.status, e.dirty], ['error', true], '내용을 못 쓰면 저장 실패');
});

test('요약만 쓰는 중에 고치면 이어 쓰고, 그 실패는 저장 실패다', async () => {
  const { e, w, timers } = opened();
  e.result(inputOf(1), NEXT);
  await timers.fire();
  e.edit({ input: inputOf(2) });
  w.calls[0].bad('잠김');
  await tick();
  assert.equal(w.calls.length, 2);
  w.calls[1].bad('잠김');
  await tick();
  assert.equal(e.status, 'error');
});

test('없어진 파일은 지금 이름 그대로 새로 저장할 수 있다', async () => {
  const { e, w, timers } = opened();
  e.edit({ input: inputOf(2) });
  await timers.fire();
  w.calls[0].bad('changed: 계산 파일이 없습니다');
  await tick();
  assert.deepEqual([e.status, e.missing], ['conflict', true]);
  e.saveCopy('');
  await tick();
  assert.deepEqual([w.calls[1].args.id, w.calls[1].args.baseRev, w.calls[1].args.name], [null, null, '가']);
});
