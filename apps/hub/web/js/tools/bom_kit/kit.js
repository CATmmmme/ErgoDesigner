// BOM 비교·BOM 검사·도면 수정이 같이 쓰는 화면 부품 — 표(열 너비 기억)·거르기 칸·되돌리기·메뉴 접기·끌어놓기·진행 막대·경계 끌기·경로 줄.
// 원본(Dear PyGui)의 `ui/widgets.py`(Table·MenuFold·Pulse·PathRow·HelpButton·Splitter)·`ui/undo.py`(History·bind) 에서 화면 동작만 옮겼다. 규칙·글은 Rust(drawbom-core)가 만든다.
// 모양은 css/tools/bom_compare.css 의 `bk-*`(세 도구 뿌리 클래스 `.t-bom-compare`·`.t-bom-check`·`.t-dwg-edit` 아래에서만 적용). 인라인 style 속성은 쓰지 않는다(CSP) — 값이 계산되는 것만 CSSOM.
import { h, modalOpen, typing } from "../../dom.js";
import { dialog } from "../../dialog.js";
import { listen, pickFolder } from "../../api.js";

/** 도구 뿌리 — 틀의 `.tool-host` 안에 세로로 가득 채운다 */
export function toolRoot(parent, cls) {
  const el = h("div", { class: `bk-root ${cls}` });
  parent.append(el);
  return el;
}

/** 경로의 폴더 부분(윈도·유닉스 구분자 둘 다) — 원본 `os.path.dirname` */
export const dirname = (p) => String(p).replace(/[\\/][^\\/]*$/, "");
/** 경로의 마지막 이름 */
const basename = (p) => String(p).replace(/[\\/]+$/, "").split(/[\\/]/).pop();


// ───────── 단추·거르기 칸 ─────────

export const btn = (text, onclick, cls = "") => h("button", { type: "button", class: `btn ${cls}`.trim(), text, onclick });

/** 도움말 단추 [?] — 누르면 설명 창(원본 HelpButton) */
export function helpButton(title, getText) {
  return h("button", { type: "button", class: "btn sq", text: "?", title: "사용법", "aria-label": "도움말",
    onclick: () => dialog({ title, body: typeof getText === "function" ? getText() : getText, wide: true, buttons: [{ text: "닫기", value: true, pri: true }] }) });
}

/** 고르기 칸(기본 select) — { el, value, set(v), setItems(items, v) } */
export function combo(items, value, onchange, label) {
  const el = h("select", { class: "input bk-sel", "aria-label": label });
  const fill = (list, v) => {
    el.replaceChildren(...list.map((t) => h("option", { value: t, text: t })));
    el.value = list.includes(v) ? v : list[0];
  };
  fill(items, value);
  el.addEventListener("change", () => onchange && onchange(el.value));
  return { el, get value() { return el.value; }, set: (v) => { el.value = v; }, setItems: fill };
}

// ───────── 진행 막대(원본 Pulse) ─────────

const WAIT_MS = 1000;   // 1초 미만 기다림에는 표시를 안 한다(R0721, 사용자 2026-12-02 기준: 1초 미만 없음·1~3초 회전·3초 넘으면 막대)

/** 쉴 때는 숨는다. pulse(text) = 진행률 모름(왔다 갔다), set(frac, text), stop(text). 시작하고 1초가 지나도 안 끝났을 때만 보인다(stop(text) 의 결과 글은 바로) */
export function makePulse() {
  const fill = h("i");
  const label = h("span", { class: "bk-pt" });
  const el = h("div", { class: "bk-pulse", role: "progressbar", "aria-label": "진행", hidden: true }, fill, label);
  let timer = 0;
  const reveal = () => { timer = 0; el.hidden = false; };
  const show = (text, frac) => {
    label.textContent = text || "";
    if (frac == null) { el.classList.add("ind"); fill.style.removeProperty("--p"); } else { el.classList.remove("ind"); fill.style.setProperty("--p", String(Math.max(0, Math.min(1, frac)))); }
    if (el.hidden && !timer) timer = setTimeout(reveal, WAIT_MS);
  };
  return {
    el,
    get running() { return !el.hidden || !!timer; },
    pulse: (text = "") => show(text, null),
    set: (frac, text = "") => (frac == null || !Number.isFinite(frac) ? show(text, null) : show(text, frac)),
    stop(text = "") { clearTimeout(timer); timer = 0; el.classList.remove("ind"); fill.style.removeProperty("--p"); label.textContent = text; el.hidden = !text; },
  };
}

