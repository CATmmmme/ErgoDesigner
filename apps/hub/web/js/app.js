// 시작 — 서버(Rust)에서 상태를 받아 화면을 세운다. 켤 때 빈 바탕이 번쩍이지 않게: 창은 숨겨 둔 채 첫 화면을 그린 뒤 app_show 로 보이고,
// 첫 화면이 몇 프레임 돈 다음 app_started 로 '정상 시작' 표식을 남긴다(업데이트 교체 스크립트가 읽는다, 설계도 3절).
import { $, frames, h } from "./dom.js";
import { act, invoke, listen } from "./api.js";
import { S, onChange } from "./state.js";
import { buildHead, installFullscreenKey, syncHead, syncWindow } from "./head.js";
import { buildPanes, renderPanes } from "./panes.js";
import { buildStatus, say } from "./status.js";
import { handleCloseRequest, runExitHooks, runSaveHooks } from "./exit.js";
import { initShellQuit } from "./shellquit.js";
import { loadLabels } from "./labels.js";
import { watchSettingsChanged } from "./settingschanged.js";
import { refreshToolbox } from "./toolbox.js";
import { blockNativeContextMenu } from "./menu.js";
import { info } from "./dialog.js";
import { initAccent } from "./accent.js";
import { installFoldKey } from "./tools/ctx.js";
import { installWindowDrag } from "./windrag.js";
import { embedded } from "./host.js";
import { loadSettings } from "./shellsettings.js"; // 설정 한 틀(R0746 나2 2단계): 껍데기 설정 탭에 허브 줄을 알린다 — 탭 안에서만 일한다
import { touchVisible, flushAutosaves } from "./autosave.js";

/** OS 에서 끌어 온 파일·폴더 — 앱이 보내는 `tauri://drag-drop` `{paths, position(물리 px)}` 을 이 한 곳에서 받아 차례로 넘긴다(원본 전역 처리기 → 탭 처리기 순서).
 *  ① conf(업데이트·설정 zip)가 가져가면 거기서 끝 ② 아니면 도구가 듣는 `drawbom:drop` `{paths, x, y(CSS px)}` — 앞에 보이는 탭인지·점이 안인지는 각 도구가 본다.
 *  (도구는 `tauri://drag-drop` 을 직접 듣지 않는다. 끌고 있는 동안의 `drag-enter/over/leave` 표시만 도구가 직접 듣는다.) */
async function forwardDrop(p) {
  if (!p?.paths?.length) return;
  if (await takeDrop(p.paths)) return;
  const k = window.devicePixelRatio || 1;
  window.dispatchEvent(new CustomEvent("drawbom:drop", { detail: { paths: p.paths, x: (p.position?.x ?? 0) / k, y: (p.position?.y ?? 0) / k } }));
}
import { initFloat, initFloatActions, openHubLink } from "./float/main.js";
import { installErgoLink } from "./ergolink.js";   // ErgoDesigner 안 `ergo://hub/…` 링크(R0726) — 일찍 세워 대기열에 쌓고 부팅이 끝나면 처리
import { initConf, takeDrop } from "./conf/index.js";
import { btn } from "./conf/kit.js";

const ergoLink = installErgoLink();   // `window.__ergoLink` — 껍데기가 탭 '준비'(머리 줄이 그려진 때) 직후에 보낼 수 있어 부팅보다 먼저 세운다

