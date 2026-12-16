// 바로가기 — 끌어 옮기기(원본 `_pointer_tick`·`_pointer_drop`·`drop_on_tile`·`drop_on_category`·`drop_category`). 틀의 탭 끌기(tabs.js)처럼 포인터 이벤트로 직접 한다.
// 6px 이상 움직여야 끌기이고, Esc 면 취소, 끌고 난 직후의 클릭은 눌림으로 치지 않는다(원본 `_pointer_suppress_until`).
import { h } from "../../dom.js";

const MOVE_MIN = 6;

/** 놓은 자리 판정 — 순수 함수(시험이 직접 부른다). tiles: [{ci, ii, id, rect:{l,t,r,b}}] 같은 보이는 타일, cats: [{ci, top}] 위에서 아래, bodyBottom, ids: 끄는 버튼 id들, cols(ci)→열 수.
 *  → { kind: "tile", ci, beforeId } | { kind: "cat", ci } | null. 원본: 타일 위면 그 앞(열 1개면 y 가운데, 아니면 x 가운데) 또는 뒤, 카테고리 빈 곳·머리글이면 그 끝 */
export function dropTarget(pt, tiles, cats, bodyBottom, ids, cols, nextOf) {
  const hit = tiles.find((t) => pt.x >= t.rect.l && pt.x < t.rect.r && pt.y >= t.rect.t && pt.y < t.rect.b);
  if (hit) {
    if (ids.includes(hit.id)) return null;
    const one = cols(hit.ci) === 1;
    const before = one ? pt.y < (hit.rect.t + hit.rect.b) / 2 : pt.x < (hit.rect.l + hit.rect.r) / 2;
    return { kind: "tile", ci: hit.ci, beforeId: before ? hit.id : nextOf(hit.ci, hit.ii, ids) };
  }
  return catAt(pt.y, cats, bodyBottom);
}

/** 카테고리 영역 — 상자 위에서 다음 상자 위까지(마지막은 본문 바닥까지) */
export function catAt(y, cats, bodyBottom) {
  for (let k = 0; k < cats.length; k++) {
    const end = k + 1 < cats.length ? cats[k + 1].top : bodyBottom;
    if (y >= cats[k].top && y < end) return { kind: "cat", ci: cats[k].ci };
  }
  return null;
}