// ───────── 표(원본 Table: 열 너비 기억·선택·색) ─────────

/** columns: [{ label, w(고정 px, 없으면 늘어남), min }] · onSelect(index|-1, data) · name: 열 너비 기억 이름(ctx.mem `columns`)
 *  migrate(saved): 저장된 폭의 개수가 열 수와 다를 때 부른다 — 맞는 길이의 배열을 돌려주면 그걸 쓰고, 아니면(null) 기본 폭
 *  행: { cells:[글], tone:"add"|"del"|"chg"|"dim"|"bad"|"", data } */
export function makeTable(ctx, { name, columns, onSelect, empty = "", label = "표", migrate = null }) {
  const minOf = (c) => c.min ?? (c.w ? Math.min(c.w, 40) : 80);
  let widths = columns.map((c) => c.w ?? null);
  let saved = ctx.mem.get("columns", name);
  if (Array.isArray(saved) && saved.length !== columns.length && migrate) saved = migrate(saved) ?? saved;   // 열이 늘기 전 판이 기억한 폭 — 호출한 쪽이 새 열만 끼워 맞춘다
  if (Array.isArray(saved) && saved.length === columns.length && saved.every((v) => v === null || (typeof v === "number" && v >= 24 && v <= 2000))) widths = saved;
  const inner = h("div", { class: "bk-inner" });
  const scroll = h("div", { class: "bk-scroll", tabindex: "0", role: "grid", "aria-label": label }, inner);
  const emptyEl = h("div", { class: "bk-empty", text: empty, hidden: !empty });
  const el = h("div", { class: "bk-table" }, scroll, emptyEl);
  // 너비는 글자 크기 배율(--k)을 곱해 쓴다 — 저장하는 값은 배율 1 기준 px
  const kf = () => parseFloat(getComputedStyle(document.documentElement).getPropertyValue("--k")) || 1;
  const apply = () => {
    inner.style.setProperty("--bk-cols", widths.map((w, i) => (w == null ? `minmax(calc(${minOf(columns[i])}px * var(--k)), 1fr)` : `calc(${w}px * var(--k))`)).join(" "));
    inner.style.minWidth = `calc(${widths.reduce((s, w, i) => s + (w == null ? minOf(columns[i]) : w), 0)}px * var(--k))`;
  };
  const persist = () => ctx.mem.set("columns", name, widths.slice());
  const head = h("div", { class: "bk-hrow", role: "row" });
  columns.forEach((c, i) => {
    const grip = h("span", { class: "bk-grip", title: "끌어서 열 너비 바꾸기(두 번 누르면 처음 너비)", "aria-hidden": "true" });
    const cell = h("div", { class: "bk-h", role: "columnheader" }, h("span", { class: "bk-ht", text: c.label }), grip);
    grip.addEventListener("pointerdown", (e) => {
      e.preventDefault(); e.stopPropagation();
      const k = kf(), x0 = e.clientX, w0 = cell.getBoundingClientRect().width / k;
      const move = (ev) => { widths[i] = Math.max(24, Math.round(w0 + (ev.clientX - x0) / k)); apply(); };
      const up = () => { removeEventListener("pointermove", move); removeEventListener("pointerup", up); removeEventListener("pointercancel", up); persist(); };
      addEventListener("pointermove", move); addEventListener("pointerup", up); addEventListener("pointercancel", up);
    });
    grip.addEventListener("dblclick", () => { widths[i] = c.w ?? null; apply(); persist(); });
    head.append(cell);
  });
  const body = h("div", { class: "bk-body", role: "rowgroup" });
  inner.append(head, body);
  apply();

  let rows = [], sel = -1;
  const mark = (i, on) => { const r = body.children[i]; if (r) { r.classList.toggle("sel", on); r.setAttribute("aria-selected", on ? "true" : "false"); } };
  const select = (i, fire = true) => {
    if (i === sel) return;
    if (sel >= 0) mark(sel, false);
    sel = i;
    if (sel >= 0) { mark(sel, true); body.children[sel]?.scrollIntoView({ block: "nearest" }); }
    if (fire && onSelect) onSelect(sel, sel >= 0 ? rows[sel].data : null);
  };
  body.addEventListener("click", (e) => { const r = e.target.closest(".bk-row"); if (r) select(Number(r.dataset.i)); });
  // 칸 글이 잘려 보이면(… 로 줄임) 올려 둔 순간 전체 글을 말풍선으로 — '앞 → 뒤' 규격처럼 길이가 칸 폭에 달린 값(1.46.0, 검토)
  body.addEventListener("pointerover", (e) => {
    const c = e.target.closest?.(".bk-c");
    if (c) c.title = c.scrollWidth > c.clientWidth ? c.textContent : "";
  });
  scroll.addEventListener("keydown", (e) => {
    if (!rows.length || e.ctrlKey || e.altKey) return;
    const page = Math.max(1, Math.floor(scroll.clientHeight / Math.max(1, body.firstElementChild?.getBoundingClientRect().height || 28)) - 1);
    const to = { ArrowDown: sel + 1, ArrowUp: sel - 1, Home: 0, End: rows.length - 1, PageDown: sel + page, PageUp: sel - page }[e.key];
    if (to === undefined) return;
    e.preventDefault();
    select(Math.max(0, Math.min(rows.length - 1, to)));
  });
  return {
    el,
    count: () => rows.length,
    selected: () => sel,
    select: (i, fire = false) => select(i == null ? -1 : i, fire),
    /** 줄을 새로 그린다(선택은 풀린다 — 호출한 쪽이 다시 고를 일이면 그린 뒤 select) */
    setRows(next) {
      rows = next;
      sel = -1;
      const frag = document.createDocumentFragment();
      next.forEach((r, i) => {
        const row = h("div", { class: "bk-row" + (r.tone ? ` tone-${r.tone}` : ""), role: "row", "aria-selected": "false", "data-i": String(i) });
        r.cells.forEach((t) => { const s = String(t ?? ""); row.append(h("div", { class: "bk-c", role: "gridcell", text: s })); });
        frag.append(row);
      });
      body.replaceChildren(frag);
      emptyEl.hidden = !empty || next.length > 0;
    },
  };
}

