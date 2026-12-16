// 화면 도우미: 요소 만들기, Lucide 선 아이콘, 알림(공용 토스트), 창(Esc 취소, 위험 동작은 Enter 기본값 없음), 우클릭 메뉴.
import { isImeKeyEvent } from "./ime.js";
import { ICONS } from "../vendor/lucide/icons.js";
import { navIndex, nativeMenuPolicy } from "./ctxmenu.js";
import { ymd, hm } from "./datefmt.js";
import { toast as sharedToast } from "../toast.js";

const SVG_NS = "http://www.w3.org/2000/svg";

/** h("div", {class, text, on:{click}, data:{k:v}, ...속성}, 자식...) — style 문자열은 받지 않는다(CSP) */
export function h(tag, attrs = {}, ...kids) {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v === undefined || v === null || v === false) continue;
    if (k === "class") el.className = v;
    else if (k === "text") el.textContent = v;
    else if (k === "on") for (const [ev, fn] of Object.entries(v)) el.addEventListener(ev, fn);
    else if (k === "data") for (const [dk, dv] of Object.entries(v)) el.dataset[dk] = dv;
    else if (k === "style") throw new Error("style 문자열 대신 CSSOM 을 쓰세요");
    else if (k === "value") el.value = v;
    else if (k === "checked") el.checked = !!v;
    else el.setAttribute(k, v === true ? "" : String(v));
  }
  for (const c of kids.flat()) if (c !== null && c !== undefined && c !== false) el.append(c instanceof Node ? c : document.createTextNode(String(c)));
  return el;
}

// 앱 안 이름 → Lucide 이름(web/vendor/lucide, ISC). 아이콘을 더하려면 원본 SVG 를 vendor/lucide/icons/ 에 복사하고 build_icons.py.
const ALIAS = {
  file: "file", note: "file-text", folder: "folder", "folder-open": "folder-open", "folder-plus": "folder-plus",
  search: "search", tag: "tag", tags: "tags", graph: "waypoints", sync: "refresh-cw", settings: "settings",
  plus: "plus", x: "x", canvas: "layout-dashboard", link: "link", "link-out": "arrow-up-right",
  trash: "trash-2", history: "history", chev: "chevron-right", "chev-down": "chevron-down",
  outline: "list", eye: "book-open", home: "house", edit: "pencil", more: "ellipsis", "more-v": "ellipsis-vertical", stop: "square",
  send: "send", undo: "undo-2", check: "check", lock: "lock", device: "smartphone", rename: "pencil-line",
  "new-note": "square-pen", sort: "arrow-up-down", collapse: "chevrons-down-up", expand: "chevrons-up-down",
  help: "circle-help", "panel-left": "panel-left", "panel-right": "panel-right", bookmark: "bookmark",
  back: "arrow-left", forward: "arrow-right", quick: "file-search", base: "table-2", command: "square-terminal",
  synced: "circle-check", "sync-off": "cloud-off", image: "image", smile: "smile", locate: "crosshair", copy: "copy",
  wide: "maximize-2", narrow: "minimize-2", alert: "circle-alert", loader: "loader-circle",
  // 파일 보기(사용자 2026-10-25 "옵시디언처럼 pdf나 다른 파일이 보였으면")
  "f-image": "file-image", "f-audio": "file-music", "f-video": "file-video-camera", "f-code": "file-code", "f-table": "file-spreadsheet",
  "f-pdf": "file-type", "f-other": "file-archive", "rot-l": "rotate-ccw", "rot-r": "rotate-cw", flip: "flip-horizontal", crop: "crop",
  "zoom-in": "zoom-in", "zoom-out": "zoom-out", fit: "scan", "open-ext": "external-link", "reveal-ext": "folder-search", memo: "sticky-note",
  prev: "chevron-left",
};

