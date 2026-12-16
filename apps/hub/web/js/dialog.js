// 대화 상자 — 가운데에 띄우고 닫힐 때까지 값을 기다린다. Esc 는 취소(null), Enter 는 기본 단추.
import { h, isImeKeyEvent } from "./dom.js";
import { leaveModal } from "./motion.js";

const open = [];   // 떠 있는 상자들(맨 뒤가 맨 위) — Enter·Esc 는 맨 위 상자만 받는다(여럿이 떠 있을 때 키 한 번에 모두 닫히던 것, ergo-shell 결함 찾기 2회차 지적 3)

/** { title, body(노드·글), buttons:[{ text, value, pri }], wide, level, foot(본문 아래 고정 노드) } → 누른 단추의 value(Esc 면 null) */
export function dialog({ title, body, buttons, wide = false, level = "", foot = null }) {
  return new Promise((resolve) => {
    const prev = document.activeElement;
    const me = {};
    const done = (v) => { document.removeEventListener("keydown", onKey, true); const i = open.indexOf(me); if (i >= 0) open.splice(i, 1); leaveModal(scrim); if (prev && prev.focus) prev.focus(); resolve(v); };
    const btns = (buttons || [{ text: "확인", value: true, pri: true }]).map((b) =>
      h("button", { type: "button", class: "btn" + (b.pri ? " pri" : ""), text: b.text, onclick: () => done(b.value) }));
    const dlg = h("div", { class: "dialog" + (wide ? " wide" : ""), role: "dialog", "aria-modal": "true", "aria-label": title, "data-motion": "pop" },
      h("h2", { text: title }),
      h("div", { class: "db " + level }, body),
      foot,
      h("div", { class: "df" }, ...btns));
    const scrim = h("div", { class: "scrim", "data-motion": "fade" }, dlg);
    const primary = btns[(buttons || [{ pri: true }]).findIndex((b) => b.pri)] || btns[btns.length - 1];
    const onKey = (e) => {
      if (isImeKeyEvent(e) || open[open.length - 1] !== me) return;
      if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); done(null); }
      else if (e.key === "Enter" && !(e.target instanceof HTMLTextAreaElement) && !(e.target instanceof HTMLButtonElement)) { e.preventDefault(); primary.click(); }
    };
    document.addEventListener("keydown", onKey, true);
    open.push(me);
    document.body.append(scrim);
    (dlg.querySelector("input, textarea") || primary).focus();
  });
}

export const info = (title, text, level = "") => dialog({ title, body: text, level });

/** 저작권 표시 글(R0670, 사용자 2026-11-24) — `LICENSE` 저작권자 줄과 같이 고친다 */
const COPYRIGHT = "© 2026 Moon. 무상 사용 허락, 보증 없음.";

/** 남의 코드 고지가 있는 곳(R0670 뒤이음) — 배포 zip 최상위의 THIRD_PARTY_NOTICES.txt(scripts/gen_third_party.py 가 만든다) */
const NOTICES_NOTE = "남의 코드 고지: 설치 폴더의 THIRD_PARTY_NOTICES.txt";

/** 프로그램 정보 창(머리 줄 버전 단추) — 본문 아래에 표시 글과 고지 자리 두 줄을 고정해 긴 업데이트 내역에도 스크롤로 안 밀린다 */
export const aboutBox = (title, text) => dialog({ title, body: text, foot: h("div", { class: "copy-foot" },
  h("div", { class: "copy-note", text: COPYRIGHT }), h("div", { class: "copy-note", text: NOTICES_NOTE })) });

export async function confirmBox(title, text, okText = "확인") {
  return (await dialog({ title, body: text, buttons: [{ text: "취소", value: false }, { text: okText, value: true, pri: true }] })) === true;
}

/** 글자 한 줄 묻기 → 글자(취소면 null). extra: 입력칸 아래 더할 노드 */
export async function promptBox(title, label, value = "", { max = 60, extra = null, okText = "확인" } = {}) {
  const input = h("input", { class: "input", type: "text", value, maxlength: String(max), "aria-label": label });
  const v = await dialog({ title, body: h("div", { class: "col" }, h("label", { class: "fld" }, h("span", { text: label }), input), extra),
    buttons: [{ text: "취소", value: null }, { text: okText, value: true, pri: true }] });
  return v === true ? input.value : null;
}
