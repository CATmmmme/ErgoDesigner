// 사례표의 C-IN-*, C-KOR-*
import assert from 'node:assert/strict';
import test from 'node:test';
import {
  Drawing, InputError, Session, dimValue, dynamicPoint, latinOption, parseCoordinate, resolveCommand, toLatin,
} from '../web/drawing/index.js';

const close = (a, b, tol = 1e-8) => assert.ok(Math.hypot(a[0] - b[0], a[1] - b[1]) < tol, `${a} != ${b}`);
const A = 36.86989764584402; // atan(3/4): 길이 10 이면 (8,6)
const mk = (opts) => { const d = new Drawing(); return { d, s: new Session(d, opts) }; };
const last = (d) => d.list().at(-1);

test('[C-IN-01] 좌표 형식 절대·상대·#·극', () => {
  const base = [10, 20];
  close(parseCoordinate('20,30', base), [20, 30]);
  close(parseCoordinate('20,30', base, { relative: true }), [30, 50]);
  close(parseCoordinate('@20,30', base), [30, 50]);
  close(parseCoordinate('#20,30', base, { relative: true }), [20, 30]);
  close(parseCoordinate(`10<${A}`, base, { relative: true }), [18, 26]);
  close(parseCoordinate(`@10<${A}`, base), [18, 26]);
  close(parseCoordinate(`10<${A}`, base), [8, 6]);
});

test('[C-IN-02] 비운 칸은 커서 값으로', () => {
  close(parseCoordinate('12,', [0, 0], { cursor: [100, 42] }), [12, 42]);
  close(parseCoordinate(',7', [0, 0], { cursor: [100, 42] }), [100, 7]);
});

test('[C-IN-03] 길이·각도 잠금', () => {
  close(dynamicPoint([10, 20], [10, 120], { length: 10 }), [10, 30]);
  const p = dynamicPoint([10, 20], [110, 20], { angle: 30 });
  assert.ok(Math.abs(Math.hypot(p[0] - 10, p[1] - 20) - 100) < 1e-9);
  assert.ok(Math.abs(Math.atan2(p[1] - 20, p[0] - 10) * 180 / Math.PI - 30) < 1e-9);
  close(dynamicPoint([0, 0], [5, 5], { length: 2, angle: 90 }), [0, 2]);
});

test('[C-IN-04] 잘못된 입력은 상태·도형 불변', () => {
  const { d, s } = mk();
  s.feed('LINE 0,0');
  for (const bad of ['틀린좌표', '1,a', '1,2,3x']) {
    s.feed(bad);
    assert.match(s.message, /입력 오류|모르는/, bad);
  }
  assert.equal(d.list().length, 0);
  assert.deepEqual(s.points, [[0, 0]]);
  assert.throws(() => parseCoordinate('abc'), InputError);
});

test('[C-IN-05] 동적 입력(상대 기본)과 명령줄이 같은 선', () => {
  const a = mk({ relativeDefault: true });
  const b = mk();
  for (const [x, text] of [[a, '20,30'], [b, '@20,30']]) {
    x.s.feed('LINE 10,20');
    x.s.feed(text);
    x.s.feed('');
  }
  assert.deepEqual(last(a.d).p2, last(b.d).p2);
  close(last(a.d).p1, [10, 20]);
  close(last(a.d).p2, [30, 50]);
  assert.equal(a.s.active, false);
});

test('[C-IN-06] CIRCLE 중심 반지름', () => {
  const { d, s } = mk();
  s.feed('CIRCLE 3,4 7.125');
  assert.deepEqual(last(d), { id: 'S1', type: 'circle', c: [3, 4], r: 7.125 });
  s.feed('CIRCLE');
  s.feed('0,0');
  s.feed({ point: [3, 4] });
  assert.equal(last(d).r, 5); // 원 위의 점으로도 반지름
});

