// 앱 대표색·테마(R0660·R0662) — Rust 가 뽑은 값(명령 `app_colors`)을 CSS 변수와 문서 뿌리의 `data-theme` 에 얹는다. 이 파일은 색 식·견본·거절 문구를 갖지 않는다(앱 쪽 약속 파일 `app_colors.rs` 한 곳 — 밝은 판 위 글자색 `ink`·견본은 앱이 넘긴다).
// `applyAccent` 하나가 색과 테마를 함께 붙이고 뗀다 — 시작·바뀜 알림(`appcolor:changed`, 알림 하나에 색과 테마가 함께 실린다)이 모두 이 길을 지난다.
// 기본색이면 변수를 지워 `theme.css`·`loop.css` 의 원래 값이 그대로 쓰인다(기본 모양 유지). 앱(Rust)이 없는 브라우저 시험에서는 명령이 없어 조용히 기본색으로 남는다.
// DrawBOM 에서 온 사용자면 값에 `vars`(CSS 변수 묶음)가 실려 온다 — 그대로 얹고, 다음 값에 없으면 남김없이 뗀다.
// 본 창(app.js)과 떠 있는 창(float/common.js)이 시작할 때 `initAccent` 를 부르고, 색이 바뀌면 앱이 모든 창에 `appcolor:changed` 를 보낸다.
import { invoke, listen } from "./api.js";

const DEFAULT_MID = "#9b5cff"; // 바로가기 글머리 대체색(tiles.js)의 기본값 — theme.css 의 --acc-mid 와 같다
const VARS = ["--acc-hi", "--acc-mid", "--acc-lo", "--ghost-img", "--acc-ink"];
/** 화면 안 이벤트 — 이 창에 새 대표색이 얹힐 때마다(내가 바꿈·앱이 알림·시작) */
export const CHANGED = "drawbom:accent";

let current = null; // 마지막으로 받은 값(기본색이면 is_default)
let laid = []; // 지금 얹어 둔 DrawBOM 색 변수 이름

/** 지금 대표색의 가운데 색(`--acc-mid`) — 글자색 계산용 */
export const accentMid = () => (current && !current.is_default ? current.b : DEFAULT_MID);

/** 마지막으로 받은 값(없으면 null) */
export const accentNow = () => current;

/** 지금 테마 — `"dark"` | `"light"`(값을 받기 전·앱 밖이면 `"dark"`) */
export const themeNow = () => (current && current.theme === "light" ? "light" : "dark");

/** 앱이 준 값을 이 창에 얹는다. 테마(밝게면 `data-theme="light"`, 어둡게면 속성 없음 = 원래 모양)와 대표색을 같이 붙이고 뗀다. 기본색(또는 값 없음)이면 얹었던 변수를 지운다 */
function applyAccent(p) {
  current = p || null;
  const root = document.documentElement;
  const st = root.style;
  const light = !!p && p.theme === "light";
  if (p) { if (light) root.setAttribute("data-theme", "light"); else root.removeAttribute("data-theme"); }
  for (const k of laid) st.removeProperty(k);
  laid = Object.keys(p?.vars || {});
  if (!p || p.is_default) {
    for (const k of VARS) st.removeProperty(k);
  } else {
    st.setProperty("--acc-hi", p.acc_hi);
    st.setProperty("--acc-mid", p.b);
    st.setProperty("--acc-lo", p.acc_lo);
    st.setProperty("--ghost-img", `url("data:image/svg+xml;utf8,${encodeURIComponent(p.icon_svg)}")`);
    if (light && p.ink) st.setProperty("--acc-ink", p.ink); // 밝은 판 위 포인트 글자·선 — 값은 앱이 준다(밝게 값 표에는 기본색의 값만 있다)
    else st.removeProperty("--acc-ink");
  }
  for (const k of laid) st.setProperty(k, p.vars[k]);
  window.dispatchEvent(new Event(CHANGED)); // 열려 있는 설정 줄·바로가기 화면이 다시 그린다(R0660 W7)
}

/** 창 시작 때 — 바뀜 이벤트를 먼저 걸고 값을 읽어 얹는다(읽는 사이에 바뀐 것을 놓치지 않게). 읽는 도중 알림이 이미 닿았으면 그 알림이 더 새것이라 늦게 온 읽은 값은 버린다. 앱 밖(브라우저 시험)에서는 아무 일도 하지 않는다 */
export async function initAccent() {
  let notified = false;
  try { await listen("appcolor:changed", (p) => { notified = true; applyAccent(p); }); } catch { /* 이벤트 없음 */ }
  try { const p = await invoke("app_colors"); if (!notified) applyAccent(p); } catch { /* 명령 없음 — 기본색 */ }
}

/** 지금 값을 앱에서 새로 읽는다(설정 쪽을 열 때). 앱 밖이면 null */
export async function readAccent() {
  try { const p = await invoke("app_colors"); applyAccent(p); return p; } catch { return null; }
}

/** 대표색을 바꾼다(`null` = 기본값). 성공하면 이 창에 바로 얹고 새 값을 돌려준다 — 어두운 색 같은 거절은 오류 글로 던진다 */
export async function setAccent(hex) {
  const p = await invoke("app_color_set", { hex });
  applyAccent(p);
  return p;
}

/** 테마를 바꾼다(`"dark"` | `"light"` | `"drawbom"` = DrawBOM 색으로 돌아가기). 성공하면 이 창에 바로 얹고 새 값을 돌려준다 — 앱이 다른 창에도 알린다. 실패는 오류 글로 던진다 */
export async function setTheme(theme) {
  const p = await invoke("app_theme_set", { theme });
  applyAccent(p);
  return p;
}
