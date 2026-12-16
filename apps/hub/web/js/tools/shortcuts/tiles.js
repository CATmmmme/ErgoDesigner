// 바로가기 — 타일 그리기(원본 `_tile`·`_tile_small`·`_add_tile`·`_icon`·`_paint_badge`)와 말풍선·아이콘만 보기 펼침(원본 `_hover_tick`).
// 모든 칸 치수는 Rust(`shortcuts_layout`)가 준 {w, h, icon} 이고 여기는 그 안에 넣을 뿐이다. 값이 계산되는 모양만 style 객체(CSSOM)로 준다.
import { h } from "../../dom.js";
import { accentMid } from "../../accent.js";
import { contrastText, elideHead, elideTail, iconPlan, kindIcon, smallTooltip, tooltipLines } from "./model.js";

const PAD_X = 12, ICON_GAP = 10;   // 원본 px(12)·px(10)
const TINT = 0.07;                  // 색상 라벨 바탕 물들이기(원본 TINT_K)

/** 글자 폭 재기 — 캔버스. 화면 글꼴 그대로 */
export function makeMeasure(root) {
  const ctx = document.createElement("canvas").getContext("2d");
  return (text, px, bold = false) => {
    const cs = getComputedStyle(root);
    ctx.font = `${bold ? 600 : 400} ${px}px ${cs.fontFamily}`;
    return ctx.measureText(String(text)).width;
  };
}

const css = (hex, pct) => `color-mix(in srgb, ${hex} ${pct}%, transparent)`;

/** 아이콘 하나(우선순위는 model.iconPlan). ics px 정사각 */
export function iconEl(sc, it, ics, dim) {
  const shell = sc.iconCache.get(sc.statusKeyOf(it));
  const copy = it.icon?.kind === "file" && it.icon.copy ? sc.copyUrls.get(it.icon.copy) : null;
  const plan = iconPlan(it, shell, copy);
  const box = h("span", { class: "sc-ico" + (dim ? " dim" : ""), style: { width: ics + "px", height: ics + "px" } });
  if (plan.type === "image") box.append(h("img", { src: plan.url, alt: "", draggable: "false", width: String(ics), height: String(ics) }));
  else if (plan.type === "badge") {
    const hex = sc.hexOf(plan.color) || accentMid();
    const [r, g, b] = contrastText(hex);
    const n = [...plan.text].length;
    box.classList.add("badge");
    box.style.background = css(hex, dim ? 47 : 100);
    box.style.borderRadius = Math.max(2, Math.floor(ics / 5)) + "px";
    box.style.color = `rgb(${r}, ${g}, ${b})`;
    box.style.fontSize = Math.round(ics * (n <= 1 ? 0.62 : 0.46)) + "px";
    box.append(plan.text);
  } else if (plan.type === "text") {
    box.classList.add("txt");
    box.style.fontSize = Math.round(ics * 0.62) + "px";
    box.append(plan.text);
  } else box.append(kindIcon(plan.kind, ics));
  return box;
}

/** 라벨 칩 — 태그 이름(원본 labelmark.chip). 라벨이 없거나 이름이 없으면 null */
function chipOf(sc, it, fs, measure) {
  const lab = sc.labelOf(it.label);
  if (!lab) return null;
  const hex = lab.hex;
  const w = Math.ceil(measure(lab.text, fs * 0.85) + 14);
  const [r, g, b] = contrastText(hex);
  const el = h("span", { class: "sc-chip", text: lab.text, style: { background: hex, color: `rgb(${r}, ${g}, ${b})`, fontSize: fs * 0.85 + "px" } });
  return { el, w };
}

function barOf(sc, it) {
  const hex = sc.hexOf(it.label);
  return hex ? h("i", { class: "sc-lbar", style: { background: hex } }) : null;
}

/** 타일 바탕 — 라벨 색을 옅게 물들인다 */
function tint(sc, it) {
  const hex = sc.hexOf(it.label);
  return hex ? { background: `color-mix(in srgb, ${hex} ${TINT * 100}%, var(--inner))` } : {};
}

/** 버튼 보기 타일 */
export function buildButtonTile(sc, ci, ii, it, d) {
  const st = sc.statusCache.get(sc.statusKeyOf(it));
  const dim = st?.state === "bad";
  const fs = sc.fontPx * sc.scale;
  const avail = d.w - 2 * PAD_X - d.icon - ICON_GAP - 2;
  const name = elideTail(it.name, avail, (s) => sc.measure(s, fs, true));
  const chip = chipOf(sc, it, fs, sc.measure);
  const chipW = chip && chip.w + 6 <= avail * 0.5 ? chip.w + 6 : 0;   // 경로 자리의 절반을 넘으면 칩은 숨긴다
  const pathText = elideHead(it.target || "", avail - chipW, (s) => sc.measure(s, fs * 0.9));
  const el = h("div", { class: "sc-tile btn-view" + (dim ? " dim" : "") + (sc.isSel(ci, ii) ? " sel" : ""), "data-ci": ci, "data-ii": ii, "data-id": it.id || "", role: "button", tabindex: "0",
    style: { width: d.w + "px", height: d.h + "px", paddingLeft: PAD_X + "px", paddingRight: PAD_X + "px", gap: ICON_GAP + "px", fontSize: fs + "px", ...tint(sc, it) } },
  iconEl(sc, it, d.icon, dim),
  h("span", { class: "sc-txt" },
    h("span", { class: "sc-name", text: name }),
    h("span", { class: "sc-sub" }, chipW ? chip.el : null, h("span", { class: "sc-path" + (dim ? " off" : ""), text: pathText }))),
  barOf(sc, it));
  return el;
}

