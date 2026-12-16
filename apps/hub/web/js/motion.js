// 나가는 움직임(R0721) — 대화 상자·메뉴·도구 모음처럼 떴다 사라지는 것이 뚝 끊기지 않게 한다. 들어옴은 요소에 `data-motion` 만 달면 vendor/motion.css 가 한다.
// 나가는 동안 요소는 `.scrim`·`.menu`·`.toolbox` 대신 `-out` 클래스를 갖는다 — 떠 있는 것을 세는 곳(modalOpen·"맨 위 상자"·열린 메뉴 검사)이 나가는 것을 열린 것으로 안 세게.
// 짝 CSS: css/app.css 의 `-out` 규칙. 움직임이 없으면(줄인 움직임·motion.css 없음) 바로 치운다.
const MAX_MS = 300;   // animationend 가 안 오는 경우의 안전 시간(가장 긴 나감 = panel 250 × .66 ≈ 165)

/** 나가는 움직임을 켜고 끝나면 치운다. swap = [옛 클래스, 나가는 클래스] 를 주면 그 클래스만 바꾼다(다른 클래스는 둔다 — `.scrim.t-shortcuts` 의 `.t-shortcuts` 아래 규칙이 그대로 먹게) */
export function leave(el, swap = null) {
  if (!el || !el.isConnected || el.dataset.state === "leaving") return;
  if (swap) el.classList.replace(swap[0], swap[1]);
  el.inert = true;
  el.setAttribute("aria-hidden", "true");
  el.dataset.state = "leaving";
  const name = getComputedStyle(el).animationName;
  if (!name || name === "none") { el.remove(); return; }
  el.addEventListener("animationend", (e) => { if (e.target === el) el.remove(); });
  setTimeout(() => el.remove(), MAX_MS);
}

/** 대화 상자 바탕(.scrim) 치우기 — 안의 상자(.dialog)도 같이 나간다 */
export function leaveModal(scrim) {
  const dlg = scrim?.firstElementChild;
  if (dlg && dlg.dataset.motion) dlg.dataset.state = "leaving";
  leave(scrim, ["scrim", "scrim-out"]);
}
