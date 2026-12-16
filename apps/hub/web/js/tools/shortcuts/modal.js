// 바로가기 전용 모달 — 틀의 dialog() 는 단추를 누르면 무조건 닫혀서, [저장] 이 입력 검사에 걸리면 창을 그대로 둬야 하는 편집 창(원본 `_open_dialog`)에 못 쓴다.
// 같은 `.scrim`·`.dialog` 모양을 쓰고, 단추 처리기가 false 를 돌려주면 닫지 않는다. Esc = 취소, Enter = 기본 단추(여러 줄 입력칸·단추 위에서는 제외).
import { h, isImeKeyEvent } from "../../dom.js";
import { leaveModal } from "../../motion.js";

/** 떠 있는 모달(틀의 dialog 포함)이 있는가 — 되돌리기 키·파일 바뀜 살피기가 이 사이엔 쉰다(원본 widgets.modal_open) */

/** { title, body, buttons:[{text, pri, onClick(ev)→false 면 안 닫음}], wide, cls } → { el, close(), msg(text, level), hide(on) } */
export function openModal({ title, body, buttons, wide = false, cls = "", onCancel = null }) {
  const prev = document.activeElement;
  const msgEl = h("div", { class: "sc-msg", role: "status" });
  const btns = buttons.map((b) => h("button", { type: "button", class: "btn" + (b.pri ? " pri" : ""), text: b.text, onclick: async () => { if ((await b.onClick?.()) !== false) close(); } }));
  const dlg = h("div", { class: "dialog" + (wide ? " wide" : "") + (cls ? " " + cls : ""), role: "dialog", "aria-modal": "true", "aria-label": title, "data-motion": "pop" },
    h("h2", { text: title }),
    h("div", { class: "db sc-db" }, body),
    msgEl,
    h("div", { class: "df" }, ...btns));
  const scrim = h("div", { class: "scrim t-shortcuts", "data-motion": "fade" }, dlg);
  const primary = btns[buttons.findIndex((b) => b.pri)] || null;
  let closed = false;
  function close() {
    if (closed) return;
    closed = true;
    document.removeEventListener("keydown", onKey, true);
    leaveModal(scrim);
    if (prev && prev.focus && document.contains(prev)) prev.focus();
  }
  const onKey = (e) => {
    if (scrim.hidden || isImeKeyEvent(e)) return;
    if (e.key === "Escape") {
      if (document.querySelector(".menu")) return;   // 떠 있는 메뉴가 먼저 닫힌다
      e.preventDefault(); e.stopPropagation(); close(); onCancel?.();
    } else if (e.key === "Enter" && primary && !e.target.dataset?.enter && !(e.target instanceof HTMLTextAreaElement) && !(e.target instanceof HTMLButtonElement) && !(e.target instanceof HTMLSelectElement)) {
      e.preventDefault(); primary.click();
    }
  };
  document.addEventListener("keydown", onKey, true);
  document.body.append(scrim);
  (dlg.querySelector("input:not([disabled]), textarea") || primary || btns[0])?.focus();
  return {
    el: dlg,
    close,
    /** 안내 줄(KIND_HINTS·오류·경고) — level: "" | ok | warn | error */
    msg(text, level = "") { msgEl.textContent = text; msgEl.className = "sc-msg " + level; },
    /** 아이콘 고르기 창이 열린 동안 편집 창을 감춘다(원본: 편집 창은 숨기고 [저장] 때만 아이콘 반영) */
    hide(on) { scrim.hidden = on; },
  };
}

/** 글 칸 하나·안내 줄을 가진 묻기 — 검사에 걸리면 닫지 않고 안내를 보인다(원본 widgets.ask_fields) → 글 | null */
export function askText(title, label, value, { max = 60, validate = null, okText = "확인" } = {}) {
  return new Promise((resolve) => {
    const input = h("input", { class: "input", type: "text", value, maxlength: String(max), "aria-label": label });
    let done = false;
    const finish = (v) => { if (!done) { done = true; resolve(v); } };
    const m = openModal({
      title,
      body: h("label", { class: "fld" }, h("span", { text: label }), input),
      buttons: [
        { text: "취소", onClick: () => finish(null) },
        { text: okText, pri: true, onClick: () => { const err = validate?.(input.value); if (err) { m.msg(err, "error"); return false; } finish(input.value); return true; } },
      ],
      onCancel: () => finish(null),
    });
    input.select();
  });
}
