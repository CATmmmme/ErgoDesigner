// 앱 대표색(R0660, 사용자 2026-11-23 "사용자가 앱 내외로 이 대표컬러들을 바꿀 수 있게 해줘(배경아이콘도 같이!)").
// 색 식·견본 목록·어두운 색 거절 문구는 여기에 없다 — 설치형(Tauri)에서 Rust 명령 `app_colors` 가 일곱 색(hex)·기본색 여부·테마·밝게의 글자 포인트(ink)·견본 목록·다시 칠한 배경 아이콘 svg 를 주고,
// 이 파일은 그것을 :root 의 CSS 변수(--acc-hi·--acc-mid·--acc-lo·--acc-ink·--ghost-img)에 덮을 뿐이다(CSSOM, CSP 그대로).
// 기본색이면 덧씌운 값을 모두 걷는다 → css/deep.css 의 원래 값이 그대로(기본 모양 한 픽셀도 안 바뀜). 브라우저만으로 도는 화면(명령 없음)은 말없이 기본으로 남는다.
// 색 파일은 PC 마다 한 벌이고 런처·다른 앱과 같이 읽는다 — 창이 초점을 받을 때 Rust 가 바뀐 것을 알아채 "app-color" 로 새 값을 보낸다.
// 문서·캔버스 안의 색과 --primary-ink(링크 색)는 건드리지 않는다.
// 밝게 테마(R0662): 문서 뿌리의 data-theme 을 붙이는 자리도 여기 한 곳(setTheme)이다 — 값 표는 css/light.css.
// 테마는 색과 같은 파일(런처와 한 벌)에서 같이 읽어 applyColors 한 곳이 붙인다: 시작 때·초점 때(app-color)·설정 '테마' 줄을 누를 때.
import { h } from "../ui.js";
import { noteInvoke } from "../host.js";

const HEX = /^#[0-9a-f]{6}$/;
const VARS = ["--acc-hi", "--acc-mid", "--acc-lo", "--acc-ink", "--ghost-img"];
const THEMES = [["dark", "어둡게"], ["light", "밝게"]];
const root = document.documentElement;
let cur = null; // 마지막으로 받은 값(없으면 기본)
let theme = "dark"; // 지금 받은 테마
let held = null; // 인쇄·내보내기가 대표색·밝게를 걷어 둔 동안 { vars, theme, stale }
const views = new Set(); // 열려 있는 설정 줄 — 밖에서 색이 바뀌면(app-color) 같이 다시 그린다(R0660 W7)

/** 테마를 문서 뿌리에 붙이는 한 곳: "light"(밝게) 아니면 "dark"(어둡게, 기본). CSS 는 :root[data-theme="light"] 한 블록(css/light.css) */
export function setTheme(name) { root.dataset.theme = name === "light" ? "light" : "dark"; }

/** 대표색 덮기를 걷고 테마를 어둡게로 둔다 — 인쇄·내보내기가 화면의 대표색·밝게를 굽지 않게(내보내기·인쇄는 두 가지와 무관, R0660 W2·R0662 N1).
 *  돌려준 함수를 부르면 되돌린다(인쇄는 비동기라 afterprint 에서 부른다). 걷혀 있는 동안 applyColors 는 받은 값만 기억하고 화면에는 닿지 않다가, 되돌릴 때 그 값을 붙인다.
 *  이미 걷혀 있으면 아무것도 안 하는 함수를 준다 */
export function holdAppDefaults() {
  if (held) return () => {};
  const mine = { vars: VARS.map((v) => [v, root.style.getPropertyValue(v)]), theme: root.dataset.theme, stale: false };
  held = mine;
  for (const [v] of mine.vars) root.style.removeProperty(v);
  setTheme("dark");
  return () => {
    if (held !== mine) return;
    held = null;
    if (mine.stale) { paint(); redraw(); return; } // 걷혀 있는 동안 새 값이 왔다
    for (const [v, x] of mine.vars) if (x) root.style.setProperty(v, x);
    if (mine.theme === undefined) delete root.dataset.theme; else root.dataset.theme = mine.theme;
  };
}

