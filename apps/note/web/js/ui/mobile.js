// 안드로이드(폰·탭) 판 표식과 시스템 막대 색 알리기(R0688). 데스크톱·브라우저에서는 아무 일도 하지 않는다.
//  - 표식: 문서 뿌리에 data-mobile="1" — css/mobile.css 의 모든 규칙이 이 표식 아래라 표식이 없으면 어느 규칙도 걸리지 않는다.
//    판별은 설치형 안드로이드(`window.__TAURI__` + 사용자 에이전트 Android). 화면 시험은 주소에 ?mobile 을 붙여 같은 모양을 브라우저에서 본다.
//  - 막대 색: 안드로이드 36 은 화면 가장자리까지 그린다. 앱(MainActivity.kt)이 시스템 막대·몸짓 막대·키보드 만큼 안으로 들이고,
//    그 틈(앱 창 바탕)이 테마를 따르게 테마가 바뀔 때마다 바탕색과 어두운지를 알린다(window.ErgoAndroid.setTheme — 앱이 단 한 방향 다리).

/** 설치형 안드로이드 앱 안인가(사용자 에이전트 Android + Tauri) */
export const isAndroidApp = (w = window) => !!(w.__TAURI__ && /Android/i.test((w.navigator && w.navigator.userAgent) || ""));

/** 폰 판 표식을 달아야 하나: 설치형 안드로이드이거나 주소에 ?mobile (화면 시험용 모의) */
export const wantsMobile = (w = window) => isAndroidApp(w) || /[?&]mobile(=1|&|$)/.test((w.location && w.location.search) || "");

/** 막대 색에 넘길 값: --bg 가 #rrggbb 면 그것, 아니면 테마별 기본(어둡게 #0c0d11 · 밝게 #d8dbe1 — deep.css·light.css 의 --bg) */
export function barTheme(bgValue, theme) {
  const light = theme === "light";
  const m = /^#([0-9a-f]{6})$/i.exec(String(bgValue || "").trim());
  return { hex: m ? "#" + m[1].toLowerCase() : light ? "#d8dbe1" : "#0c0d11", dark: !light };
}

/** 표식을 달고 테마가 바뀔 때마다 앱에 알린다. 안드로이드가 아니면(다리가 없으면) 표식만 단다 */
export function initMobile(root = document.documentElement, w = window) {
  if (!wantsMobile(w)) return false;
  root.dataset.mobile = "1";
  const push = () => {
    const bridge = w.ErgoAndroid;
    if (!bridge || typeof bridge.setTheme !== "function") return;
    const t = barTheme(w.getComputedStyle(root).getPropertyValue("--bg"), root.dataset.theme);
    try { bridge.setTheme(t.hex, t.dark); } catch { /* 막대 색만 못 바꿈 */ }
  };
  new MutationObserver(push).observe(root, { attributes: true, attributeFilter: ["data-theme"] });
  push();
  return true;
}

/** 글 속 '이 PC' 를 폰에서는 '이 기기' 로(문서 뿌리에 폰 표식이 있을 때) */
export const thisDevice = (root = document.documentElement) => (root.dataset.mobile === "1" ? "이 기기" : "이 PC");
