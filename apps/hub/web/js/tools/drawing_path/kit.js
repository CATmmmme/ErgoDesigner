// 도면 복사·도면 검색이 함께 쓰는 화면 부품 — 표·접는 구역·로그·진행 막대·모달·되돌리기. 원본의 widgets.py(Table·ListEditor·LogView·Pulse·Splitter)·
// rule_lists.py·undo.py 에 해당한다. 이 폴더(도면 복사 전용)에 두고 도면 검색이 가져다 쓴다 — 틀(`web/js/*.js`)은 고치지 않는다.
// 모양은 `css/tools/drawing_path.css` 의 `.t-drawing-path` 아래 클래스(도면 검색 화면도 같은 클래스를 단다).
import { h, modalOpen, typing, isImeKeyEvent } from "../../dom.js";
import { leaveModal } from "../../motion.js";

// ---- 조각 ---------------------------------------------------------------------------------------------------------------

export const btn = (text, onclick, cls = "", attrs = {}) => h("button", { type: "button", class: "btn " + cls, text, onclick, ...attrs });

/** 라벨 + 입력(원본 `_field`: 입력칸 위 흐린 라벨, `라벨(힌트)`) */
export function box(label, control, hint = "") {
  return h("label", { class: "dp-field" }, h("span", { class: "dp-lab", text: hint ? `${label}(${hint})` : label }), control);
}

export function textInput(chars, attrs = {}) {
  return h("input", { class: "input dp-in", type: "text", spellcheck: "false", autocomplete: "off", style: { width: `calc(${chars}ch + 28px)` }, ...attrs });
}

export function check(label, attrs = {}) {
  const input = h("input", { type: "checkbox", ...attrs });
  return { input, el: h("label", { class: "dp-check" }, input, h("span", { text: label })) };
}

/** 콤보 — pairs = [[보이는 글, 내부값]…] */
export function select(pairs, attrs = {}) {
  return h("select", { class: "input dp-sel", ...attrs }, pairs.map(([t, v]) => h("option", { value: v, text: t })));
}

/** 줄 바꿈이 되는 한 줄 묶음(원본 `Flow`) */
export const flow = (...kids) => h("div", { class: "dp-flow" }, ...kids);

export const muted = (text, cls = "") => h("span", { class: "dp-muted " + cls, text });

/** 접는 구역(원본 접이식 머리) — 펼침은 `onToggle(open)` 으로 알린다 */
export function fold(title, open, onToggle) {
  const body = h("div", { class: "dp-fold-body" });
  const head = h("button", { type: "button", class: "dp-fold-head", "aria-expanded": String(!!open) }, h("span", { class: "dp-caret", text: "▸" }), h("span", { text: title }));
  const el = h("section", { class: "dp-fold" }, head, body);
  const set = (v, notify = true) => { el.classList.toggle("open", v); head.setAttribute("aria-expanded", String(v)); body.hidden = !v; if (notify && onToggle) onToggle(v); };
  head.addEventListener("click", () => set(!el.classList.contains("open")));
  set(!!open, false);
  return { el, body, set, get open() { return el.classList.contains("open"); } };
}

/** 구역 제목 줄 */
export const section = (title, sub = "") => h("div", { class: "dp-sec" }, h("b", { text: title }), sub ? muted(sub) : null);

// ---- 표 -----------------------------------------------------------------------------------------------------------------

/** 고르는 표 — cols: [{t:머리글, w:고정 px | fr:늘어나는 비중, min}]. 한 칸 눌러 고르고 Ctrl 로 더하고 Shift 로 범위(multi).
 *  setRows(rows, statuses, data, tints): rows = 글자 배열의 배열, statuses = 줄 상태(완료·경고·오류·흐림), data = 줄마다 따라다니는 값, tints = 줄 왼쪽 색 띠
 *  머리 정렬(DrawBOM 1.45.0): 열에 `sort: true` 를 주면 머리를 눌러 `onSort(열 번호)` 를 부른다 — 어떤 순서로 보일지는 부른 쪽이 정하고(줄을 바꿔 setRows), 표는 머리 화살표만 `setSort(열, 내림차순)` 으로 그린다.
 *  setSelection(줄 번호들, 기준 줄) 은 줄이 다시 놓인 뒤 같은 줄을 알림 없이 다시 고른다. */