// ───────── 되돌리기(원본 undo.History·bind) ─────────

/** 화면 없는 기록 스택. 상태는 바꾸지 않고 통째로 갈아 끼우는 값(참조 비교) — capture() = 지금 상태, restore(state) = 그 상태로 */
export class History {
  constructor(capture, restore, { limit = 100, same = (a, b) => Object.keys(a).every((k) => a[k] === b[k]) } = {}) {
    this.capture = capture; this.restore = restore; this.limit = limit; this.same = same;
    this.undoStack = []; this.redoStack = []; this.last = capture(); this.applying = false;
  }
  /** 상태가 바뀐 뒤에 부른다 — 달라졌으면 이전 상태를 쌓는다 */
  poll() {
    if (this.applying) return false;
    const now = this.capture();
    if (this.same(this.last, now)) return false;
    this.undoStack.push(this.last);
    if (this.undoStack.length > this.limit) this.undoStack.shift();
    this.redoStack.length = 0;
    this.last = now;
    return true;
  }
  _apply(state) {
    this.applying = true;
    return Promise.resolve(this.restore(state)).finally(() => { this.applying = false; this.last = this.capture(); });
  }
  /** → true(했음) · null(할 것 없음) */
  async undo() {
    if (!this.undoStack.length) return null;
    this.redoStack.push(this.last);
    await this._apply(this.undoStack.pop());
    return true;
  }
  async redo() {
    if (!this.redoStack.length) return null;
    this.undoStack.push(this.last);
    await this._apply(this.redoStack.pop());
    return true;
  }
}

