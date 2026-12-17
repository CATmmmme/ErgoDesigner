// 설정 한 틀(ErgoDesigner 껍데기 설정 탭, R0746 나2 2단계 — 설계 연동.md §20)에 허브 설정을 알리고 받는 이음 — 줄·저장 규칙은 shellrows.js(순수), 여기는 값 읽기·알림·허브 안 창 열기만 한다.
// 탭 안(`embedded`)에서만 만들어진다 — 단독판은 부르는 이가 없다. 준비(S.ready: 화면을 다 그림 + 값을 읽음) 전에는 {ready:false} 를 알리고 값도 안 받는다.
import { invoke } from "./api.js";
import { S } from "./state.js";
import { embedded } from "./host.js";
import { CHANGED, accentNow, readAccent, setAccent, setTheme } from "./accent.js";
import { hubApply, hubSettings } from "./shellrows.js";
import { toggleFullscreen } from "./head.js";
import { openSettingsWindow } from "./conf/win.js";

let D = null; // {win, clock, accent, screen}
let notice = null, seq = 0, loading = null;
const FROM_TOKEN = { bg: "--card", fg: "--text", date: "--text-muted", accent: "--primary", border: "--border-strong", hand: "--text" };
const hex = (v) => (typeof v === "string" && /^#[0-9a-f]{6}$/i.test(v.trim()) ? v.trim().toLowerCase() : null);
const screenColors = () => Object.fromEntries(Object.entries(FROM_TOKEN).map(([k, t]) => [k, hex(getComputedStyle(document.documentElement).getPropertyValue(t))]));
const changed = () => { try { window.__ergoSettingsChanged?.(); } catch { /* 알리기는 덤 */ } };

/** 값을 허브 코어에서 다시 읽는다 — 읽는 동안 두 번 부르면 하나로 합친다. 읽기가 실패하면 옛 값을 지우지 않고 그대로 둔다 */
export function loadSettings() {
  if (loading) return loading;
  loading = (async () => {
    try {
      const [win, clock] = await Promise.all([invoke("conf_window_state"), invoke("conf_clock_state")]);
      D = { win, clock, accent: accentNow(), screen: screenColors() };
    } catch { /* 앱 밖(시험)이면 값이 없다 — 준비 전으로 남는다 */ }
    loading = null;
    changed();
  })();
  return loading;
}

if (embedded) {
  window.__ergoSettings = () => ({ ...hubSettings(D && { ...D, accent: accentNow() || D.accent, screen: screenColors() }, { ready: !!S.ready, mobile: !!S.info?.mobile }), notice });
  // 쓰기는 한 줄로 차례대로 — 두 줄을 빨리 바꿔도 앞의 쓰기가 끝난 뒤 다음이 코어 값을 다시 읽고 쓴다(결함 찾기 1회차 1)
  let chain = Promise.resolve();
  const apply = async (id, value) => {
    let n = null;
    try {
      n = await hubApply(D, id, value, { invoke, setAccent, setTheme, openConf: (page) => openSettingsWindow(page), fullscreen: () => toggleFullscreen() });
    } catch (e) { n = { text: String((e && e.message) || e), level: "error" }; }
    if (n) notice = { ...n, seq: ++seq };
    await loadSettings(); // 저장한 값을 코어에서 다시 읽어 알린다(거절된 값은 옛 값으로 돌아온다)
  };
  window.__ergoSetSetting = (id, value) => (chain = chain.then(() => apply(id, value), () => apply(id, value)));
  // 대표색이 밖에서 바뀌어도(런처·다른 창) 설정 탭이 따라온다. 설정이 동기화로 바뀐 때도 다시 읽는다
  window.addEventListener(CHANGED, changed);
  document.addEventListener("hub:settings-changed", () => { loadSettings(); });
  document.addEventListener("hub:settings-reread", () => { loadSettings(); }); // 허브 안 [가져오기] 뒤
  readAccent().then(() => loadSettings());
}