export function makeTable({ cols, head = true, multi = false, label = "표", onSelect, onDouble, onContext, onResize, onSort, cls = "" }) {
  const widths = cols.map((c) => c.w ?? null);
  const tpl = () => cols.map((c, i) => (widths[i] != null ? `${Math.round(widths[i])}px` : `minmax(${c.min ?? 60}px, ${c.fr ?? 1}fr)`)).join(" ");
  const bodyEl = h("div", { class: "dp-tb", role: "rowgroup" });
  let justDragged = false;   // 칸 폭을 끈 직후의 click 은 정렬이 아니다
  const headEl = head ? h("div", { class: "dp-th", role: "row" }, cols.map((c, i) => {
    const cell = h("div", { class: "dp-hc", role: "columnheader" }, h("span", { text: c.t }));
    if (c.w != null) {
      const grip = h("i", { class: "dp-colgrip", title: "끌어서 칸 폭 조절" });
      grip.addEventListener("pointerdown", (ev) => {
        ev.preventDefault();
        const x0 = ev.clientX, w0 = widths[i];
        trackDrag(ev, (e) => { widths[i] = Math.max(c.min ?? 40, w0 + e.clientX - x0); apply(); }, () => { justDragged = true; setTimeout(() => { justDragged = false; }, 0); if (onResize) onResize(widths.map((w) => w)); });
      });
      cell.append(grip);
    }
    if (c.sort && onSort) {
      cell.classList.add("sortable"); cell.tabIndex = 0; cell.setAttribute("aria-sort", "none"); cell.title = "누르면 정렬 — 오름차순 → 내림차순 → 원래 순서";
      cell.addEventListener("click", (e) => { if (justDragged || e.target.closest(".dp-colgrip")) return; onSort(i); });
      cell.addEventListener("keydown", (e) => { if (isImeKeyEvent(e)) return; if (e.key === "Enter" || e.key === " ") { e.preventDefault(); onSort(i); } });
    }
    return cell;
  })) : null;
  const el = h("div", { class: "dp-table " + cls, role: "grid", "aria-label": label, tabindex: "0" }, headEl, bodyEl);
  const apply = () => el.style.setProperty("--cols", tpl());
  apply();
  let rows = [], sel = new Set(), anchor = null, nodes = [];
  const t = {
    el, bodyEl,
    get length() { return rows.length; },
    get data() { return rows.map((r) => r.data); },
    get selected() { return [...sel].sort((a, b) => a - b); },
    get first() { return t.selected[0] ?? null; },
    setWidths(w) { (w || []).forEach((v, i) => { if (i < widths.length && Number.isFinite(v) && cols[i].w != null) widths[i] = v; }); apply(); },
    resetWidths() { cols.forEach((c, i) => { widths[i] = c.w ?? null; }); apply(); },
    setHeader(i, text) { const s = headEl && headEl.children[i]?.querySelector("span"); if (s) s.textContent = text; },
    get headers() { return headEl ? [...headEl.children].map((c) => c.querySelector("span")?.textContent ?? "") : []; },
    /** 머리 정렬 화살표 — col = 열 번호 또는 null(원래 순서), desc = 내림차순 */
    setSort(col, desc = false) {
      if (!headEl) return;
      [...headEl.children].forEach((c, i) => { const on = i === col; c.classList.toggle("sort-asc", on && !desc); c.classList.toggle("sort-desc", on && !!desc); if (c.classList.contains("sortable")) c.setAttribute("aria-sort", on ? (desc ? "descending" : "ascending") : "none"); });
    },
    get anchor() { return anchor; },
    /** 줄이 다시 놓인 뒤 같은 줄을 다시 고른다 — onSelect 를 부르지 않는다 */
    setSelection(list, anchorAt = null) {
      sel = new Set(list.filter((i) => i >= 0 && i < rows.length)); anchor = anchorAt != null && anchorAt >= 0 && anchorAt < rows.length ? anchorAt : null;
      nodes.forEach((n, k) => { const on = sel.has(k); n.classList.toggle("sel", on); n.setAttribute("aria-selected", String(on)); });
    },
    setRows(newRows, statuses = [], data = [], tints = []) {
      const keep = new Set([...sel].filter((i) => i < newRows.length));
      rows = newRows.map((cells, i) => ({ cells, status: statuses[i] || null, data: data[i] }));
      sel = multi ? keep : new Set([...keep].slice(0, 1));
      nodes = rows.map((r, i) => {
        const row = h("div", { class: "dp-tr" + (r.status ? " st-" + r.status : ""), role: "row", "data-i": String(i), "aria-selected": String(sel.has(i)) },
          r.cells.map((c, j) => h("div", { class: "dp-td" + (cols[j]?.cls ? " " + cols[j].cls : ""), role: "gridcell", title: String(c ?? ""), text: String(c ?? "") })));
        row.classList.toggle("sel", sel.has(i));
        if (tints[i]) { row.classList.add("tinted"); row.style.setProperty("--tint", tints[i]); }   // 대상 폴더 색 띠(원본 `ResultTable.set_row_keys`)
        return row;
      });
      bodyEl.replaceChildren(...nodes);
    },
    /** 줄 상태 글자(경로 줄 색 따위)를 더한다 */
    tag(i, name, on = true) { nodes[i]?.classList.toggle(name, on); },
    select(i, { add = false, extend = false, silent = false } = {}) {
      if (!rows.length) { sel = new Set(); return; }
      i = Math.max(0, Math.min(rows.length - 1, i));
      if (extend && anchor != null && multi) { const [a, b] = anchor < i ? [anchor, i] : [i, anchor]; sel = new Set(); for (let k = a; k <= b; k++) sel.add(k); }
      else if (add && multi) { if (sel.has(i)) sel.delete(i); else sel.add(i); anchor = i; }
      else { sel = new Set([i]); anchor = i; }
      nodes.forEach((n, k) => { const on = sel.has(k); n.classList.toggle("sel", on); n.setAttribute("aria-selected", String(on)); });
      nodes[i]?.scrollIntoView({ block: "nearest" });
      if (!silent && onSelect) onSelect(t.selected);
    },
    clearSelection(silent = false) { sel = new Set(); nodes.forEach((n) => { n.classList.remove("sel"); n.setAttribute("aria-selected", "false"); }); if (!silent && onSelect) onSelect([]); },
    move(d) { const cur = t.selected; t.select((cur.length ? (d < 0 ? cur[0] : cur[cur.length - 1]) : d < 0 ? 0 : -1) + d); },
    focus() { el.focus(); },
  };
  bodyEl.addEventListener("click", (e) => {
    const row = e.target.closest(".dp-tr"); if (!row) return;
    t.select(+row.dataset.i, { add: e.ctrlKey || e.metaKey, extend: e.shiftKey });
  });
  bodyEl.addEventListener("dblclick", (e) => { const row = e.target.closest(".dp-tr"); if (!row) return; const i = +row.dataset.i; if (!sel.has(i)) t.select(i); if (onDouble) onDouble(i, rows[i].data); });
  bodyEl.addEventListener("contextmenu", (e) => {
    const row = e.target.closest(".dp-tr"); if (!row) return;
    e.preventDefault(); const i = +row.dataset.i; if (!sel.has(i)) t.select(i);
    if (onContext) onContext(i, e);
  });
  return t;
}

