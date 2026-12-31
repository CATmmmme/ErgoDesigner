// 일정·회의 — 원본 ui/tabs/todo_plan.py(Plan·ScheduleDialog). 일정 표 걸러내기·정렬·종류·회의 저장 합치기·할 일로 보내기는 Rust(`schedule_list`·`sched_*`·`meeting_*`·`send_line`·`band`)가 하고,
// 여기는 표·편집 창·회의 편집기를 그리고 입력을 모아 보낸다(회의 칸은 0.8초 쉬면 저장 — 원본 SAVE_DELAY).
import { h } from "../../dom.js";
import { invoke } from "../../api.js";
import { openMenu } from "../../menu.js";
import { floatFail } from "../../status.js";
import { modal, labelMenu, labelColor, debounced, ask, dot } from "./util.js";
import { createPicker } from "./picker.js";
import { createTagRow } from "./filter.js";
import { markList } from "../../findmark.js";
import { oneLine } from "../../one_line.js";

const SAVE_DELAY = 800;   // 원본 todo_plan.SAVE_DELAY = 0.8초
const SCHED_HINT = "일정은 참고용입니다(팀원 휴가·출장·교육 등) — 칸반·완료 체크·알람·보고서에는 들어가지 않습니다.\n표에서 더블클릭 = 편집 · 휠 클릭 = 색상 라벨 · 달력에서 빈 날짜를 끌면 그 기간으로 새 일정.";
const NEW_KIND = "새 종류…";
const ALL = "(모두)";
const DESK_ON = "바탕화면에 띄우기";
const DESK_OFF = "바탕화면에서 내리기";

// ═════════════ 일정 편집 창 ═════════════
export async function openScheduleDialog(app, { sid = null, defaults = {} } = {}) {
  const o = await app.call("sched_open", sid ? { sid } : { defaults: { label: app.filter.defaultLabel(), ...defaults } });
  if (!o) return null;
  if (o.missing) { app.say("그 일정을 찾을 수 없습니다(지워졌을 수 있음)", "warn"); return null; }
  app.busy++;
  const f = o.fields, isNew = o.is_new, opened = { ...f };
  const person = h("input", { class: "input", type: "text", placeholder: "대상자", "aria-label": "사람" });
  const kind = h("select", { class: "input td-sel", "aria-label": "종류" }, ...[...o.kinds, NEW_KIND].map((k) => h("option", { value: k, text: k })));
  const title = h("input", { class: "input", type: "text", "aria-label": "제목" });
  const start = h("input", { class: "input td-date", type: "text", "aria-label": "시작" });
  const end = h("input", { class: "input td-date", type: "text", "aria-label": "끝" });
  const note = h("textarea", { class: "td-area", rows: "4", "aria-label": "메모" });
  const msg = h("div", { class: "td-err", role: "alert" });
  const picker = createPicker(app, "range");
  person.value = f.person; kind.value = f.kind; title.value = f.title; start.value = f.start; end.value = f.end; note.value = f.note;
  const tagRow = createTagRow(); tagRow.set(f.label);
  kind.onchange = () => { if (kind.value === NEW_KIND) { kind.value = o.kinds[0] || ""; openKindsDialog(app); } };
  const form = () => ({ person: person.value, title: title.value, start: start.value, end: end.value, kind: kind.value, note: note.value, label: tagRow.get() });
  let saving = false;
  async function save() {
    if (saving) return; saving = true; msg.textContent = "";
    try {
      const r = await app.call("sched_save", { sid: isNew ? null : o.id, form: form(), opened });
      if (!r) return;
      if (r.ok === false) { msg.textContent = r.error || "저장하지 못했습니다"; return; }
      m.close(); await app.commit(r, { note: app.filter.hiddenNote(tagRow.get()) });
    } finally { saving = false; }
  }
  const lab = (t, el) => h("label", { class: "td-lab" }, h("span", { text: t }), el);
  const buttons = [{ text: "저장", pri: true, onClick: () => save() }, { text: "취소", onClick: (c) => c() }];
  if (!isNew) buttons.push({ text: "지우기", onClick: async (c) => { c(); await app.run("plan_update", { kind: "schedule", id: o.id, values: { deleted: true }, label: "일정 지움", msg: "일정을 지웠습니다(지운 일정 보기에서 되살릴 수 있습니다 · Ctrl+Z)" }); } });
  const body = h("div", { class: "td-form" },
    h("div", { class: "td-row" }, lab("사람", person), lab("종류", kind)), lab("제목", title),
    h("div", { class: "td-row" }, lab("기간", start), h("span", { text: "~" }), end, h("button", { type: "button", class: "btn", text: "달력", onclick: () => picker.toggle(start, end) })),
    picker.el, tagRow.el, lab("메모", note),
    h("div", { class: "faint td-hint", text: "날짜: 2026-10-06 · 10/6 · 오늘 · 내일 · +3 — 끝을 비우면 하루" }), msg);
  const m = modal({ title: isNew ? "새 일정" : "일정 편집", body, buttons, wide: true, cls: "td-sched-dlg", onCancel: (c) => c(), onClose: () => { app.busy = Math.max(0, app.busy - 1); } });
  (isNew ? person : title).focus();
  return m;
}

