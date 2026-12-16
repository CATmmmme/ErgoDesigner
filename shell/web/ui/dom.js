// 설정·찾기 화면이 같이 쓰는 작은 DOM 도우미(R0714). 글은 늘 textContent 로 — 폰 카드·에이전트가 쓴 글이 HTML 로 읽히지 않게 한다. 의존성 없음.
/** el("button", {class:"primary", onclick: f, "aria-label": "x"}, "글", 자식…) — on* 은 이벤트, class·data-*·그 밖은 속성. false·null 은 건너뛴다. */
export function el(tag, attrs, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v === false || v == null) continue;
    if (k.startsWith("on") && typeof v === "function") e.addEventListener(k.slice(2), v);
    else if (k === "class") e.className = v;
    else if (v === true) e.setAttribute(k, "");
    else e.setAttribute(k, String(v));
  }
  add(e, kids);
  return e;
}
function add(e, kids) {
  for (const k of kids.flat(Infinity)) {
    if (k === false || k == null) continue;
    e.append(k instanceof Node ? k : document.createTextNode(String(k)));
  }
}
/** 자식을 통째로 바꾼다 */
export function fill(e, ...kids) {
  e.replaceChildren();
  add(e, kids);
  return e;
}
export const $ = (id) => document.getElementById(id);
/** 월-일 시:분(로컬) — 없으면 빈 글 */
export function when(iso) {
  const d = iso ? new Date(iso) : null;
  if (!d || Number.isNaN(d.getTime())) return "";
  const p = (n) => String(n).padStart(2, "0");
  return `${p(d.getMonth() + 1)}-${p(d.getDate())} ${p(d.getHours())}:${p(d.getMinutes())}`;
}
export function bytes(n) {
  if (n < 1024) return `${n} B`;
  if (n < 1024 * 1024) return `${(n / 1024).toFixed(1)} KB`;
  return `${(n / 1024 / 1024).toFixed(1)} MB`;
}
/** 지우기 같은 되돌리기 어려운 단추 — 한 번 누르면 그 자리에서 '정말?' 두 단추로 바뀐다(대화 상자 없이) */
export function sure(label, run, { cls = "", ask = "정말요?", yes = label } = {}) {
  const box = el("span", { class: "sure" });
  const show = () => fill(box, el("button", { type: "button", class: cls, onclick: () => fill(box, el("span", { class: "muted" }, ask), el("button", { type: "button", class: "danger", onclick: run }, yes), el("button", { type: "button", onclick: show }, "아니요")) }, label));
  show();
  return box;
}
