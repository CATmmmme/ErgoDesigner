// 사례표 tests/drawing-cases.md 의 C-SNAP-* (정답은 손계산 좌표)
import assert from 'node:assert/strict';
import test from 'node:test';
import {
  SNAP_BITS, SNAP_OFF, arc, circle, dimension, line, resolveDeferred, snapCandidates, snapModes, snapPointer,
} from '../web/drawing/index.js';

const close = (a, b, tol = 1e-8) => assert.ok(Math.hypot(a[0] - b[0], a[1] - b[1]) < tol, `${a} != ${b}`);
const pts = (shapes, mode, cursor, base) => snapCandidates(shapes, snapModes(mode), cursor, base).map((c) => c.point);
function same(actual, expected) {
  assert.equal(actual.length, expected.length, JSON.stringify(actual));
  for (const e of expected) assert.ok(actual.some((a) => Math.hypot(a[0] - e[0], a[1] - e[1]) < 1e-8), `${e} 없음: ${JSON.stringify(actual)}`);
}
const L = line([0, 0], [10, 0]);

test('[C-SNAP-01] 스냅 이름·별칭·비트·OFF', () => {
  const bits = { END: 1, MID: 2, CEN: 4, NOD: 8, QUA: 16, INT: 32, PER: 128, TAN: 256, NEA: 512, APP: 2048, EXT: 4096, PAR: 8192 };
  for (const [k, v] of Object.entries(bits)) { assert.equal(snapModes(k.toLowerCase()), v); assert.equal(SNAP_BITS[k], v); }
  assert.equal(snapModes('Endpoint'), 1);
  assert.equal(snapModes('END end Endpoint'), 1);
  assert.equal(snapModes('NON'), 0);
  assert.equal(snapModes('32767'), 32767);
  for (const bad of ['', 'UNKNOWN', '-1', '32768', '1.5']) assert.throws(() => snapModes(bad), bad);
  assert.deepEqual(snapCandidates([L], 32767 | 0, [1, 1], [0, 2]).length > 0, false);
  assert.equal(snapCandidates([L], SNAP_OFF | 1).length, 0);
  assert.deepEqual(snapPointer([0.1, 0.1], [L], SNAP_OFF | 1, 1), [0.1, 0.1]);
});

test('[C-SNAP-02] END 선·호', () => {
  same(pts([L], 'END'), [[0, 0], [10, 0]]);
  same(pts([arc([0, 0], 2, 0, 90)], 'END'), [[2, 0], [0, 2]]);
});

test('[C-SNAP-03] MID 선·호(호 중간)', () => {
  same(pts([L], 'MID'), [[5, 0]]);
  same(pts([arc([0, 0], 2, 0, 180)], 'MID'), [[0, 2]]);
});

test('[C-SNAP-04] CEN', () => same(pts([circle([4, 5], 3)], 'CEN'), [[4, 5]]));

test('[C-SNAP-05] QUA 원·부호 있는 호', () => {
  same(pts([circle([1, 2], 3)], 'QUA'), [[4, 2], [1, 5], [-2, 2], [1, -1]]);
  same(pts([arc([0, 0], 2, 350, 120)], 'QUA'), [[2, 0], [0, 2]]);
  same(pts([arc([0, 0], 2, 110, -120)], 'QUA'), [[2, 0], [0, 2]]);
});

test('[C-SNAP-06] INT', () => same(pts([L, line([2, -2], [2, 2])], 'INT'), [[2, 0]]));

test('[C-SNAP-07] NOD 치수 정의점', () => {
  const c = snapCandidates({ D: dimension([4, 5], [6, 7], [5, 9]) }, 8);
  assert.deepEqual(c.map((x) => [x.kind, x.point, x.id]), [['NODE', [4, 5], 'D'], ['NODE', [6, 7], 'D']]);
});

test('[C-SNAP-08] PER 선(밖은 없음)·원', () => {
  same(pts([L], 'PER', null, [3, 4]), [[3, 0]]);
  same(pts([L], 'PER', null, [12, 4]), []);
  same(pts([circle([0, 0], 5)], 'PER', null, [10, 0]), [[5, 0], [-5, 0]]);
  same(pts([circle([0, 0], 5)], 'PER', null, [0, 0]), []);
});

test('[C-SNAP-09] PER 비스듬한 선', () => same(pts([line([0, 0], [6, 6])], 'PER', null, [4, 0]), [[2, 2]]));