/** 달력·날짜 목록에서 일정·회의 열기 — 일정은 편집 창, 회의는 회의 페이지 */
export function openPlanItem(app, kind, id) { return kind === "schedule" ? openScheduleDialog(app, { sid: id }) : app.gotoMeeting(id); }

export async function planLabel(app, kind, id, pos) {
  const r = kind === "schedule" ? await app.call("sched_open", { sid: id }) : await app.call("meeting_get", { mid: id });
  const item = kind === "schedule" ? r?.item : r?.meeting;
  if (!item) return;
  labelMenu(pos, item.label || null, (key) => app.run("plan_update", { kind, id, values: { label: key || "" }, label: kind === "schedule" ? "일정 라벨" : "회의 라벨" }), "색상 라벨");
}

/** 회의를 바탕화면에 띄우거나 내린다(원본 `Plan.toggle_desk`) — `desk.on` 을 되돌리기 기록과 함께 저장하고, 켜면 창(Rust 바탕 회의 창)을 띄운다. 내리면 창이 2초 안에 스스로 닫힌다 */
async function toggleDesk(app, id) {
  const r = await app.call("meeting_get", { mid: id });
  const m = r?.meeting;
  if (!m) return false;
  const on = !m.desk?.on;
  const ok = await app.run("plan_update", { kind: "meeting", id, values: { desk: { ...m.desk, on } }, label: on ? "회의 바탕화면에 띄움" : "회의 바탕화면에서 내림",
    msg: on ? "회의를 바탕화면에 띄웠습니다 — 창의 [×] 또는 [바탕화면에서 내리기]로 내립니다" : "회의를 바탕화면에서 내렸습니다" });
  if (ok && on) {
    try { await invoke("float_meeting_open", { id }); } catch (e) { floatFail("바탕화면 회의 창을 띄우지 못했습니다", e); }
  }
  return ok;
}

export async function planMenu(app, kind, id, pos) {
  const deskOn = kind === "meeting" ? !!(await app.call("meeting_get", { mid: id }))?.meeting?.desk?.on : false;
  const items = kind === "schedule"
    ? [{ text: "편집", onClick: () => openScheduleDialog(app, { sid: id }) }, { text: "색상 라벨…", onClick: () => planLabel(app, kind, id, pos) },
      { text: "지우기", onClick: () => app.run("plan_update", { kind, id, values: { deleted: true }, label: "일정 지움", msg: "일정을 지웠습니다(지운 일정 보기에서 되살릴 수 있습니다 · Ctrl+Z)" }) }]
    : [{ text: "회의 열기", onClick: () => app.gotoMeeting(id) }, { text: deskOn ? DESK_OFF : DESK_ON, onClick: () => toggleDesk(app, id) }, { text: "색상 라벨…", onClick: () => planLabel(app, kind, id, pos) }];
  openMenu(pos, items);
}

