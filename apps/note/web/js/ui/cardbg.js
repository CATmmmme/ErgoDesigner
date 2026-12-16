// 카드 바탕 — 설정 '모양' 의 한 줄(사용자 2026-11-22 R0645 "딥만 남기고 배경 번짐도 빼줘 그걸로 최종이야").
// 번짐(canvas·종류·세기·퍼짐·칸 불투명·끄기 스위치)과 테마 고르기는 모두 뺐다 — 앱은 딥 하나이고 판은 불투명하다(css/deep.css).
// 남긴 것: 판 위 카드(홈 카드·표지 칸 등)에 얹는 바탕 진하기 하나. 저장은 이 기기 localStorage `odyssey.card` = 0~60 한 숫자 [AI 제안: 가장 단순한 저장 꼴].
// 옛 키 `odyssey.bg`·`odyssey.skin` 은 읽지도 지우지도 않는다. 기본값(15%)은 theme.css `--bgimg-card` 이고, 여기서는 사용자가 바꾼 값만 :root 에 덧씌운다(CSSOM, CSP 그대로).
import { h } from "../ui.js";

const KEY = "odyssey.card";
const PROP = "--bgimg-card";
export const CARD_MIN = 0, CARD_MAX = 60;
const root = document.documentElement;

const num = (v) => (v === null || v === "" || v === undefined || !Number.isFinite(Number(v)) ? null : Number(v));
/** 0~60 으로 잘라 맞춘 정수 */
export const clampCard = (n) => Math.min(CARD_MAX, Math.max(CARD_MIN, Math.round(n)));

export function loadCard() {
  try { const n = num(localStorage.getItem(KEY)); return n === null ? null : clampCard(n); } catch { return null; }
}
function saveCard(v) { try { if (v === null) localStorage.removeItem(KEY); else localStorage.setItem(KEY, String(v)); } catch { /* 저장 못 해도 이번 화면은 그대로 */ } }
/** 저장한 값(없으면 기본)을 :root 에 덧씌운다 */
export function applyCard(v = loadCard()) {
  if (v === null) root.style.removeProperty(PROP); else root.style.setProperty(PROP, v + "%");
}
/** CSS 기본값(덧씌운 값을 잠깐 걷고 읽는다) */
function defaultCard() {
  const was = root.style.getPropertyValue(PROP);
  root.style.removeProperty(PROP);
  const d = parseFloat(getComputedStyle(root).getPropertyValue(PROP)) || 0;
  if (was) root.style.setProperty(PROP, was);
  return d;
}

/** 화면에 적용 중인 값(저장한 값이 없으면 CSS 기본값) — 설정 탭 한 틀(shellsettings.js)이 쓴다 */
export const cardNow = () => { const v = loadCard(); return v === null ? defaultCard() : v; };
/** 설정 탭 한 틀의 바로 저장: 값을 0~60 으로 맞춰 적용·기억한다. null 은 [기본값](기억한 값을 지운다) */
export function setCard(v) {
  const n = v === null ? null : clampCard(Number(v));
  saveCard(n);
  applyCard(n);
}

/** 설정 창 '모양' 의 카드 바탕 한 줄 — 미닫이 + 숫자 칸(1 단위·직접 입력·범위 밖은 잘라 맞춤) + 기본값.
 *  돌려줌: { el, save(), revert() } — 저장 누르면 save, 취소·Esc 면 revert */
export function cardSettings() {
  const saved = loadCard();
  let draft = saved;
  const range = h("input", { type: "range", class: "bg-range set-card", min: CARD_MIN, max: CARD_MAX, step: 1, "aria-label": "카드 바탕" });
  const field = h("input", { type: "number", class: "input bg-num set-card-n", min: CARD_MIN, max: CARD_MAX, step: 1, inputmode: "numeric", "aria-label": "카드 바탕 숫자" });
  const reset = h("button", { type: "button", class: "btn set-card-reset", text: "기본값" });
  const show = () => {
    const v = draft === null ? defaultCard() : draft;
    range.value = String(v); field.value = String(v);
    range.style?.setProperty?.("--rng", `${((v - CARD_MIN) / (CARD_MAX - CARD_MIN)) * 100}%`); // 미닫이 채운 부분(css/deep.css)
  };
  const set = (v) => { draft = v; applyCard(v); show(); };
  range.addEventListener("input", () => set(clampCard(Number(range.value))));
  // 숫자 칸: 치는 동안은 범위 안의 값만 따라가고, 칸을 떠나거나 Enter 면 잘라 맞춰 다시 적는다. 화살표·휠은 브라우저가 1 단위
  field.addEventListener("input", () => { const n = num(field.value); if (n !== null) { draft = clampCard(n); applyCard(draft); range.value = String(draft); } });
  field.addEventListener("change", () => { const n = num(field.value); set(n === null ? draft : clampCard(n)); });
  reset.addEventListener("click", () => set(null));
  show();
  const knob = h("label", { class: "bg-knob" }, h("span", { class: "bg-name", text: "카드 바탕" }), range, field, h("span", { class: "bg-unit small", text: "%" }));
  const hint = h("span", { class: "small muted", text: "이 기기에 기억해요. 내보내기·인쇄에는 들어가지 않아요." });
  const el = h("div", { class: "field bg-settings" }, knob, h("div", { class: "row bg-foot" }, reset, hint));
  return {
    el,
    save() { saveCard(draft); applyCard(draft); },
    revert() { applyCard(saved); },
  };
}

applyCard();