/** 목록 편집(원본 `ListEditor`) — 표 + 옆 단추(추가·삭제·위로·아래로). items 는 글자 배열 */
export function listEditor({ items = [], column = "폴더 경로", rank = false, labels = ["＋ 폴더 추가", "− 선택 삭제", "▲ 위로", "▼ 아래로"], onAdd, onChange, normalize = (v) => v, label = "목록", height = 150 }) {
  let list = [...items];
  const table = makeTable({ cols: rank ? [{ t: "순위", w: 56, min: 40 }, { t: column, fr: 1 }] : [{ t: column, fr: 1 }], label, multi: false });
  table.el.classList.add("dp-list");
  table.el.style.height = height + "px";
  const render = (select = null) => { table.setRows(list.map((p, i) => (rank ? [String(i + 1), p] : [p])), [], list); if (select != null && list.length) table.select(select, { silent: true }); };
  const changed = () => { if (onChange) onChange([...list]); };
  const api = {
    el: null, table,
    get items() { return list; },
    set(v, select = null) { list = [...v]; render(select); },
    add(p) { const n = normalize(String(p ?? "").trim().replace(/^"|"$/g, "")); if (!n || list.some((x) => x.toLowerCase() === n.toLowerCase())) return false; list.push(n); render(list.length - 1); changed(); return true; },
    removeSelected() { const i = table.first; if (i == null) return; list.splice(i, 1); render(list.length ? Math.min(i, list.length - 1) : null); changed(); },
    moveSelected(d) { const i = table.first; if (i == null || i + d < 0 || i + d >= list.length) return; [list[i], list[i + d]] = [list[i + d], list[i]]; render(i + d); changed(); },
  };
  const side = h("div", { class: "dp-side" },
    btn(labels[0], () => onAdd && onAdd(), "", { "data-act": "add" }), btn(labels[1], () => api.removeSelected(), "", { "data-act": "del" }),
    btn(labels[2], () => api.moveSelected(-1), "", { "data-act": "up" }), btn(labels[3], () => api.moveSelected(1), "", { "data-act": "down" }));
  api.el = h("div", { class: "dp-listed" }, table.el, side);
  render();
  return api;
}

