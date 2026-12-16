// 나감 움직임 도우미(R0721, orca-ui docs/motion.md): 화면에서 치울 요소에 data-state="leaving" 을 달고 animationend 에서 치운다.
// 고전 스크립트: 브라우저에서는 window.padMotion, node 시험에서는 require. 움직임을 못 돌리는 곳(시험 가짜 DOM·getAnimations 없음)은 곧바로 치운다.
(function (root) {
  const GIVE_UP_MS = 300; // animationend 가 안 와도(탭이 숨겨짐 등) 이 안에 치운다. 가장 긴 나감 = 250 × .66
  const canAnimate = (el) => typeof el.getAnimations === "function" && typeof el.addEventListener === "function";

  /** el 에 나감을 돌리고 끝나면 done() 을 한 번 부른다. 이미 나가는 중이면 같은 done 을 기다린다. */
  function leave(el, done) {
    if (!canAnimate(el)) { done(); return; }
    if (el._leaving) { el._leaving.push(done); return; }
    const waiting = (el._leaving = [done]);
    el.setAttribute("data-state", "leaving");
    const end = () => {
      if (el._leaving !== waiting) return;
      el._leaving = null;
      el.removeAttribute("data-state");
      el.removeEventListener("animationend", onEnd);
      clearTimeout(timer);
      for (const f of waiting) f();
    };
    const onEnd = (e) => { if (e.target === el) end(); };
    const timer = setTimeout(end, GIVE_UP_MS);
    el.addEventListener("animationend", onEnd);
    el._leaveEnd = end;
  }
  /** 나가는 중인 것을 기다리지 않고 지금 끝낸다(다음 것이 같은 자리를 쓰기 전에). */
  function settle(el) { el._leaveEnd?.(); }
  /** el 을 DOM 에서 뗀다(나감 뒤). */
  const remove = (el, after) => leave(el, () => { el.remove(); after?.(); });
  /** el.hidden 을 켠다(나감 뒤). 그 사이 다시 보이면(settle) 곧바로 끝낸다. */
  const hide = (el, after) => leave(el, () => { el.hidden = true; after?.(); });

  /**
   * 기다림 표시 켜짐(1초 넘는 동작만 표시, R0721). sync(busy) → 표시를 켤지. 바쁨이 1초 넘게 이어질 때만 true, 끝나면 곧바로 false.
   * 켜질 때 onChange() 를 불러 다시 그리게 한다. 시험·가짜 시계는 setTimer·clearTimer 로 바꾼다.
   */
  function slow(onChange, ms = 1000, setTimer = setTimeout, clearTimer = clearTimeout) {
    let timer = null, on = false;
    return {
      sync(busy) {
        if (!busy) { clearTimer(timer); timer = null; on = false; }
        else if (!on && timer === null) timer = setTimer(() => { timer = null; on = true; onChange(); }, ms);
        return on;
      },
      dispose() { clearTimer(timer); timer = null; },
    };
  }

  const api = { leave, settle, remove, hide, slow };
  if (typeof module === "object" && module.exports) module.exports = api;
  else root.padMotion = api;
})(typeof window !== "undefined" ? window : globalThis);
