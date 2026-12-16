// 바탕화면 시계 창(원본 ui/desk_clock.py + ui/clock.py `Clock`) — 디지털·아날로그, [−] [100%] [+] [✥] [맨 위], 휠 = 크기, 더블클릭 = 허브 열기, 우클릭 = 메뉴(윈도 기본 메뉴 — Rust).
// 글자·바늘·크기는 모두 Rust(`float_clock_tick`)가 계산해 주고 여기는 그리기만 한다. 설정이 바뀐 것(설정 창·메뉴·다른 곳)도 이 값으로 따라온다.
import { h } from "../dom.js";
import { invoke } from "../api.js";
import { DRAG } from "../windrag.js";
import { svg, drawFace, styleTime } from "../clockface.js";
import { bootFloat, headBtn, listen, ontopButton, showWindow } from "./common.js";

const NEXT_SEC = 30;   // 원본 `Clock.next_line` — 다음 알람·할 일 줄은 30초마다 다시 셈

async function main() {
  await bootFloat();
  const k = () => parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--k")) || 1;
  let st = null, last = "", locked = false, nextAt = 0, nextText = "";

  const time = h("div", { class: "ck-time" }), date = h("div", { class: "ck-date" });
  const digital = h("div", { class: "ck-digital" }, time, date);
  const face = svg("svg", { class: "ck-face", role: "img", "aria-label": "아날로그 시계" });
  const aDate = h("div", { class: "ck-ad" }), aDay = h("div", { class: "ck-ad" });
  const analog = h("div", { class: "ck-analog" }, face, h("div", { class: "ck-adt" }, aDate, aDay));
  const next = h("div", { class: "ck-next" });
  const minus = headBtn("", "시계 작게", "", () => scale(-1), "−");
  const pct = h("button", { type: "button", class: "btn ghost sm ck-pct", title: "시계 크기(배율) — 누르면 100%. [−]·[+]·휠·우클릭 메뉴에서 바꾸기", onclick: () => scale(0) });
  const plus = headBtn("", "시계 크게", "", () => scale(1), "+");
  const grip = h("button", { type: "button", class: "btn ghost sm sq ck-grip", "aria-label": "시계 옮기기", ...DRAG }, "✥");
  const top = ontopButton(true, (on) => invoke("float_clock_set", { values: { ontop: on } }), "맨 위에 고정됨 — 누르면 풀기", "맨 위에 고정 — 시계를 다른 창 위에 늘 둡니다");
  const btns = h("div", { class: "ck-btns" }, minus, pct, plus, grip, top.el);
  const panel = h("div", { class: "ck" }, h("div", { class: "ck-main" }, digital, analog), next, btns);
  document.getElementById("app").append(panel);

  async function scale(delta) {
    try { await invoke("float_clock_scale", { delta }); } catch (e) { console.error(e); }
    await tick();
  }

  function render(v) {
    const s = v.state, style = v.style, kk = k();
    st = s;
    locked = !!s.locked;
    const key = JSON.stringify([v.time, v.date, v.a_date, v.a_day, v.hands, s, style, v.diam, nextText, kk]);
    if (key === last) return;
    last = key;
    panel.style.opacity = String(s.opacity);
    panel.style.borderRadius = style.rounding + "px";
    digital.hidden = s.mode !== "digital";
    analog.hidden = s.mode !== "analog";
    time.textContent = v.time;
    styleTime(time, v, style, kk);
    date.textContent = v.date;
    date.hidden = !v.date;
    aDate.textContent = v.a_date; aDate.hidden = !v.a_date;
    aDay.textContent = v.a_day; aDay.hidden = !v.a_day;
    if (s.mode === "analog") drawFace(face, v, kk, style);
    next.textContent = nextText;
    next.hidden = !(style.show_next && nextText);
    btns.hidden = !!s.menu_hidden;
    pct.textContent = v.scale_label;
    grip.disabled = locked;
    grip.title = locked ? "위치 고정 중 — 우클릭 메뉴에서 풀면 끌어 옮길 수 있습니다" : "끌어서 시계를 옮기기";
    if (locked) grip.removeAttribute("data-drag"); else grip.setAttribute("data-drag", "");
    top.set(s.ontop);
  }

  let fitted = "";
  // 맞춤 번호 — 앱이 겹쳐 돌다 늦게 끝난 옛 크기를 버리게(R0748). 창을 다시 읽어도 앞서 보낸 번호보다 커지도록 시각으로 시작한다
  let fitSeq = Date.now();
  function fit() {
    const r = panel.getBoundingClientRect();
    const key = `${Math.ceil(r.width)}x${Math.ceil(r.height)}`;
    if (key === fitted) return;
    fitted = key;
    invoke("float_clock_fit", { seq: ++fitSeq, width: Math.ceil(r.width), height: Math.ceil(r.height) }).catch(() => {});
  }

  async function tick() {
    try {
      const v = await invoke("float_clock_tick");
      if (v.style.show_next && Date.now() >= nextAt) {
        nextAt = Date.now() + NEXT_SEC * 1000;
        try { nextText = await invoke("float_clock_next"); } catch { nextText = ""; }
      }
      if (!v.style.show_next) nextText = "";
      render(v);
      fit();
    } catch (e) { console.error(e); }
  }

  new ResizeObserver(fit).observe(panel);
  panel.addEventListener("contextmenu", (e) => { e.preventDefault(); invoke("float_clock_popup").catch((err) => console.error(err)); });
  panel.addEventListener("dblclick", (e) => { if (!e.target.closest(".ck-btns")) invoke("float_show_main").catch(() => {}); });   // 더블클릭 = 허브 열기
  panel.addEventListener("wheel", (e) => { e.preventDefault(); if (e.deltaY) scale(e.deltaY < 0 ? 1 : -1); }, { passive: false });   // 휠 = 크기
  await listen("float:clock", () => tick());
  await tick();
  setInterval(tick, 1000);
  await showWindow();
}

main().catch(async (e) => {
  document.body.textContent = `시계를 열지 못했습니다 — ${e}`;
  try { await invoke("float_ready"); } catch { /* 창이 안 뜨면 앱 쪽 안전장치(3초)가 보인다 */ }
});
