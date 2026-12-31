// 휴지통·보드 설정·업무 보고서 — 원본 TodoTab._build_trash·_build_board·open_report. 목록·검사·저장은 Rust(`trash`·`board_view`·`board_apply`·`report`), 여기는 그리기.
import { h, isImeKeyEvent } from "../../dom.js";
import { copyText } from "../../api.js";
import { modal, labelColor, dot } from "./util.js";
import { oneLine } from "../../one_line.js";

const TRASH_EMPTY = "휴지통이 비어 있습니다. 칸반이나 달력에서 삭제한 할 일이 여기에 모입니다.";

// ═════════════ 휴지통 ═════════════
export function createTrash(app) {
  const el = h("div", { class: "td-page td-trash" });
  const table = h("div", { class: "td-table", role: "table" });
  let sel = new Set(), anchor = null, rows = [];
  const restore = () => { if (!sel.size) { app.say("되살릴 할 일을 고르세요"); return; } return app.run("restore_tasks", { tids: [...sel] }); };
  const note = "삭제는 파일을 지우지 않고 표시만 합니다 — 되살릴 수 있고 영구 삭제는 없습니다.";
  el.append(table, h("div", { class: "td-toolbar one-line" }, h("button", { type: "button", class: "btn pri", text: "되살리기", onclick: restore }), h("span", { class: "faint td-tail", text: note, title: note })));
  async function render() {
    const r = await app.call("trash", {});
    if (!r) return;
    rows = r.rows;
    for (const id of [...sel]) if (!rows.some((x) => x.id === id)) sel.delete(id);
    table.replaceChildren(h("div", { class: "td-tr td-th", role: "row" }, ...["제목", "칸", "마감", "삭제 시각", ""].map((t) => h("span", { role: "columnheader", text: t }))),
      ...(rows.length ? rows.map(row) : [h("div", { class: "td-empty faint", text: TRASH_EMPTY })]));
  }
  function row(r) {
    const lab = r.label ? labelColor(r.label) : "";
    const n = h("div", { class: "td-tr" + (sel.has(r.id) ? " sel" : ""), role: "row", "data-id": r.id, tabindex: "0", style: lab ? { "--lab": lab } : null },
      h("span", { text: r.title, title: r.title }), h("span", { text: r.col }), h("span", { text: r.due }), h("span", { text: r.updated }), h("span", {}, lab ? dot(lab) : null));
    n.addEventListener("click", (e) => {
      const ids = rows.map((x) => x.id);
      if (e.shiftKey && anchor && ids.includes(anchor)) { const [a, b] = [ids.indexOf(anchor), ids.indexOf(r.id)].sort((x, y) => x - y); if (!e.ctrlKey) sel.clear(); ids.slice(a, b + 1).forEach((x) => sel.add(x)); }
      else if (e.ctrlKey || e.metaKey) { if (sel.has(r.id)) sel.delete(r.id); else sel.add(r.id); anchor = r.id; } else { sel.clear(); sel.add(r.id); anchor = r.id; }
      for (const t of table.querySelectorAll(".td-tr[data-id]")) t.classList.toggle("sel", sel.has(t.dataset.id));
    });
    n.addEventListener("dblclick", () => app.run("restore_tasks", { tids: [r.id] }));
    return n;
  }
  return { el, render };
}

