// 떠 있는 메뉴 — 단추 아래(또는 한 점)에 띄우고, 바깥을 누르거나 Esc 면 닫는다. 항목: { text, hint, mark, swatch, disabled, onClick } · "-"(가름선) · { head } (작은 제목)
import { h } from "./dom.js";
import { leave } from "./motion.js";

let cur = null;

/** 닫는다. 나가는 움직임 뒤에 치운다 — 다른 메뉴로 바꿀 때(`instant === true`)만 바로 치운다(리스너에 이벤트가 넘어와도 켜지지 않게 `=== true`) */
export function closeMenu(instant) {
  if (!cur) return;
  const { el, off } = cur;
  cur = null;
  off();
  if (instant === true) el.remove(); else leave(el, ["menu", "menu-out"]);
}

/** anchor: 요소(그 아래에 맞춰 띄움) 또는 { x, y }. opts.right 면 요소의 오른쪽 끝에 맞춘다 */
export function openMenu(anchor, items, opts = {}) {
  closeMenu(true);
  const el = h("div", { class: "menu", role: "menu", tabindex: "-1", "data-motion": "menu" });
  for (const it of items) {
    if (it === "-") { el.append(h("hr")); continue; }
    if (it.head) { el.append(h("div", { class: "mh", text: it.head })); continue; }
    el.append(h("button", {
      type: "button", class: "mi" + (it.cur ? " cur" : ""), role: "menuitem", disabled: it.disabled, title: it.title,
      onclick: () => { closeMenu(); if (it.onClick) it.onClick(); },
    },
    it.swatch ? h("span", { class: "sw", style: { background: it.swatch } }) : h("span", { class: "mk", text: it.mark ? "✓" : "" }),
    h("span", { text: it.text }),
    it.hint ? h("small", { text: it.hint }) : null));
  }
  document.body.append(el);
  const r = el.getBoundingClientRect();
  const a = anchor instanceof Element ? anchor.getBoundingClientRect() : { left: anchor.x, right: anchor.x, bottom: anchor.y };
  let x = opts.right && anchor instanceof Element ? a.right - r.width : a.left;
  let y = a.bottom + 4;
  x = Math.max(8, Math.min(x, innerWidth - r.width - 8));
  if (y + r.height > innerHeight - 8) y = Math.max(8, (anchor instanceof Element ? a.top - 4 : a.bottom) - r.height);
  el.style.left = x + "px";
  el.style.top = y + "px";

  const onDown = (e) => { if (!el.contains(e.target)) closeMenu(); };
  const onKey = (e) => {
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); closeMenu(); return; }   // 메뉴만 닫는다 — 아래 대화 상자까지 닫히지 않게
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const bs = [...el.querySelectorAll(".mi:not(:disabled)")];
    if (!bs.length) return;
    const i = bs.indexOf(document.activeElement);
    bs[(i + (e.key === "ArrowDown" ? 1 : -1) + bs.length) % bs.length].focus();
  };
  const off = () => {
    document.removeEventListener("pointerdown", onDown, true);
    removeEventListener("keydown", onKey, true);
    removeEventListener("resize", closeMenu);
    removeEventListener("blur", closeMenu);
  };
  document.addEventListener("pointerdown", onDown, true);
  addEventListener("keydown", onKey, true);   // window — 대화 상자의 document 리스너보다 먼저 받는다
  addEventListener("resize", closeMenu);
  addEventListener("blur", closeMenu);
  cur = { el, off };
  el.focus();
  return el;
}

/** 이 칸 어디서든 기본 우클릭 메뉴(뒤로·새로고침 같은 브라우저 메뉴)는 막는다 — 입력칸은 복사·붙여넣기가 필요해 둔다 */
export function blockNativeContextMenu() {
  document.addEventListener("contextmenu", (e) => {
    if (!(e.target instanceof Element) || !e.target.closest("input, textarea")) e.preventDefault();
  });
}