/** 누른 뒤 끌기 — 창 전체에서 같은 포인터의 이동·놓기를 받는다(손잡이 밖으로 나가도 이어짐). move(e) · end(e) */
export function trackDrag(ev, move, end) {
  const id = ev.pointerId;
  const mv = (e) => { if (e.pointerId === id) move(e); };
  const up = (e) => {
    if (e.pointerId !== id) return;
    window.removeEventListener("pointermove", mv); window.removeEventListener("pointerup", up); window.removeEventListener("pointercancel", up);
    end(e);
  };
  window.addEventListener("pointermove", mv); window.addEventListener("pointerup", up); window.addEventListener("pointercancel", up);
}

/** 높이 끌기 손잡이(원본 `Splitter`) — 끌어서 `get()` 높이를 바꾸고 `set(px)` 로 알린다. 두 번 누르면 기본값 */
export function grip({ get, set, min = 80, max = 900, dflt, tip }) {
  const el = h("div", { class: "dp-grip", title: tip || "끌어서 높이 조절 · 두 번 누르면 기본", role: "separator", "aria-orientation": "horizontal" });
  el.addEventListener("pointerdown", (ev) => {
    ev.preventDefault();
    const y0 = ev.clientY, h0 = get(), to = (e) => Math.max(min, Math.min(max, Math.round(h0 + e.clientY - y0)));
    trackDrag(ev, (e) => set(to(e), false), (e) => set(to(e), true));
  });
  el.addEventListener("dblclick", () => set(dflt, true));
  return el;
}

// ---- 로그·진행 ------------------------------------------------------------------------------------------------------------

/** 로그 창(원본 `LogView`) — 줄마다 수준(error·warn·ok·check·muted·info), 상한을 넘으면 앞부분을 버린다 */
export function logView(max = 4000, label = "로그") {
  const el = h("div", { class: "dp-log", role: "log", "aria-label": label, tabindex: "0" });
  return {
    el,
    get lines() { return el.children.length; },
    append(text, level = "info") {
      const near = el.scrollHeight - el.scrollTop - el.clientHeight < 40;
      el.append(h("div", { class: "ll " + level, text }));
      while (el.children.length > max) el.firstChild.remove();
      if (near) el.scrollTop = el.scrollHeight;
    },
    clear() { el.replaceChildren(); },
    get text() { return [...el.children].map((c) => c.textContent).join("\n"); },
  };
}

