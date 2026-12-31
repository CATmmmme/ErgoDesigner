// 도구 줄은 좁아도 한 줄(사용자 2026-12-30 "다른 곳도 괜히 두 줄 만들지 않게") — 찾기 칸·안내 글이 먼저 줄고, 그래도 넘치면 덜 쓰는 것부터 [⋯] 안으로 옮긴다.
// 없애는 것은 없다: 같은 요소를 옮기므로 누르기·고른 값이 그대로다. 줄에 줄어들 칸이 있으면 CSS 에서 `min-width` 를 준다. 허브의 같은 부품은 apps/hub/web/js/one_line.js.

import { isImeKeyEvent } from "../ime.js";

/** row = 가로 줄, fold = 접는 차례(먼저 접는 것부터, 빈 것은 건너뜀). 줄이 화면에서 빠지면 함께 버려진다 */
export function foldLine(row, fold, title = "더 보기") {
  row.className += " fold-line";
  if (typeof ResizeObserver === "undefined" || !row.ownerDocument) return row; // 화면 없는 시험(가짜 DOM)
  const doc = row.ownerDocument;
  const more = doc.createElement("button"), pop = doc.createElement("div");
  Object.assign(more, { type: "button", className: "btn small fold-more", textContent: "⋯", title, hidden: true });
  more.setAttribute("aria-label", title); more.setAttribute("aria-haspopup", "true");
  pop.className = "fold-pop"; pop.hidden = true; pop.setAttribute("role", "group"); pop.setAttribute("aria-label", title);
  const items = fold.filter(Boolean).map((el) => { const at = doc.createComment(""); el.before(at); return { el, at }; });
  row.append(more, pop);
  const order = [...row.childNodes];
  const spot = (el) => order.indexOf(el);

  const outside = (e) => { if (!pop.contains(e.target) && !more.contains(e.target)) open(false); };
  function open(on) {
    pop.hidden = !on; more.setAttribute("aria-expanded", String(on));
    doc[on ? "addEventListener" : "removeEventListener"]("pointerdown", outside, true);
  }
  more.addEventListener("click", () => { open(pop.hidden); if (!pop.hidden) pop.querySelector("button, input, select")?.focus(); });
  pop.addEventListener("click", (e) => { if (e.target.closest("button, a")) open(false); });
  pop.addEventListener("keydown", (e) => { if (isImeKeyEvent(e)) return; if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); open(false); more.focus(); } });

  const fits = () => row.scrollWidth <= row.clientWidth + 1;
  function arrange() {
    if (!row.isConnected || !row.clientWidth) return;
    const had = doc.activeElement;
    pop.style.display = "none"; // 열린 채 재면 창 폭까지 넘친 것으로 셈한다
    for (const { el, at } of items) if (el.parentNode === pop) at.after(el);
    more.hidden = true;
    for (const { el } of items) {
      if (fits()) break;
      if (el.hidden) continue;
      more.hidden = false;
      pop.insertBefore(el, [...pop.children].find((x) => spot(x) > spot(el)) ?? null);
    }
    pop.style.display = "";
    if (more.hidden && !pop.hidden) open(false);
    if (had !== doc.activeElement && row.contains(had)) had.focus({ preventScroll: true });
  }
  const ro = new ResizeObserver(arrange);
  ro.observe(row);
  for (const e of row.children) if (e !== pop && e !== more) ro.observe(e);
  // 떠 있는 줄(캔버스)은 접히면 스스로 좁아져, 자리가 다시 넓어진 것을 부모에게서만 알 수 있다
  queueMicrotask(() => { if (row.parentElement) ro.observe(row.parentElement); });
  return row;
}
