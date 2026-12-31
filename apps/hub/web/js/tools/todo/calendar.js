// 달력 페이지 — 원본 TodoTab._build_calendar·_cal_draw·_cal_list + todo_calview.py + todo_undated.py + calendar_layout.py.
// 달·주 격자·막대 줄 배치·날짜 목록·날짜 없음 목록·네 칸 배치는 Rust(`calendar`·`day_list`·`undated`·`layout_*`)가 계산하고, 여기는 그리기와 끌기(막대 날짜 이동·빈 날짜 끌어 새 일정)만 한다.
import { h } from "../../dom.js";
import { dragger, colorOf, labelColor, md, isoOf, markOver } from "./util.js";
import { taskMenu, taskLabel } from "./task_menu.js";
import { createLayout } from "./layout.js";
import { planMenu, planLabel, openScheduleDialog, openPlanItem } from "./plan.js";
import { createCanvasView } from "./memo.js";
import { oneLine } from "../../one_line.js";

const VIEWS = [["month", "월"], ["week", "주"]];   // 일 보기는 뺌 [사용자 2026-11-23] — 그날 목록 칸이 늘 있다
const UNDATED_HINT = "달력 날짜에 끌어 놓으면 그날 마감 · 누르면 열기";   // 원본 todo_undated.HINT
const DAY_HINT = "제목을 끌어 순서를 바꿉니다. 빈 곳에 놓으면 끝으로 갑니다.";
const NUM_EM = 1.75, MORE_EM = 1.3, BAR_EM = 1.55;   // 날짜 숫자 줄·"+N" 줄·막대 한 줄 높이(em) — 막대 줄 수 계산용

const parseIso = (s) => { const [y, m, d] = s.split("-").map(Number); return new Date(Date.UTC(y, m - 1, d)); };
const daysBetween = (a, b) => Math.round((parseIso(b) - parseIso(a)) / 86400000);