test('[C-IN-07] ARC 중심·시작·끝(반시계)', () => {
  const { d, s } = mk();
  s.feed('ARC 0,0');
  s.feed('2,0');
  s.feed('0,2');
  const a = last(d);
  assert.equal(a.type, 'arc');
  assert.deepEqual([a.c, a.r, a.start], [[0, 0], 2, 0]);
  assert.ok(Math.abs(a.sweep - 90) < 1e-9);
  s.feed('ARC 0,0');
  s.feed('0,2');
  s.feed('2,0');
  assert.ok(Math.abs(last(d).sweep - 270) < 1e-9);
});

test('[C-IN-08] DIM 값', () => {
  const { d, s } = mk();
  s.feed('DIM 0,0');
  s.feed('3,4');
  s.feed('0,5');
  assert.equal(dimValue(last(d)), 5);
});

test('[C-IN-09] 되돌리기와 안정 id', () => {
  const { d, s } = mk();
  s.feed('LINE 0,0');
  s.feed('1,0');
  s.feed('2,0');
  s.feed('');
  assert.deepEqual(d.list().map((x) => x.id), ['S1', 'S2']);
  s.feed('U');
  assert.deepEqual(d.list().map((x) => x.id), ['S1']);
  s.feed('CIRCLE 0,0 1');
  assert.deepEqual(d.list().map((x) => x.id), ['S1', 'S3']);
});

test('[C-IN-10] 빈 Enter 는 직전 명령 반복', () => {
  const { s } = mk();
  s.feed('LINE 0,0');
  s.feed('1,1');
  s.feed('');
  assert.equal(s.active, false);
  s.feed('');
  assert.equal(s.command, 'line');
});

test('[C-IN-11] 길이만 입력하면 추적 방향으로', () => {
  const { d, s } = mk();
  s.feed('LINE 0,0');
  s.trackAngle = 45;
  s.feed('10');
  close(last(d).p2, [7.0710678119, 7.0710678119]);
  s.trackAngle = null;
  s.feed('5');
  assert.match(s.message, /입력 오류/);
  assert.equal(d.list().length, 1);
});

test('[C-IN-12] 반지름 0·음수·같은 점은 거절하고 명령 유지', () => {
  const { d, s } = mk();
  s.feed('CIRCLE 0,0');
  for (const bad of ['0', '-3', '0,0']) {
    s.feed(bad);
    assert.ok(s.message, bad);
  }
  assert.equal(d.list().length, 0);
  assert.equal(s.command, 'circle');
  assert.deepEqual(s.points, [[0, 0]]);
});

test('[C-KOR-01] 한글 자판 상태 명령', () => {
  assert.equal(resolveCommand('ㅣㅑㅜㄷ'), 'line');
  assert.equal(resolveCommand('ㅊㅑㄱㅊㅣㄷ'), 'circle');
  assert.equal(resolveCommand('ㅁㄱㅊ'), 'arc');
  assert.equal(resolveCommand('ㅇㅑㅡ'), 'dimension');
  assert.equal(resolveCommand('LINE'), 'line');
});

test('[C-KOR-02] 한글 동의어', () => {
  assert.deepEqual(['선', '원', '호', '치수'].map(resolveCommand), ['line', 'circle', 'arc', 'dimension']);
});

test('[C-KOR-03] 모르는 말·옵션 변환', () => {
  assert.equal(resolveCommand('ㅂㅂㅂ'), null);
  assert.equal(latinOption('ㅊ', ['Close', 'Undo']), 'c');
  assert.equal(latinOption('ㅋ', ['Close', 'Undo']), 'ㅋ');
  assert.equal(latinOption('c', ['Close']), 'c');
});

test('[C-KOR-04] 받침·겹받침 조합', () => {
  assert.equal(toLatin('한'), 'gks');
  assert.equal(toLatin('값'), 'rkqt');
  assert.equal(toLatin('ㄳ'), 'rt');
});

test('[C-KOR-05] 세션에서 한글 명령 실행', () => {
  const { d, s } = mk();
  s.feed('ㅣㅑㅜㄷ 0,0');
  s.feed('10,0');
  assert.deepEqual([last(d).p1, last(d).p2], [[0, 0], [10, 0]]);
});