// ═════════════ 보드 설정 ═════════════
export function createBoard(app) {
  const el = h("div", { class: "td-page td-board" });
  const name = h("input", { class: "input td-find", type: "text", placeholder: "칸 이름", "aria-label": "칸 이름", maxlength: "40" });
  const msg = h("div", { class: "td-msg", role: "status" });
  const table = h("div", { class: "td-table", role: "table" });
  const week = h("select", { class: "input td-sel", "aria-label": "주 시작 요일", onchange: () => apply({ op: "week", week: week.value }) });
  const path = h("div", { class: "faint td-path td-pre" });
  let sel = null, cols = [];
  const say = (t, level = "") => { msg.textContent = t; msg.className = "td-msg " + level; };
  async function apply(args) {
    const r = await app.call("board_apply", args);
    if (!r) return;
    if (r.ok === false) { say(r.error, "error"); return; }
    say(r.msg, "ok");
    await app.commit(r, { board: true });
  }
  const need = (fn) => () => { if (!sel) { say("칸을 고르세요", "warn"); return; } fn(sel); };
  const btn = (t, fn) => h("button", { type: "button", class: "btn", text: t, onclick: fn });
  const rename = btn("이름 바꾸기", need((c) => apply({ op: "rename", cid: c, name: name.value }))), up = btn("위로", need((c) => apply({ op: "move", cid: c, delta: -1 }))), down = btn("아래로", need((c) => apply({ op: "move", cid: c, delta: 1 })));
  const done = btn("완료칸 지정", need((c) => apply({ op: "done", cid: c }))), del = btn("삭제", need((c) => apply({ op: "delete", cid: c })));
  const bar = h("div", { class: "td-toolbar" }, name, btn("추가", () => apply({ op: "add", name: name.value })), rename, up, down, done, del);
  oneLine(app.ctx, bar, { fold: [del, done, down, up, rename], root: el, title: "칸 더 보기" });
  el.append(h("h4", { class: "td-h", text: "칸 (왼쪽부터 순서대로)" }),
    bar, msg, table, h("div", { class: "td-toolbar one-line" }, h("span", { text: "주 시작 요일" }), week), path);
  async function render() {
    const v = await app.call("board_view", {});
    if (!v) return;
    cols = v.columns;
    if (!cols.some((c) => c.id === sel)) sel = null;
    table.replaceChildren(h("div", { class: "td-tr td-th", role: "row" }, ...["순서", "이름", "완료칸", "할 일 수"].map((t) => h("span", { role: "columnheader", text: t }))),
      ...cols.map((c) => { const n = h("div", { class: "td-tr" + (c.id === sel ? " sel" : ""), role: "row", "data-id": c.id, tabindex: "0", onclick: () => { sel = c.id; name.value = c.name; for (const t of table.querySelectorAll(".td-tr[data-id]")) t.classList.toggle("sel", t.dataset.id === sel); } },
        h("span", { text: String(c.n) }), h("span", { text: c.name }), h("span", { text: c.done ? "✓ 완료칸" : "" }), h("span", { text: String(c.count) })); return n; }));
    week.replaceChildren(...v.week_options.map((o) => h("option", { value: o.key, text: o.label })));
    week.value = v.week_start;
    path.textContent = v.path;
  }
  return { el, render };
}

// ═════════════ 업무 보고서(그날 완료한 일 모아 복사) ═════════════
export function openReport(app) {
  let day = app.st?.today || "";
  const date = h("input", { class: "input td-date", type: "text", placeholder: "날짜", "aria-label": "날짜", onkeydown: (e) => { if (e.key === "Enter" && !isImeKeyEvent(e)) { e.preventDefault(); e.stopPropagation(); fill({ text: date.value }); } } });
  const headTx = h("b", { class: "td-rep-head" });
  const msg = h("div", { class: "faint td-hint", role: "status" });
  const list = h("div", { class: "td-rep-list" });
  let data = null;
  async function fill(args) {
    const r = await app.call("report", { day, ...args });
    if (!r) return;
    if (!r.rows && r.msg) { msg.textContent = r.msg; return; }
    data = r; day = r.day; date.value = r.day; headTx.textContent = r.head; msg.textContent = "";
    list.replaceChildren(...(r.rows.length ? r.rows.map((x, i) => h("div", { class: "td-rep-item" },
      h("div", { class: "td-row" }, h("button", { type: "button", class: "btn sm", text: "복사", onclick: async () => { if (await copyText(x.copy)) msg.textContent = `복사했습니다 — ${x.title}`; } }), h("b", { text: x.head })),
      x.body ? h("div", { class: "td-pre", text: x.body }) : null)) : [h("div", { class: "faint", text: r.empty })]));
  }
  const m = modal({ title: "업무 보고서", wide: true, cls: "td-report-dlg", enter: false,
    body: h("div", { class: "td-form" },
      h("div", { class: "td-row" }, h("button", { type: "button", class: "btn", text: "◀ 전날", onclick: () => fill({ step: -1 }) }), h("button", { type: "button", class: "btn", text: "오늘", onclick: () => { day = app.st?.today || day; fill({}); } }),
        h("button", { type: "button", class: "btn", text: "다음 날 ▶", onclick: () => fill({ step: 1 }) }), date),
      h("div", { class: "td-row" }, h("button", { type: "button", class: "btn pri", text: "모두 복사", onclick: async () => { if (data && await copyText(data.text)) msg.textContent = `복사했습니다 — 전체 ${data.rows.length}건`; } }), headTx),
      msg, list),
    buttons: [{ text: "닫기", pri: true, onClick: (c) => c() }], onCancel: (c) => c() });
  fill({});
  return m;
}