/** 작은 보기(아이콘만·아이콘+이름·목록) 타일 */
export function buildSmallTile(sc, ci, ii, it, view, d) {
  const st = sc.statusCache.get(sc.statusKeyOf(it));
  const dim = st?.state === "bad";
  const fs = sc.fontPx * sc.scale;
  const pad = 3;
  const cls = "sc-tile sm " + view + (dim ? " dim" : "") + (sc.isSel(ci, ii) ? " sel" : "");
  const attrs = { class: cls, "data-ci": ci, "data-ii": ii, "data-id": it.id || "", role: "button", tabindex: "0" };
  const size = { width: d.w + "px", height: d.h + "px", fontSize: fs + "px", ...tint(sc, it) };
  if (view === "icons") return h("div", { ...attrs, "data-ics": d.icon, style: size }, iconEl(sc, it, d.icon, dim), barOf(sc, it));
  if (view === "icon_names") {
    const name = elideTail(it.name, d.w - 2 * pad, (s) => sc.measure(s, fs));
    return h("div", { ...attrs, style: size }, iconEl(sc, it, d.icon, dim), h("span", { class: "sc-name" + (dim ? " off" : ""), text: name }), barOf(sc, it));
  }
  // 목록 — 줄 왼쪽 띠 + 작은 아이콘 + 이름 + 태그 칩
  const gap = 4, barW = 5;
  const x = Math.max(pad, barW + gap);
  const availW = d.w - x - d.icon - gap - pad;
  const chip = chipOf(sc, it, fs, sc.measure);
  const chipW = chip && chip.w + 6 <= availW * 0.4 ? chip.w + 6 : 0;   // 좁으면 칩은 숨긴다
  const name = elideTail(it.name, availW - chipW, (s) => sc.measure(s, fs));
  return h("div", { ...attrs, style: { ...size, paddingLeft: x + "px", paddingRight: pad + "px", gap: gap + "px" } },
    iconEl(sc, it, d.icon, dim), h("span", { class: "sc-name" + (dim ? " off" : ""), text: name }), chipW ? chip.el : null, barOf(sc, it));
}

/** 편집 모드의 "+ 버튼 추가" 타일 */
export function buildAddTile(sc, ci, view, d) {
  return h("button", { type: "button", class: "sc-tile sc-add" + (view === "buttons" ? "" : " sm"), "data-add": ci, text: view === "buttons" || view === "list" ? "+  버튼 추가" : "+",
    style: { width: d.w + "px", height: d.h + "px", fontSize: sc.fontPx * sc.scale + "px" } });
}

// ---- 말풍선 ---------------------------------------------------------------------------------------------------
/** 타일 위에 올리면 0.15초 뒤 말풍선(첫 줄 굵게, "상태: " 줄은 경고색) — 원본 dpg.tooltip(delay=0.15) */
export function makeTips(sc) {
  let timer = 0, tip = null, expand = null;
  const hideTip = () => { clearTimeout(timer); timer = 0; if (tip) { tip.remove(); tip = null; } };
  const hideExpand = () => { if (expand) { expand.remove(); expand = null; } };
  function linesOf(el) {
    const ci = +el.dataset.ci, ii = +el.dataset.ii, it = sc.item(ci, ii);
    if (!it) return null;
    const st = sc.statusCache.get(sc.statusKeyOf(it));
    const view = sc.viewOf(ci);
    const tipText = it.label ? sc.labelOf(it.label)?.tip ?? null : null;
    return view === "buttons" ? tooltipLines(it, st, tipText) : smallTooltip(it, st, tipText);
  }
  function show(el, x, y) {
    const lines = linesOf(el);
    if (!lines) return;
    tip = h("div", { class: "sc-tip t-shortcuts" }, lines.map((s, k) => h("div", { class: k === 0 ? "b" : s.startsWith("상태: ") ? "w" : "", text: s })));
    document.body.append(tip);
    const r = tip.getBoundingClientRect();
    tip.style.left = Math.max(6, Math.min(x + 14, innerWidth - r.width - 6)) + "px";
    tip.style.top = Math.max(6, Math.min(y + 18, innerHeight - r.height - 6)) + "px";
  }
  /** 아이콘만 보기 — 올리면 옆으로 펼쳐 이름(원본 1.12.0 HoverExpand). 칸 배치는 안 밀고 위에 겹쳐 그린다. 펼친 동안 말풍선은 숨긴다 */
  function showExpand(el) {
    const it = sc.item(+el.dataset.ci, +el.dataset.ii);
    if (!it) return;
    const r = el.getBoundingClientRect();
    const fs = sc.fontPx * sc.scale;
    const w = Math.ceil(sc.measure(it.name, fs)) + r.width + 14;
    const left = Math.min(r.left, Math.max(6, innerWidth - w - 6));
    expand = h("div", { class: "sc-expand t-shortcuts", style: { left: left + "px", top: r.top + "px", width: w + "px", height: r.height + "px", fontSize: fs + "px" } },
      iconEl(sc, it, +el.dataset.ics || 24, false), h("span", { class: "sc-name", text: it.name }));
    document.body.append(expand);
  }
  return {
    over(el, x, y) {
      hideTip(); hideExpand();
      if (sc.drag.active || !el) return;
      if (el.classList.contains("icons")) { showExpand(el); return; }
      timer = setTimeout(() => show(el, x, y), 150);
    },
    out() { hideTip(); hideExpand(); },
    hide() { hideTip(); hideExpand(); },
  };
}
