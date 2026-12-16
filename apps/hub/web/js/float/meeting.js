// 바탕화면 회의 창(원본 ui/meeting_desk.py) — 회의 한 건의 주요사항(`desk_text`)을 읽기 전용으로. 머리 줄: [≡] 끌어 옮기기 · 제목 · 맨 위에 고정 · [×] 바탕화면에서 내리기.
// 오른쪽 아래 ◢ 로 크기를 바꾼다(200×120 ~ 1200×1200). 자리·크기·맨 위·내림은 Rust 가 그 회의 파일의 `desk` 에 바뀐 것만 적는다. 고치기는 앱의 할 일 관리 → 회의.
import { h } from "../dom.js";
import { invoke } from "../api.js";
import { DRAG } from "../windrag.js";
import { bootFloat, buildFrame, floatHead, headBtn, ontopButton, resizeGrip, say, showWindow } from "./common.js";

const POLL_MS = 2000;   // 원본 `POLL_SEC`

async function main() {
  const i = await bootFloat();
  const handle = h("span", { class: "fl-handle", ...DRAG, title: "끌어서 옮기기 — 고치기는 앱의 할 일 관리 → 회의", text: "≡" });
  const top = ontopButton(i.payload.ontop, (on) => invoke("float_meeting_ontop", { on }), "맨 위에 고정됨 — 누르면 풀기", "맨 위에 고정 — 이 창을 다른 창보다 늘 위에 둡니다");
  const down = headBtn("", "바탕화면에서 내리기", "바탕화면에서 내리기(회의는 그대로 — 회의 페이지에서 다시 띄울 수 있습니다)", async () => {
    try { await invoke("float_meeting_down"); } catch (e) { say(String(e), "error"); }
  }, "×");
  const head = floatHead("회의", top.el, down);
  head.el.prepend(handle);
  const body = h("textarea", { class: "input mt-text", readonly: true, spellcheck: false, "aria-label": "회의 주요사항(읽기 전용)" });
  buildFrame(head.el, h("main", { class: "fl-body" }, body));
  document.body.append(resizeGrip());

  async function poll() {
    try {
      const r = await invoke("float_meeting_poll");
      if (r.close) return;   // 앱이 지웠거나 내렸다 — Rust 가 창을 닫는다
      head.setTitle(r.title, r.title);
      if (body.value !== r.text) body.value = r.text;   // 같으면 건드리지 않는다(읽던 자리 유지)
      top.set(r.ontop);
    } catch (e) { console.error(e); }
  }
  await poll();
  setInterval(poll, POLL_MS);
  await showWindow();
}

main().catch(async (e) => {
  document.body.textContent = `회의 창을 열지 못했습니다 — ${e}`;
  try { await invoke("float_ready"); } catch { /* 창이 안 뜨면 앱 쪽 안전장치(3초)가 보인다 */ }
});
