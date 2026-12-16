// 시계 그리기 공통(R0707) — 바탕화면 시계 창(float/clock.js)과 할 일 탭 안 시계(tools/todo/clock.js)가 같이 쓴다.
// 글자·바늘·크기는 모두 Rust(`desk::tick_value`)가 계산해 주고 여기는 그리기만 한다.
const SVG = "http://www.w3.org/2000/svg";
export const svg = (tag, attrs = {}) => { const e = document.createElementNS(SVG, tag); for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, String(v)); return e; };
export const FONTS = { title: "var(--font)", normal: "var(--font)", mono: "var(--font-mono)" };

/** 디지털 시각 글자 모양 — 글꼴·굵기(원본 `Clock.time_font`) */
export function styleTime(el, v, style, kk) {
  el.style.fontSize = v.time_px * kk + "px";
  el.style.fontFamily = FONTS[style.font] || FONTS.title;
  el.style.fontWeight = style.bold ? "700" : style.font === "title" ? "300" : "400";
}

/** 아날로그 — 원본 `Clock.draw`: 테두리 원·눈금·시침·분침·(초 켜면)초침·가운데 점. 좌표는 Rust 가 100% 글자 배율 기준 px 로 준다 */
export function drawFace(face, v, kk, style) {
  const s = v.diam, c = s / 2, r = v.r;
  face.setAttribute("width", String(s * kk)); face.setAttribute("height", String(s * kk));
  face.setAttribute("viewBox", `0 0 ${s} ${s}`);
  face.replaceChildren();
  face.append(svg("circle", { cx: c, cy: c, r, class: "ck-ring" }));
  for (const [i, n, major] of v.ticks) {
    const a = (i / n) * 2 * Math.PI, kin = major ? 0.8 : n === 60 ? 0.9 : 0.88;
    face.append(svg("line", { x1: c + Math.sin(a) * r * kin, y1: c - Math.cos(a) * r * kin, x2: c + Math.sin(a) * r * 0.96, y2: c - Math.cos(a) * r * 0.96, class: major ? "ck-tick hi" : "ck-tick", "stroke-width": major ? 2 : 1 }));
  }
  const hand = (name, cls) => face.append(svg("line", { x1: c, y1: c, x2: v.hands[name][0], y2: v.hands[name][1], class: cls, "stroke-width": v.hand_w[name] }));
  hand("hour", "ck-hand"); hand("minute", "ck-hand");
  if (style.seconds) hand("second", "ck-sec");
  face.append(svg("circle", { cx: c, cy: c, r: v.hand_w.hub, class: "ck-hub" }));
}