test('[C-SNAP-10] TAN 원·호·원 위·안·선', () => {
  const c = circle([0, 0], 5);
  const t = [[2.5, Math.sqrt(18.75)], [2.5, -Math.sqrt(18.75)]];
  same(pts([c], 'TAN', null, [10, 0]), t);
  same(pts([arc([0, 0], 5, 0, 90)], 'TAN', null, [10, 0]), [t[0]]);
  same(pts([c], 'TAN', null, [5, 0]), [[5, 0]]);
  same(pts([c], 'TAN', null, [1, 0]), []);
  same(pts([L], 'TAN', null, [3, 4]), []);
});

test('[C-SNAP-11] 지연 PER/TAN 풀기', () => {
  const shapes = { L, C: circle([0, 0], 5) };
  const d = snapCandidates(shapes, 128 | 256, [3, 0.1]);
  assert.deepEqual(d.map((c) => [c.kind, c.point, c.id]), [['PERPENDICULAR', null, 'L'], ['PERPENDICULAR', null, 'C'], ['TANGENT', null, 'C']]);
  same(resolveDeferred(shapes, d[0], [3, 4]).map((c) => c.point), [[3, 0]]);
  same(resolveDeferred(shapes, d[2], [10, 0]).map((c) => c.point), [[2.5, Math.sqrt(18.75)], [2.5, -Math.sqrt(18.75)]]);
  assert.deepEqual(snapPointer([3, 0.1], shapes, 128 | 256, 0.5), [3, 0.1]);
  assert.throws(() => resolveDeferred(shapes, { kind: 'ENDPOINT', point: [0, 0], id: 'L' }, [3, 4]));
});

test('[C-SNAP-12] NEA 선·원·호', () => {
  same(pts([L], 'NEA', [3, 4]), [[3, 0]]);
  same(pts([L], 'NEA', [12, 4]), [[10, 0]]);
  same(pts([circle([0, 0], 10)], 'NEA', [3, 4]), [[6, 8]]);
  same(pts([arc([0, 0], 5, 0, 90)], 'NEA', [-10, 0]), [[0, 5]]);
});

test('[C-SNAP-13] NEA 는 반경 안에서 가장 낮은 우선순위', () => {
  close(snapPointer([0.8, 0.1], [L], 1 | 512, 1), [0, 0]);
  close(snapPointer([0.8, 0.1], [L], 1 | 512, 0.2), [0.8, 0]);
});

test('[C-SNAP-14] APP 연장 교점·평행은 없음', () => {
  const two = [line([0, 0], [1, 0]), line([2, 1], [2, 2])];
  same(pts(two, 'INT'), []);
  same(pts(two, 'APP'), [[2, 0]]);
  same(pts([line([0, 0], [1, 0]), line([0, 1], [1, 1])], 'INT APP'), []);
});

test('[C-SNAP-15] EXT 선 연장·호 밖', () => {
  same(pts([line([0, 0], [1, 1])], 'EXT', [4, 0]), [[2, 2]]);
  same(pts([line([0, 0], [1, 1])], 'EXT', [0.5, 0.2]), []);
  same(pts([arc([0, 0], 2, 0, 90)], 'EXT', [-3, 0]), [[-2, 0]]);
});

test('[C-SNAP-16] PAR', () => {
  same(pts([line([0, 0], [1, 1])], 'PAR', [6, 4], [1, 3]), [[4, 6]]);
  same(pts([line([0, 0], [1, 1])], 'PAR', [6, 4]), []);
});

test('[C-SNAP-17] 퇴화 도형은 후보 없음', () => {
  const bad = [line([1, 1], [1, 1]), circle([0, 0], 0), arc([0, 0], 0, 0, 90)];
  assert.deepEqual(snapCandidates(bad, 16383, [2, 2], [3, 3]), []);
});

test('[C-SNAP-18] 아주 큰 원의 접선도 유한', () => {
  const t = pts([circle([0, 0], 1e155)], 'TAN', null, [2e155, 0]);
  assert.equal(t.length, 2);
  for (const [x, y] of t) {
    assert.ok(Math.abs(x / 5e154 - 1) < 1e-12);
    assert.ok(Math.abs(Math.abs(y) / 8.660254037844386e154 - 1) < 1e-12);
  }
});
