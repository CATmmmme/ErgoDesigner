// [개선 요청 쓰기](원본 1.1.0 feedback_ui) — 머리 줄 맨 오른쪽 단추·쓰기 창·시작 때 처음 한 번 안내. 규칙(파일 이름·저장·보관함)은 Rust(core feedback).
// 제목(한 줄, 필수)·내용(여러 줄, 필수)·[보내기]/[취소]. Esc = 취소, 제목 칸 Enter·Ctrl+Enter = 보내기(내용 칸의 Enter 는 줄바꿈).
import { invoke, listen } from "../api.js";
import { h, isImeKeyEvent } from "../dom.js";
import { S } from "../state.js";
import { say } from "../status.js";
import { info } from "../dialog.js";
import { addHeadButton } from "../head.js";
import { btn, modal } from "./kit.js";

const TITLE = "개선 요청 쓰기";
let busy = false;
let openOne = null;

/** 지금 보던 탭 이름(없으면 "") — 요청 파일에 적힌다 */
function currentTab() {
  const v = S.view;
  if (!v) return "";
  const side = v.ws.split.on ? v.ws.focus : "left";
  return (v.labels && v.labels[v.ws.active[side]]) || "";
}

export async function openFeedback() {
  if (openOne) return;
  const st = await invoke("feedback_state");
  if (!st.folder_set) {   // 폴더가 정해지지 않은 판 — 안내만(원본: 알림 창 + 상태 줄)
    say(st.no_folder_text, "warn");
    await info(TITLE, `${st.no_folder_text}.\n배포한 사람에게 알려 주세요.`, "warn");
    return;
  }
  const tab = currentTab();
  const m = modal({ title: TITLE, cls: "fb-win", onEsc: (close) => { if (!busy) close(null); } });
  openOne = m;
  const title = h("input", { class: "input", type: "text", "aria-label": "제목(필수)", placeholder: "한 줄로 요약", maxlength: "200" });
  const body = h("textarea", { class: "input fb-body", "aria-label": "내용(필수)", rows: "8" });
  const msg = h("div", { class: "conf-msg", role: "status" });
  const send = btn("보내기", () => doSend(), { pri: true });
  const cancel = btn("취소", () => { if (!busy) m.close(null); });
  m.body.append(
    h("div", { class: "set-note", text: `${st.label} ${st.version}${tab ? ` — 보던 탭: ${tab}` : ""}` }),
    h("label", { class: "fld" }, h("span", { text: "제목(필수)" }), title),
    h("label", { class: "fld" }, h("span", { text: "내용(필수) — 무엇을, 왜, 어떻게 바뀌면 좋은지" }), body),
    msg);
  m.foot.append(send, cancel);
  title.addEventListener("keydown", (e) => { if (isImeKeyEvent(e)) return; if (e.key === "Enter") { e.preventDefault(); doSend(); } });
  body.addEventListener("keydown", (e) => { if (isImeKeyEvent(e)) return; if (e.key === "Enter" && (e.ctrlKey || e.metaKey)) { e.preventDefault(); doSend(); } });
  title.focus();

  async function doSend() {
    if (busy) return;
    busy = true;
    msg.textContent = "보내는 중…";
    send.disabled = cancel.disabled = true;
    let res = null;
    try {
      res = await invoke("feedback_send", { title: title.value, body: body.value, tab });
    } catch (e) {   // 제목·내용이 비었음 등 — 창에 보이고 그대로 둔다
      msg.textContent = String(e);
    }
    busy = false;
    send.disabled = cancel.disabled = false;
    if (!res) return;
    if (res.status === "sent" || res.status === "kept") {
      m.close(null);
      say(res.message, res.status === "sent" ? "ok" : "warn");
    } else {
      msg.textContent = res.message || "저장하지 못했습니다";
      say(res.message || "개선 요청을 저장하지 못했습니다", "error");
    }
  }
  await m.done;
  openOne = null;
}

const HINT_SECONDS = 15;

/** 처음 한 번 메뉴 위치 안내 — 단추 바로 아래 작은 말풍선. 누르거나 15초 뒤 닫힌다. 띄우면 설정에 적는다 */
function showHint(anchor, text) {
  const r = anchor.getBoundingClientRect();
  if (!r.width) return false;   // 접혀 보이지 않음 — 적지 않고 다음 실행에
  const tip = h("button", { type: "button", class: "fb-hint", text: `▴ ${text}  (클릭하면 닫힘)` });
  document.body.append(tip);
  const w = tip.getBoundingClientRect().width;
  Object.assign(tip.style, { top: `${Math.round(r.bottom + 4)}px`, left: `${Math.round(Math.max(4, Math.min(r.right - w, innerWidth - w - 4)))}px` });
  const close = () => tip.remove();
  tip.addEventListener("click", close);
  setTimeout(close, HINT_SECONDS * 1000);
  return true;
}

export async function initFeedback() {
  let st;
  try { st = await invoke("feedback_state"); } catch { return; }
  if (!st.enabled) return;
  const button = h("button", { type: "button", class: "btn ghost", text: TITLE, title: "이 프로그램에 바라는 점·불편한 점을 적어 보냅니다(요청 하나당 파일 하나로 공유 폴더에 저장)", onclick: openFeedback });
  addHeadButton(button, TITLE, openFeedback);
  await listen("feedback:resent", (r) => {
    const t = `이 PC 에 보관해 둔 개선 요청 ${r.sent}건을 보냈습니다${r.left ? `(남은 ${r.left}건은 다음 실행 때)` : ""}`;
    say(t, "ok");
  });
  let s;
  try { s = await invoke("feedback_startup"); } catch { return; }
  if (s.hint) {
    await new Promise((r) => setTimeout(r, 600));   // 첫 화면·알림 창이 가라앉은 뒤
    if (showHint(button, s.text)) invoke("feedback_hint_done").catch(() => {});
  }
}