/** body: 타일·머리글을 품은 요소. sc: 제어기(item·sel·cols·move 들). */
export function attachDrag(sc, body) {
  let src = null, ghost = null, mark = null;
  const st = sc.drag;   // { active }
  st.active = false;

  const rectOf = (el) => { const r = el.getBoundingClientRect(); return { l: r.left, t: r.top, r: r.right, b: r.bottom }; };
  function geometry() {
    const tiles = [...body.querySelectorAll(".sc-tile[data-id]")].map((e) => ({ ci: +e.dataset.ci, ii: +e.dataset.ii, id: e.dataset.id, rect: rectOf(e), el: e }));
    const cats = [...body.querySelectorAll(".sc-cat")].map((e) => ({ ci: +e.dataset.ci, top: e.getBoundingClientRect().top }));
    return { tiles, cats, bottom: Math.max(body.getBoundingClientRect().bottom, ...cats.map((c) => c.top)) };
  }
  const dragIds = () => {
    const id = src.id;
    const picked = sc.edit && sc.selected.size ? sc.selList().map(([c, i]) => sc.item(c, i)?.id).filter(Boolean) : [];
    return picked.includes(id) ? picked : [id];
  };
  const nextOf = (ci, ii, ids) => {
    const items = sc.data.categories[ci]?.items || [];
    for (let k = ii + 1; k < items.length; k++) if (!ids.includes(items[k].id)) return items[k].id;
    return null;
  };
  function targetAt(x, y) {
    const g = geometry();
    if (src.type === "cat") return catAt(y, g.cats, g.bottom);
    return dropTarget({ x, y }, g.tiles, g.cats, g.bottom, dragIds(), (ci) => sc.colsOf(ci), nextOf);
  }

  function clearMark() { mark?.remove(); mark = null; }
  function showMark(t, x, y) {
    clearMark();
    if (!t) return;
    const g = geometry();
    if (src.type === "cat") {
      const c = body.querySelector(`.sc-cat[data-ci="${t.ci}"]`);
      if (!c) return;
      const r = c.getBoundingClientRect();
      mark = h("div", { class: "sc-dropmark t-shortcuts h", style: { left: r.left + "px", top: r.top - 2 + "px", width: r.width + "px", height: "3px" } });
    } else if (t.kind === "tile") {
      const hit = g.tiles.find((q) => x >= q.rect.l && x < q.rect.r && y >= q.rect.t && y < q.rect.b);
      const r = hit?.rect;
      if (!r) return;
      const left = t.beforeId === hit.id;
      mark = h("div", { class: "sc-dropmark t-shortcuts", style: { left: (left ? r.l - 5 : r.r + 3) + "px", top: r.t + "px", width: "3px", height: r.b - r.t + "px" } });
    } else {
      const c = body.querySelector(`.sc-cat[data-ci="${t.ci}"]`);
      if (!c) return;
      const r = c.getBoundingClientRect();
      mark = h("div", { class: "sc-dropmark t-shortcuts cat", style: { left: r.left + "px", top: r.top + "px", width: r.width + "px", height: r.height + "px" } });
    }
    document.body.append(mark);
  }

  function finish(cancel, x, y) {
    document.removeEventListener("pointermove", onMove, true);
    document.removeEventListener("pointerup", onUp, true);
    document.removeEventListener("pointercancel", onCancel, true);
    document.removeEventListener("keydown", onKey, true);
    const s = src, moved = st.active, go = !!(s && moved && !cancel);
    const t = go ? targetAt(x, y) : null;
    const ids = go && s.type === "tile" ? dragIds() : [];
    src = null;
    ghost?.remove(); ghost = null; clearMark();
    st.active = false;
    if (!moved) return;
    sc.suppressClick();
    if (!t) return;
    if (s.type === "cat") sc.dropCategory(s.ci, t.ci);
    else sc.dropButtons(ids, t.ci, t.kind === "tile" ? t.beforeId : null);
  }
  const onMove = (e) => {
    if (!src) return;
    if (!st.active) {
      if (Math.max(Math.abs(e.clientX - src.x), Math.abs(e.clientY - src.y)) < MOVE_MIN) return;
      st.active = true;
      sc.tips.hide();
      const n = src.type === "tile" ? dragIds().length : 1;
      ghost = h("div", { class: "sc-ghost t-shortcuts" }, h("b", { text: src.name }), n > 1 ? h("small", { text: `외 ${n - 1}개` }) : null);
      document.body.append(ghost);
    }
    ghost.style.left = e.clientX + 12 + "px";
    ghost.style.top = e.clientY + 12 + "px";
    showMark(targetAt(e.clientX, e.clientY), e.clientX, e.clientY);
  };
  const onUp = (e) => finish(false, e.clientX, e.clientY);
  const onCancel = (e) => finish(true, e.clientX, e.clientY);
  const onKey = (e) => { if (e.key === "Escape" && src) { e.preventDefault(); e.stopPropagation(); finish(true, 0, 0); } };

  body.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || src) return;
    const tile = e.target.closest(".sc-tile[data-id]");
    const cat = e.target.closest(".sc-cat-name");
    if (!tile && !cat) return;
    src = tile
      ? { type: "tile", id: tile.dataset.id, ci: +tile.dataset.ci, ii: +tile.dataset.ii, name: sc.item(+tile.dataset.ci, +tile.dataset.ii)?.name ?? "", x: e.clientX, y: e.clientY }
      : { type: "cat", ci: +cat.closest(".sc-cat").dataset.ci, name: sc.data.categories[+cat.closest(".sc-cat").dataset.ci]?.name ?? "", x: e.clientX, y: e.clientY };
    st.active = false;
    document.addEventListener("pointermove", onMove, true);
    document.addEventListener("pointerup", onUp, true);
    document.addEventListener("pointercancel", onCancel, true);
    document.addEventListener("keydown", onKey, true);
  });
  return () => { finish(true, 0, 0); };
}
