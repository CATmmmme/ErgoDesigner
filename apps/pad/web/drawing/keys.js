// F키·Ctrl 대체키. 도면 영역에 포커스가 있을 때만 AutoCAD 뜻이고, 밖(또는 모르는 키)은 handled:false 로 돌려
// 패드 단축키(F5 전체 다시 계산 등)가 받게 한다. 키 배치 근거: AutoCAD 공개 도움말 '기능 키'(F1~F12, Ctrl 대체키).
// Ctrl+글자는 한글 자판 상태(IME)에서도 같도록 event.code(물리 키)로 판별한다.

const F_KEYS = { F1: 'help', F2: 'history', F3: 'osnap', F7: 'grid', F8: 'ortho', F9: 'gridsnap', F10: 'polar', F11: 'otrack', F12: 'dynin' };
const CTRL_KEYS = { KeyF: 'osnap', KeyG: 'grid', KeyL: 'ortho', KeyB: 'gridsnap', KeyU: 'polar' };
const TOGGLES = new Set(['osnap', 'grid', 'ortho', 'gridsnap', 'polar', 'otrack', 'dynin']);

export class DrawingModes {
  constructor() {
    Object.assign(this, { osnap: true, grid: true, ortho: false, gridsnap: false, polar: false, otrack: false, dynin: true });
    this.helpOpen = false;
    this.historyOpen = false;
  }
  toggle(name) {
    this[name] = !this[name];
    // 직교와 극좌표 추적은 배타: 하나를 켜면 다른 하나는 꺼진다.
    if (this[name] && name === 'ortho') this.polar = false;
    if (this[name] && name === 'polar') this.ortho = false;
  }
}

/**
 * 키 이벤트 → {handled, action}. state: DrawingModes, ctx: {drawingFocus, commandActive, hasSelection}.
 * Esc: 명령 중이면 명령 취소, 아니면 선택 해제(두 단계).
 */
export function handleKey(e, state, ctx) {
  if (!ctx.drawingFocus) return { handled: false };
  let action = null;
  if (e.key === 'Escape') action = ctx.commandActive ? 'cancel' : ctx.hasSelection ? 'clear-selection' : null;
  else if (!e.altKey && !e.shiftKey && !e.ctrlKey && F_KEYS[e.key]) action = F_KEYS[e.key];
  else if (e.ctrlKey && !e.altKey && !e.shiftKey && CTRL_KEYS[e.code]) action = CTRL_KEYS[e.code];
  if (!action) return { handled: false };
  if (TOGGLES.has(action)) state.toggle(action);
  else if (action === 'help') state.helpOpen = !state.helpOpen;
  else if (action === 'history') state.historyOpen = !state.historyOpen;
  return { handled: true, action };
}
