// 도구 모음 새 창(원본 ui/toolbox_window.py, 1.6.0) — 도구 모음을 따로 떠 있는 창으로. 도구를 누르면 본 창의 칸에 열고(칸 규칙은 팝업과 같다),
// 고정(핀)이 꺼져 있으면 누른 뒤 창이 닫힌다. 제목 줄: 핀(설정 ui.toolbox_pinned) · 맨 위에 고정(창 위치·크기와 함께 ui_window.toolbox_window 에 기억).
// 열린 수·칸은 본 창이 알린다(float:ws).
import { h, icon, ICON } from "../dom.js";
import { toolRows } from "../tool_icons.js";
import { invoke } from "../api.js";
import { S } from "../state.js";
import { bootFloat, buildFrame, floatHead, headBtn, listen, ontopButton, say, showWindow, windowButtons } from "./common.js";

const SIDE_TEXT = { left: "왼쪽", right: "오른쪽" };

/** 제목 글 — 원본 `head_text`: 분할이 꺼졌으면 "탭에 열기" */
const headText = (side, split) => (split ? `도구 모음 — ${SIDE_TEXT[side] || "왼쪽"} 칸에 열기` : "도구 모음 — 탭에 열기");
/** 머리 줄은 좁아서 "도구 모음" 만, 어디에 열리는지는 본문 첫 줄에 둔다 */
const destText = (side, split) => headText(side, split).replace("도구 모음 — ", "");

async function main() {
  const i = await bootFloat();
  const side = i.payload.side === "right" ? "right" : "left";
  let pinned = !!i.toolbox_pinned;
  const list = h("div", { class: "tools fl-tools" });
  const dest = h("p", { class: "fl-sub" });
  const pin = headBtn("", "창 고정", "", async () => {
    pinned = !pinned;
    try { await invoke("ui_set", { key: "toolbox_pinned", value: pinned }); } catch (e) { pinned = !pinned; say("창 고정을 저장하지 못했습니다 — " + e, "error"); }
    fill();
  }, icon(ICON.pin));
  const top = ontopButton(i.payload.ontop, (on) => invoke("float_set_ontop", { on }), "맨 위에 고정됨 — 누르면 풀기", "맨 위에 고정 — 이 창을 다른 창보다 늘 위에 둡니다");
  const head = floatHead("도구 모음", pin, top.el, windowButtons());

  function fill() {
    const ws = S.view.ws;
    head.setTitle("도구 모음", headText(side, ws.split.on));
    dest.textContent = destText(side, ws.split.on);
    pin.classList.toggle("on", pinned);
    pin.title = pinned ? "창 고정됨 — 도구를 눌러도 남습니다. 누르면 풀기" : "창 고정 — 도구를 눌러도 이 창이 남습니다";
    list.replaceChildren(...toolRows(S.info.tools, ws, choose));
  }

  async function choose(tool) {
    try {
      const v = await invoke("float_toolbox_choose", { tool, side });
      if (v && v.ws) S.view = v;
    } catch (e) { say(String(e), "error"); return; }   // 본 창에 전하지 못하면 고정이 꺼져 있어도 닫지 않고 알린다(원본 POST_FAIL)
    if (!pinned) await invoke("float_close_me");
    else fill();
  }

  buildFrame(head.el, h("main", { class: "fl-body" }, dest, list));
  fill();
  await listen("float:ws", (v) => { if (v && v.ws) { S.view = v; fill(); } });
  // 본 창 팝업의 핀을 바꿨을 수 있다 — 창에 돌아올 때 다시 읽는다
  addEventListener("focus", async () => { try { pinned = !!(await invoke("float_info")).toolbox_pinned; fill(); } catch { /* 닫히는 중 */ } });
  await showWindow();
}

main().catch(async (e) => {
  document.body.textContent = `도구 모음을 열지 못했습니다 — ${e}`;
  try { await invoke("float_ready"); } catch { /* 창이 안 뜨면 앱 쪽 안전장치(3초)가 보인다 */ }
});