/** fn 을 도는 동안만 대표색·밝게를 걷는다(동기 내보내기용) */
export function withAppDefaults(fn) {
  const release = holdAppDefaults();
  try { return fn(); } finally { release(); }
}

const tauri = () => globalThis.__TAURI__;
/** 설치형(명령이 있는 곳)인가 — 브라우저 판에서는 설정 줄도 보이지 않는다 */
export const colorAvailable = () => !!tauri()?.core?.invoke;
const valid = (c) => !!c && typeof c === "object" && [c.acc_hi, c.b, c.acc_lo].every((v) => typeof v === "string" && HEX.test(v)) && typeof c.ghost_svg === "string";
/** 배경 아이콘 svg 글 → CSS url(...) */
const ghostUrl = (svg) => `url("data:image/svg+xml;utf8,${encodeURIComponent(svg)}")`;

/** 지금 받은 값(cur·theme)을 문서 뿌리에 붙인다: 테마를 붙이고, 기본색(또는 잘못된 값)이면 덧씌운 변수를 모두 걷는다. 밝게 + 바꾼 색이면 글자·선 포인트(--acc-ink)도 Rust 가 준 값으로 덮는다 */
function paint() {
  setTheme(theme);
  for (const v of VARS) root.style.removeProperty(v);
  if (cur && !cur.is_default) {
    root.style.setProperty("--acc-hi", cur.acc_hi);
    root.style.setProperty("--acc-mid", cur.b);
    root.style.setProperty("--acc-lo", cur.acc_lo);
    root.style.setProperty("--ghost-img", ghostUrl(cur.ghost_svg));
    if (theme === "light" && HEX.test(cur.ink)) root.style.setProperty("--acc-ink", cur.ink); // 어둡게의 --acc-ink 는 --primary 그대로(덮지 않는다)
  }
}

/** 화면에 붙인 뒤 알려 줄 곳(캔버스처럼 그릴 때 CSS 변수를 읽어 칠하는 것 — 열린 그래프 다시 그리기, R0662 N2). 한 곳의 실패가 반영을 막지 않게 따로 감싼다 */
const afterPaint = [];
export function onColorsApplied(fn) { afterPaint.push(fn); }
function redraw() { for (const fn of afterPaint) { try { fn(); } catch { /* 다시 그리기 실패는 색 반영과 무관 */ } } }

/** 받은 값을 화면에 반영한다(테마·대표색을 붙이는 한 곳). 인쇄·내보내기가 걷어 둔 동안에는 값만 기억하고, 되돌릴 때 붙인다 */
export function applyColors(c) {
  const ok = valid(c);
  cur = ok ? c : null;
  theme = ok && c.theme === "light" ? "light" : "dark";
  if (held) held.stale = true; else { paint(); redraw(); }
  for (const v of views) { if (v.el.isConnected === false) views.delete(v); else v.show(); } // 열려 있는 설정 줄(떨어진 것은 뺀다)
}

/** Rust 에서 지금 값을 받는다. 명령이 없거나 실패하면 null(기본으로 남는다) */
async function loadColors() {
  const t = tauri();
  if (!t?.core?.invoke) return null;
  try { const c = await noteInvoke("app_colors"); return valid(c) ? c : null; } catch { return null; }
}

/** 시작 때 한 번 읽어 반영하고, 초점 때 Rust 가 보내는 "app-color" 를 듣는다 */
function initAppColor() {
  // 호스트(ErgoDesigner 껍데기)가 이 화면에 새 값을 곧바로 밀어 넣는 문(밝게·어둡게 공유, 2026-12-04) — 껍데기는 `eval` 로 부르고(`__setLook` 과 같은 꼴), 이 웹뷰에 이벤트 듣기 권한을 따로 주지 않는다. 단독판은 부르는 이가 없다
  globalThis.__setAppColors = (c) => applyColors(c);
  loadColors().then((c) => { if (c) applyColors(c); });
  try { Promise.resolve(tauri()?.event?.listen?.("app-color", (e) => applyColors(e && e.payload))).catch(() => {}); } catch { /* 듣지 못해도 시작 때 값은 이미 적용 */ }
}

