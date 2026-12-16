// S펜 필기 칸 화면(사용자 2026-12-01) — 페이지에 끼운 필기 칸(SVG 첨부)을 펜으로 쓰고 지우는 판. 획 모양·SVG 는 js/ink.js(순수), 여기는 입력·그리기·저장 때만.
//  - 입력: Pointer Events. pointerType "pen" 만 그린다(손가락은 화면 굴리기 — 기본 설정, 손가락 쓰기 단추를 켜면 손가락도 그림).
//    칸의 touch-action 은 늘 none — 펜 획이 브라우저의 굴리기에 끊기지 않게(pan-y 였을 때 안드로이드 에뮬레이터에서 호버 없이 시작한 세로 획이 pointercancel 로 끊겼다, 2026-12-01 실측).
//    손가락 굴리기는 여기서 직접 한다(`panBy`·관성). 펜이 닿았거나 화면 위에 떠 있는 동안(1.2초) 터치는 무시해 손바닥이 화면을 굴리지 못하게 한다.
//    지우개: S펜 옆 단추를 누른 채 닿음(`buttons & 2` = 펜 단추, W3C Pointer Events 3) 또는 펜 지우개 끝(`buttons & 32`, button 5), 그리고 도구 막대의 지우개.
//    필압 `pressure`·기울기 `tiltX/tiltY`·이어진 점 `getCoalescedEvents` 를 쓴다.
//  - 저장: 펜을 뗀 뒤 700ms 늦춰 자동 저장(env.saveNew·env.saveAt = 앱의 볼트 쓰기), 앱이 가려지거나(visibilitychange·pagehide) 판을 닫을 때 바로 밀어 넣는다.
//  - 새 칸인데 한 획도 없으면 파일을 만들지 않는다.
import { h, toast, confirmDanger } from "../ui.js";
import { isImeKeyEvent } from "../ime.js";
import { displayColor, SIZES, COLORS, HL_COLORS, PENS, PEN_IDS, ERASERS, GROW_H, MAX_H, makePoint, strokePath, inkToSvg, emptyDoc, eraseWhole, erasePart, InkHistory } from "../ink.js";

const PREF_KEY = "ergo.ink.tool";
const SAVE_DELAY = 700;
const NEAR_MS = 1200; // 펜이 화면에 닿거나 떠 있던 뒤 이 시간 동안은 '펜이 가까이 있음'
const NS = "http://www.w3.org/2000/svg";
const COLOR_RE = /^#[0-9a-f]{6}$/;
const open = new Set();
const isDark = () => document.documentElement.dataset.theme !== "light";

/** 필기 칸은 펜·터치 기기(안드로이드 앱)에서만 연다 — 문서 뿌리의 폰 표식 */
export const inkAvailable = () => document.documentElement.dataset.mobile === "1";
export const inkOpen = () => open.size > 0;
/** 열린 필기 칸을 닫는다(저장하고 닫음 — Esc 와 같다). 닫기 시작했으면 true */
export function closeInk() {
  if (!open.size) return false;
  for (const s of open) s.close();
  return true;
}

const DEFAULTS = { pen: "ball", color: COLORS[0], hl: HL_COLORS[0], size: 1, eraser: "stroke", finger: false };
function loadPrefs() {
  let j = {};
  try { j = JSON.parse(localStorage.getItem(PREF_KEY) || "{}") || {}; } catch { /* 깨진 값은 기본값 */ }
  return {
    pen: PEN_IDS.includes(j.pen) || j.pen === "eraser" ? j.pen : DEFAULTS.pen,
    color: COLOR_RE.test(j.color) ? j.color : DEFAULTS.color,
    hl: COLOR_RE.test(j.hl) ? j.hl : DEFAULTS.hl,
    size: [0, 1, 2].includes(j.size) ? j.size : DEFAULTS.size,
    eraser: j.eraser === "part" ? "part" : "stroke",
    finger: j.finger === true,
  };
}
const savePrefs = (p) => { try { localStorage.setItem(PREF_KEY, JSON.stringify(p)); } catch { /* 저장 못 해도 이번 판은 계속 */ } };

/**
 * 필기 칸 열기. env: {doc(없으면 새 칸), path(고치는 파일, 새 칸이면 null), saveNew(bytes) → path, saveAt(path, bytes), name(제목 줄 글)}
 * 닫힐 때 {path, changed} 로 풀린다.
 */
