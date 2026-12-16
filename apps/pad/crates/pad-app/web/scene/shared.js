// 원본: OdysseySelector 2973f202 webapp/ui/shared.js 중 md-scene 이 쓰는 여섯 이름(LitElement·html·css·baseStyles·define·tok)만 — baseStyles·define 은 내용 그대로.
// 고친 곳: Lit 경로, tok 이 패드 전역(:root)에 없는 값을 장면 그릇(.pad-scene3d, scene.css)에서 읽음.
import { LitElement, html, css } from "../vendor/lit/lit-all.min.js";

export { LitElement, html, css };

/** 토큰 숫자 읽기. 예) tok("scene-fov") → 40 (px 단위는 떼고 숫자만). :root 에 없으면 장면 그릇에서 읽는다. */
export function tok(name) {
  const read = (el) => parseFloat(getComputedStyle(el).getPropertyValue("--" + name).trim());
  let n = read(document.documentElement);
  if (!Number.isFinite(n)) {
    const host = document.querySelector(".pad-scene3d");
    if (host) { n = read(host); }
  }
  return Number.isFinite(n) ? n : 0;
}

/** 모든 부품이 쓰는 바탕 CSS(단추 초기화, 초점 고리, 배지, 숫자 모양). */
export const baseStyles = css`
  :host {
    display: block;
    box-sizing: border-box;
    font-family: var(--font);
    font-size: var(--fs-body);
    font-weight: var(--fw-regular);
    line-height: var(--lh-body);
    color: var(--text);
    word-break: keep-all;
    overflow-wrap: break-word;
  }
  :host([hidden]) { display: none; }
  *, *::before, *::after { box-sizing: inherit; }
  button, input {
    font: inherit;
    color: inherit;
    margin: 0;
    -webkit-tap-highlight-color: transparent;
  }
  button { background: var(--card); border: var(--hair) solid var(--border-strong); border-radius: var(--r-btn); padding: 0; cursor: pointer; touch-action: manipulation; }
  :focus-visible { outline: var(--hair) solid var(--primary); outline-offset: var(--hair); }
  /* 콤보박스(md-chips·md-segmented 의 긴 묶음, 참고처: Material Design 3 outlined 드롭다운) */
  select.combo {
    display: block; width: 100%; max-width: var(--layout-column); min-height: var(--tap);
    padding: 0 var(--sp-4); margin: 0; font: inherit; font-weight: var(--fw-semi); color: var(--text);
    background: var(--input); border: var(--hair) solid var(--border-strong); border-radius: var(--r-btn);
    cursor: pointer; touch-action: manipulation; text-overflow: ellipsis;
  }
  button:hover { background: var(--hover); }
  ::selection { background: var(--checked); }
  .ico { width: 1.25em; height: 1.25em; flex: none; }
  .num { font-variant-numeric: tabular-nums; }
  .badge {
    display: inline-flex;
    align-items: center;
    gap: var(--sp-1);
    padding: var(--sp-1) var(--sp-3);
    border-radius: var(--r-pill);
    font-size: var(--fs-small);
    font-weight: var(--fw-semi);
    line-height: var(--lh-tight);
    white-space: nowrap;
  }
  .badge.ok { color: var(--ok-ink); background: var(--ok-bg); }
  .badge.warn { color: var(--warn-ink); background: var(--warn-bg); }
  .badge.error { color: var(--error-ink); background: var(--error-bg); }
  .badge.info { color: var(--primary-ink); background: var(--primary-bg); }
  @media (prefers-reduced-motion: reduce) { * { animation: none !important; transition: none !important; } }
`;

/** 부품 이름 규칙: md-<이름>. 같은 이름을 두 번 등록하면 건너뛴다. */
export function define(tag, ctor) {
  if (!customElements.get(tag)) { customElements.define(tag, ctor); }
}