/** 설정 탭 한 틀(shellsettings.js)이 읽는 지금 대표색: {b, swatches, isDefault} — 아직 못 받았으면 null */
export function accentState() {
  if (!valid(cur)) return null;
  return { b: cur.b, swatches: (Array.isArray(cur.swatches) ? cur.swatches : []).filter((x) => HEX.test(x)), isDefault: !!cur.is_default };
}
/** 설정 탭 한 틀의 바로 저장: 대표색 하나를 고른다(null = 기본). 어두운 색 거절 글은 Rust 가 준 그대로 던진다 */
export async function setAccent(hex) { applyColors(await noteInvoke("app_color_set", { hex })); }

/** 설정 '모양' 의 '대표색' 한 줄 — 견본 8개 + 자유 색(<input type=color>) + 기본값. 고르면 바로 저장하고 반영한다(저장·취소 단추와 무관).
 *  돌려줌: { el } */
export function colorSettings() {
  const msg = h("span", { class: "small muted app-color-msg", role: "status", text: "" });
  const sw = h("div", { class: "color-swatches" });
  let swatches = []; // 견본 단추 — 목록은 Rust 가 준다(앱 다섯 기본색 + 셋). 목록이 달라질 때만 다시 만든다
  let built = null;
  const build = (list) => {
    if (list.join() === built) return;
    built = list.join();
    swatches = list.map((hex) => {
      const b = h("button", { type: "button", class: "color-swatch", "aria-label": `대표색 ${hex}`, title: hex, "aria-pressed": "false" });
      b.style.setProperty("--sw", hex);
      b.addEventListener("click", () => choose(hex));
      return b;
    });
    sw.replaceChildren(...swatches, free);
  };
  const free = h("input", { type: "color", class: "bg-color set-instant set-app-color", "aria-label": "대표색 직접 고르기" });
  const reset = h("button", { type: "button", class: "btn set-app-color-reset", text: "기본값" });
  const show = () => {
    const list = Array.isArray(cur?.swatches) ? cur.swatches.filter((x) => HEX.test(x)) : [];
    build(list);
    const now = cur ? cur.b : list[0] || free.value;
    free.value = now;
    swatches.forEach((b, i) => b.setAttribute("aria-pressed", String(list[i] === now)));
  };
  async function choose(hex) {
    msg.textContent = "";
    try {
      const c = await noteInvoke("app_color_set", { hex });
      applyColors(c); // 열려 있는 설정 줄(이 줄 포함)이 따라 그려진다
    } catch (e) {
      msg.textContent = typeof e === "string" ? e : "색을 바꾸지 못했어요."; // 어두운 색의 거절 글은 Rust 가 준 그대로
      show(); // 거절된 색은 되돌려 보인다
    }
  }
  free.addEventListener("change", () => choose(free.value));
  reset.addEventListener("click", () => choose(null));
  show();
  const el = h("div", { class: "field bg-settings app-color-settings" }, sw, h("div", { class: "row bg-foot" }, reset, msg));
  views.add({ el, show });
  return { el };
}

/** 설정 '모양' 의 '테마' 한 줄 — 어둡게·밝게 둘 가운데 고른다(지금 값이 눌린 모양). 누르면 바로 저장하고 반영한다(저장·취소 단추와 무관, 대표색 줄과 같은 꼴).
 *  돌려줌: { el } */
export function themeSettings() {
  const msg = h("span", { class: "small muted app-color-msg app-theme-msg", role: "status", text: "" });
  const btns = THEMES.map(([id, label]) => {
    const b = h("button", { type: "button", class: "chip set-instant set-app-theme", "aria-pressed": "false", text: label });
    b.addEventListener("click", () => choose(id));
    return b;
  });
  const show = () => btns.forEach((b, i) => b.setAttribute("aria-pressed", String(THEMES[i][0] === theme)));
  async function choose(id) {
    msg.textContent = "";
    try {
      applyColors(await noteInvoke("app_theme_set", { theme: id })); // 열려 있는 설정 줄이 따라 그려진다
    } catch (e) {
      msg.textContent = typeof e === "string" ? e : "테마를 바꾸지 못했어요.";
      show();
    }
  }
  show();
  const el = h("div", { class: "row app-theme-settings", role: "group", "aria-label": "테마" }, btns, msg);
  views.add({ el, show });
  return { el };
}

initAppColor();
