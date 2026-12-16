// 설치형 트레이(사용자 2026-10-25 "트레이아이콘 기능도 추가해줘"). 트레이 아이콘·메뉴는 Rust(src-tauri/src/main.rs)가 만들고,
// 창 닫기(X·Alt+F4)는 Rust 가 막고 "app-close" 를, 트레이 메뉴는 "tray-sync"·"tray-quit" 를 이 창에 보낸다.
//  - 닫기 = 저장 밀어 넣기 → (처음 한 번만) "트레이에서 계속 돌아요" 안내 → 창 숨기기
//  - 끝내기 = 저장 밀어 넣기 → 저장 안 된 글이 남으면 끝내지 않고 창을 보여 준다 → Rust app_quit
//  - 저장 대기 중에 창을 다시 보이라는 요청(트레이 열기·왼쪽 클릭·두 번째 실행 → Rust "app-activate")이 오면 늦게 끝난 숨기기·끝내기가 그 요청을 뒤집지 않는다(hooks.cancelled)
// 웹(브라우저) 판에서는 아무것도 하지 않는다.

import { isAndroidApp } from "./mobile.js";
import { embedded, hostAvailable } from "../host.js";

export const TOLD_KEY = "odyssey.tray.told";

/** 창 닫기 → 트레이로 숨기기. hooks: {flush, hide, told() → bool, setTold(), notify() → Promise, cancelled?() → bool} */
export async function closeToTray(hooks) {
  await hooks.flush();
  if (!hooks.told()) { await hooks.notify(); hooks.setTold(); }
  if (hooks.cancelled?.()) return; // 기다리는 사이 창을 다시 보이라는 요청이 왔다
  await hooks.hide();
}

/** 트레이 '끝내기'. hooks: {flush, dirty() → bool, show(), warn(), quit(), cancelled?() → bool}. 끝냈으면 true */
export async function quitFromTray(hooks) {
  await hooks.flush();
  if (hooks.dirty()) { await hooks.show(); hooks.warn(); return false; } // 저장 못 한 글을 잃지 않게
  if (hooks.cancelled?.()) return false; // 창은 Rust 가 이미 보였다
  await hooks.quit();
  return true;
}

/** ErgoDesigner 탭 안(R0714 3차): 껍데기가 종료 때 `window.__ergoQuit()` 를 불러 저장을 밀어 넣게 하고, 답을 `__ergo.report("quit_flush", {dirty})` 로 기다린다(고정 대기 대신).
 * 흐름은 단독판 '끝내기'(quitFromTray)와 같다 — 저장 밀어 넣기 → 저장 못 한 글이 남으면 dirty:true(껍데기가 끝내지 않고 창·노트 탭을 보인다). 탭 밖(단독판·웹)에서는 아무것도 안 한다.
 * app: {flush, dirty, warn}. 달았으면 true */
export function initShellQuit(w, app) {
  if (!embedded(w) || typeof w.__ergo?.report !== "function") return false;
  const answer = (dirty) => w.__ergo.report("quit_flush", { dirty });
  w.__ergoQuit = () => quitFromTray({ flush: app.flush, dirty: app.dirty, show: async () => answer(true), warn: app.warn, quit: async () => answer(false) })
    .catch(() => { answer(true); app.warn(); }); // 저장이 터져도 끝내지 않는다 — 글을 잃지 않게
  return true;
}

/** Tauri 일 때만 이벤트를 잇는다. app: {flush, dirty, sync, notify, warn}. 이었으면 { tooltip(text) } */
export function initTray(w, app) {
  const t = w && w.__TAURI__;
  if (!t || !t.event || !t.window || !t.core) return null;
  if (isAndroidApp(w)) return null; // 안드로이드(R0688): 트레이·닫기 가로채기가 없다 — Rust 도 이 명령들을 안 만든다
  if (!hostAvailable(w)) return null; // ErgoDesigner 탭 안(R0714): 창·트레이는 껍데기가 맡는다
  const win = t.window.getCurrentWindow();
  const store = w.localStorage;
  const refresh = () => t.core.invoke("suite_tray_refresh").catch(() => {}); // 묶음 트레이(R0654): 런처 메뉴의 보임·숨김 표시를 Rust 가 맞춘다
  const show = async () => { try { await win.show(); await win.unminimize(); await win.setFocus(); } catch { /* 보이기 실패는 무시 */ } refresh(); };
  let busy = null; // 지금 도는 흐름 이름("close"·"quit") — 두 번 눌러도 한 번만
  let gen = 0; // "app-activate"(창 다시 보이기 요청)를 받을 때마다 +1
  let quitQueued = false; // 바쁜 중에 온 끝내기(R0654 결함 찾기 노트 4) — 지금 흐름이 끝난 뒤 이어서 처리한다
  const run = (kind, fn) => async () => { busy = kind; const g = gen; try { await fn(() => gen !== g); } finally { busy = null; if (quitQueued) { quitQueued = false; onQuit(); } } };
  const onClose = () => { if (!busy) return run("close", (cancelled) => closeToTray({
    flush: app.flush, hide: async () => { await win.hide(); refresh(); }, told: () => store.getItem(TOLD_KEY) === "1", setTold: () => store.setItem(TOLD_KEY, "1"), notify: app.notify, cancelled }))(); };
  const quitFlow = run("quit", async (cancelled) => {
    try { await quitFromTray({ flush: app.flush, dirty: app.dirty, show, warn: app.warn, quit: () => t.core.invoke("app_quit"), cancelled }); }
    catch { await show(); app.warn(); } // 저장·끝내기가 터져도 말없이 사라지지 않게 — 창을 보이고 알린다(끝내지는 않는다)
  });
  const onQuit = () => { if (busy === "quit") return; if (busy) { quitQueued = true; return; } return quitFlow(); };
  const listening = [
    t.event.listen("app-activate", () => { gen++; quitQueued = false; if (busy) show(); }), // 늦게 온 숨기기가 창을 가린 채 남기지 않게. 창을 보이라는 요청이 끝내기보다 늦으면 대기 중 끝내기는 접는다
    t.event.listen("app-close", onClose),
    t.event.listen("tray-quit", () => { t.core.invoke("tray_quit_ack").catch(() => {}); return onQuit(); }), // 듣고 있다고 Rust 에 알린다 — 안 알리면 Rust 가 정한 시간 뒤 창을 보인다
  ];
  listening.push(t.event.listen("tray-sync", () => app.sync()));
  // 듣기 전에 온 끝내기를 이어받는다: 귀를 단 뒤 Rust 에 물어 답 없는 끝내기가 있었으면 지금 처리한다
  Promise.all(listening).then(() => t.core.invoke("tray_quit_ack")).then((pending) => { if (pending) onQuit(); }).catch(() => {});
  let last = null;
  return {
    /** 트레이 툴팁(동기화 진행). 같은 글이면 다시 보내지 않는다 */
    tooltip(text) { if (text === last) return; last = text; t.core.invoke("tray_tooltip", { text }).catch(() => {}); },
  };
}
