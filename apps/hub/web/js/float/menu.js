// 머리 줄 [플로팅 ▾] 메뉴 — 원본 머리 줄 [플로팅](1.8.0)은 [플로팅 모두 끄기]·[플로팅 다시 띄우기] 두 항목이다. 거기에 바탕화면 시계·도구 모음 새 창 바로가기를 더했다(지시서 W8).
// 회의 창은 할 일 관리의 회의 페이지 [바탕화면에 띄우기] 에서 띄운다. 메모 창은 원본 1.43.2 에 없어 옮기지 않았다.
import { invoke } from "../api.js";
import { S } from "../state.js";
import { say, floatFail } from "../status.js";
import { openMenu } from "../menu.js";

const fail = (what) => (e) => say(`${what} — ${e}`, "error");

/** 바탕화면 시계 켜기·끄기 — 설정 `clock.desktop.on` 을 바꾸고 창을 띄우거나 닫는다. 지금 켜 있는지는 시계 상태에서 읽는다 */
export async function toggleDesktopClock() {
  try {
    const on = !(await invoke("float_clock_tick")).state.on;
    await invoke("float_clock_set_on", { on });
    say(on ? "바탕화면 시계를 띄웠습니다" : "바탕화면 시계를 껐습니다", "ok");
  } catch (e) { floatFail("바탕화면 시계를 바꾸지 못했습니다", e); }
}

export async function openFloatMenu(anchor) {
  const side = S.view.ws.focus;
  let clockOn = false;
  try { clockOn = !!(await invoke("float_clock_tick")).state.on; } catch { /* 표시만 — 눌러서 켜진다 */ }
  openMenu(anchor, [
    { text: "도구 모음 새 창", onClick: () => invoke("float_toolbox_open", { side }).catch((e) => floatFail("도구 모음 새 창을 열지 못했습니다", e)) },
    { text: "시계", mark: clockOn, hint: "바탕화면", onClick: toggleDesktopClock },
    "-",
    { text: "플로팅 모두 끄기", hint: "켜 둔 목록은 그대로", onClick: () => invoke("float_all_off").then(() => say("플로팅 창을 모두 껐습니다 — 다시 띄우기 전까지 앱을 켜도 뜨지 않습니다", "ok")).catch(fail("플로팅을 끄지 못했습니다")) },
    { text: "플로팅 다시 띄우기", onClick: () => invoke("float_all_on").then(() => say("플로팅 창을 다시 띄웠습니다", "ok")).catch(fail("플로팅을 다시 띄우지 못했습니다")) },
  ]);
}
