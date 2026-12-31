// 한 줄 도구 막대 — 도구 줄은 칸이 좁아도 줄을 바꾸지 않는다(사용자 2026-12-30 "다른 곳도 괜히 두 줄 만들지 않게"). 검색칸처럼 줄어드는 것이 먼저 최소 폭까지 줄고,
// 그래도 모자라면 덜 쓰는 것부터 [⋯] 안으로(그 도구에 뜨는 메뉴가 이미 있으면 그 안으로) 옮긴다. 없애는 것은 없다 — 같은 요소를 옮기므로 누르기·체크·고른 값이 그대로다.
// 새 도구 줄은 이것으로 만들고 tests/web/one_line_check.mjs 의 LINES 에 넣는다. 할 일 관리의 머리 줄은 시계와 자리를 다투므로 따로 있다(tools/todo/bar.js).
import { h } from "./dom.js";
import { makePop } from "./pop_menu.js";

/**
 * oneLine(ctx, row, { fold, pop, root, title })
 *   row = 가로 줄(자식이 곧 항목) · fold = 접는 차례(먼저 접는 것부터) — 여기 없는 자식은 늘 줄에 남는다 · pop = 접힌 것을 담을 뜨는 메뉴(없으면 줄 끝에 [⋯] 를 만든다)
 *   root = [⋯] 창이 붙는 도구 뿌리(pop 이 없을 때) · title = [⋯] 창 제목 · sm = 작은 단추 줄
 *   줄어드는 자식 = CSS 에 `flex-shrink` 와 px 로 정해지는 `min-width` 가 있는 것(그 최소 폭으로 셈한다). `--fit: <글자 수(em)>` 를 주면 그만큼은 남도록 다른 것을 먼저 접는다
 * → { arrange(), setFold(목록) — 항목이 새로 그려졌을 때, dispose() }
 */
export function oneLine(ctx, row, { fold, pop = null, root = null, title = "더 보기", sm = false }) {
  const slot = h("div", { class: "row-folded", hidden: true });
  const own = pop ? null : makePop(ctx, { root, title, text: "⋯", plain: true, body: [slot] });
  if (pop) pop.el.querySelector(".pop-body").append(slot); else { own.btn.setAttribute("aria-label", title); own.btn.hidden = true; own.btn.classList.toggle("sm", sm); row.append(own.btn); }
  const btn = (pop || own).btn;
  row.classList.add("one-line");
  let items = [], n = 0;   // items = [{ el, at(줄에서의 자리) }] 접는 차례대로 · n = 앞에서부터 접은 수

  const shown = (e) => e.getClientRects().length > 0;
  /** 줄에 있는 자식이 적어도 차지하는 폭 */
  const least = (e) => { const s = getComputedStyle(e), fit = parseFloat(s.getPropertyValue("--fit")); return fit ? fit * parseFloat(s.fontSize) : parseFloat(s.flexShrink) > 0 && s.minWidth.endsWith("px") ? parseFloat(s.minWidth) : e.getBoundingClientRect().width; };
  /** 접혀 있는 항목들이 줄에 있다면 차지할 폭 — 사본을 잠깐 놓아 잰다 */
  function foldedWidths() {
    const out = new Map();
    if (!n) return out;
    const probe = row.cloneNode(false), copies = items.slice(0, n).map(({ el }) => [el, el.cloneNode(true)]);
    probe.classList.add("row-probe"); probe.setAttribute("aria-hidden", "true"); probe.removeAttribute("id");
    probe.append(...copies.map(([, c]) => c));
    row.parentElement.append(probe);
    for (const [el, c] of copies) out.set(el, shown(c) ? least(c) : null);
    probe.remove();
    return out;
  }

  function move(want) {
    const had = document.activeElement;
    while (n < want) { const { el } = items[n++]; const next = [...slot.children].find((x) => order(x) > order(el)); slot.insertBefore(el, next || null); }
    while (n > want) { const { el, at } = items[--n]; at.after(el); }
    if (had && had !== document.activeElement && row.contains(had)) had.focus({ preventScroll: true });
  }
  /** 줄에서의 차례 — 접힌 것도 줄에서 보던 차례대로 놓는다 */
  const order = (el) => [...row.childNodes].indexOf(items.find((i) => i.el === el).at);

  function arrange() {
    if (!row.isConnected || !shown(row)) return;   // 뒤에 있는 탭·접힌 칸 — 보이게 되면 크기가 생겨 다시 불린다
    const s = getComputedStyle(row), gap = parseFloat(s.columnGap) || 0;
    const room = row.clientWidth - parseFloat(s.paddingLeft) - parseFloat(s.paddingRight) + 0.5;
    const foldable = new Set(items.map((i) => i.el)), folded = foldedWidths();
    const fixed = [...row.children].filter((e) => !foldable.has(e) && e !== own?.btn && shown(e)).map(least);
    const each = items.map(({ el }) => (folded.has(el) ? folded.get(el) : shown(el) ? least(el) : null));   // null = 지금은 안 쓰는 항목(hidden)
    const dots = own ? Math.max(own.btn.getBoundingClientRect().width, parseFloat(getComputedStyle(own.btn).height) || 0) : 0;
    const need = (k) => { const w = [...fixed, ...each.slice(k).filter((v) => v !== null)]; if (own && each.slice(0, k).some((v) => v !== null)) w.push(dots); return w.reduce((a, v) => a + v, 0) + Math.max(0, w.length - 1) * gap; };
    let k = 0;
    while (k < items.length && need(k) > room) k++;
    if (k !== n) move(k);
    sync();
  }
  /** 접힌 것이 있으면 [⋯] 를 보이고, 그 안에 켜 둔 것이 있으면 단추에 점을 찍는다(왜 이렇게 보이는지 한 줄에서 알 수 있게). 평소에 켜져 있는 것은 `data-quiet` 로 빼고, 단추는 `data-on` 으로 알린다 */
  function sync() {
    const any = items.slice(0, n).some(({ el }) => !el.hidden);
    slot.hidden = !any;
    if (own) { if (!any) own.close(); own.btn.hidden = !any; }
    const on = any && [...slot.querySelectorAll("input[type=checkbox], select, [data-on]")].some((e) => !e.dataset.quiet && !e.closest("[hidden]") && (e.matches("select") ? e.selectedIndex > 0 : e.checked || e.hasAttribute("data-on")));
    btn.classList.toggle("has-on", on);
  }

  const ro = new ResizeObserver(arrange);
  function setFold(list) {
    for (const { el, at } of items.slice(0, n)) if (list.includes(el)) at.after(el); else el.remove();
    for (const { at } of items) at.remove();
    n = 0;
    items = list.map((el) => { const at = document.createComment(""); el.before(at); return { el, at }; });
    ro.disconnect(); ro.observe(row);
    for (const e of row.children) if (e !== own?.btn) ro.observe(e);
    arrange();
  }
  setFold(fold);
  slot.addEventListener("change", sync);
  const dispose = () => ro.disconnect();
  ctx.onDispose(dispose);
  return { arrange, setFold, dispose };
}
