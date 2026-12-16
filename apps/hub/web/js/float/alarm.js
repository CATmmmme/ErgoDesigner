// 알람 울림 창(원본 ui/alarm_ui.py `AlarmWindow`·`MessageAlarm`) — 할 일 알람·놓친 알람은 줄마다 [열기]·[10분 뒤 다시]·[끄기] 와 [모두 닫기],
// 쉬는 시간 알림은 [알람] 제목·글과 [확인]만(Enter·Esc = 확인). Rust(float/alarm.rs)가 주기마다 보고 이 창을 띄운다 — 이미 차지한(`alarm_done`) 알람이라 창을 닫아도 다시 울리지 않는다.
// 저장이 실패하면 줄을 남겨 다시 누를 수 있게 한다(원본 1.26.2). 창 높이는 내용에 맞춘다(줄이 줄면 창도 준다).
import { h, $ } from "../dom.js";
import { invoke } from "../api.js";
import { bootFloat, buildFrame, floatHead, say, showWindow, windowButtons } from "./common.js";

const close = () => invoke("float_close_me").catch(() => {});

async function main() {
  const i = await bootFloat();
  const p = i.payload;
  if (p.kind === "notice") return notice(p);
  await rows(p);
  await showWindow();
}

/** 쉬는 시간 알림 — 원본 `MessageAlarm` */
async function notice(p) {
  const ok = h("button", { type: "button", class: "btn pri", text: "확인", onclick: close });
  const body = h("main", { class: "fl-body" },
    h("div", { class: "al-list" }, h("p", { class: "al-head", text: `[알람] ${p.title || "알림"}` }), h("p", { class: "al-msg", text: p.text || "" })),
    h("div", { class: "al-foot" }, ok));
  buildFrame(floatHead(p.title || "알람", windowButtons(close)).el, body);
  addEventListener("keydown", (e) => { if (e.key === "Enter" || e.key === "Escape") { e.preventDefault(); close(); } });
  await fit(body);
  await showWindow();
  ok.focus();
}

let fitSeq = Date.now(); // 맞춤 번호 — 앱이 겹쳐 돌다 늦게 끝난 옛 높이를 버리게(R0748). 창을 다시 읽어도 앞서 보낸 번호보다 커지도록 시각으로 시작한다

/** 창 높이 = 머리 줄·상태 줄·칸 둘레 + 목록의 원래 높이 + [모두 닫기]/[확인] 줄(목록은 늘어나지 않고 내용만큼만 차지한다) */
async function fit(body) {
  const list = body.querySelector(".al-list"), foot = body.querySelector(".al-foot"), cs = getComputedStyle(body);
  await new Promise((r) => requestAnimationFrame(r));
  const need = $("#app").offsetHeight - body.clientHeight + parseFloat(cs.paddingTop) + parseFloat(cs.paddingBottom) + list.scrollHeight + foot.offsetHeight;
  await invoke("float_alarm_fit", { seq: ++fitSeq, height: Math.ceil(need) }).catch(() => {});
}

/** 할 일 알람·놓친 알람 — 원본 `AlarmWindow` */
async function rows(p) {
  const list = h("div", { class: "al-list" });
  const body = h("main", { class: "fl-body" }, list, h("div", { class: "al-foot" }, h("button", { type: "button", class: "btn", text: "모두 닫기", onclick: close })));
  buildFrame(floatHead(p.kind === "missed" ? "놓친 알람" : "할 일 알람", windowButtons(close)).el, body);
  if (p.note) list.append(h("p", { class: "al-note", text: p.note }));
  const box = new Map();
  const drop = (id) => {
    box.get(id)?.remove();
    box.delete(id);
    if (!box.size) close(); else fit(body);
  };
  const act = async (what, id) => {
    try { await invoke("float_alarm_act", { what, id }); } catch (e) { say(`${e} (잠시 뒤 다시 누르세요)`, "error"); return; }   // 저장 실패 — 줄을 남긴다
    drop(id);
  };
  for (const r of p.rows) {
    const row = h("div", { class: "al-row", "data-id": r.id },
      h("p", { class: "al-title" }, h("span", { class: "al-at", text: r.text }), r.title),
      h("div", { class: "al-btns" },
        h("button", { type: "button", class: "btn pri", text: "열기", onclick: () => act("open", r.id) }),
        h("button", { type: "button", class: "btn", text: "10분 뒤 다시", onclick: () => act("snooze", r.id) }),
        h("button", { type: "button", class: "btn", text: "끄기", onclick: () => act("off", r.id) })));
    box.set(r.id, row);
    list.append(row);
  }
  addEventListener("keydown", (e) => { if (e.key === "Escape") { e.preventDefault(); close(); } });
  await fit(body);
}

main().catch(async (e) => {
  document.body.textContent = `알람 창을 열지 못했습니다 — ${e}`;
  try { await invoke("float_ready"); } catch { /* 창이 안 뜨면 앱 쪽 안전장치(3초)가 보인다 */ }
});