export function icon(name, label) {
  const svg = document.createElementNS(SVG_NS, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("class", "icon");
  svg.dataset.icon = name;
  if (label) { svg.setAttribute("role", "img"); svg.setAttribute("aria-label", label); } else svg.setAttribute("aria-hidden", "true");
  for (const [tag, attrs] of ICONS[ALIAS[name] || name] || ICONS.file) {
    const el = document.createElementNS(SVG_NS, tag);
    for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
    svg.append(el);
  }
  return svg;
}

// ---------- 알림 ----------
// 공용 orca-ui 토스트(web/toast.js, vendor_web.py 사본) — 한 자리·한 번에 하나·놓친 목록. 앱 안 호출은 옛 꼴(kind info|ok|warn|err, ms) 그대로.
const TOAST_LEVEL = { info: "info", ok: "ok", warn: "warn", err: "error" };
export function toast(msg, kind = "info", ms) {
  return sharedToast(msg, { level: TOAST_LEVEL[kind] || "info", timeout: ms });
}

// ---------- 나감 ----------
/** 나가는 움직임(data-state=leaving)을 틀고 끝나면(animationend, 못 받으면 220ms 뒤) 치운다. 움직임이 없으면(시험) 바로. */
export function leave(el) {
  if (!el || !el.isConnected) return;
  const name = typeof getComputedStyle === "function" ? getComputedStyle(el).animationName : "none";
  if (!name || name === "none" || el.dataset.state === "leaving") { el.remove(); return; }
  el.dataset.state = "leaving";
  let fin = false;
  const end = () => { if (!fin) { fin = true; el.remove(); } };
  el.addEventListener("animationend", (e) => { if (e.target === el) end(); });
  setTimeout(end, 220);
}

// ---------- 창 ----------
const openDialogs = [];
export function isDialogOpen() { return openDialogs.length > 0; }
/** 맨 위 창을 Esc·바깥 누름과 같이(null 로) 닫는다 — 안드로이드 뒤로 가기(R0748). 돌려줌: 닫을 창이 있었나 */
export function closeTopDialog() {
  const ov = openDialogs[openDialogs.length - 1];
  if (!ov) return false;
  ov.__close();
  return true;
}

/**
 * buttons: [{label, value, kind:'primary'|'danger'|'', enter:true}] — Enter 는 enter:true 인 단추 하나만, 위험 단추는 받지 않는다.
 * 돌려줌: Promise(value | null) — Esc·바깥 누름은 null
 */
export function dialog({ title, body, buttons = [{ label: "닫기", value: null }], className = "", onOpen }) {
  return new Promise((resolve) => {
    const prevFocus = document.activeElement;
    const foot = h("div", { class: "dialog-foot" });
    const box = h("div", { class: "dialog " + className, role: "dialog", "aria-modal": "true", "aria-label": title || "창", "data-motion": "pop" },
      title ? h("div", { class: "dialog-head", text: title }) : null,
      h("div", { class: "dialog-body" }, body), foot);
    const ov = h("div", { class: "overlay", "data-motion": "fade" }, box);
    let done = false;
    const finish = (v) => {
      if (done) return;
      done = true;
      openDialogs.splice(openDialogs.indexOf(ov), 1);
      document.removeEventListener("keydown", onKey, true);
      if (prevFocus && prevFocus.focus) prevFocus.focus();
      box.dataset.state = "leaving";
      leave(ov); // 상자(pop)와 뒤 막(fade)이 같이 나간다
      resolve(v);
    };
    for (const b of buttons) {
      foot.append(h("button", { class: "btn " + (b.kind || ""), type: "button", text: b.label, on: { click: () => finish(typeof b.value === "function" ? b.value() : b.value) } }));
    }
    const onKey = (e) => {
      if (openDialogs[openDialogs.length - 1] !== ov || isImeKeyEvent(e)) return;
      if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); finish(null); }
      else if (e.key === "Enter" && !isImeKeyEvent(e) && !e.shiftKey && !/^(TEXTAREA|BUTTON|A|SUMMARY)$/.test(e.target.tagName)) { // 단추·링크는 스스로 눌린다
        const def = buttons.find((b) => b.enter && b.kind !== "danger");
        if (def) { e.preventDefault(); finish(typeof def.value === "function" ? def.value() : def.value); }
      }
    };
    ov.addEventListener("mousedown", (e) => { if (e.target === ov) finish(null); });
    document.addEventListener("keydown", onKey, true);
    document.body.append(ov);
    ov.__close = () => finish(null);
    openDialogs.push(ov);
    const first = box.querySelector("input, textarea, select") || box.querySelector(".btn.primary") || box.querySelector(".btn");
    if (first) first.focus();
    if (onOpen) onOpen(box, finish);
  });
}

export async function askText(title, label, value = "", { okLabel = "확인", placeholder = "" } = {}) {
  const input = h("input", { class: "input", value, placeholder, "aria-label": label });
  const body = h("label", { class: "field" }, h("span", { text: label }), input);
  const r = await dialog({ title, body, buttons: [{ label: "취소", value: null }, { label: okLabel, kind: "primary", enter: true, value: () => input.value }] });
  if (r !== null) setTimeout(() => {}, 0);
  return r;
}

export function confirmDanger(title, text, okLabel = "지우기") {
  return dialog({ title, body: h("p", { text }), buttons: [{ label: "취소", value: false }, { label: okLabel, kind: "danger", value: true }] }).then((v) => v === true);
}

export function confirmPlain(title, text, okLabel = "확인") {
  return dialog({ title, body: h("p", { text }), buttons: [{ label: "취소", value: false }, { label: okLabel, kind: "primary", enter: true, value: true }] }).then((v) => v === true);
}

