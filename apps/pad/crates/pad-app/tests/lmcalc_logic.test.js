// LM 가이드 계산기(R0762)의 화면 없는 논리: 상태 → 입력 JSON, 배치 그림 좌표, 요청 순서(web/lmcalc/logic.js).
const test = require('node:test');
const assert = require('node:assert/strict');
const G = require('../web/lmcalc/logic.js');

const mass = (over) => ({ ...G.newMass(), ...over });

test('빈 상태는 정해진 배치(레일 2·블록 4)만 보낸다 — 빈 칸은 추측하지 않는다', () => {
  assert.deepEqual(G.toInput(G.newState()), { layout: { rails: 2, blocks_per_rail: 2 } });
});

test('글 → 수: 빈 칸은 빼고, 쉼표는 지우고, 수가 아닌 글은 그대로 보내 엔진이 오류를 내게 한다', () => {
  assert.equal(G.num(''), undefined);
  assert.equal(G.num(' 1,200 '), 1200);
  assert.equal(G.num('0'), 0);
  assert.equal(G.num('1..2'), '1..2');
  assert.equal(G.num('1e999'), '1e999');
});

test('질량: 무게와 크기+재질 가운데 고른 방식만 보낸다', () => {
  const s = G.newState();
  s.masses = [
    mass({ mass_kg: '25', size: ['1', '2', '3'], x_mm: '0', y_mm: '0', z_mm: '60' }),
    mass({ mode: 'size', mass_kg: '99', size: ['200', '150', '80'], material: 'SUS304', carried: 'go' }),
    mass({ mode: 'size', size: ['200', '', '80'], material: '직접', density: '2700' }),
    mass({}),
  ];
  const m = G.toInput(s).masses;
  assert.deepEqual(m[0], { carried: 'both', x_mm: 0, y_mm: 0, z_mm: 60, mass_kg: 25 });
  assert.deepEqual(m[1], { carried: 'go', size_mm: [200, 150, 80], material: 'SUS304' });
  assert.deepEqual(m[2], { carried: 'both', density_kg_m3: 2700 }, '크기가 덜 차면 size_mm 를 보내지 않는다');
  assert.deepEqual(m[3], { carried: 'both' }, '칸 번호가 화면과 맞도록 빈 질량도 자리를 지킨다');
});

test('기울임 각도·사유·구동·왕복 단위·형번', () => {
  const s = G.newState();
  s.posture = { kind: 'horizontal', angle_deg: '30' };
  s.criteria = { fS_min: '', fS_reason: '남은 글', life_h: '' };
  s.usage = { per: 'day', count: '100' };
  let input = G.toInput(s);
  assert.deepEqual(input.posture, { kind: 'horizontal' }, '기울임이 아니면 각도를 보내지 않는다');
  assert.equal(input.criteria, undefined, '하한이 비면 사유도 보내지 않는다');
  assert.deepEqual(input.usage, { cycles_per_day: 100 });
  assert.equal(input.drive, undefined);
  assert.equal(input.selected, undefined);
  s.posture = { kind: 'slant_lateral', angle_deg: '30' };
  s.criteria = { fS_min: '3', fS_reason: ' 저속 ', life_h: '20000' };
  G.pick(s, 'SHS 25C', 'SHS');
  input = G.toInput(s);
  assert.equal(input.posture.angle_deg, 30);
  assert.deepEqual(input.criteria, { fS_min: 3, fS_reason: '저속', life_h: 20000 });
  assert.deepEqual(input.selected, { model: 'SHS 25C', series: 'SHS' });
});

test('형번을 바꾸면 확정한 예압·정도를 버리고, 같은 형번이면 둔다', () => {
  const s = G.newState();
  G.pick(s, 'SHS 15V', 'SHS');
  s.selected.preload = 'C1';
  G.pick(s, 'SHS 15V', 'SHS');
  assert.equal(s.selected.preload, 'C1');
  G.pick(s, 'SHS 25C', 'SHS');
  assert.equal(s.selected.preload, '');
});

test('임시 보관: 받은 상태를 복사해 이어 쓰고 모자란 칸은 빈 값', () => {
  const saved = { motion: { stroke_mm: '600' }, masses: [mass({ mass_kg: '1' })] };
  const s = G.restore(saved);
  assert.equal(s.motion.stroke_mm, '600');
  assert.equal(s.motion.speed_m_s, '');
  s.masses[0].mass_kg = '2';
  assert.equal(saved.masses[0].mass_kg, '1', '원본은 건드리지 않는다');
});

const frameOf = (s) => G.keepFrame(null, G.needed(s));
const viewOf = (s) => G.viewOf(frameOf(s), { w: 460, h: 260 }, { w: 460, h: 160 });

