// 사례표의 C-KEY-*
import assert from 'node:assert/strict';
import test from 'node:test';
import { DrawingModes, handleKey } from '../web/drawing/index.js';

const F = (key, extra = {}) => ({ key, code: key, ...extra });
const ctrl = (code, key = 'ㄴ') => ({ key, code, ctrlKey: true }); // 한글 IME 상태: key 는 다른 글자, code 는 물리 키
const IN = { drawingFocus: true, commandActive: false, hasSelection: false };

test('[C-KEY-01] 도면 밖에서는 아무것도 가로채지 않는다', () => {
  const m = new DrawingModes();
  const before = { ...m };
  for (let i = 1; i <= 12; i++) assert.deepEqual(handleKey(F(`F${i}`), m, { ...IN, drawingFocus: false }), { handled: false });
  for (const c of ['KeyF', 'KeyG', 'KeyL', 'KeyB', 'KeyU']) assert.equal(handleKey(ctrl(c), m, { ...IN, drawingFocus: false }).handled, false);
  assert.equal(handleKey(F('Escape'), m, { ...IN, drawingFocus: false, commandActive: true }).handled, false);
  assert.deepEqual({ ...m }, before);
});

test('[C-KEY-02] 모드 키·배타·Ctrl 대체(IME 무관)', () => {
  const m = new DrawingModes();
  const was = { ...m };
  for (const [k, name] of [['F3', 'osnap'], ['F7', 'grid'], ['F9', 'gridsnap'], ['F11', 'otrack'], ['F12', 'dynin']]) {
    assert.deepEqual(handleKey(F(k), m, IN), { handled: true, action: name });
    assert.equal(m[name], !was[name], name);
  }
  handleKey(F('F8'), m, IN);
  assert.equal(m.ortho, true);
  handleKey(F('F10'), m, IN);
  assert.deepEqual([m.ortho, m.polar], [false, true]);
  handleKey(F('F8'), m, IN);
  assert.deepEqual([m.ortho, m.polar], [true, false]);
  handleKey(ctrl('KeyU'), m, IN);
  assert.deepEqual([m.ortho, m.polar], [false, true]);
  handleKey(ctrl('KeyL'), m, IN);
  assert.deepEqual([m.ortho, m.polar], [true, false]);
  const g = m.grid;
  assert.equal(handleKey(ctrl('KeyG', 'ㅎ'), m, IN).action, 'grid');
  assert.equal(m.grid, !g);
  assert.equal(handleKey(ctrl('KeyF', 'ㄹ'), m, IN).action, 'osnap');
  assert.equal(handleKey(ctrl('KeyB', 'ㅠ'), m, IN).action, 'gridsnap');
  assert.equal(handleKey({ ...ctrl('KeyF'), shiftKey: true }, m, IN).handled, false);
  assert.equal(handleKey(F('F1'), m, IN).action, 'help');
  assert.equal(m.helpOpen, true);
  handleKey(F('F2'), m, IN);
  assert.equal(m.historyOpen, true);
});

test('[C-KEY-03] Esc 두 단계', () => {
  const m = new DrawingModes();
  assert.equal(handleKey(F('Escape'), m, { ...IN, commandActive: true, hasSelection: true }).action, 'cancel');
  assert.equal(handleKey(F('Escape'), m, { ...IN, hasSelection: true }).action, 'clear-selection');
  assert.equal(handleKey(F('Escape'), m, IN).handled, false);
});

test('[C-KEY-04] F4·F5·F6 은 도면 안에서도 패드에 양보', () => {
  const m = new DrawingModes();
  for (const k of ['F4', 'F5', 'F6']) assert.equal(handleKey(F(k), m, IN).handled, false);
});