/** 진행 막대(원본 `Pulse`) — set(비율, 글자) 확정 · pulse(글자) 흐르는 막대 · stop(글자, 비율) */
export function progressBar() {
  const fill = h("i");
  const bar = h("div", { class: "dp-bar", role: "progressbar", "aria-valuemin": "0", "aria-valuemax": "100", "aria-valuenow": "0" }, fill);
  const label = h("span", { class: "dp-barlab", text: "대기 중" });
  const el = h("div", { class: "dp-prog" }, bar, label);
  let timer = 0;   // 흐르는 막대는 시작하고 1초가 지나도 안 끝났을 때부터(R0721 — 1초 미만 기다림에는 표시 없음). 글자는 바로 바뀐다
  const api = {
    el, label,
    set(frac, text) { clearTimeout(timer); timer = 0; bar.classList.remove("pulsing"); fill.style.setProperty("--p", String(Math.max(0, Math.min(1, frac)))); bar.setAttribute("aria-valuenow", String(Math.round(frac * 100))); if (text != null) label.textContent = text; },
    pulse(text) { if (!timer && !bar.classList.contains("pulsing")) timer = setTimeout(() => { timer = 0; bar.classList.add("pulsing"); }, 1000); fill.style.removeProperty("--p"); bar.removeAttribute("aria-valuenow"); if (text != null) label.textContent = text; },
    stop(text, frac = 0) { api.set(frac, text); },
  };
  return api;
}

// ---- 모달(떠 있는 창 — 안에서 단추를 눌러도 닫히지 않는다) ------------------------------------------------------------------
/** { title, body, buttons:[{text, pri, onClick(close)}], wide, onClose } → { close, el, dlg }. Esc = 닫기(저장 없이) */
export function modal({ title, body, buttons = [], wide = false, onClose, cls = "" }) {
  const prev = document.activeElement;
  let closed = false;
  const close = (v) => { if (closed) return; closed = true; document.removeEventListener("keydown", onKey, true); leaveModal(scrim); if (prev && prev.focus) prev.focus(); if (onClose) onClose(v); };
  const bs = buttons.map((b) => btn(b.text, () => b.onClick ? b.onClick(close) : close(), b.pri ? "pri" : "", b.attrs || {}));
  const dlg = h("div", { class: "dialog dp-modal " + (wide ? "wide " : "") + cls, role: "dialog", "aria-modal": "true", "aria-label": title, "data-motion": "pop" }, h("h2", { text: title }), h("div", { class: "db dp-mbody" }, body), h("div", { class: "df" }, ...bs));
  const scrim = h("div", { class: "scrim dp-scrim", "data-motion": "fade" }, dlg);
  const onKey = (e) => {
    if (isImeKeyEvent(e)) return;
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(null); return; }
    if (e.key === "Enter" && e.target instanceof HTMLElement && !(e.target instanceof HTMLButtonElement) && !(e.target instanceof HTMLTextAreaElement) && e.target.dataset.enter !== "own") {
      const p = buttons.findIndex((b) => b.pri); if (p >= 0) { e.preventDefault(); bs[p].click(); }
    }
  };
  document.addEventListener("keydown", onKey, true);
  document.body.append(scrim);
  (dlg.querySelector("input:not([type=checkbox]), textarea, select") || bs.find((b) => b.classList.contains("pri")) || bs[0])?.focus();
  return { close, el: scrim, dlg };
}

// ---- 되돌리기(원본 ui/undo.py — 상태 스냅숏 방식) -----------------------------------------------------------------------------
const UNDO_LIMIT = 100;      // [사용자 2026-10-02]
const UNDO_POLL_MS = 200;    // [사용자 2026-10-02]

/** capture() → 비교할 값(JSON 으로 바꿀 수 있어야 함), restore(state) → 되돌림. poll() 은 입력 중이 아닐 때 바뀐 상태를 쌓는다 */
export class History {
  constructor(capture, restore, limit = UNDO_LIMIT) { this.capture = capture; this.restore = restore; this.limit = limit; this.undoS = []; this.redoS = []; this.last = JSON.stringify(capture()); }
  poll() {
    const now = JSON.stringify(this.capture());
    if (now === this.last) return false;
    this.undoS.push(this.last); if (this.undoS.length > this.limit) this.undoS.shift();
    this.redoS = []; this.last = now; return true;
  }
  /** 지금 상태를 기준으로 삼는다(프로그램이 값을 바꾼 뒤 — 되돌리기 칸에 쌓지 않는다) */
  rebase() { this.last = JSON.stringify(this.capture()); }
  undo() {
    this.poll();
    if (!this.undoS.length) return false;
    const cur = JSON.stringify(this.capture()); this.redoS.push(cur);
    const st = this.undoS.pop(); this.restore(JSON.parse(st)); this.last = JSON.stringify(this.capture()); return true;
  }
  redo() {
    this.poll();
    if (!this.redoS.length) return false;
    const cur = JSON.stringify(this.capture()); this.undoS.push(cur);
    const st = this.redoS.pop(); this.restore(JSON.parse(st)); this.last = JSON.stringify(this.capture()); return true;
  }
}