export function openInk(env) {
  const prefs = loadPrefs();
  const doc = env.doc ? { w: env.doc.w, h: env.doc.h, strokes: env.doc.strokes } : emptyDoc();
  const hist = new InkHistory(doc.strokes);
  let path = env.path || null, version = 0, savedVersion = 0, timer = null, chain = Promise.resolve(true), changed = false, closing = false;
  let near = 0;

  // ---- 칸(SVG) ----
  const svg = document.createElementNS(NS, "svg");
  const gHl = document.createElementNS(NS, "g"), gFg = document.createElementNS(NS, "g");
  gHl.setAttribute("opacity", "0.35");
  svg.append(gHl, gFg);
  svg.setAttribute("class", "ink-board");
  svg.setAttribute("role", "img");
  svg.setAttribute("aria-label", "필기 칸 — S펜으로 쓰는 곳");
  const setSize = () => { svg.setAttribute("viewBox", `0 0 ${doc.w} ${doc.h}`); svg.style.aspectRatio = `${doc.w} / ${doc.h}`; };
  setSize();
  const els = new Map();
  const mk = (st) => {
    const pen = PENS[st.t], el = document.createElementNS(NS, "path");
    el.setAttribute("fill", pen.back ? st.c : displayColor(st.c, isDark())); // 어둡게 테마에서 어두운 색은 밝혀 보인다(저장 색은 그대로)
    if (pen.alpha) el.setAttribute("fill-opacity", String(pen.alpha));
    el.setAttribute("d", strokePath(st));
    return el;
  };
  /** 보일 획 배열을 그린다(바뀐 획만 만들고, 없어진 획은 뺀다) */
  const view = (strokes) => {
    const want = new Set(strokes);
    for (const [st, el] of els) if (!want.has(st)) { el.remove(); els.delete(st); }
    for (const st of strokes) {
      let el = els.get(st);
      if (!el) { el = mk(st); els.set(st, el); }
      (PENS[st.t].back ? gHl : gFg).append(el);
    }
  };

  // ---- 도구 막대 ----
  const btn = (label, title, fn, cls = "") => h("button", { type: "button", class: "ink-btn " + cls, title, "aria-label": title, on: { click: fn } }, label);
  const status = h("span", { class: "ink-status muted small", role: "status" });
  const undoBtn = btn("↶", "되돌리기", () => step(hist.undo()), "ink-icon");
  const redoBtn = btn("↷", "다시 하기", () => step(hist.redo()), "ink-icon");
  const growBtn = btn("＋ 칸", "아래로 칸 늘리기", () => grow());
  const fingerBtn = btn("손가락 쓰기", "켜면 손가락으로도 써요(기본은 펜만, 손가락은 화면 굴리기)", () => { prefs.finger = !prefs.finger; savePrefs(prefs); paintTools(); }, "ink-toggle");
  const doneBtn = btn("완료", "필기 칸 닫기(자동 저장돼요)", () => close(), "primary");
  const penBtns = PEN_IDS.map((id) => btn(PENS[id].label, `${PENS[id].label} — ${PENS[id].hint}`, () => { prefs.pen = id; savePrefs(prefs); paintTools(); }, "ink-pen"));
  const eraserBtn = btn("지우개", "지우개 — S펜 단추를 누른 채 써도 지워요", () => { prefs.pen = "eraser"; savePrefs(prefs); paintTools(); }, "ink-pen");
  const eraseModeBtns = Object.entries(ERASERS).map(([id, label]) => btn(label, id === "stroke" ? "닿은 획을 통째로 지워요" : "닿은 곳만 지워요(획이 둘로 갈라져요)", () => { prefs.eraser = id; savePrefs(prefs); paintTools(); }, "ink-mode"));
  const swatches = [], swatchBox = h("span", { class: "ink-swatches", role: "group", "aria-label": "색" });
  const customColor = h("input", { type: "color", class: "ink-custom", title: "색 고르기", "aria-label": "색 고르기", on: { input: (e) => setColor(String(e.target.value).toLowerCase()) } });
  const sizeBtns = SIZES.map((s, i) => h("button", { type: "button", class: "ink-btn ink-size", title: ["가늘게", "보통", "굵게"][i], "aria-label": ["가늘게", "보통", "굵게"][i], on: { click: () => { prefs.size = i; savePrefs(prefs); paintTools(); } } }, h("span", { class: "ink-dot", "aria-hidden": "true", data: { n: String(i) } })));
  const styleRow = h("div", { class: "ink-row ink-style" }, swatchBox, customColor, h("span", { class: "ink-sep", "aria-hidden": "true" }), ...sizeBtns);
  const eraseRow = h("div", { class: "ink-row ink-erase" }, ...eraseModeBtns);
  const bar = h("div", { class: "ink-bar" },
    h("div", { class: "ink-row" }, doneBtn, undoBtn, redoBtn, growBtn, fingerBtn, status),
    h("div", { class: "ink-row ink-pens", role: "group", "aria-label": "펜" }, ...penBtns, eraserBtn),
    styleRow, eraseRow);

  const colorsFor = () => (prefs.pen === "hl" ? HL_COLORS : COLORS);
  const curColor = () => (prefs.pen === "hl" ? prefs.hl : prefs.color);
  function setColor(c) { if (!COLOR_RE.test(c)) return; if (prefs.pen === "hl") prefs.hl = c; else prefs.color = c; savePrefs(prefs); paintTools(); }
  function paintTools() {
    PEN_IDS.forEach((id, i) => penBtns[i].setAttribute("aria-pressed", String(prefs.pen === id)));
    eraserBtn.setAttribute("aria-pressed", String(prefs.pen === "eraser"));
    const erasing = prefs.pen === "eraser";
    styleRow.hidden = erasing; eraseRow.hidden = !erasing;
    Object.keys(ERASERS).forEach((id, i) => eraseModeBtns[i].setAttribute("aria-pressed", String(prefs.eraser === id)));
    fingerBtn.setAttribute("aria-pressed", String(prefs.finger));
    sizeBtns.forEach((b, i) => b.setAttribute("aria-pressed", String(prefs.size === i)));
    const list = colorsFor(), c = curColor();
    swatchBox.replaceChildren(...list.map((col) => {
      const b = h("button", { type: "button", class: "ink-swatch", title: col, "aria-label": "색 " + col, "aria-pressed": String(c === col), on: { click: () => setColor(col) } });
      b.style.background = prefs.pen === "hl" ? col : displayColor(col, isDark()); // 칸 위 글씨와 같은 보정을 걸어 같은 색으로 보인다
      return b;
    }));
    customColor.value = c;
    customColor.classList.toggle("is-picked", !list.includes(c));
    undoBtn.disabled = !hist.canUndo; redoBtn.disabled = !hist.canRedo;
    growBtn.disabled = doc.h >= MAX_H;
  }

  // ---- 저장 ----
  const setStatus = (t) => { status.textContent = t; };
  function touched() {
    changed = true; version++;
    setStatus("저장 안 됨");
    clearTimeout(timer);
    timer = setTimeout(() => { flush(); }, SAVE_DELAY);
    paintTools();
  }
  function flush() {
    clearTimeout(timer); timer = null;
    const run = async () => {
      if (savedVersion === version) return true;
      const v = version, strokes = hist.cur;
      if (!path && !strokes.length) { savedVersion = v; setStatus(""); return true; } // 새 칸이 비었으면 파일을 만들지 않는다
      const bytes = new TextEncoder().encode(inkToSvg({ w: doc.w, h: doc.h, strokes }));
      setStatus("저장 중…");
      try {
        if (!path) path = await env.saveNew(bytes); else await env.saveAt(path, bytes);
        savedVersion = v; setStatus(version === v ? "저장됨" : "저장 안 됨");
        return true;
      } catch (e) { setStatus("저장 못 함"); toast("필기를 저장하지 못했어요: " + (e && e.message || e), "err", 8000); return false; }
    };
    chain = chain.then(run, run);
    return chain;
  }
  const session = { flush, close: () => close() };
  const onHide = () => { if (document.hidden) flush(); };
  const onPageHide = () => { flush(); };

  function step(next) { if (!next) return; view(next); touched(); }
  function grow() { if (doc.h >= MAX_H) return; doc.h = Math.min(MAX_H, doc.h + GROW_H); setSize(); touched(); scroller.scrollTop = scroller.scrollHeight; }

  // ---- 펜 입력 ----
  let drawing = null; // {id, kind: "stroke"|"erase", stroke, el, work, last, dirty, rect}
  const markNear = () => {
    near = performance.now();
  };
  const penNow = () => performance.now() - near < NEAR_MS;
  const pos = (e, rect) => [(e.clientX - rect.left) * (doc.w / rect.width), (e.clientY - rect.top) * (doc.h / rect.height)];
  const isEraseGesture = (e) => prefs.pen === "eraser" || (e.pointerType === "pen" && (e.buttons & 34) !== 0); // 펜 단추(2)·펜 지우개(32)
  const eraseR = (rect) => 8 * (doc.w / rect.width); // 화면 약 8px

  function eraseAt(x, y, rect) {
    const r = eraseR(rect), f = prefs.eraser === "part" ? erasePart : eraseWhole;
    const lp = drawing.last;
    // 빠르게 움직여 건너뛴 구간도 지운다(이전 점에서 새 점까지 반지름 절반 간격)
    if (lp) { const n = Math.floor(Math.hypot(x - lp[0], y - lp[1]) / (r / 2)); for (let i = 1; i <= n; i++) drawing.work = f(drawing.work, lp[0] + (x - lp[0]) * i / (n + 1), lp[1] + (y - lp[1]) * i / (n + 1), r); }
    drawing.work = f(drawing.work, x, y, r);
    drawing.last = [x, y];
  }
  function addPoint(e) {
    const [x, y] = pos(e, drawing.rect);
    if (drawing.kind === "erase") { eraseAt(x, y, drawing.rect); drawing.dirty = true; return; }
    const p = drawing.stroke.p, l = p[p.length - 1], min = 0.8 * (doc.w / drawing.rect.width) / 2;
    if (l && Math.hypot(x - l[0], y - l[1]) < min) return;
    p.push(makePoint(x, y, e.pointerType === "pen" ? e.pressure : 0.5, e.tiltX, e.tiltY));
    drawing.dirty = true;
  }
  let raf = 0;
  const paint = () => {
    raf = 0;
    if (!drawing || !drawing.dirty) return;
    drawing.dirty = false;
    if (drawing.kind === "erase") view(drawing.work);
    else if (drawing.el) drawing.el.setAttribute("d", strokePath(drawing.stroke));
  };
  const later = () => { if (!raf) raf = requestAnimationFrame(paint); };

  // ---- 손가락 굴리기(touch-action 이 none 이라 직접 한다) ----
  let pan = null, fling = 0;
  const stopFling = () => { if (fling) { cancelAnimationFrame(fling); fling = 0; } };
  function startPan(e) {
    stopFling();
    try { svg.setPointerCapture(e.pointerId); } catch { /* 잡지 못해도 칸 위에서는 계속 받는다 */ }
    pan = { id: e.pointerId, y: e.clientY, top: scroller.scrollTop, ly: e.clientY, lt: e.timeStamp, v: 0 };
  }
  function panMove(e) {
    scroller.scrollTop = pan.top - (e.clientY - pan.y);
    const dt = e.timeStamp - pan.lt;
    if (dt > 0) { pan.v = 0.5 * pan.v + 0.5 * ((pan.ly - e.clientY) / dt); pan.ly = e.clientY; pan.lt = e.timeStamp; }
  }
  function panEnd(e) {
    const p = pan; pan = null;
    try { svg.releasePointerCapture(e.pointerId); } catch { /* 이미 놓임 */ }
    if (e.type !== "pointerup" || Math.abs(p.v) < 0.3 || e.timeStamp - p.lt > 80) return; // 멈췄다 떼면 관성 없음
    let v = p.v, last = performance.now();
    const tick = (t) => {
      const dt = t - last; last = t;
      scroller.scrollTop += v * dt; v *= Math.pow(0.996, dt);
      fling = Math.abs(v) > 0.03 ? requestAnimationFrame(tick) : 0;
    };
    fling = requestAnimationFrame(tick);
  }

  svg.addEventListener("pointerdown", (e) => {
    if (e.pointerType === "pen") markNear();
    else if (e.pointerType === "touch" && (penNow() || drawing)) { e.preventDefault(); return; } // 손바닥
    const allowed = e.pointerType === "pen" || (e.pointerType === "touch" && prefs.finger);
    if (!allowed) { if (e.pointerType === "touch") startPan(e); return; } // 손가락(쓰기 꺼짐)은 칸을 굴린다
    if (drawing) return;
    e.preventDefault();
    const rect = svg.getBoundingClientRect();
    try { svg.setPointerCapture(e.pointerId); } catch { /* 잡지 못해도 칸 위에서는 계속 받는다 */ }
    drawing = { id: e.pointerId, rect, last: null, dirty: false };
    if (isEraseGesture(e)) { drawing.kind = "erase"; drawing.work = hist.cur; }
    else {
      const id = prefs.pen, c = id === "hl" ? prefs.hl : prefs.color;
      drawing.kind = "stroke"; drawing.stroke = { t: id, c, s: SIZES[prefs.size], p: [] };
      drawing.el = mk({ ...drawing.stroke, p: [makePoint(0, 0, 0.5)] });
      (PENS[id].back ? gHl : gFg).append(drawing.el);
    }
    addPoint(e); paint(); later();
  });
  svg.addEventListener("pointermove", (e) => {
    if (e.pointerType === "pen") markNear();
    if (pan && e.pointerId === pan.id) { panMove(e); return; }
    if (!drawing || e.pointerId !== drawing.id) return;
    e.preventDefault();
    const list = e.getCoalescedEvents ? e.getCoalescedEvents() : [];
    for (const ev of list.length ? list : [e]) addPoint(ev);
    later();
  });
  const finish = (e) => {
    if (pan && e.pointerId === pan.id) { panEnd(e); return; }
    if (!drawing || e.pointerId !== drawing.id) return;
    const d = drawing; drawing = null;
    if (raf) { cancelAnimationFrame(raf); raf = 0; }
    try { svg.releasePointerCapture(e.pointerId); } catch { /* 이미 놓임 */ }
    if (d.kind === "erase") {
      if (d.work !== hist.cur) { hist.push(d.work); touched(); }
      view(hist.cur);
    } else {
      d.el && d.el.remove();
      if (d.stroke.p.length) { hist.push([...hist.cur, d.stroke]); view(hist.cur); touched(); }
    }
    markNear();
  };
  svg.addEventListener("pointerup", finish);
  svg.addEventListener("pointercancel", finish);
  svg.addEventListener("contextmenu", (e) => e.preventDefault()); // 펜 단추·길게 누르기 메뉴 막기

  // ---- 틀 ----
  const paper = h("div", { class: "ink-paper" });
  paper.append(svg);
  const scroller = h("div", { class: "ink-scroll" }, paper);
  const title = h("div", { class: "ink-title", text: env.name || "새 필기 칸" });
  const sheet = h("div", { class: "ink-sheet", role: "dialog", "aria-modal": "true", "aria-label": "필기 칸" }, title, bar, scroller);
  const onKey = (e) => {
    if (isImeKeyEvent(e)) return;
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(); }
    else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") { e.preventDefault(); step(e.shiftKey ? hist.redo() : hist.undo()); }
  };

  // 테마가 바뀌면 보이는 색을 다시 입힌다
  const themeWatch = new MutationObserver(() => { for (const el of els.values()) el.remove(); els.clear(); view(hist.cur); paintTools(); });
  themeWatch.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
  let resolveClose;
  const result = new Promise((r) => { resolveClose = r; });
  async function close() {
    if (closing) return;
    closing = true;
    const ok = await flush();
    if (!ok && !(await confirmDanger("저장하지 못했어요", "그래도 닫으면 저장하지 못한 필기가 사라져요.", "그래도 닫기"))) { closing = false; return; }
    open.delete(session);
    document.removeEventListener("visibilitychange", onHide);
    window.removeEventListener("pagehide", onPageHide);
    document.removeEventListener("keydown", onKey, true);
    themeWatch.disconnect();
    sheet.remove();
    resolveClose({ path, changed });
  }
  open.add(session);
  document.addEventListener("visibilitychange", onHide);
  window.addEventListener("pagehide", onPageHide);
  document.addEventListener("keydown", onKey, true);
  document.body.append(sheet);
  view(hist.cur);
  paintTools();
  doneBtn.focus({ preventScroll: true });
  return result;
}