// ═════════════ 종류 관리 ═════════════
async function openKindsDialog(app) {
  const list = h("div", { class: "td-kinds" });
  const msg = h("div", { class: "td-err", role: "alert" });
  const newName = h("input", { class: "input", type: "text", placeholder: "새 종류 이름", "aria-label": "새 종류 이름" });
  const newColor = h("input", { type: "color", class: "td-color", value: "#a0a8b0", "aria-label": "새 종류 색" });
  const apply = async (name, args) => { const r = await app.call(name, args); if (!r) return; if (r.ok === false) msg.textContent = r.why || r.error || ""; else { msg.textContent = ""; await app.commit(r); } await draw(); };
  async function draw() {
    const k = await app.call("kinds_list", {});
    if (!k) return;
    list.replaceChildren(...k.kinds.map((x) => {
      const isMeet = x.id === k.meeting;
      const name = h("input", { class: "input", type: "text", value: x.name, disabled: isMeet, "aria-label": `${x.name} 이름`, onchange: () => apply("kind_edit", { kid: x.id, name: name.value }) });
      const color = h("input", { type: "color", class: "td-color", value: /^#[0-9a-fA-F]{6}$/.test(x.color) ? x.color.toLowerCase() : "#a0a8b0", "aria-label": `${x.name} 색`, onchange: () => apply("kind_edit", { kid: x.id, color: color.value }) });
      return h("div", { class: "td-row" }, color, name, isMeet ? h("span", { class: "faint", text: "(회의 날짜 — 색만)" }) : h("button", { type: "button", class: "btn sm", text: "지우기", onclick: () => apply("kind_delete", { kid: x.id }) }));
    }));
  }
  modal({ title: "일정 종류 관리", wide: true, cls: "td-kinds-dlg",
    body: h("div", { class: "td-form" }, h("div", { class: "faint td-hint", text: "종류별 색이 달력 일정 막대에 쓰입니다. 쓰는 일정이 있는 종류는 지울 수 없습니다." }), list,
      h("div", { class: "td-row" }, newColor, newName, h("button", { type: "button", class: "btn", text: "더하기", onclick: async () => { await apply("kind_add", { name: newName.value, color: newColor.value }); newName.value = ""; } })), msg),
    buttons: [{ text: "닫기", pri: true, onClick: (c) => c() }], onCancel: (c) => c(), enter: false });
  await draw();
}

// ═════════════ 일정 페이지 ═════════════
export function createSchedule(app) {
  const el = h("div", { class: "td-page td-sched" });
  const f = { text: "", person: ALL, kind: ALL, from: "", to: "", sort: "start", reverse: false };
  let deleted = false, rows = [], sel = new Set(), anchor = null, filterOpen = !!app.set.schedule_filter_open;
  const text = h("input", { class: "input td-find", type: "text", placeholder: "제목·메모·사람으로 찾기", "aria-label": "찾기", oninput: (e) => { f.text = e.target.value; render(); } });
  const filterBtn = h("button", { type: "button", class: "btn", onclick: () => { filterOpen = !filterOpen; app.save({ schedule_filter_open: filterOpen }); render(); } });
  const count = h("span", { class: "faint" });
  const delBtn = h("button", { type: "button", class: "btn", text: "지우기", onclick: () => act("delete") });
  const delChk = h("input", { type: "checkbox", "aria-label": "지운 일정 보기", onchange: (e) => { deleted = e.target.checked; sel.clear(); render(); } });
  const person = h("select", { class: "input td-sel", "aria-label": "사람", onchange: (e) => { f.person = e.target.value; render(); } });
  const kind = h("select", { class: "input td-sel", "aria-label": "종류", onchange: (e) => { f.kind = e.target.value; render(); } });
  const from = h("input", { class: "input td-date", type: "text", placeholder: "부터", "aria-label": "기간 시작", oninput: (e) => { f.from = e.target.value; render(); } });
  const to = h("input", { class: "input td-date", type: "text", placeholder: "까지", "aria-label": "기간 끝", oninput: (e) => { f.to = e.target.value; render(); } });
  const sort = h("select", { class: "input td-sel", "aria-label": "정렬", onchange: (e) => { f.sort = e.target.value; render(); } });
  const rev = h("input", { type: "checkbox", "aria-label": "거꾸로", onchange: (e) => { f.reverse = e.target.checked; render(); } });
  const filterRow = h("div", { class: "td-toolbar" });
  const pair = (...kids) => h("span", { class: "td-pair" }, ...kids);
  const byPerson = pair(h("span", { text: "사람" }), person), byKind = pair(h("span", { text: "종류" }), kind), byDate = pair(h("span", { text: "기간" }), from, h("span", { text: "~" }), to), bySort = pair(h("span", { text: "정렬" }), sort), revLab = h("label", { class: "chk" }, rev, h("span", { text: "거꾸로" }));
  filterRow.append(byPerson, byKind, byDate, bySort, revLab);
  const editBtn = h("button", { type: "button", class: "btn", text: "편집", onclick: () => act("edit") }), kindsBtn = h("button", { type: "button", class: "btn", text: "종류 관리…", onclick: () => openKindsDialog(app) }), delLab = h("label", { class: "chk" }, delChk, h("span", { text: "지운 일정 보기" }));
  const bar = h("div", { class: "td-toolbar" }, h("button", { type: "button", class: "btn pri", text: "+ 새 일정", onclick: () => openScheduleDialog(app) }), text, filterBtn, count, h("span", { class: "td-grow" }), editBtn, delBtn, kindsBtn, delLab);
  const table = h("div", { class: "td-table", role: "table" });
  el.append(bar, filterRow, table);
  oneLine(app.ctx, bar, { fold: [kindsBtn, delLab, count, delBtn, editBtn], root: el, title: "일정 더 보기" });
  oneLine(app.ctx, filterRow, { fold: [revLab, bySort, byDate, byKind], root: el, title: "필터 더 보기" });

  async function act(what) {
    const ids = [...sel];
    if (!ids.length) { app.say("표에서 일정을 먼저 고르세요"); return; }
    if (what === "edit") return openScheduleDialog(app, { sid: ids[0] });
    await app.hist.group(`일정 ${ids.length}건`, async () => {
      for (const id of ids) await app.commit(await app.call("plan_update", { kind: "schedule", id, values: { deleted: !deleted }, label: deleted ? "일정 되살림" : "일정 지움" }), { refresh: false });
    });
    sel.clear(); await app.refresh();
  }
  async function render() {
    const r = await app.call("schedule_list", { ...f, person: f.person, kind: f.kind, deleted, filter: app.filter.arg() });
    if (!r) return;
    rows = r.rows;
    for (const id of [...sel]) if (!rows.some((x) => x.id === id)) sel.delete(id);
    fillSel(person, [ALL, ...r.people], f.person); fillSel(kind, [ALL, ...r.kinds], f.kind);
    sort.replaceChildren(...r.sorts.map((s) => h("option", { value: s.key, text: s.name }))); sort.value = f.sort;
    filterBtn.textContent = `필터 ▾${r.filters_on ? " " + r.filters_on : ""}`; filterBtn.classList.toggle("on", !!r.filters_on);
    filterRow.hidden = !filterOpen; count.textContent = `${r.count}건`;
    delBtn.textContent = deleted ? "되살리기" : "지우기"; delChk.checked = deleted;
    table.replaceChildren(h("div", { class: "td-tr td-th", role: "row" }, ...["사람", "제목", "기간", "종류", "메모"].map((t) => h("span", { role: "columnheader", text: t }))),
      ...(rows.length ? rows.map(row) : [h("div", { class: "td-empty faint", text: r.empty })]));
    markList(table, f.text); // 찾기칸의 낱말을 남은 줄에 칠한다(R0745)
  }
  const fillSel = (s, items, cur) => { s.replaceChildren(...items.map((v) => h("option", { value: v, text: v }))); s.value = items.includes(cur) ? cur : ALL; };
  function row(r) {
    const lab = r.label ? labelColor(r.label) : "";
    const n = h("div", { class: "td-tr" + (sel.has(r.id) ? " sel" : "") + (r.deleted ? " gone" : ""), role: "row", "data-id": r.id, tabindex: "0", style: lab ? { "--lab": lab } : null },
      h("span", { text: r.person, title: r.person }), h("span", { text: r.title, title: r.title }), h("span", { text: r.span }), h("span", { class: "td-kind" }, dot(r.color), h("span", { text: r.kind })), h("span", { class: "muted", text: r.note, title: r.note }));
    n.addEventListener("click", (e) => {
      const ids = rows.map((x) => x.id);
      if (e.shiftKey && anchor && ids.includes(anchor)) { const [a, b] = [ids.indexOf(anchor), ids.indexOf(r.id)].sort((x, y) => x - y); if (!e.ctrlKey) sel.clear(); ids.slice(a, b + 1).forEach((x) => sel.add(x)); }
      else if (e.ctrlKey || e.metaKey) { if (sel.has(r.id)) sel.delete(r.id); else sel.add(r.id); anchor = r.id; } else { sel.clear(); sel.add(r.id); anchor = r.id; }
      for (const t of table.querySelectorAll(".td-tr[data-id]")) t.classList.toggle("sel", sel.has(t.dataset.id));
    });
    n.addEventListener("dblclick", () => openScheduleDialog(app, { sid: r.id }));
    n.addEventListener("auxclick", (e) => { if (e.button === 1) { e.preventDefault(); planLabel(app, "schedule", r.id, { x: e.clientX, y: e.clientY }); } });
    n.addEventListener("contextmenu", (e) => e.preventDefault());
    return n;
  }
  return { el, render };
}

// ═════════════ 회의 페이지 ═════════════
export function createMeeting(app) {
  const el = h("div", { class: "td-page td-meet" });
  let sel = null, edit = null, base = null, linked = [], lineKinds = [], dirty = new Set(), meetDeleted = false, showOld = false, listSeq = 0;
  const search = h("input", { class: "input", type: "text", placeholder: "회의명, 내용, 참석자로 찾기", "aria-label": "회의 찾기", oninput: () => drawList() });
  const list = h("div", { class: "td-meet-list" });
  const delChk = h("input", { type: "checkbox", "aria-label": "지운 회의 보기", onchange: (e) => { meetDeleted = e.target.checked; drawList(); } });
  const left = h("div", { class: "td-meet-left" }, h("button", { type: "button", class: "btn pri", text: "+ 새 회의", onclick: () => newMeeting() }), search, list, h("label", { class: "chk" }, delChk, h("span", { text: "지운 회의 보기" })));
  const editor = h("div", { class: "td-meet-ed" });
  el.append(left, h("div", { class: "td-meet-right" }, editor));
  const saver = debounced(() => flush(), SAVE_DELAY);

  async function drawList() {
    const my = ++listSeq;
    const r = await app.call("meeting_list", { query: search.value, deleted: meetDeleted, filter: app.filter.arg() });
    if (!r || my !== listSeq) return;
    delChk.checked = meetDeleted;
    const rowEl = (m) => { const lab = m.label ? labelColor(m.label) : ""; const b = h("button", { type: "button", class: "td-meet-row" + (m.id === sel ? " sel" : "") + (m.deleted ? " gone" : ""), text: m.text, title: m.text, style: lab ? { "--lab": lab } : null, onclick: () => open(m.id) });
      b.addEventListener("auxclick", (e) => { if (e.button === 1) { e.preventDefault(); planLabel(app, "meeting", m.id, { x: e.clientX, y: e.clientY }); } }); return b; };
    const kids = [];
    if (!r.found) kids.push(h("div", { class: "faint td-empty", text: r.empty }));
    kids.push(...r.recent.map(rowEl));
    if (r.old.length) {
      const d = h("details", { class: "td-old" }, h("summary", { text: `지난 회의 ${r.old.length}건 (${r.old_days}일 넘음)` }), ...r.old.map(rowEl));
      d.open = showOld; d.addEventListener("toggle", () => { showOld = d.open; });
      kids.push(d);
    }
    list.replaceChildren(...kids);
    markList(list, search.value); // 찾기칸의 낱말을 남은 회의 줄에 칠한다(R0745)
  }

  const clone = (x) => JSON.parse(JSON.stringify(x));
  async function open(mid, show = true) {
    if (!(await flush())) return null;
    const r = await app.call("meeting_get", { mid });
    if (!r) return null;
    if (r.missing) { app.say("그 회의를 찾을 수 없습니다(지워졌을 수 있음)", "warn"); return null; }
    sel = mid; base = clone(r.meeting); edit = clone(r.meeting); linked = r.linked; lineKinds = r.line_kinds; dirty.clear();
    if (edit.deleted && !meetDeleted) meetDeleted = true;
    drawEditor(); await drawList();
    return edit;
  }
  async function newMeeting() {
    if (!(await flush())) return;
    const r = await app.call("meeting_new", { day: app.st?.today, title: "", label: app.filter.defaultLabel() });
    if (!r) return;
    if (r.ok === false) { app.say(r.error || "새 회의를 만들지 못했습니다", "warn"); return; }
    await app.commit(r, { refresh: false, note: app.filter.hiddenNote(app.filter.defaultLabel()) });
    await open(r.plan.id);
    editor.querySelector(".td-m-title")?.focus();
  }
  const touch = (field) => { dirty.add(field); saver(); };
  const msg = h("div", { class: "td-err", role: "alert" });
  const setMsg = (t) => { msg.textContent = t || ""; };

  let inflight = null;   // 도는 저장 — 겹친 호출이 '비었으니 저장됨' 으로 앞질러 답하지 않게(껍데기 종료 신호가 겹쳐 올 수 있다)
  /** 미뤄 둔 회의 저장을 지금 — 저장했거나 할 것이 없으면 true, 실패하면 false(입력은 그대로). 이미 저장이 도는 중이면 그것이 끝난 뒤(실패해 되돌아온 입력이 있으면 다시) 답한다 */
  async function flush(exit = false) {
    saver.cancel();
    while (inflight) await inflight;
    if (!dirty.size || !edit) return true;
    let release;
    inflight = new Promise((r) => { release = r; });
    try { return await saveEdit(exit); } finally { inflight = null; release(); }
  }
  async function saveEdit(exit) {
    const fields = [...dirty]; dirty.clear();
    const r = await app.call("meeting_save", { mid: edit.id, edit, base, fields });
    if (!r || r.ok === false) {
      for (const x of fields) dirty.add(x);
      if (r && r.error) setMsg(r.error);
      if (exit) throw new Error("회의 입력을 저장하지 못했습니다");
      return false;
    }
    setMsg("");
    base = clone(r.item);
    // 다른 창이 더한 줄이 있으면 편집본을 새로
    if (JSON.stringify(r.item.lines.map((x) => x.id)) !== JSON.stringify(edit.lines.map((x) => x.id))) { edit = clone(r.item); drawEditor(); }
    else edit = { ...clone(r.item), date: edit.date, title: edit.title, attendees: edit.attendees };
    await app.commit(r, { refresh: false });
    await drawList();
    return true;
  }

  function field(name, labelText, input, cls = "") {
    input.value = edit[name] ?? "";
    input.addEventListener("input", () => { edit[name] = input.value; touch(name); });
    input.addEventListener("change", () => { if (name === "date") { flush(); } });
    return h("label", { class: "td-lab " + cls }, h("span", { text: labelText }), input);
  }
  function drawEditor() {
    if (!edit) { editor.replaceChildren(h("div", { class: "faint", text: "왼쪽에서 회의를 고르거나 [+ 새 회의]를 누르세요." })); return; }
    const date = h("input", { class: "input td-date", type: "text", "aria-label": "날짜" });
    const title = h("input", { class: "input td-m-title", type: "text", placeholder: "회의 이름", "aria-label": "회의명" });
    const att = h("input", { class: "input", type: "text", placeholder: "쉼표로 구분", "aria-label": "참석자" });
    const rlab = edit.deleted ? "되살리기" : "지우기";
    const head = h("div", { class: "td-row" }, field("date", "날짜", date), field("title", "회의명", title, "td-grow"),
      h("button", { type: "button", class: "btn", text: edit.desk?.on ? DESK_OFF : DESK_ON, title: "회의 주요사항을 바탕화면에 읽기 전용 창으로 띄웁니다", onclick: async () => { if (!(await flush())) return; await toggleDesk(app, edit.id); await open(edit.id); } }),
      h("button", { type: "button", class: "btn", text: rlab, onclick: async () => { if (!(await flush())) return; await app.run("plan_update", { kind: "meeting", id: edit.id, values: { deleted: !edit.deleted }, label: edit.deleted ? "회의 되살림" : "회의 지움", msg: edit.deleted ? "회의를 되살렸습니다" : "회의를 지웠습니다(지운 회의 보기에서 되살릴 수 있습니다 · Ctrl+Z)" }); await open(edit.id); } }));
    const lines = h("div", { class: "td-lines" });
    if (!edit.lines.length) lines.append(h("div", { class: "faint td-empty", text: "주요사항이 없습니다. 아래 [+ 결정]·[+ 할 일]·[+ 참고]로 줄을 더하세요." }));
    edit.lines.forEach((ln, i) => lines.append(lineRow(ln, i)));
    lines.append(h("div", { class: "td-row" }, ...lineKinds.map((k) => h("button", { type: "button", class: "btn sm", text: "+ " + k.name, onclick: () => addLine(k.key) }))));
    editor.replaceChildren(head, field("attendees", "참석자", att), msg, h("h4", { class: "td-h", text: "주요사항" }), lines);
  }
  function lineRow(ln, i) {
    const kind = h("select", { class: "input td-sel", "aria-label": "종류", onchange: () => { ln.kind = kind.value; touch("lines"); flush().then(drawEditor); } }, ...lineKinds.map((k) => h("option", { value: k.key, text: k.name })));
    kind.value = ln.kind;
    const text = h("input", { class: "input td-grow", type: "text", placeholder: "내용", "aria-label": "내용", oninput: () => { ln.text = text.value; touch("lines"); } });
    text.value = ln.text;
    const kids = [kind, text];
    if (ln.kind === "todo") {
      const owner = h("input", { class: "input td-own", type: "text", "aria-label": "담당", oninput: () => { ln.owner = owner.value; touch("lines"); } });
      owner.value = ln.owner || "";
      const due = h("input", { class: "input td-date", type: "text", placeholder: "10/9·+3", "aria-label": "기한" });
      due.value = ln.due || "";
      due.addEventListener("change", async () => {
        const r = await app.call("line_date", { text: due.value });
        if (r?.warn) { setMsg(r.warn); return; }
        setMsg(""); ln.due = r?.iso || null; if (r?.iso) due.value = r.iso; touch("lines");
      });
      kids.push(h("span", { class: "faint", text: "담당" }), owner, h("span", { class: "faint", text: "기한" }), due);
      kids.push(linked[i]
        ? h("button", { type: "button", class: "btn sm", text: "할 일 보기", onclick: () => app.gotoTask(ln.task) })
        : h("button", { type: "button", class: "btn sm pri", text: "할 일로 보내기", onclick: () => sendLine(ln) }));
    }
    kids.push(h("button", { type: "button", class: "btn sm sq", text: "▲", title: "위로", "aria-label": "위로", onclick: () => moveLine(i, -1) }), h("button", { type: "button", class: "btn sm sq", text: "▼", title: "아래로", "aria-label": "아래로", onclick: () => moveLine(i, 1) }),
      h("button", { type: "button", class: "btn sm sq", text: "×", title: "이 줄 지우기", "aria-label": "이 줄 지우기", onclick: () => removeLine(ln.id) }));
    return h("div", { class: "td-row td-line" }, ...kids);
  }
  async function addLine(kind) {
    const r = await app.call("line_new", { kind, text: "", taken: edit.lines.map((x) => x.id) });
    if (!r) return;
    edit.lines.push(r.line); linked.push(false); touch("lines"); await flush(); drawEditor();
    editor.querySelectorAll(".td-line")[edit.lines.length - 1]?.querySelector("input")?.focus();
  }
  async function removeLine(lid) { const i = edit.lines.findIndex((x) => x.id === lid); if (i < 0) return; edit.lines.splice(i, 1); linked.splice(i, 1); touch("lines"); await flush(); drawEditor(); }
  async function moveLine(i, d) { const j = i + d; if (j < 0 || j >= edit.lines.length) return; [edit.lines[i], edit.lines[j]] = [edit.lines[j], edit.lines[i]]; [linked[i], linked[j]] = [linked[j], linked[i]]; touch("lines"); await flush(); drawEditor(); }
  async function sendLine(ln) {
    if (!(await flush())) return;
    const r = await app.call("send_line", { mid: edit.id, lid: ln.id });
    if (!r) return;
    if (r.already) app.say("이미 할 일로 보냈습니다", "warn"); else await app.commit(r, { refresh: false });
    await open(edit.id); await app.refresh();
  }

  async function render() {
    if (edit && !dirty.size) {
      const r = await app.call("meeting_get", { mid: edit.id });
      if (r && !r.missing && JSON.stringify(r.meeting) !== JSON.stringify(base) && !el.contains(document.activeElement)) { base = clone(r.meeting); edit = clone(r.meeting); linked = r.linked; lineKinds = r.line_kinds; drawEditor(); }
      else if (r && !r.missing) { linked = r.linked; }
    }
    if (!edit) drawEditor();
    await drawList();
  }
  return { el, render, open, flush, save: flush, leave: async () => (await flush()) !== false, dispose: () => saver.cancel() };
}

// ═════════════ 할 일 탭 위 띠 — 최근 회의 결정·참고 ═════════════
export function createBand(app) {
  const el = h("details", { class: "td-band", hidden: true });
  const sum = h("summary", { class: "td-band-sum" });
  const rows = h("div", { class: "td-band-rows" });
  el.append(sum, rows);
  el.open = !!app.set.meeting_band_open;
  el.addEventListener("toggle", () => { if (!!app.set.meeting_band_open !== el.open) app.save({ meeting_band_open: el.open }); });
  async function render() {
    const b = await app.call("band", {});
    if (!b) return;
    el.hidden = !b.rows.length;
    sum.textContent = b.head;
    rows.replaceChildren(...b.rows.map((r) => h("button", { type: "button", class: "td-band-row", text: r.text, title: r.text, onclick: () => app.gotoMeeting(r.mid) })));
  }
  return { el, render };
}