// ---------- 우클릭 메뉴 ----------
// 사용자 2026-10-25 노션처럼: 화살표·Home·End 로 옮기고 Enter 로 고름, Esc 는 닫고 원래 초점으로. 화면 밖으로 안 나감. 불투명(.menu = --bg-raised).
let menuEl = null, menuBack = null;
export function closeMenu(restore = false) {
  if (!menuEl) return;
  menuEl.remove(); menuEl = null; // 메뉴는 들어올 때만 움직인다 — 닫힘은 바로(나가는 중인 메뉴가 .menu 로 남아 앞 메뉴를 센다·바로 다시 열리는 일이 잦다)
  const b = menuBack; menuBack = null;
  if (restore === true && b && b.isConnected && typeof b.focus === "function") b.focus();
}
export const isMenuOpen = () => !!menuEl;
export function contextMenu(x, y, items) {
  const back = menuEl ? menuBack : document.activeElement;
  closeMenu();
  menuBack = back;
  menuEl = h("div", { class: "menu", role: "menu", "data-motion": "menu" });
  for (const it of items) {
    if (it === "-") { menuEl.append(h("hr")); continue; }
    if (it.header) { menuEl.append(h("div", { class: "menu-head", text: it.header })); continue; }
    menuEl.append(h("button", { type: "button", role: "menuitem", tabindex: "-1", class: (it.danger ? "danger" : "") + (it.checked ? " checked" : ""), disabled: it.disabled ? "" : null, title: it.title || null, on: { click: () => { closeMenu(); it.run(); } } },
      it.icon ? icon(it.icon) : h("span", { class: "icon-gap" }), h("span", { class: "grow", text: it.label }), it.hint ? h("span", { class: "hint", text: it.hint }) : null, it.checked ? icon("check") : null));
  }
  menuEl.addEventListener("keydown", (e) => {
    if (!["ArrowDown", "ArrowUp", "Home", "End"].includes(e.key)) return;
    e.preventDefault(); e.stopPropagation();
    const bs = [...menuEl.querySelectorAll("button")];
    const i = navIndex(bs.length, bs.indexOf(document.activeElement), e.key, bs.map((b) => b.disabled));
    if (i >= 0 && bs[i]) bs[i].focus();
  });
  menuEl.addEventListener("contextmenu", (e) => e.preventDefault());
  document.body.append(menuEl);
  const r = menuEl.getBoundingClientRect();
  menuEl.style.left = Math.max(8, Math.min(x, innerWidth - r.width - 8)) + "px";
  menuEl.style.top = Math.max(8, Math.min(y, innerHeight - r.height - 8)) + "px";
  menuEl.querySelector("button:not([disabled])")?.focus();
}
document.addEventListener("mousedown", (e) => { if (menuEl && !menuEl.contains(e.target)) closeMenu(); });
document.addEventListener("keydown", (e) => { if (e.key === "Escape" && !isImeKeyEvent(e) && menuEl) { e.preventDefault(); e.stopPropagation(); closeMenu(true); } }, true);
// Shift+우클릭 = 브라우저·웹뷰 기본 메뉴: 앱 메뉴 손잡이까지 가지 않게 맨 앞(창, 캡처)에서 끊는다.
// 설치형(Tauri): 앱이 메뉴를 안 연 자리도 웹뷰 기본 메뉴(새로 고침·검사)는 막는다 — 글 칸(입력·글 상자)은 그대로.
const isTauri = () => !!window.__TAURI__;
window.addEventListener("contextmenu", (e) => { if (nativeMenuPolicy({ shift: e.shiftKey }) === "native") e.stopImmediatePropagation(); }, true);
window.addEventListener("contextmenu", (e) => {
  const t = e.target;
  const editable = !!(t && t.closest && t.closest("input, textarea, [contenteditable='true']"));
  if (nativeMenuPolicy({ shift: e.shiftKey, handled: e.defaultPrevented, tauri: isTauri(), editable }) === "block") e.preventDefault();
});

/** 글을 클립보드로(성공 알림은 부른 쪽 문구, 실패하면 안내) */
export async function copyText(text, okMsg = "복사했어요.") {
  try { await navigator.clipboard.writeText(text); toast(okMsg, "ok"); return true; }
  catch { toast("복사하지 못했어요. 브라우저가 클립보드를 막았어요.", "err"); return false; }
}

/** YYYY-MM-DD HH:MM */
export function fmtTime(t) {
  const d = new Date(t);
  return `${ymd(d)} ${hm(d)}`;
}
export function fmtBytes(n) {
  if (n < 1024) return n + " B";
  if (n < 1024 * 1024) return (n / 1024).toFixed(1) + " KB";
  return (n / 1024 / 1024).toFixed(1) + " MB";
}
export function debounce(fn, ms) {
  let t = null;
  const f = (...a) => { clearTimeout(t); t = setTimeout(() => fn(...a), ms); };
  f.flush = (...a) => { clearTimeout(t); fn(...a); };
  f.cancel = () => clearTimeout(t);
  return f;
}