async function boot() {
  const i = await invoke("app_info");
  S.info = i;
  S.view = i.view;
  S.toolboxPinned = i.toolbox_pinned;
  const root = document.documentElement;
  root.dataset.frame = embedded ? "embedded" : "tauri";   // 탭 안은 껍데기가 창 틀을 그린다 — 둥근 투명 틀(loop.css `data-frame="tauri"`)을 쓰지 않는다
  if (i.mobile) root.dataset.mobile = "1";   // 안드로이드(폰·탭, R0688) — 모바일 모양 CSS(`:root[data-mobile]`)와 모바일 갈래가 모두 이 한 표식·`S.info.mobile` 하나를 본다
  root.style.setProperty("--k", String(i.font_scale));
  await initAccent();              // 앱 대표색(R0660) — 첫 그림 전에 얹는다(번쩍임 없이)
  blockNativeContextMenu();

  $("#app").append(...[buildHead()].filter(Boolean), buildPanes(), buildStatus(i.portable ? "시연판 — 자료는 exe 옆 ErgoHub_data 에만 둡니다" : ""));
  onChange(() => { renderPanes(); syncHead(); refreshToolbox(); });
  // 앱(Rust)이 보내는 이벤트 — 일꾼 스레드의 상태 줄 알림(`status`)과 창 닫기 요청(`app:close-request` → 탭 저장 훅 → app_exit)
  await listen("status", (p) => say(p.text, p.level || ""));
  await listen("app:close-request", () => handleCloseRequest());
  // 동기화가 설정 파일의 섹션을 바꿨다(R0739 4b, 껍데기가 보낸다) — 탭 새 창과 같은 한 곳(settingschanged.js)에서 받는다
  await watchSettingsChanged(() => invoke("app_info"));
  // 탭 안: 껍데기의 종료·업데이트가 두 단계로 부른다(shellquit.js) — 준비는 저장 훅만, 확정은 껍데기가 끝내기로 정한 뒤 마무리 훅까지. 저장 못 한 것은 질문 대신 알림으로(껍데기가 이 탭을 앞에 낸다).
  let dirtyBox = null;
  if (embedded) initShellQuit(window, { saveHooks: runSaveHooks, finalHooks: () => runExitHooks("commit"), onDirty: (reason, timeout) => {
    if (timeout) {   // 새 창이 한계 안에 답하지 않았다 — 저장 실패가 아니다. 한 번은 멈추고 30초 안에 다시 끝내면 그대로 끝난다(껍데기 규칙)
      say("새 창이 응답하지 않아 종료·업데이트를 멈췄습니다 — 30초 안에 한 번 더 하면 그대로 끝납니다", "warn");
      return;
    }
    say("저장하지 못한 것이 있어 종료·업데이트를 멈췄습니다", "error");
    dirtyBox ??= info("저장하지 못한 것이 있습니다", `${reason}\n\n저장하지 못해 종료·업데이트를 멈췄습니다. 원인을 해결한 뒤 다시 해 주세요.`, "error").finally(() => { dirtyBox = null; });
  } });
  if (!i.mobile) {
    await listen("tauri://drag-drop", forwardDrop);
    if (!embedded) {               // 창 틀은 껍데기가 맡는다 — 끌기·전체화면은 단독판만
      installWindowDrag();           // 머리 줄·탭 줄·아래 줄 끌기·두 번 누르기 최대화(R0664, web/js/windrag.js)
      installFullscreenKey();        // F11 — 전체화면(머리 줄 [전체화면] 과 같은 동작, web/js/head.js)
    }
  }
  // 마지막 모습 기억(R0714): 파일·폴더를 고르면 앞 탭 설정을 저장해 두고, 탭이 가려지거나 끝나기 직전이면 바로 저장을 시작한다(껍데기 종료는 이 화면을 기다려 주지 않는다)
  document.addEventListener("hub:picked", () => { const ws = S.view?.ws; touchVisible(ws && ws.active[ws.focus]); });
  document.addEventListener("visibilitychange", () => { if (document.visibilityState === "hidden") flushAutosaves(); });
  window.addEventListener("beforeunload", () => { flushAutosaves(); });
  installFoldKey();                // Ctrl+H — 앞에 보이는 탭이 메뉴 접기를 등록했으면 그것을 접고 편다(web/js/tools/ctx.js)
  if (!i.mobile) await initFloat(); // 떠 있는 창(W8) — 도구 모음·탭 새 창 이벤트·끝낼 때 새 창 탭 저장(단독판·ErgoDesigner 허브 탭 모두, R0748). 안드로이드에는 떠 있는 창이 없다
  try { await loadLabels("tabs"); } catch (e) { say("색상 라벨 목록을 읽지 못했습니다 — " + e, "error"); }   // 탭의 색 점을 그리려면 첫 그림 전에 필요하다
  // 안드로이드: 도구는 할 일 하나 — 켜면 바로 열려 있게(저장된 탭이 없거나 닫힌 경우)
  if (i.mobile && !S.view.ws.panes.left.some((id) => S.view.ws.instances[id]?.tool === "todo")) await act("ws_open", { tool: "todo", side: "left" });
  renderPanes();
  syncHead();
  await syncWindow();
  await frames(2);
  if (!embedded) {                 // 창 보이기·'정상 시작' 표식은 단독판 몫 — 탭은 껍데기가 보인다
    await invoke("app_show");
    await frames(10);
    invoke("app_started");
  }
  for (const n of i.notices) await info(n.title || "알림", n.text, n.level);
  initConf();                      // 설정·업데이트(W9) — 끌어놓기 업데이트·시작할 때 확인
  S.ready = true; window.__ergoCommandsChanged?.(); loadSettings();   // 화면을 다 그린 뒤에야 공용 팔레트에 명령(설정 포함)을 알린다 — 그 전에 설정 문이 열리면 부팅 중에 설정 창이 뜬다(R0746 결함 찾기 5·2회차 1)
  if (!i.mobile) await initFloatActions();   // 떠 있는 창(알람 [열기]·시계 [위치]·[설정…])이 맡긴 일 — 탭 안에서도 받는다(R0748). 안드로이드에는 떠 있는 창이 없다
  ergoLink?.ready((v) => openHubLink(v || {}).catch((e) => say(`링크를 열지 못했습니다 — ${e}`, "error")));   // 부팅 전에 쌓인 링크도 이제 연다(R0726)
  // 앱이 다시 앞에 오면(안드로이드 재개·창 복원) 할 일 동기화를 한 번 맞춘다(R0688 검토 12). 연결 전이거나 자동이 꺼져 있으면 Rust 쪽이 아무것도 안 한다
  document.addEventListener("visibilitychange", () => { if (document.visibilityState === "visible") invoke("todosync_wake").catch(() => {}); });
}

