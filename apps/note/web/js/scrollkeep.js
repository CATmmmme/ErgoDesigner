// 탭마다 보던 스크롤 자리를 기억하고(탭 객체의 `scroll`, workspace.json 에 실려 이 기기만) 다시 열 때 되돌린다(R0714 상태 기억).
// 글이 그려지는 동안(그림·표·위젯) 키가 늘어나므로 되돌릴 자리가 닿을 때까지 몇 프레임 다시 시도하고, 그 사이 사용자가 직접 움직이면 포기한다.
// 되돌리는 동안의 scroll 사건은 기록하지 않는다 — 키가 덜 자란 채 눌린 값으로 지난 자리를 덮지 않게.

const MAX_FRAMES = 40; // 약 0.7초(60Hz) 안에 닿지 않으면 닿은 데까지만

/** el: 스크롤 칸 · tab: 탭 객체(scroll 숫자를 읽고 쓴다) · onChange: 기록이 바뀔 때(저장 예약). 멈추는 함수를 돌려 준다 */
export function keepScroll(el, tab, onChange) {
  const want = Number.isFinite(tab.scroll) && tab.scroll > 0 ? tab.scroll : 0;
  let restoring = want > 0, frames = 0, raf = 0, last = tab.scroll || 0;
  const stop = () => { restoring = false; if (raf) cancelAnimationFrame(raf); raf = 0; };
  const user = () => stop(); // 사용자가 직접 돌리거나 누르면 되돌리기를 그만둔다
  const step = () => {
    raf = 0;
    if (!restoring || !el.isConnected) { restoring = false; return; }
    el.scrollTop = want;
    if (Math.abs(el.scrollTop - want) <= 1 || ++frames >= MAX_FRAMES) { restoring = false; last = Math.round(el.scrollTop); return; }
    raf = requestAnimationFrame(step);
  };
  el.addEventListener("scroll", () => {
    if (restoring) return;
    const y = Math.round(el.scrollTop);
    if (y === last) return;
    last = y;
    if (y > 0) tab.scroll = y; else delete tab.scroll;
    onChange && onChange();
  }, { passive: true });
  for (const ev of ["wheel", "touchstart", "keydown", "pointerdown"]) el.addEventListener(ev, user, { passive: true, once: true });
  if (restoring) step();
  return stop;
}
