// 작은 도우미 — 색 이름 → CSS 변수, 날짜 글, 끌기(드래그) 공용 처리, 떠 있는 상자(모달).
import { h, isImeKeyEvent } from "../../dom.js";

/** Rust 가 주는 색 이름(원본 theme 상수) → CSS 값. 새 색은 만들지 않고 tokens.css·theme.css 변수만 쓴다 */
const COLOR = {
  FG: "var(--text)", FG_MUTE: "var(--text-muted)", BAD: "var(--error-ink)", SAT: "var(--sat-ink)", WARN: "var(--warn)", ACCENT: "var(--primary)",
  BTN: "var(--btn)", BTN_H: "var(--checked)", LINE: "var(--hair)", LINE_HI: "var(--border-strong)", FIELD: "var(--field)",
};
export const colorOf = (name) => COLOR[name] || name || "";

const pad2 = (n) => String(n).padStart(2, "0");
export const isoOf = (d) => `${d.getFullYear()}-${pad2(d.getMonth() + 1)}-${pad2(d.getDate())}`;

/** 같은 일을 짧은 간격으로 몰아 부를 때 마지막 것만(rAF) */
export function rafOnce(fn) {
  let queued = false, last;
  return (...a) => { last = a; if (queued) return; queued = true; requestAnimationFrame(() => { queued = false; fn(...last); }); };
}

/** 미룬 저장 — 마지막 입력 뒤 ms 가 지나면 fn. flush() 는 지금 하고, cancel() 은 버린다 */
export function debounced(fn, ms) {
  let t = null;
  const run = async () => { if (t) { clearTimeout(t); t = null; } return fn(); };
  const d = () => { if (t) clearTimeout(t); t = setTimeout(() => { t = null; fn(); }, ms); };
  d.flush = run; d.pending = () => t !== null; d.cancel = () => { if (t) clearTimeout(t); t = null; };
  return d;
}

// ───────── 끌기: 포인터를 누른 채 6px 넘게 움직이면 시작(원본 DRAG_THRESHOLD) ─────────
const DRAG_THRESHOLD = 6;

/**
 * 끌기 시작 준비 — pointerdown 에서 부른다. 끌기가 시작되면 `onStart()`가 `{ghost?: Node|string, ...}` 를 돌려 주고, 움직임마다 `onMove(e, pos)`,
 * 놓으면 `onEnd(e, moved)`(Esc 는 `cancel`)가 불린다. 문턱을 못 넘으면 `onClick`(없으면 아무것도 안 함).
 */
export function dragger(downEvent, { onStart, onMove, onEnd, onClick, ghostClass = "td-ghost" }) {
  if (downEvent.button !== 0) return;
  const x0 = downEvent.clientX, y0 = downEvent.clientY, id = downEvent.pointerId;
  let started = false, ghost = null;
  const move = (e) => {
    if (e.pointerId !== id) return;
    if (!started) {
      if (Math.hypot(e.clientX - x0, e.clientY - y0) < DRAG_THRESHOLD) return;
      const info = onStart ? onStart(e) : {};
      if (info === false) { off(); return; }
      started = true;
      document.body.classList.add("td-dragging");
      if (info && info.ghost) {
        ghost = typeof info.ghost === "string" ? h("div", { class: ghostClass, text: info.ghost }) : info.ghost;
        ghost.classList.add(ghostClass);
        document.body.append(ghost);
      }
    }
    if (ghost) { ghost.style.left = e.clientX + 12 + "px"; ghost.style.top = e.clientY + 8 + "px"; }
    if (onMove) onMove(e, { x: e.clientX, y: e.clientY });
  };
  const finish = (e, cancel) => {
    off();
    if (!started) { if (!cancel && onClick) onClick(e); return; }
    if (onEnd) onEnd(e, !cancel);
  };
  const up = (e) => { if (e.pointerId === id) finish(e, false); };
  const key = (e) => { if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); finish(e, true); } };
  const off = () => {
    removeEventListener("pointermove", move, true); removeEventListener("pointerup", up, true); removeEventListener("pointercancel", up, true);
    removeEventListener("keydown", key, true);
    document.body.classList.remove("td-dragging");
    if (ghost) ghost.remove();
  };
  addEventListener("pointermove", move, true); addEventListener("pointerup", up, true); addEventListener("pointercancel", up, true);
  addEventListener("keydown", key, true);
}

/** 포인터 아래의 놓을 자리(`data-drop` 가진 가장 가까운 조상) */
export function dropAt(e, root = document) {
  const el = document.elementFromPoint(e.clientX, e.clientY);
  return el ? el.closest("[data-drop]") : null;
}

/** 놓을 자리를 강조(`.td-over`) — 앞 자리를 지운다 */
export function markOver(el, root = document) {
  for (const o of root.querySelectorAll(".td-over")) if (o !== el) o.classList.remove("td-over");
  if (el) el.classList.add("td-over");
}

// ───────── 떠 있는 상자(모달) — 저장 확인처럼 단추가 곧바로 닫지 않는 것 ─────────
/**
 * `{title, body, buttons:[{text, pri, danger, onClick(close, btn)}], wide, onCancel}` → `{close, el, buttons}`
 * Esc = 취소(조합 중이면 건너뜀). Enter 는 입력칸 한 줄에서만 기본 단추. 닫으면 열기 전 포커스로 돌아간다.
 */