/** Ctrl+Z 되돌리기 · Ctrl+Y · Ctrl+Shift+Z 다시 하기 — 앞에 보이는 탭에만, 대화 상자·글 입력 칸이 먼저(원본 handle_key). hint: 되돌릴 게 없을 때 덧붙일 말 */
export function bindUndo(ctx, hist, hint = "") {
  const run = async (action) => {
    try {
      const r = await hist[action]();
      if (r === null) ctx.say(action === "undo" ? "되돌릴 것이 없습니다" + (hint ? ` — ${hint}` : "") : "다시 할 것이 없습니다");
      else ctx.say(action === "undo" ? "되돌렸습니다 (Ctrl+Y 다시 하기)" : "다시 했습니다");
    } catch (e) { ctx.say(`되돌리지 못했습니다: ${e}`, "error"); }
  };
  const onKey = (e) => {
    if (!(e.ctrlKey || e.metaKey) || e.altKey || !ctx.visible() || modalOpen() || typing()) return;
    const k = e.key.toLowerCase();
    const action = k === "z" ? (e.shiftKey ? "redo" : "undo") : k === "y" ? "redo" : null;
    if (!action) return;
    e.preventDefault();
    run(action);
  };
  document.addEventListener("keydown", onKey);
  ctx.onDispose(() => document.removeEventListener("keydown", onKey));
  return run;
}

// ───────── 위쪽 메뉴 접기(원본 MenuFold) ─────────

/** parts 는 펼친 메뉴 요소들, bar 는 접힌 줄(그 안에 [≡ 메뉴] 가 있다). 접힘은 인스턴스 설정 `menu_hidden` 에 기억. 탭 우클릭·Ctrl+H 는 틀(`ctx.setFold`)이 맡는다 */
export function makeFold(ctx, { parts, bar, initial, onChange }) {
  let hidden = !!initial;
  const apply = () => { for (const p of parts) p.hidden = hidden; bar.hidden = !hidden; if (onChange) onChange(hidden); };
  const set = async (v, save = true) => {
    hidden = !!v;
    apply();
    if (save) { try { await ctx.save({ menu_hidden: hidden }); } catch (e) { ctx.say(`설정을 저장하지 못했습니다 — ${e}`, "error"); } }
    return hidden;
  };
  ctx.setFold({ hidden: () => hidden, set });   // 탭 우클릭 [메뉴 숨기기]·Ctrl+H 는 틀이 듣고 이것을 부른다
  apply();
  return { set, get hidden() { return hidden; } };
}

/** [≡ 메뉴] 단추(접힌 줄에 둔다) · 펼친 메뉴 안의 [▴] 단추 */
export const unfoldButton = (fold) => h("button", { type: "button", class: "btn sm", text: "≡ 메뉴", title: "위쪽 메뉴 보이기(Ctrl+H)", onclick: () => fold.set(false) });
export const foldButton = (fold) => h("button", { type: "button", class: "btn sm sq ghost", text: "▴", title: "메뉴 숨기기(Ctrl+H) — 본문만 보이게", "aria-label": "메뉴 숨기기", onclick: () => fold.set(true) });

// ───────── 경계 끌기(원본 Splitter) ─────────

/** host 안에 a | 경계 | b — 본문이 stackW 보다 좁으면 위아래로 쌓는다. 비율(a 쪽 몫)은 가로·세로 따로 기억(ctx.mem `splits`).
 *  defaults: { h, v } a 쪽 기본 몫 · mins: { h:[a,b], v:[a,b] } px · 두 번 누르면 기본으로. onLayout(stacked) 는 배치가 바뀔 때 */