export function createCalendar(app) {
  const set = app.set;
  const today = app.st?.today || isoOf(new Date());
  const cal = { view: ["month", "week"].includes(set.calendar_view) ? set.calendar_view : "month", month: [Number(today.slice(0, 4)), Number(today.slice(5, 7))], sel: today, planSel: null, lanesFor: 6 };
  let hideDone = !!set.hide_done, dayHideDone = !!set.day_hide_done;   // 그날 목록은 달력의 [완료 숨기기]와 따로 — 기본으로 완료도 보인다(사용자 2026-12-30)
  const el = h("div", { class: "td-page td-calendar" });

  // ── 달력 칸 ──
  const title = h("h3", { class: "td-cal-title" });
  const viewBtns = Object.fromEntries(VIEWS.map(([v, t]) => [v, h("button", { type: "button", class: "btn sm", text: t, "aria-label": `${t} 보기`, onclick: () => setView(v) })]));
  const hideChk = h("input", { type: "checkbox", "aria-label": "완료 숨기기", onchange: (e) => { hideDone = e.target.checked; app.save({ hide_done: hideDone }); render(); } });
  const todayBtn = h("button", { type: "button", class: "btn sm", text: "오늘", onclick: () => goToday() });
  const seg = h("span", { class: "td-seg" }, ...Object.values(viewBtns)), hideLab = h("label", { class: "chk" }, hideChk, h("span", { text: "완료 숨기기" }));
  const bar = h("div", { class: "td-cal-bar" },
    h("button", { type: "button", class: "btn sm sq", text: "◀", "aria-label": "이전", onclick: () => step(-1) }),
    todayBtn,
    h("button", { type: "button", class: "btn sm sq", text: "▶", "aria-label": "다음", onclick: () => step(1) }),
    seg, title, h("span", { class: "td-grow" }), hideLab);
  oneLine(app.ctx, bar, { fold: [hideLab, seg, todayBtn], root: el, title: "달력 더 보기", sm: true });
  const head = h("div", { class: "td-cal-head" });
  const weeksEl = h("div", { class: "td-weeks" });
  const calBox = h("div", { class: "td-cal-box" }, bar, head, weeksEl);

  // ── 날짜 없음 칸 ──
  const undCount = h("span", { class: "td-und-count" });   // 제목 줄에
  const undList = h("div", { class: "td-und-list" });
  const undBox = h("div", { class: "td-und" }, h("div", { class: "faint td-hint", text: UNDATED_HINT }), undList);

  // ── 그날 목록 칸 ──
  const dayLab = h("div", { class: "td-day-lab" });
  const dayHideChk = h("input", { type: "checkbox", "aria-label": "그날 목록 완료 숨기기", onchange: (e) => { dayHideDone = e.target.checked; app.save({ day_hide_done: dayHideDone }); drawDay(); } });
  const dayHideLab = h("label", { class: "chk", title: "이 목록에만 듣습니다 — 달력의 [완료 숨기기]와 따로" }, dayHideChk, h("span", { text: "완료 숨기기" }));
  const dayTop = h("div", { class: "td-day-top" }, dayLab, dayHideLab);   // 제목 줄에
  const dayLine = oneLine(app.ctx, dayTop, { fold: [dayHideLab], root: el, title: "그날 목록 더 보기", sm: true });
  const daySub = h("div", { class: "faint" });
  const dayPlan = h("div", { class: "td-day-plan" });
  const dayRows = h("div", { class: "td-day-rows", "data-drop": "dayend" });
  const dayPlanBtn = h("button", { type: "button", class: "btn", text: "새 일정", title: "이 날짜로 새 일정(참고용 — 팀원 휴가 등). 달력에서 빈 날짜를 끌면 그 기간으로.\nCtrl 을 누른 채 끌면 그 기간으로 새 할 일.", onclick: () => openScheduleDialog(app, { defaults: { start: cal.sel, end: cal.sel } }) });
  const dayFoot = h("div", { class: "td-day-foot" }, h("button", { type: "button", class: "btn pri grow", text: "이 날짜로 새 할 일", title: "이 날짜로 새 할 일", onclick: () => app.newTask({ due: cal.sel }) }), dayPlanBtn);
  oneLine(app.ctx, dayFoot, { fold: [dayPlanBtn], root: el, title: "더 보기" });
  const dayBox = h("div", { class: "td-daybox" }, daySub, dayPlan, h("div", { class: "faint td-hint", text: DAY_HINT }), dayRows, dayFoot);

  // ── 메모판 칸(같은 메모, 다른 보기 기억 키) ──
  const notes = createCanvasView(app, { key: "calendar_notes_canvas", compact: true });

  const state = { tree: null, collapsed: [], hidden: [] };
  const layout = createLayout(app, { calendar: calBox, undated: undBox, notes: notes.el, day: dayBox }, state, async (s) => { await app.save({ calendar_layout: { tree: s.tree, collapsed: s.collapsed, hidden: s.hidden } }, { replace: true }); }, { calendar: bar }, { undated: undCount, notes: notes.bar, day: dayTop });
  el.append(layout.el);
  layout.el.addEventListener("td-arranged", () => { if (!app.loading) drawGrid(); notes.resize?.(); });
  (async () => {
    const r = await app.call("layout_normalize", { value: set.calendar_layout ?? null, legacy: typeof set.undated_notes_ratio === "number" ? set.undated_notes_ratio : null, day_ratio: 0.75 });
    if (r) { state.tree = r.tree; state.collapsed = r.collapsed; state.hidden = r.hidden || []; layout.arrange(); }
  })();

  // ───── 보기·이동 ─────
  function paintView() {
    for (const [v, b] of Object.entries(viewBtns)) { b.classList.toggle("on", v === cal.view); b.setAttribute("aria-pressed", String(v === cal.view)); }
  }
  async function setView(v) {
    cal.view = v;
    if (cal.sel) cal.month = [Number(cal.sel.slice(0, 4)), Number(cal.sel.slice(5, 7))];
    app.save({ calendar_view: v });
    paintView(); await render();
  }
  async function step(n) {
    const r = await app.call("view_step", { view: cal.view, month: cal.month, sel: cal.sel, n });
    if (r) { cal.month = r.month; cal.sel = r.sel || cal.sel; await render(); }
  }
  async function goToday() { const t = app.st?.today || isoOf(new Date()); cal.month = [Number(t.slice(0, 4)), Number(t.slice(5, 7))]; cal.sel = t; await render(); }
  async function selectDate(d) { cal.sel = d; await render(); }

  // ───── 달력 격자 ─────
  let gridSeq = 0;
  async function drawGrid() {
    if (!weeksEl.isConnected) return;
    const my = ++gridSeq;
    const emPx = parseFloat(getComputedStyle(weeksEl).fontSize) || 14;
    const lanesFor = (n) => Math.max(0, Math.floor((weeksEl.clientHeight / n / emPx - NUM_EM - MORE_EM) / BAR_EM));
    const ask = (n) => app.call("calendar", { view: cal.view, month: cal.month, sel: cal.sel, hide_done: hideDone, lanes: lanesFor(n), selected: app.selected || null, plan_sel: cal.planSel, filter: app.filter.arg() });
    let c = await ask(cal.lanesFor);
    if (c && c.weeks.length !== cal.lanesFor) { cal.lanesFor = c.weeks.length; c = await ask(cal.lanesFor); }
    if (!c || my !== gridSeq) return;
    cal.month = c.month; title.textContent = c.title;
    head.replaceChildren(...c.head.map((d) => h("span", { class: "td-wd", style: { color: colorOf(d.color) }, text: d.name })));
    weeksEl.replaceChildren(...c.weeks.map((w) => week(w, c)));
  }

  function week(w, c) {
    const days = h("div", { class: "td-days" }, ...w.days.map((d) => h("div", { class: "td-day" + (d.other ? " other" : "") + (d.today ? " today" : "") + (d.sel ? " sel" : "") + (d.over ? " over" : ""), "data-date": d.date, role: "gridcell", "aria-label": `${d.date} ${d.count}건` },
      h("span", { class: "td-num", style: { color: colorOf(d.color) }, text: d.num }),
      c.tiny && d.count ? h("span", { class: "td-cnt", text: `${d.count}건` }) : null,
      !c.tiny && d.more ? h("span", { class: "td-more", text: `+${d.more}`, "data-more": d.date }) : null)));
    const layer = h("div", { class: "td-bars" });
    for (const b of w.bars) for (const s of b.segs) layer.append(barEl(b, s));
    return h("div", { class: "td-week" }, days, layer);
  }

  function barEl(b, s) {
    const isPlan = b.kind === "plan";
    const lab = b.label ? labelColor(b.label) : "";
    const st = { left: `calc(${s.a} / 7 * 100% + 2px)`, width: `calc(${s.e - s.a + 1} / 7 * 100% - 4px)`, top: `calc(${NUM_EM}em + ${b.lane * BAR_EM}em)`, height: `${BAR_EM - 0.12}em` };
    if (isPlan) { if (b.color) st["--pc"] = b.color; }
    else { st.background = colorOf(b.fill); st.color = colorOf(b.fg); st.borderColor = colorOf(b.edge); }
    if (lab) st["--lab"] = lab;
    const n = h("div", { class: "td-bar" + (isPlan ? " plan" : "") + (b.preview ? " preview" : "") + (b.sel ? " sel" : "") + (s.lo ? " lo" : "") + (s.ro ? " ro" : "") + (b.high ? " high" : "") + (lab ? " labeled" : ""),
      style: st, "data-kind": b.kind, "data-id": b.id, title: `${b.title}${b.rep ? " " + b.rep : ""}`, role: "button" },
    h("span", { class: "td-bar-tx", text: (b.high ? "! " : "") + b.title + (b.rep ? " " + b.rep : "") }));
    if (!b.preview) n.dataset.hit = "1";
    n._bar = b;
    return n;
  }

  const dateAt = (x, y) => { for (const e of document.elementsFromPoint(x, y)) if (e.classList && e.classList.contains("td-day")) return e.dataset.date; return null; };
  const highlight = (from, to, cls = "td-over") => {
    for (const d of weeksEl.querySelectorAll(".td-day." + cls)) d.classList.remove(cls);
    if (!from || !to) return;
    const [a, b] = from <= to ? [from, to] : [to, from];
    for (const d of weeksEl.querySelectorAll(".td-day")) if (d.dataset.date >= a && d.dataset.date <= b) d.classList.add(cls);
  };

  weeksEl.addEventListener("pointerdown", (e) => {
    if (e.button === 1) { e.preventDefault(); return; }
    if (e.button !== 0) return;
    const barNode = e.target.closest(".td-bar");
    const from = dateAt(e.clientX, e.clientY);
    if (barNode && barNode._bar && barNode.dataset.hit) {
      const b = barNode._bar;
      const shiftable = b.kind === "task" || (b.kind === "plan" && b.cal && b.cal[0] === "schedule");
      dragger(e, {
        onStart: () => (shiftable ? { ghost: h("div", { class: "td-ghost-bar", text: b.title }) } : false),
        onMove: (ev) => { const t = dateAt(ev.clientX, ev.clientY); highlight(t, t); },
        onEnd: async (ev, ok) => {
          highlight(null, null);
          const t = dateAt(ev.clientX, ev.clientY);
          if (!ok || !from || !t || t === from) return;
          const days = daysBetween(from, t);
          if (b.kind === "task") { app.selected = b.id; cal.planSel = null; await app.run("shift_task", { tid: b.id, days }); }
          else { cal.planSel = b.cal; await app.run("plan_shift", { id: b.cal[1], days }); }
        },
        onClick: () => { if (b.kind === "task") { app.selected = b.id; cal.planSel = null; } else cal.planSel = b.cal; if (from) cal.sel = from; render(); },
      });
      return;
    }
    if (e.target.closest(".td-more")) { if (from) selectDate(from); return; }
    if (!from) return;
    // 빈 날짜: 누르면 고르기, 끌면 그 기간으로 새 일정(Ctrl 이면 새 할 일)
    dragger(e, {
      onStart: () => ({ ghost: h("div", { class: "td-ghost-bar", text: "새 일정" }) }),
      onMove: (ev) => {
        const t = dateAt(ev.clientX, ev.clientY) || from;
        highlight(from, t, "td-range");
        const n = Math.abs(daysBetween(from, t)) + 1;
        const g = document.querySelector(".td-ghost");
        if (g) g.textContent = `${ev.ctrlKey ? "새 할 일" : "새 일정"} (${n}일)`;
      },
      onEnd: async (ev, ok) => {
        highlight(null, null, "td-range");
        const t = dateAt(ev.clientX, ev.clientY) || from;
        if (!ok) return;
        const [a, z] = from <= t ? [from, t] : [t, from];
        if (ev.ctrlKey) app.newTask({ start: a, due: z });   // 사용자 2026-10-20: Ctrl+끌기 = 시작~마감 새 할 일
        else openScheduleDialog(app, { defaults: { start: a, end: z } });
      },
      onClick: () => { cal.planSel = null; selectDate(from); },
    });
  });
  weeksEl.addEventListener("dblclick", (e) => {
    const b = e.target.closest(".td-bar");
    if (b && b._bar && b.dataset.hit) { if (b._bar.kind === "task") app.editTask(b._bar.id); else openPlanItem(app, b._bar.cal[0], b._bar.cal[1]); return; }
    const d = dateAt(e.clientX, e.clientY);
    if (d && !e.target.closest(".td-more")) app.newTask({ due: d });
  });
  weeksEl.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    const b = e.target.closest(".td-bar");
    if (!b || !b._bar || !b.dataset.hit) return;
    const pos = { x: e.clientX, y: e.clientY };
    if (b._bar.kind === "task") { app.selected = b._bar.id; taskMenu(app, b._bar.id, pos); } else { cal.planSel = b._bar.cal; planMenu(app, b._bar.cal[0], b._bar.cal[1], pos); }
  });
  weeksEl.addEventListener("auxclick", (e) => {
    if (e.button !== 1) return;
    e.preventDefault();
    const b = e.target.closest(".td-bar");
    if (!b || !b._bar || !b.dataset.hit) return;
    const pos = { x: e.clientX, y: e.clientY };
    if (b._bar.kind === "task") { app.selected = b._bar.id; taskLabel(app, b._bar.id, pos); } else planLabel(app, b._bar.cal[0], b._bar.cal[1], pos);
  });

  // ───── 날짜 목록 ─────
  async function drawDay() {
    const d = await app.call("day_list", { date: cal.sel, view: cal.view, hide_done: dayHideDone, orders: app.set.calendar_day_order || {}, filter: app.filter.arg() });
    if (!d) return;
    dayLab.textContent = d.label; daySub.textContent = d.sub;
    dayPlan.replaceChildren(...d.plan.map((p) => h("button", { type: "button", class: "td-plan-row", style: { color: p.color }, title: p.text, onclick: () => openPlanItem(app, p.kind, p.id) },
      h("span", { class: "td-plan-mark", style: p.label ? { color: labelColor(p.label) } : null, text: "▨" }), h("span", { text: p.text }))));
    dayLab.title = d.label;
    dayBox.classList.toggle("late", !!d.late); dayHideLab.hidden = !!d.late; dayLine.arrange();   // 지난 것만 볼 때는 완료 숨기기가 없다
    dayRows.replaceChildren(...d.rows.map((r) => dayRow(r, d.late)));
  }

  function dayRow(r, late) {
    const lab = r.label ? labelColor(r.label) : "";
    const chk = h("input", { type: "checkbox", class: "td-chk", "aria-label": `완료: ${r.title}`, onpointerdown: (e) => e.stopPropagation(), onclick: (e) => e.stopPropagation(), onchange: () => app.run("toggle_done", { tid: r.id }) });
    chk.checked = !!r.done;
    const n = h("div", { class: "td-dayrow st-" + (r.status || "none") + (app.selected === r.id ? " sel" : ""), "data-tid": r.id, "data-drop": "dayrow", tabindex: "0", role: "row", style: lab ? { "--lab": lab } : null },
      chk, h("span", { class: "td-dr-title", text: r.title, title: r.title }), h("span", { class: "td-dr-col muted", text: r.col }), h("span", { class: "td-dr-span muted", text: r.span }));
    n.addEventListener("pointerdown", (e) => {
      if (e.button !== 0) return;
      dragger(e, {
        onStart: () => (late ? false : { ghost: h("div", { class: "td-ghost-card", text: r.title }) }),
        onMove: (ev) => { const t = document.elementFromPoint(ev.clientX, ev.clientY)?.closest("[data-drop=dayrow],[data-drop=dayend]"); markOver(t && t.dataset.tid !== r.id ? t : null, dayRows); },
        onEnd: async (ev, ok) => {
          const t = document.elementFromPoint(ev.clientX, ev.clientY)?.closest("[data-drop=dayrow],[data-drop=dayend]");
          markOver(null, dayRows);
          if (!ok || !t) return;
          const o = await app.call("day_order", { date: cal.sel, moved: r.id, target: t.dataset.drop === "dayrow" ? t.dataset.tid : null, hide_done: dayHideDone, orders: app.set.calendar_day_order || {}, filter: app.filter.arg() });
          if (!o || !o.planned) return;
          // 중첩 객체는 합쳐 저장된다 — 이 날짜 것만 넘겨 다른 창이 저장한 다른 날짜 순서를 덮지 않는다(원본 drop_day)
          await app.save({ calendar_day_order: { [cal.sel]: o.planned } });
          app.selected = r.id; app.say(o.msg, "ok"); await drawDay();
        },
        onClick: () => { app.selected = r.id; for (const x of dayRows.children) x.classList.toggle("sel", x.dataset.tid === r.id); drawGrid(); },
      });
    });
    n.addEventListener("dblclick", () => app.editTask(r.id));
    n.addEventListener("auxclick", (e) => { if (e.button === 1) { e.preventDefault(); taskLabel(app, r.id, { x: e.clientX, y: e.clientY }); } });
    n.addEventListener("contextmenu", (e) => { e.preventDefault(); });
    return n;
  }

  // ───── 날짜 없음 목록 ─────
  async function drawUndated() {
    const u = await app.call("undated", { hide_done: hideDone, filter: app.filter.arg() });
    if (!u) return;
    undCount.textContent = `${u.count}건`;
    undList.replaceChildren(...(u.rows.length ? u.rows.map(undRow) : [h("div", { class: "faint", text: "없음" })]));
  }
  function undRow(r) {
    const lab = r.label ? labelColor(r.label) : "";
    const n = h("div", { class: "td-undrow" + (r.done ? " done" : "") + (app.selected === r.id ? " sel" : ""), "data-tid": r.id, tabindex: "0", role: "button", title: `${r.full}\n${UNDATED_HINT}`, style: lab ? { "--lab": lab } : null }, h("span", { text: r.title }));
    n.addEventListener("pointerdown", (e) => {
      if (e.button !== 0) return;
      dragger(e, {
        onStart: () => ({ ghost: h("div", { class: "td-ghost-card", text: r.full }) }),
        onMove: (ev) => { const t = dateAt(ev.clientX, ev.clientY); highlight(t, t); },
        onEnd: async (ev, ok) => { highlight(null, null); const t = dateAt(ev.clientX, ev.clientY); if (ok && t) { app.selected = r.id; await app.run("drop_undated", { tid: r.id, date: t }); } },
        onClick: () => { app.selected = r.id; app.editTask(r.id); },
      });
    });
    n.addEventListener("auxclick", (e) => { if (e.button === 1) { e.preventDefault(); taskLabel(app, r.id, { x: e.clientX, y: e.clientY }); } });
    return n;
  }

  async function render() {
    hideChk.checked = hideDone; dayHideChk.checked = dayHideDone;
    paintView();
    await Promise.all([drawGrid(), drawDay(), drawUndated(), notes.render()]);
  }
  return { el, render, flush: (exit) => notes.flush(exit), save: (exit) => notes.save(exit), leave: () => notes.finish?.(), dispose() { layout.dispose(); notes.dispose?.(); }, external: (r) => notes.external?.(r) };
}