export function modal({ title, body, buttons, wide = false, cls = "", onCancel, onClose, enter = true }) {
  const prev = document.activeElement;
  let closed = false;
  const close = (v) => { if (closed) return; closed = true; if (onClose) onClose(); document.removeEventListener("keydown", onKey, true); leaveModal(scrim); if (prev && prev.focus && document.contains(prev)) prev.focus(); return v; };
  const btnEls = (buttons || []).map((b) => h("button", { type: "button", class: "btn" + (b.pri ? " pri" : ""), text: b.text, title: b.title, onclick: () => b.onClick && b.onClick(close, btnEl(b)) }));
  const btnEl = (b) => btnEls[buttons.indexOf(b)];
  const dlg = h("div", { class: "dialog t-todo-dlg " + (wide ? "wide " : "") + cls, role: "dialog", "aria-modal": "true", "aria-label": title, "data-motion": "pop" }, h("h2", { text: title }), h("div", { class: "db" }, body), h("div", { class: "df" }, ...btnEls));
  const scrim = h("div", { class: "scrim", "data-motion": "fade" }, dlg);
  const primary = btnEls[(buttons || []).findIndex((b) => b.pri)];
  const onKey = (e) => {
    if (!scrim.isConnected || scrim !== [...document.querySelectorAll(".scrim")].pop()) return; // 맨 위 상자만
    if (isImeKeyEvent(e)) return;
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); if (onCancel) onCancel(close); else close(null); }
    else if (e.key === "Enter" && enter && primary && e.target instanceof HTMLInputElement && e.target.type !== "checkbox") { e.preventDefault(); primary.click(); }
  };
  document.addEventListener("keydown", onKey, true);
  document.body.append(scrim);
  (dlg.querySelector("input:not([type=checkbox]), textarea") || primary || dlg).focus?.();
  return { close, el: dlg, buttons: btnEls };
}

/** 안내(알림 상자) — 확인 하나 */
export function notice(title, text, level = "") {
  return new Promise((res) => modal({ title, body: h("div", { class: "td-pre " + level, text }), buttons: [{ text: "확인", pri: true, onClick: (c) => { c(); res(true); } }], onCancel: (c) => { c(); res(false); } }));
}

/** 예/아니오 — true/false */
export function ask(title, text, okText = "확인", { danger = false } = {}) {
  return new Promise((res) => modal({ title, body: h("div", { class: "td-pre", text }),
    buttons: [{ text: "취소", onClick: (c) => { c(); res(false); } }, { text: okText, pri: true, onClick: (c) => { c(); res(true); } }], onCancel: (c) => { c(); res(false); } }));
}

/** 글자 한 칸 묻기(여러 칸도 가능) — fields:[{key,label,value,hint,area}] → 값 객체|null. validate(values) → 오류글|"" */
export function askFields(title, fields, { okText = "확인", validate = null, wide = false } = {}) {
  return new Promise((res) => {
    const inputs = fields.map((f) => (f.area ? h("textarea", { class: "td-area", rows: String(f.rows || 4), "aria-label": f.label }) : h("input", { class: "input", type: "text", "aria-label": f.label, placeholder: f.hint || "" })));
    fields.forEach((f, i) => { inputs[i].value = f.value ?? ""; });
    const err = h("div", { class: "td-err", role: "alert" });
    const vals = () => Object.fromEntries(fields.map((f, i) => [f.key, inputs[i].value]));
    const ok = async (close) => { const v = vals(); const m = validate ? await validate(v) : ""; if (m) { err.textContent = m; return; } close(); res(v); };
    modal({ title, wide, body: h("div", { class: "col" }, ...fields.map((f, i) => h("label", { class: "fld" }, h("span", { text: f.label }), inputs[i])), err),
      buttons: [{ text: "취소", onClick: (c) => { c(); res(null); } }, { text: okText, pri: true, onClick: ok }], onCancel: (c) => { c(); res(null); } });
  });
}

/** "월 일" 짧게 — "11/20" */
export const md = (iso) => (iso ? `${Number(iso.slice(5, 7))}/${Number(iso.slice(8, 10))}` : "");

/** 라벨 색 점 */
export function dot(color) { return h("i", { class: "td-dot", style: { background: color || "transparent" } }); }

/** 도움말 풍선(툴팁) — title 속성 */
export const tip = (el, text) => { if (text) el.title = text; return el; };

// ───────── 색상 라벨 고르기(원본 widgets.label_popup) ─────────
import { openMenu } from "../../menu.js";
import { leaveModal } from "../../motion.js";
import { loadLabels, labelHex } from "../../labels.js";
import { openTagManager, MANAGE_TEXT } from "../../tags.js";

/** 라벨 메뉴 — 휠 클릭·메뉴 항목에서. `pos` 는 요소 또는 {x,y}, `cur` 는 지금 키, `pick(key|null)` */
export async function labelMenu(pos, cur, pick, title = "색상 라벨") {
  let lab;
  try { lab = await loadLabels("todo"); } catch (e) { lab = null; }
  const items = [{ head: title }];
  let group = null;
  for (const c of lab?.choices || []) {
    if (c.group && c.group !== group) { group = c.group; items.push({ head: c.group }); }
    items.push({ text: c.text, swatch: c.hex, mark: c.key === cur, title: c.tip || undefined, onClick: () => pick(c.key) });
  }
  items.push("-", { text: "없음", mark: !cur, onClick: () => pick(null) }, "-", { text: MANAGE_TEXT, onClick: () => openTagManager("todo") });
  openMenu(pos, items);
}

/** 라벨 키 → 색(없으면 ""). `labelMenu` 가 한 번 읽어 둔 목록을 쓴다 */
export const labelColor = (key) => (key ? labelHex(key, "todo") || "" : "");