export const MSG_NO_UNDO = "되돌릴 것이 없습니다", MSG_NO_REDO = "다시 할 것이 없습니다";

/** Ctrl+Z·Ctrl+Y·Ctrl+Shift+Z — 이 탭이 앞에 있고 모달이 없고 글 입력 칸에 초점이 없을 때만(입력 칸의 기본 되돌리기가 먼저). 정리 함수를 돌려준다 */
export function bindUndo(ctx, history, { hint = "", alive = () => true } = {}) {
  const onKey = (e) => {
    if (!alive() || !ctx.visible() || modalOpen()) return;
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    const k = e.key.toLowerCase();
    if (k !== "z" && k !== "y") return;
    if (typing(document.activeElement, { textOnly: true })) return;
    e.preventDefault();
    const redo = k === "y" || (k === "z" && e.shiftKey);
    const done = redo ? history.redo() : history.undo();
    ctx.say(done ? (redo ? "다시 했습니다" : "되돌렸습니다") + (hint ? ` — ${hint}` : "") : redo ? MSG_NO_REDO : MSG_NO_UNDO, done ? "ok" : "");
  };
  document.addEventListener("keydown", onKey);
  const timer = setInterval(() => { if (alive() && ctx.visible() && !modalOpen() && !typing(document.activeElement, { textOnly: true })) history.poll(); }, UNDO_POLL_MS);
  return () => { document.removeEventListener("keydown", onKey); clearInterval(timer); };
}

/** 두 목록(정확히 일치·단어 포함 등) 편집 — 규칙 편집 창용. lists = { key: [글자…] }, defs = [[key, 제목, 도움말, 나누기 함수?]] */
export function ruleLists(defs, lists) {
  const state = Object.fromEntries(defs.map(([k]) => [k, [...(lists[k] || [])]]));
  const tables = {};
  const cells = defs.map(([key, title, help, splitter]) => {
    const table = makeTable({ cols: [{ t: "규칙", fr: 1 }], label: title, multi: true });
    table.el.classList.add("dp-rule");
    const redraw = (sel = null) => { table.setRows(state[key].map((x) => [x]), [], state[key]); if (sel != null && state[key].length) table.select(sel, { silent: true }); };
    const entry = h("input", { class: "input", type: "text", placeholder: "새 항목", "aria-label": `${title} 새 항목`, "data-enter": "own" });
    const add = () => { const words = splitter ? splitter(entry.value) : entry.value.trim() ? [entry.value.trim()] : []; if (!words.length) return; state[key].push(...words); redraw(state[key].length - 1); entry.value = ""; entry.focus(); };
    entry.addEventListener("keydown", (e) => { if (isImeKeyEvent(e)) return; if (e.key === "Enter") { e.preventDefault(); e.stopPropagation(); add(); } });
    const del = () => { const sel = table.selected; if (!sel.length) return; for (const i of [...sel].reverse()) state[key].splice(i, 1); redraw(state[key].length ? Math.min(sel[0], state[key].length - 1) : null); };
    tables[key] = { table, redraw, add, del, entry };
    redraw();
    return h("div", { class: "dp-rulebox", "data-key": key },
      h("div", { class: "dp-rulehead" }, h("b", { text: title }), h("button", { type: "button", class: "btn sm sq ghost", text: "?", title: help, "aria-label": `${title} 도움말` })),
      table.el, h("div", { class: "dp-ruleadd" }, entry, btn("추가", add, "sm", { "data-act": "add" }), btn("선택 지우기", del, "sm", { "data-act": "del" })),
      h("p", { class: "dp-help", text: help }));
  });
  return { el: h("div", { class: "dp-rules" }, ...cells), state, tables, values: () => Object.fromEntries(defs.map(([k]) => [k, [...state[k]]])) };
}

/** 지금 시각 `YYYY-MM-DDTHH:MM:SS`(지역) — 파이썬 `datetime.now().isoformat(timespec="seconds")` */
export function localIso(d = new Date()) {
  const p = (n) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}:${p(d.getSeconds())}`;
}
