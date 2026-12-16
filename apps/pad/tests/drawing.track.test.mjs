// 사례표의 C-TRK-*
import assert from 'node:assert/strict';
import test from 'node:test';
import {
  Acquisition, angles, circle, line, lengthAlong, objectTrack, orthoPoint, polar, polarTrack, resolvePointer,
} from '../web/drawing/index.js';

const close = (a, b, tol = 1e-6) => assert.ok(Math.hypot(a[0] - b[0], a[1] - b[1]) < tol, `${a} != ${b}`);

test('[C-TRK-01] 극 증분 골든·추가각·각도 밖', () => {
  const expected = { 90: [0, 10], 45: [7.0710678119, 7.0710678119], 30: [8.6602540378, 5], 15: [9.6592582629, 2.588190451] };
  for (const [inc, p] of Object.entries(expected)) {
    const raw = [p[0] - p[1] * 0.002, p[1] + p[0] * 0.002];
    const r = polarTrack(raw, [0, 0], 0.03, angles(Number(inc)));
    close(r.point, p, 1e-8);
    assert.equal(r.angle, Number(inc));
  }
  for (const inc of [22.5, 18, 10, 5]) assert.equal(angles(inc).length, Math.round(360 / inc));
  close(polarTrack([7.988, 6.016], [0, 0], 0.03, angles(90, ['36.86989764584402'])).point, [8, 6], 1e-8);
  assert.equal(polarTrack([10, 3], [0, 0], 0.1, angles()), null);
  assert.equal(polarTrack([10, 0], null, 1, angles()), null);
});

test('[C-TRK-02] 모든 증분·모든 사분면', () => {
  for (const inc of [90, 45, 30, 15]) {
    for (const a of angles(inc)) {
      const u = polar(1, a);
      const raw = [10 * u[0] - 0.01 * u[1], 10 * u[1] + 0.01 * u[0]];
      close(polarTrack(raw, [0, 0], 0.02, angles(inc)).point, [10 * u[0], 10 * u[1]]);
    }
  }
});

test('[C-TRK-03] 객체 추적 교점·투영', () => {
  let r = objectTrack([2.04, 3.03], [[2, 0], [0, 3]], 0.1);
  assert.equal(r.kind, 'intersection');
  assert.equal(r.paths.length, 2);
  close(r.point, [2, 3]);
  r = objectTrack([2.01, 2.01], [[0, 0], [0, 4]], 0.05, angles(45));
  assert.equal(r.kind, 'intersection');
  close(r.point, [2, 2]);
  r = objectTrack([8, 0.02], [[0, 0]], 0.05);
  assert.equal(r.kind, 'projection');
  close(r.point, [8, 0]);
  assert.equal(objectTrack([5, 5], [[0, 0]], 0.05), null);
});

test('[C-TRK-04] 점 획득·해제·7점 상한', () => {
  const a = new Acquisition(0.5);
  assert.equal(a.dwell([0, 0], 0), false);
  assert.ok(Math.abs(a.remainingSeconds(0.1) - 0.4) < 1e-12);
  assert.equal(a.dwell([0, 0], 0.499), false);
  assert.equal(a.dwell([0, 0], 0.5), true);
  assert.equal(a.dwell([0, 0], 2), false);
  assert.equal(a.remainingSeconds(2), null);
  a.dwell(null, 3);
  a.dwell([0, 0], 4);
  assert.equal(a.dwell([0, 0], 4.5), true);
  assert.deepEqual(a.points, []);
  for (let i = 0; i < 8; i++) { a.dwell([i, 1], 10 + i); a.dwell([i, 1], 10.5 + i); }
  assert.deepEqual(a.points, [1, 2, 3, 4, 5, 6, 7].map((i) => [i, 1]));
});

test('[C-TRK-05] 직교', () => {
  assert.deepEqual(orthoPoint([10, 3], [2, 2]), [10, 2]);
  assert.deepEqual(orthoPoint([3, 10], [2, 2]), [2, 10]);
});

test('[C-TRK-06] 우선순위 osnap > 객체 추적 > 직교/극 > 격자, Shift 는 직교만 반대로', () => {
  const shapes = [line([5, 5], [9, 9]), circle([50, 50], 1)];
  const ctx = (modes, raw) => resolvePointer(raw, { shapes, base: [0, 0], aperture: 0.3, acquired: [[0, 3]], modes });
  const all = { osnap: 1, otrack: true, ortho: true, polar: true, grid: [1, 1] };
  let r = ctx(all, [5.1, 5.1]);
  assert.equal(r.by, 'osnap');
  close(r.point, [5, 5]);
  r = ctx(all, [7.03, 3.1]);
  assert.equal(r.by, 'otrack-projection');
  close(r.point, [7.03, 3]);
  r = ctx({ ...all, otrack: false }, [7.03, 3.1]);
  assert.equal(r.by, 'ortho');
  close(r.point, [7.03, 0]);
  r = ctx({ ...all, ortho: false }, [10.01, 0.02]);
  assert.equal(r.by, 'polar');
  close(r.point, [10.01, 0]);
  r = ctx({ ...all, osnap: 0, otrack: false, ortho: false, polar: false }, [3.4, 4.6]);
  assert.equal(r.by, 'grid');
  assert.deepEqual(r.point, [3, 5]);
  // Shift: 직교가 켜져 있으면 임시로 꺼지고, 꺼져 있으면 임시로 켜진다
  r = ctx({ ...all, osnap: 0, otrack: false, shiftInvert: true }, [7.03, 3.1]);
  assert.equal(r.by, 'grid');
  r = ctx({ osnap: 0, ortho: false, shiftInvert: true }, [7, 3.1]);
  assert.equal(r.by, 'ortho');
  assert.equal(ctx({ osnap: 0 }, [1.234, 5.6]).by, 'none');
});

test('[C-TRK-07] 길이만 입력하면 추적 방향으로', () => close(lengthAlong([0, 0], 45, 10), [7.0710678119, 7.0710678119], 1e-8));
