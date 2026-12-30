// 할 일 머리 줄의 폭 맞춤 — 메뉴는 어느 페이지에서나 본문 위 같은 한 줄에 있고(사용자 2026-12-30), 칸이 좁으면 줄을 늘리지 않고 LEVELS 차례로 접는다.
// 시계는 탭 줄의 빈자리에 올린다. 요소는 도구 안(머리 줄의 `strip`)에 그대로 두고 탭 줄의 빈칸(`.tabbar > .grow`) 자리에 겹쳐 놓기만 한다 — 탭을 옮기거나 닫으면 함께 사라지고, 빈 곳을 눌러 창을 끄는 것은 밑의 빈칸이 그대로 받는다.
// 탭이 많으면 시계의 날짜를 접고 그래도 모자라면 탭들이 굴림으로 준다(빈칸의 최소 폭 `--bar-min`). 탭 하나 자리도 안 남거나 탭 줄이 없으면(새 창으로 띄운 탭) 시계는 메뉴 줄로 내려온다.
import { h } from "../../dom.js";

/** 넓은 것부터: more = 회의·메모 단추도 줄에 · filter = 필터 칩도 줄에 · fold = 보기 단추를 [달력 ▾] 하나로 */
const LEVELS = [{ more: true, filter: true }, { filter: true }, {}, { fold: true }];
const TAB_MIN = 120;     // 탭 줄에 남겨 둘 최소 폭(px × 글자 배율) — 탭 하나
const SLACK = 16;        // 넓은 모습으로 돌아갈 때 더 있어야 하는 폭 — 시계 숫자 폭이 1초마다 달라져도 오락가락하지 않게

/**
 * createBar({ root, head, strip, compose, parts, clock, moved })
 *   strip = 시계가 놓이는 자리(머리 줄의 마지막 요소) · compose(level) = 그 모습대로 진짜 단추를 놓는다 · parts(level) = 폭을 잴 사본들 · clock() = 탭 안 시계(clock.js) 또는 null · moved() = 머리 줄이 옮겨졌다
 * → { arrange(), level(지금 모습), dispose() }
 */
export function createBar({ root, head, strip, compose, parts, clock, moved }) {
  let at = 0, up = null, slim = false, watched = null;   // at = LEVELS 번호 · up = 시계가 탭 줄에 · slim = 시계의 날짜를 접음
  const kOf = () => parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--k")) || 1;

  /** 잠깐 놓아 폭만 재고 지운다 */
  function widthOf(cls, ...kids) {
    const box = h("div", { class: `${cls} td-probe`, "aria-hidden": "true" }, ...kids);
    root.append(box);
    const w = box.offsetWidth;
    box.remove();
    return w;
  }
  /** 시계의 폭(없으면 0) — 줄여 보이던 것이 돌아올 비율까지 */
  function clockWidth(nodate) {
    const c = clock()?.copy();
    return c ? Math.ceil(widthOf(`td-ckline${nodate ? " nodate" : ""}`, c.el) * c.ratio) : 0;
  }

  /** 시계를 탭 줄에 놓는다 → 못 올리면 메뉴 줄에서 차지하는 폭, 올렸으면 0 */
  function placeClock(pane, grow) {
    const full = clockWidth(false), min = full && clockWidth(true);
    let ok = !!grow && !clock()?.tooTall();
    if (ok && full) {
      const bar = grow.parentElement, cs = getComputedStyle(bar);
      const rest = [...bar.children].filter((e) => e !== grow && !e.matches(".tabs") && e.offsetWidth);
      const room = bar.clientWidth - parseFloat(cs.paddingLeft) - parseFloat(cs.paddingRight) - rest.reduce((a, e) => a + e.offsetWidth, 0) - (rest.length + 1) * (parseFloat(cs.columnGap) || 0);
      ok = room - TAB_MIN * kOf() >= min + (up === false ? SLACK : 0);
    }
    const want = ok ? `${min}px` : "0px";
    if (pane && pane.style.getPropertyValue("--bar-min") !== want) {
      pane.style.setProperty("--bar-min", want);
      pane.querySelector('.tab[aria-selected="true"]')?.scrollIntoView({ inline: "nearest", block: "nearest" });   // 탭들이 줄어도 지금 탭은 보이게
    }
    const g = ok && grow.getBoundingClientRect();
    slim = ok && full + (slim ? SLACK : 0) > g.width;
    up = ok;
    strip.classList.toggle("line", ok); strip.classList.toggle("nodate", slim);
    if (!ok) { for (const p of ["left", "top", "width", "height"]) strip.style[p] = ""; return full; }
    const b = grow.parentElement.getBoundingClientRect();
    Object.assign(strip.style, { left: `${g.left}px`, top: `${b.top}px`, width: `${g.width}px`, height: `${b.height}px` });
    return 0;
  }

  function arrange() {
    if (!root.getClientRects().length) return;   // 뒤에 있는 탭 — 앞에 오면 크기가 생겨 다시 불린다
    const pane = root.closest(".pane"), grow = pane?.querySelector(".tabbar > .grow") ?? null;
    if (grow !== watched) { if (watched) ro.unobserve(watched); watched = grow; if (grow) ro.observe(grow); }
    const ck = placeClock(pane, grow), w = head.offsetWidth;
    const needs = LEVELS.map((l, j) => widthOf("td-head", ...parts(l), h("div", { class: "td-grow" })) + (j < at ? SLACK : 0));
    const fit = (room) => needs.findIndex((n) => n <= room);
    let next = ck ? fit(w - ck) : -1;
    if (next < 0) next = fit(w);   // 시계와 함께 못 놓으면 시계가 다음 줄로
    if (next < 0) next = LEVELS.length - 1;
    if (next !== at) { at = next; compose(LEVELS[at]); }
    moved();
  }

  const ro = new ResizeObserver(arrange);
  compose(LEVELS[at]);
  ro.observe(root);
  document.addEventListener("hub:panes", arrange);   // 탭을 다른 칸으로 옮김(폭이 같으면 크기로는 알 수 없다)
  return { arrange, level: () => LEVELS[at], dispose() { ro.disconnect(); document.removeEventListener("hub:panes", arrange); } };
}