test('좌표: mm ↔ px 가 되돌아오고, 높은 점은 옆 그림만 줄인다', () => {
  const s = G.newState();
  const v = viewOf(s);
  const [px, py] = v.topPx(60, 40);
  assert.ok(px > v.top.w / 2 && py < v.top.h / 2, 'x 는 오른쪽, y 는 위');
  const back = v.topMm(px, py);
  assert.ok(Math.abs(back.x - 60) < 1e-9 && Math.abs(back.y - 40) < 1e-9);
  const [sx, sz] = v.sidePx(-30, 100);
  assert.ok(Math.abs(v.sideMm(sx, sz).z - 100) < 1e-9 && Math.abs(v.sideMm(sx, sz).x + 30) < 1e-9);
  s.masses = [mass({ z_mm: '900' })];
  const tall = viewOf(s);
  assert.equal(tall.scale, v.scale);
  assert.ok(tall.sideScale < v.sideScale);
});

test('틀은 범위 안의 변화에는 그대로, 넘치면 다시 잡는다', () => {
  const s = G.newState();
  const first = frameOf(s);
  s.masses = [mass({ x_mm: '120', y_mm: '40', z_mm: '100' })];
  assert.deepEqual(G.keepFrame(first, G.needed(s)), first);
  s.masses[0].x_mm = '900';
  assert.ok(G.keepFrame(first, G.needed(s)).x > 900);
});

test('끌기: 위 그림은 x·y, 옆 그림은 x·z, 5 mm 단위. 구동은 y·z 만이고 다른 쪽은 0', () => {
  const s = G.newState();
  s.masses = [mass({})];
  const v = viewOf(s);
  G.dragTo(s, v, 'top', 'mass', 0, ...v.topPx(61, -38));
  assert.deepEqual([s.masses[0].x_mm, s.masses[0].y_mm, s.masses[0].z_mm], ['60', '-40', ''], '안 끈 높이는 비운 채');
  G.dragTo(s, v, 'side', 'mass', 0, ...v.sidePx(-22, 88));
  assert.deepEqual([s.masses[0].x_mm, s.masses[0].y_mm, s.masses[0].z_mm], ['-20', '-40', '90']);
  G.dragTo(s, v, 'side', 'drive', 0, ...v.sidePx(100, 20));
  assert.deepEqual(s.drive, { y_mm: '0', z_mm: '20' });
  G.dragTo(s, v, 'top', 'drive', 0, -500, v.topPx(0, 30)[1]);
  assert.deepEqual(s.drive, { y_mm: '30', z_mm: '20' });
});

test('중력 방향은 자세의 축을 따른다', () => {
  assert.deepEqual(G.gravityDir('horizontal'), [0, 0, -1]);
  assert.deepEqual(G.gravityDir('vertical'), [-1, 0, 0]);
  assert.deepEqual(G.gravityDir('wall'), [0, 1, 0]);
  assert.ok(G.gravityDir('slant_lateral', '30')[1] > 0 && G.gravityDir('slant_frontal', '30')[0] < 0);
  assert.equal(G.gravityDir(''), null);
  assert.equal(G.gravityDir('slant_frontal', ''), null, '각도를 모르면 방향을 지어내지 않는다');
});

/** 손으로 답을 푸는 가짜 엔진. */
function gate() {
  const sent = [], applied = [];
  const runner = G.createRunner((input) => new Promise((ok, bad) => sent.push({ input, ok, bad })), (a) => applied.push(a));
  const tick = () => new Promise((r) => setImmediate(r));
  return { sent, applied, runner, tick };
}

test('요청: 한 번에 하나, 밀린 것은 마지막만, 늦은 답은 버린다', async () => {
  const { sent, applied, runner, tick } = gate();
  runner.request(1); await tick();
  runner.request(2); runner.request(3); await tick();
  assert.equal(sent.length, 1);
  sent[0].ok('a'); await tick();
  assert.equal(applied.length, 0, '더 새 요청이 있으면 앞 답은 그리지 않는다');
  assert.deepEqual(sent.map((s) => s.input), [1, 3]);
  sent[1].ok('c'); await tick();
  assert.deepEqual(applied.map((a) => a.reply), ['c']);
  assert.ok(runner.idle());
});

test('요청: 끄는 중이면 앞 답도 그리고(stale) 이어서 마지막 것을 보낸다', async () => {
  const { sent, applied, runner, tick } = gate();
  runner.request(1, { preview: true }); await tick();
  runner.request(2, { preview: true }); await tick();
  sent[0].ok('a'); await tick();
  assert.deepEqual(applied.map((a) => [a.reply, a.stale]), [['a', true]]);
  assert.equal(sent[1].input, 2);
});

test('요청: 한 번짜리(once)는 버리지 않고 먼저, 오류는 전하고, stop 뒤에는 아무것도 하지 않는다', async () => {
  const { sent, applied, runner, tick } = gate();
  const got = [];
  runner.once('choices', (e, r) => got.push(r));
  runner.request(1); await tick();
  assert.equal(sent[0].input, 'choices');
  sent[0].ok('list'); await tick();
  assert.deepEqual(got, ['list']);
  sent[1].bad('팩 없음'); await tick();
  assert.equal(applied[0].error, '팩 없음');
  runner.request(2); await tick();
  runner.stop();
  sent[2].ok('late'); await tick();
  assert.equal(applied.length, 1);
});
