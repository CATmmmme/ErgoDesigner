// 설정 창 쪽 작은 부품 — 모달 틀·한 줄·확인 칸·상태 글. 규칙은 모두 Rust(drawbom-core)에 있고 여기는 그리기만 한다.
import { h, isImeKeyEvent } from "../dom.js";
import { leaveModal } from "../motion.js";

/** 모달 — dialog() 와 같은 틀(.scrim > .dialog)이지만 단추·본문을 직접 바꿀 수 있다(안에서 비동기 일을 하며 열려 있어야 할 때).
 *  { title, cls, onEsc } → { scrim, dlg, body, foot, close(value), done(Promise) }. Esc 는 맨 위 모달만 받는다. */
export function modal({ title, cls = "", onEsc = null }) {
  let finish;
  const done = new Promise((r) => { finish = r; });
  const body = h("div", { class: "db" });
  const foot = h("div", { class: "df" });
  const dlg = h("div", { class: `dialog ${cls}`.trim(), role: "dialog", "aria-modal": "true", "aria-label": title, "data-motion": "pop" }, h("h2", { text: title }), body, foot);
  const scrim = h("div", { class: "scrim", "data-motion": "fade" }, dlg);
  const prev = document.activeElement;
  const close = (v = null) => {
    document.removeEventListener("keydown", onKey, true);
    leaveModal(scrim);
    if (prev && prev.focus) prev.focus();
    finish(v);
  };
  const onKey = (e) => {
    if (isImeKeyEvent(e)) return;
    if (e.key !== "Escape" || [...document.querySelectorAll(".scrim")].pop() !== scrim) return;
    e.preventDefault(); e.stopPropagation();
    if (onEsc) onEsc(close); else close(null);
  };
  document.addEventListener("keydown", onKey, true);
  document.body.append(scrim);
  return { scrim, dlg, body, foot, close, done };
}

export const btn = (text, onclick, { pri = false, cls = "" } = {}) => h("button", { type: "button", class: `btn${pri ? " pri" : ""} ${cls}`.trim(), text, onclick });
export const hint = (text) => h("div", { class: "set-hint", text });
export const heading = (text) => h("div", { class: "set-h", text });
export const note = (text) => h("div", { class: "set-note", text });

/** 켬·끔 칸 — { el, input }. onChange(checked) */
export function check(label, value, onChange, { cls = "" } = {}) {
  const input = h("input", { type: "checkbox" });
  input.checked = !!value;
  input.addEventListener("change", () => onChange && onChange(input.checked));
  return { el: h("label", { class: `chk ${cls}`.trim() }, input, h("span", { text: label })), input };
}

/** 한 줄 — 앞 이름 + 자식들 */
export const line = (label, ...kids) => h("div", { class: "set-line" }, label ? h("span", { class: "set-lbl", text: label }) : null, ...kids);

/** 상태 글 한 줄 — say(text, level: ""|ok|warn|error) */
export function status() {
  const el = h("div", { class: "conf-msg set-status", role: "status" });
  return { el, say(text, level = "") { el.textContent = text || ""; el.dataset.level = level; } };
}

export const select = (items, value, onChange, label) => {
  const el = h("select", { class: "input sel", "aria-label": label || "선택" }, ...items.map((it) => h("option", { value: it.key, text: it.label })));
  el.value = value;
  el.addEventListener("change", () => onChange(el.value));
  return el;
};
