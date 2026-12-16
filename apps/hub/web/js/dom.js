// 작은 DOM 도우미 — 번들러가 없어 직접 쓴다. h("button", { class: "btn", text: "열기", onclick: fn }, 자식…)
// 주의: 화면 CSP 가 인라인 style 속성을 막는다 — 모양은 CSS 파일의 class 로, 값이 계산되는 것만 style: { 속성: 값 } 객체(CSSOM)로 준다.

/** 요소 만들기: class·text·on<이벤트>·style(객체)·data-*·그 밖은 속성. 자식은 노드·글자·null(건너뜀) */
export function h(tag, attrs, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v === undefined || v === null || v === false) continue;
    if (k === "class") el.className = v;
    else if (k === "text") el.textContent = v;
    else if (k === "style" && typeof v === "object") for (const [p, x] of Object.entries(v)) p.startsWith("--") ? el.style.setProperty(p, x) : (el.style[p] = x); // 글자 속성 style 은 CSP(style-src 'self')가 막는다 — CSSOM 으로. 사용자 정의 속성(--lab 등)은 대입이 안 먹어 setProperty
    else if (k.startsWith("on") && typeof v === "function") el.addEventListener(k.slice(2), v);
    else el.setAttribute(k, v === true ? "" : v);
  }
  for (const c of kids.flat()) if (c !== null && c !== undefined && c !== false) el.append(c);
  return el;
}

export const $ = (sel, root = document) => root.querySelector(sel);

/** 모달 대화 상자(.scrim)가 떠 있는가 — 되돌리기·단축키가 대화 상자 뒤 탭으로 새지 않게(원본 widgets.modal_open) */
export const modalOpen = () => !!document.querySelector(".scrim");
/** 입력기(한글 등) 조합 중에 눌린 키인가 — 입력칸의 Enter·Esc 처리는 맨 앞에서 이 값이면 넘긴다(조합을 확정하는 Enter 가 저장·전송으로 새지 않게, 감싸는 훅은 두지 않는다) */
export const isImeKeyEvent = (e) => !!(e && (e.isComposing || e.keyCode === 229));
/** 입력 칸에 초점이 있는가(단축키를 건너뛸 때). textOnly = 체크박스·라디오·단추와 select·contenteditable 은 입력으로 안 침 */
export const typing = (el = document.activeElement, { textOnly = false } = {}) => {
  if (!el) return false;
  if (textOnly) return (el.tagName === "INPUT" && !["checkbox", "radio", "button"].includes(el.type)) || el.tagName === "TEXTAREA";
  return el.tagName === "INPUT" || el.tagName === "TEXTAREA" || el.tagName === "SELECT" || !!el.isContentEditable;
};

/** 고정 글(우리가 쓴 상수) 그림 표식을 요소로 — 사용자 글자는 절대 넣지 않는다 */
export function icon(markup) {
  const s = document.createElement("span");
  s.className = "ico";
  s.innerHTML = markup;
  return s;
}

export const ICON = Object.freeze({
  pin: '<svg width="12" height="12" viewBox="0 0 12 12" fill="currentColor" aria-hidden="true"><path d="M4 1h4l-.5 3.3L9.6 6.4v1.1H6.6V11L6 11.9 5.4 11V7.5H2.4V6.4l2.1-2.1z"/></svg>',
  top: '<svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" aria-hidden="true"><rect x="1" y="3.5" width="7.5" height="7.5" rx="1.5"/><path d="M4 1.2h5.3a1.5 1.5 0 0 1 1.5 1.5V8"/></svg>',
  newwin: '<svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="1.2" aria-hidden="true"><rect x="1" y="3" width="8" height="8" rx="1.5"/><path d="M5 1h6v6M11 1 6.5 5.5"/></svg>',
  min: '<svg viewBox="0 0 10 10" aria-hidden="true"><path d="M0 5.5h10"/></svg>',
  max: '<svg viewBox="0 0 10 10" aria-hidden="true"><rect x="0.5" y="0.5" width="9" height="9"/></svg>',
  restore: '<svg viewBox="0 0 10 10" aria-hidden="true"><rect x="0.5" y="2.5" width="7" height="7"/><path d="M2.5 2.5V0.5h7v7h-2"/></svg>',
  close: '<svg viewBox="0 0 10 10" aria-hidden="true"><path d="M0.5 0.5l9 9M9.5 0.5l-9 9"/></svg>',
});

const nextFrame = () => new Promise((r) => requestAnimationFrame(() => r()));
export const frames = async (n) => { for (let i = 0; i < n; i++) await nextFrame(); };
