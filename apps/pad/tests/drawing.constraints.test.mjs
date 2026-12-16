import test from 'node:test';
import assert from 'node:assert/strict';
import { addConstraint, applicable, attachDimension, diagnosisText, failed, nextId, removeConstraint } from '../web/drawing/constraints.js';

const line = (ref) => ({ ref, type: 'line' });
const point = (ref) => ({ ref, type: 'point' });

test('golden: 고른 항목에 따라 쓸 수 있는 구속', () => {
  assert.deepEqual(applicable([line('S1'), line('S2')]), ['parallel', 'perpendicular', 'equal']);
  assert.deepEqual(applicable([line('S1')]), ['horizontal', 'vertical']);
  assert.deepEqual(applicable([point('S1.p1'), point('S2.p2')]), ['coincident', 'horizontal', 'vertical']);
  assert.deepEqual(applicable([point('S1.p1')]), ['fix']);
  assert.deepEqual(applicable([{ ref: 'S3', type: 'circle' }]), ['radius']);
  assert.deepEqual(applicable([{ ref: 'S4', type: 'dim' }, line('S1')]), ['parallel', 'perpendicular', 'equal']);
  assert.deepEqual(applicable([]), []);
});

test('golden: 추가는 새 목록이고 id 는 K<n> 으로 늘어난다', () => {
  const a = [];
  const b = addConstraint(a, 'horizontal', [line('S1')]);
  const c = addConstraint(b, 'radius', [{ ref: 'S3', type: 'circle' }], { value: 5 });
  assert.deepEqual(a, []);
  assert.deepEqual(c, [{ id: 'K1', kind: 'horizontal', of: ['S1'] }, { id: 'K2', kind: 'radius', of: ['S3'], value: 5 }]);
  assert.equal(addConstraint([], 'fix', [point('S1.p1')], { at: [0, 0] })[0].at.length, 2);
});

test('edge: 안 맞는 종류·값 없는 반지름·0 길이 값은 던진다', () => {
  assert.throws(() => addConstraint([], 'parallel', [line('S1')]), /걸 수 없습니다/);
  assert.throws(() => addConstraint([], 'radius', [{ ref: 'S3', type: 'arc' }]), /양수/);
  assert.throws(() => addConstraint([], 'radius', [{ ref: 'S3', type: 'arc' }], { value: 0 }), /양수/);
  assert.throws(() => addConstraint([], 'radius', [{ ref: 'S3', type: 'arc' }], { value: NaN }), /양수/);
});

test('regression: 지운 id 는 다시 쓰지 않는다', () => {
  let list = addConstraint([], 'horizontal', [line('S1')]);
  list = addConstraint(list, 'vertical', [line('S2')]);
  list = removeConstraint(list, 'K2');
  assert.equal(nextId(list), 'K2');
  assert.equal(nextId(list, ['K2']), 'K3');
  assert.deepEqual(removeConstraint(list, 'nope'), list);
});

test('golden: 치수 끝점을 도형 점에 붙이면 일치 구속 둘', () => {
  const list = attachDimension([], 'S5', 'S1.p1', 'S2.p2');
  assert.deepEqual(list.map((c) => c.of), [['S5.p1', 'S1.p1'], ['S5.p2', 'S2.p2']]);
});

test('golden: 진단 문구', () => {
  assert.deepEqual(diagnosisText({ status: 'solved', dof: 0 }), { level: 'ok', text: '완전 구속', partial: [] });
  const under = diagnosisText({ status: 'under', dof: 2, exports: [{ name: 'L', partial: true }, { name: 'W', partial: false }] });
  assert.equal(under.text, '구속 부족: 자유도 2');
  assert.deepEqual(under.partial, ['L']);
  assert.match(diagnosisText({ status: 'conflict', involved: ['K1', 'S3'] }).text, /K1, S3.*마지막 해/);
  assert.match(diagnosisText({ status: 'redundant', involved: ['H', 'H2'] }).text, /과잉/);
  assert.match(diagnosisText({ status: 'no_convergence' }).text, /수렴/);
  assert.match(diagnosisText({ status: 'solved', issues: ['x'] }).text, /건너뜀 1건/);
  assert.equal(diagnosisText({ status: '??' }).level, 'error');
});

test('edge: 실패 판정', () => {
  assert.ok(failed({ status: 'conflict' }) && failed({ status: 'no_convergence' }));
  assert.ok(!failed({ status: 'under' }) && !failed({ status: 'redundant' }));
});