export function makeSplit(ctx, { host, a, b, key = "table_detail", stackW = 1020, defaults = { h: 0.68, v: 0.56 }, mins = { h: [240, 200], v: [120, 120] }, onLayout }) {
  const gutter = h("div", { class: "bk-gutter", role: "separator", "aria-orientation": "vertical", title: "끌어서 크기 바꾸기(두 번 누르면 처음 크기)", tabindex: "0" });
  host.classList.add("bk-split");
  host.append(a, gutter, b);
  let stacked = null;
  const name = () => (stacked ? `${key}_v` : key);
  const dflt = () => (stacked ? defaults.v : defaults.h);
  const clamp = (r) => {
    const total = stacked ? host.clientHeight : host.clientWidth;
    const [ma, mb] = stacked ? mins.v : mins.h;
    const g = stacked ? gutter.offsetHeight : gutter.offsetWidth;
    const lo = ma / Math.max(1, total - g), hi = 1 - mb / Math.max(1, total - g);
    return lo >= hi ? 0.5 : Math.max(lo, Math.min(hi, r));
  };
  const place = (r) => { a.style.flexBasis = `${(clamp(r) * 100).toFixed(2)}%`; };
  const stored = () => { const v = ctx.mem.get("splits", name()); return typeof v === "number" && v > 0 && v < 1 ? v : dflt(); };
  const fit = () => {
    const w = host.clientWidth;
    if (w === 0) return;
    const now = w < stackW;
    if (now !== stacked) { stacked = now; host.classList.toggle("stacked", stacked); gutter.setAttribute("aria-orientation", stacked ? "horizontal" : "vertical"); if (onLayout) onLayout(stacked); }
    place(stored());
  };
  const ro = new ResizeObserver(fit);
  ro.observe(host);
  ctx.onDispose(() => ro.disconnect());
  gutter.addEventListener("pointerdown", (e) => {
    e.preventDefault();
    gutter.classList.add("drag");
    const r0 = host.getBoundingClientRect(), total = stacked ? r0.height : r0.width, g = stacked ? gutter.offsetHeight : gutter.offsetWidth;
    let ratio = stored();
    const move = (ev) => { ratio = clamp(((stacked ? ev.clientY - r0.top : ev.clientX - r0.left) - g / 2) / Math.max(1, total - g)); place(ratio); };
    const up = () => { gutter.classList.remove("drag"); removeEventListener("pointermove", move); removeEventListener("pointerup", up); removeEventListener("pointercancel", up); ctx.mem.set("splits", name(), Math.round(ratio * 1000) / 1000); };
    addEventListener("pointermove", move); addEventListener("pointerup", up); addEventListener("pointercancel", up);
  });
  gutter.addEventListener("dblclick", () => { place(dflt()); ctx.mem.set("splits", name(), dflt()); });
  return { fit, get stacked() { return !!stacked; } };
}

// ───────── 끌어놓기(원본 dragdrop.add_target) ─────────

/** 끌어놓기 설명 — "이름" 또는 "이름 외 N개"(원본 dragdrop.describe) */
const describe = (paths) => (paths.length ? (paths.length === 1 ? basename(paths[0]) : `${basename(paths[0])} 외 ${paths.length - 1}개`) : "(없음)");

/** 창에 끌어놓은 파일·폴더를 점 아래의 칸에 넘긴다(원본 dragdrop: 칸 → 탭 처리기 → 안내). 놓기는 틀(app.js)이 `tauri://drag-drop`(`dragDropEnabled` — docs/stage3/frame.md)을
 *  업데이트·설정 zip 을 걸러낸 뒤 `drawbom:drop` {paths, x, y(CSS px)} 로 넘겨 주고, 끌고 있는 동안의 `tauri://drag-enter/over/leave` 는 여기서 직접 들어 칸을 밝힌다.
 *  zones: () => [{ el, accept(paths) → Promise<true|문구|거짓> }] — 앞에 보이는 탭 안에서 점이 든 첫 칸. 받으면 true·문구(상태 줄에), 안 받으면 거짓 → "[도구] 화면에서 쓸 수 없습니다".
 *  끌고 있는 동안 그 칸에 `drop-hot`. tab: 칸 밖(탭 어디든)에 놓았을 때 받는 처리기(없으면 못 받음) */
