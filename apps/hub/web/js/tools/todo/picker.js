// 창 안 작은 달력 — 원본 todo.py TaskDialog.open_picker(날짜 하나)·widgets.RangePicker(기간: 시작일 → 끝일). 달 격자·주 시작 요일은 Rust(`month_grid`·`date_parse`)가 주고 여기는 눌러서 칸에 쓰기만 한다.
import { h } from "../../dom.js";

/** 기간 달력 한 번 누름 — 원본 widgets.range_pick_step: 단계 0 = 누른 날이 시작·끝(끝을 안 누르면 하루), 단계 1 = 끝(시작보다 앞이면 서로 바꿈) */
function rangePickStep(start, end, phase, d) {
  if (phase === 0 || !start) return [d, d, 1, false];
  return d >= start ? [start, d, 0, true] : [d, start, 0, true];
}

/** mode "single": open(input) / "range": open(startInput, endInput). 열고 닫기만 이 객체가 맡는다 */
export function createPicker(app, mode = "single") {
  const el = h("div", { class: "td-picker", hidden: true });
  let ym = null, start = "", end = "", phase = 0, inputs = [], cur = null;

  const parse = async (text) => (text && text.trim() ? (await app.call("date_parse", { text }))?.iso || "" : "");
  const write = () => {
    if (mode === "single") inputs[0].value = start || "";
    else { inputs[0].value = start || ""; inputs[1].value = end || ""; }
  };
  async function draw(step = 0) {
    const g = await app.call("month_grid", { ym, step });
    if (!g) return;
    ym = g.ym; el.hidden = false;
    const click = (d) => {
      if (mode === "single") { start = d; write(); close(); return; }
      const [a, b, p, done] = rangePickStep(start, end, phase, d);
      start = a; end = b; phase = p; write();
      if (done) close(); else draw();
    };
    const label = mode === "range" ? `기간 ${phase ? "끝일을 누르세요" : "시작일을 누르세요"}` : "날짜 고르기";
    el.replaceChildren(
      h("div", { class: "td-picker-head" },
        h("span", { class: "faint", text: label }),
        h("button", { type: "button", class: "btn sm sq", text: "◀", "aria-label": "이전 달", onclick: () => draw(-1) }),
        h("b", { text: g.title }),
        h("button", { type: "button", class: "btn sm sq", text: "▶", "aria-label": "다음 달", onclick: () => draw(1) }),
        h("button", { type: "button", class: "btn sm", text: "오늘", onclick: () => click(g.today) }),
        h("button", { type: "button", class: "btn sm", text: "지우기", onclick: () => { start = end = ""; phase = 0; write(); close(); } }),
        h("button", { type: "button", class: "btn sm ghost", text: "닫기", onclick: () => close() })),
      h("div", { class: "td-picker-grid" },
        ...g.head.map((n) => h("span", { class: "td-pk-h faint", text: n })),
        ...g.weeks.flat().map((c) => h("button", { type: "button", class: "td-pk" + (c.other ? " other" : "") + (c.date === g.today ? " today" : "") + (start && (mode === "single" ? c.date === start : c.date >= start && c.date <= (end || start)) ? " cur" : ""), text: String(c.day), "data-date": c.date, onclick: () => click(c.date) }))));
  }
  function close() { el.hidden = true; el.replaceChildren(); cur = null; }
  async function open(...ins) {
    inputs = ins; cur = ins[0];
    start = await parse(ins[0].value); end = mode === "range" ? await parse(ins[1].value) : "";
    if (mode === "range" && !start) start = end;
    phase = 0;
    const base = start || g0();
    ym = [Number(base.slice(0, 4)), Number(base.slice(5, 7))];
    await draw();
  }
  const g0 = () => app.st?.today || new Date().toISOString().slice(0, 10);
  return { el, open, close, toggle: async (...ins) => { if (!el.hidden && cur === ins[0]) close(); else await open(...ins); }, get isOpen() { return !el.hidden; } };
}