/** 첫 복사가 실패해 안 열린 화면의 [DrawBOM 자료 없이 시작] — 고른 것을 이 PC 에 적기만 한다. 빈 허브는 다음에 켤 때부터다(탭 안에는 앱 다시 시작이 없다) */
function emptyStartRow() {
  const note = h("p", { role: "status" });
  const go = btn("DrawBOM 자료 없이 시작", async () => {
    go.disabled = true;
    try {
      await invoke("conf_start_empty");
      note.textContent = "ErgoDesigner 를 완전히 끝냈다가(알림 영역 아이콘 우클릭 → 종료) 다시 켜면 빈 허브로 시작합니다. DrawBOM 자료는 나중에 설정의 [DrawBOM 자료 가져오기] 로 합칠 수 있습니다.";
    } catch (e) { note.textContent = String(e); go.disabled = false; }
  });
  return h("div", null, h("p", null, go), note);
}

boot().catch(async (e) => {
  document.body.textContent = `시작하지 못했습니다 — ${e}`;
  Object.assign(document.body.style, { padding: "24px", boxSizing: "border-box", overflow: "auto", whiteSpace: "pre-line" });   // 까닭이 여러 줄이다 — 낮은 창에서도 아래 단추에 닿게
  try { if (await invoke("conf_split_failed")) document.body.append(emptyStartRow()); } catch { /* 물어볼 수 없으면 까닭만 보인다 */ }
  try { await invoke("app_show"); } catch { /* 창이 안 뜨면 앱 쪽 안전장치(5초)가 보인다 */ }
});