export function dropZones(ctx, root, zones, tab = null) {
  const inside = (x, y) => {
    if (!ctx.visible() || modalOpen()) return null;
    const r = root.getBoundingClientRect();
    if (!(r.width > 0 && x >= r.left && x <= r.right && y >= r.top && y <= r.bottom)) return null;
    return { x, y };
  };
  const at = (pt) => zones().find((z) => { if (z.el.closest("[hidden]")) return false; const r = z.el.getBoundingClientRect(); return r.width > 0 && pt.x >= r.left && pt.x <= r.right && pt.y >= r.top && pt.y <= r.bottom; }) || null;
  let hot = null;
  const heat = (el) => { if (hot === el) return; hot?.classList.remove("drop-hot"); hot = el; hot?.classList.add("drop-hot"); };
  const aim = (p) => { const k = window.devicePixelRatio || 1, pt = p.position && inside(p.position.x / k, p.position.y / k); if (!pt) return heat(null); heat((at(pt)?.el) || (tab ? root : null)); };
  const offs = [];
  let dead = false;
  const sub = (name, fn) => listen(name, fn).then((off) => { if (dead) off(); else offs.push(off); }, () => {});
  sub("tauri://drag-enter", aim);
  sub("tauri://drag-over", aim);
  sub("tauri://drag-leave", () => heat(null));
  sub("tauri://drag-drop", () => heat(null));   // 놓으면 밝힘을 끈다(받는 쪽은 아래 `drawbom:drop` — conf 가 가져간 zip 은 오지 않는다)
  const onDropEvt = async (e) => {
    const p = e.detail, pt = p?.paths?.length && inside(p.x, p.y);
    if (!pt) return;
    try {
      const z = at(pt);
      let r = z ? await z.accept(p.paths) : false;
      if (!r && tab) r = await tab(p.paths);
      if (typeof r === "string") ctx.say(r);
      else if (!r) ctx.say(`끌어놓은 ${describe(p.paths)} 을(를) [${ctx.tool.name}] 화면에서 쓸 수 없습니다`, "warn");
    } catch (er) { ctx.say(String(er), "error"); }
  };
  window.addEventListener("drawbom:drop", onDropEvt);
  ctx.onDispose(() => { dead = true; window.removeEventListener("drawbom:drop", onDropEvt); for (const off of offs.splice(0)) off(); });
}

// ───────── 경로 줄(원본 PathRow, 폴더 전용) ─────────

const DROP_HINT_FOLDER = "찾아보기 또는 여기에 폴더를 끌어놓기";

/** `[라벨] [입력칸] [찾아보기]` — get()·set(v)·enable(on). 바뀌면 onChange(값) */
export function pathRow({ label, value = "", title, onChange }) {
  const input = h("input", { class: "input bk-path", type: "text", value, placeholder: DROP_HINT_FOLDER, spellcheck: "false", "aria-label": label });
  const button = h("button", { type: "button", class: "btn", text: "찾아보기", title: "끌어놓기 가능 — 폴더를 이 줄에 끌어놓아도 됩니다" });
  const el = h("div", { class: "bk-pathrow" }, h("span", { class: "bk-pl", text: label }), input, button);
  const api = {
    el, input,
    get: () => input.value.trim(),
    set(v) { input.value = v; },
    enable(on) { input.disabled = !on; button.disabled = !on; },
  };
  input.addEventListener("input", () => onChange && onChange(api.get()));
  button.addEventListener("click", async () => {
    const p = await pickFolder({ title: title || label, initial: api.get() || null });
    if (p) { api.set(p); if (onChange) onChange(api.get()); }
  });
  return api;
}

/** 줄 묶음에서 쓰는 작은 도우미 — 하위 요소들을 감싸는 가로 줄(좁으면 줄바꿈) */
export const bar = (...kids) => h("div", { class: "bk-bar" }, ...kids);
