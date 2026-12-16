// S펜 필기 칸의 순수 부분(사용자 2026-12-01 "안드로이드 버전은 갤럭시탭s9의 펜 필기도 가능하게 해줘" · "필압지원 다양한 펜"):
// 획 자료 모형·펜별 획 모양 계산·SVG 쓰기/읽기·지우개·되돌리기 기록. 화면(DOM)은 ui/inkpad.js — 여기는 화면·볼트를 모른다(node 로 시험).
//
// 저장 형식: 볼트 첨부 폴더의 `필기-YYYYMMDD-HHmmss.svg` 한 파일. 눈에 보이는 그림은 획마다 채운 <path>(펜 종류마다 모양이 달라도 어느 앱에서나 그림으로 보임)이고,
// 다시 고칠 획 자료(점 x·y·필압·기울기, 펜·색·굵기)는 같은 파일 <metadata id="ergo-ink-data"> 안 JSON 이다. 이어 쓰기는 이 JSON 만 읽는다 — path 는 읽지 않고 다시 만든다.
// 좌표는 폭 1000 짜리 가상 칸(BOARD_W) 기준이라 화면 크기·페이지 폭이 달라도 같은 모양이다.
//
// 획 모양 계산은 직접 짰다(perfect-freehand 같은 의존성 없음 — 펜 다섯 종·SVG 쓰기에 필요한 건 '점마다 반지름 + 양쪽 가장자리 + 둥근 끝' 뿐이라 100줄 남짓).

export const BOARD_W = 1000;
export const DEFAULT_H = 600;
export const MAX_H = 8000;
export const GROW_H = 400; // '칸 늘리기' 한 번에 늘리는 높이
export const MIN_R = 0.35; // 가장 가는 곳 반지름(가상 좌표) — 너무 얇아져 끊겨 보이지 않게
export const SIZES = [2.5, 4.5, 9]; // 가늘게·보통·굵게(가상 좌표 기준 굵기. 폭 360px 화면에서 약 0.9·1.6·3.2px)
export const COLORS = ["#111111", "#1f5fd1", "#d93025", "#1e8e3e"]; // 검정·파랑·빨강·초록(고르기는 화면의 색 단추)
export const HL_COLORS = ["#f2c200", "#5fc800", "#ff4fb0", "#1fb0f0"]; // 형광펜 기본 네 가지(노랑·연두·분홍·하늘) — 밝기가 가운데쯤이라 어둡게 테마 반전 보정 뒤에도 비쳐 보인다
export const HL_OPACITY = 0.35;

/** 펜 종류. width(필압 0~1, 기울기 0~1) → 굵기 배수. 필압이 없는 입력은 0.5 로 저장돼 배수가 1 이 된다 */
export const PENS = {
  ball:     { label: "볼펜",   hint: "필압을 약하게 반영", pressure: (p) => 0.8 + 0.4 * p, tilt: 0, taper: 0, round: 1 },
  fountain: { label: "붓펜",   hint: "필압을 크게 반영 · 끝이 가늘어짐", pressure: (p) => 0.25 + 1.5 * p, tilt: 0.5, taper: 1, round: 1 },
  pencil:   { label: "연필",   hint: "약간 거친 질감 · 기울이면 넓어짐", pressure: (p) => 0.7 + 0.6 * p, tilt: 1.2, taper: 0, round: 1, rough: 0.14, alpha: 0.82 },
  hl:       { label: "형광펜", hint: "반투명 · 글씨 뒤에 깔림 · 필압 없음", pressure: () => 1, tilt: 0, taper: 0, round: 0, mul: 4, back: true },
};
export const PEN_IDS = Object.keys(PENS);
export const ERASERS = { stroke: "획 지우개", part: "부분 지우개" };

const r1 = (v) => Math.round(v * 10) / 10, r2 = (v) => Math.round(v * 100) / 100;
const num = (v, lo, hi) => typeof v === "number" && Number.isFinite(v) && v >= lo && v <= hi;
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

/** 점 하나 [x,y,필압(,tiltX,tiltY)] — 저장 자릿수로 맞춘다(왕복이 같도록 기록할 때부터 이 자릿수). 기울기는 정수 도(°) */
export function makePoint(x, y, pressure, tiltX, tiltY) {
  const p = [r1(x), r1(y), r2(clamp(pressure > 0 ? pressure : 0.5, 0, 1))];
  if (tiltX || tiltY) p.push(Math.round(clamp(tiltX || 0, -90, 90)), Math.round(clamp(tiltY || 0, -90, 90)));
  return p;
}

// ---------- 획 모양 ----------

/** 기울기 0~1 (30° 까지는 0, 90° 에서 1 — 보통 쓰는 각도는 굵기가 안 변하게) */
const tiltAmount = (pt) => (pt.length > 3 ? clamp((Math.hypot(pt[3], pt[4]) - 30) / 60, 0, 1) : 0);

function hash01(i, x, y) { // 같은 점이면 늘 같은 값 — 연필 질감이 다시 그려도 그대로
  let h = (Math.imul(i + 1, 2654435761) ^ Math.imul(Math.round(x * 10) + 7, 40503) ^ Math.imul(Math.round(y * 10) + 13, 69069)) >>> 0;
  h = Math.imul(h ^ (h >>> 15), 2246822507) >>> 0;
  return (h >>> 8) / 16777216;
}

/** 점마다 반지름(필압 평활화·기울기·끝 가늘기 반영). 돌려줌 [{x,y,r}] */
export function strokeSamples(stroke) {
  const pen = PENS[stroke.t] || PENS.ball, pts = stroke.p, out = [];
  const base = stroke.s * (pen.mul || 1);
  let ps = pts.length ? pts[0][2] : 0.5, len = 0;
  const cum = [0];
  for (let i = 1; i < pts.length; i++) cum.push(len += Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]));
  const tl = Math.min(len / 2, base * 9); // 끝 가늘기 길이
  for (let i = 0; i < pts.length; i++) {
    const pt = pts[i];
    ps = i ? ps * 0.55 + pt[2] * 0.45 : pt[2]; // 필압을 이웃과 섞어 굵기가 매끄럽게 변하게
    let w = base * pen.pressure(ps) * (1 + pen.tilt * tiltAmount(pt));
    if (pen.taper && tl > 0) {
      const a = Math.min(1, 0.3 + 0.7 * (cum[i] / tl)), b = Math.min(1, 0.08 + 0.92 * ((len - cum[i]) / tl));
      w *= Math.min(a, b);
    }
    out.push({ x: pt[0], y: pt[1], r: Math.max(MIN_R, w / 2) });
  }
  return out;
}

const f1 = (v) => String(Math.round(v * 10) / 10);
const mid = (a, b) => [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];

/** 점들(닫힌 다각형)을 이웃 중점을 지나는 2차 곡선으로 부드럽게 이은 path d */
function smoothClosed(poly) {
  const n = poly.length;
  if (n < 3) return "";
  const m0 = mid(poly[n - 1], poly[0]);
  let d = `M${f1(m0[0])} ${f1(m0[1])}`;
  for (let i = 0; i < n; i++) { const c = poly[i], m = mid(c, poly[(i + 1) % n]); d += `Q${f1(c[0])} ${f1(c[1])} ${f1(m[0])} ${f1(m[1])}`; }
  return d + "Z";
}

/** 획 하나의 path d. 점이 하나면 점(원), 아니면 양쪽 가장자리 + 둥근 끝 */
export function strokePath(stroke) {
  const pen = PENS[stroke.t] || PENS.ball;
  let s = strokeSamples(stroke);
  if (!s.length) return "";
  // 너무 촘촘한 점은 건너뛴다(path 가 짧아지고 가장자리가 덜 떨림). 마지막 점은 늘 남김
  const thin = [s[0]];
  for (let i = 1; i < s.length; i++) { const l = thin[thin.length - 1]; if (Math.hypot(s[i].x - l.x, s[i].y - l.y) >= 1.1 || i === s.length - 1) thin.push(s[i]); }
  s = thin;
  if (s.length === 1 || (s.length === 2 && Math.hypot(s[1].x - s[0].x, s[1].y - s[0].y) < 0.01)) {
    const { x, y, r } = s[0];
    return `M${f1(x - r)} ${f1(y)}a${f1(r)} ${f1(r)} 0 1 0 ${f1(2 * r)} 0a${f1(r)} ${f1(r)} 0 1 0 ${f1(-2 * r)} 0Z`;
  }
  const n = s.length, dir = [];
  for (let i = 0; i < n; i++) {
    const a = s[Math.max(0, i - 1)], b = s[Math.min(n - 1, i + 1)];
    const dx = b.x - a.x, dy = b.y - a.y, l = Math.hypot(dx, dy) || 1;
    dir.push([dx / l, dy / l]);
  }
  const L = [], R = [];
  for (let i = 0; i < n; i++) {
    const { x, y } = s[i]; let r = s[i].r;
    if (pen.rough) r *= 1 + pen.rough * (hash01(i, x, y) - 0.5) * 2;
    const nx = -dir[i][1], ny = dir[i][0];
    L.push([x + nx * r, y + ny * r]); R.push([x - nx * r, y - ny * r]);
  }
  const cap = (i, sign) => { // 끝 둥글리기: sign 1 = 끝(앞쪽), -1 = 시작(뒤쪽)
    const { x, y, r } = s[i], nx = -dir[i][1], ny = dir[i][0], dx = dir[i][0], dy = dir[i][1], pts = [];
    if (!pen.round || r < 0.6) return pts;
    for (let k = 1; k < 5; k++) { const t = (Math.PI * k) / 5, c = Math.cos(t), sn = Math.sin(t); pts.push(sign > 0 ? [x + r * (c * nx + sn * dx), y + r * (c * ny + sn * dy)] : [x - r * (c * nx + sn * dx), y - r * (c * ny + sn * dy)]); }
    return pts;
  };
  const poly = [...L, ...cap(n - 1, 1), ...R.reverse(), ...cap(0, -1)];
  return smoothClosed(poly);
}

// ---------- SVG 쓰기·읽기 ----------

const XML = { "&": "&amp;", "<": "&lt;", ">": "&gt;" };
const esc = (s) => s.replace(/[&<>]/g, (c) => XML[c]);
const unesc = (s) => s.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&amp;/g, "&");
const META = "ergo-ink-data";

export function emptyDoc(h = DEFAULT_H) { return { w: BOARD_W, h, strokes: [] }; }

/**
 * 어둡게 테마에서 보이는 색: 어두운 색(검정·진한 파랑 …)은 같은 색상으로 밝게 올리고, 밝은 색·형광펜은 그대로 둔다. 밝게 테마는 그대로.
 * 저장하는 SVG 는 이 보정을 안 쓴다(흰 종이 기준 원래 색) — 화면에 보일 때(그리는 판·노트에 끼운 그림)만.
 */
export function displayColor(hex, dark) {
  if (!dark) return hex;
  const c = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
  const mx = Math.max(...c), mn = Math.min(...c), l = (mx + mn) / 2, d = mx - mn;
  if (l >= 0.5) return l >= 0.55 ? hex : toHex(c.map((v) => v + (0.55 - l)));
  const s = d === 0 ? 0 : d / (1 - Math.abs(2 * l - 1));
  let hu = 0;
  if (d) hu = mx === c[0] ? ((c[1] - c[2]) / d + 6) % 6 : mx === c[1] ? (c[2] - c[0]) / d + 2 : (c[0] - c[1]) / d + 4;
  const l2 = 1 - 0.9 * l, q = (1 - Math.abs(2 * l2 - 1)) * s, x = q * (1 - Math.abs((hu % 2) - 1)), m = l2 - q / 2;
  const [r, g, b] = [[q, x, 0], [x, q, 0], [0, q, x], [0, x, q], [x, 0, q], [q, 0, x]][Math.floor(hu) % 6];
  return toHex([r + m, g + m, b + m]);
}
const toHex = (c) => "#" + c.map((v) => Math.round(clamp(v, 0, 1) * 255).toString(16).padStart(2, "0")).join("");

/** 필기 문서 {w,h,strokes} → SVG 글. 형광펜은 맨 뒤(한 묶음, 묶음 투명도)·나머지는 그린 차례. opts.dark = 화면용 어둡게 색 보정(저장에는 안 씀) */
export function inkToSvg(doc, { dark = false } = {}) {
  const hl = [], fg = [];
  for (const st of doc.strokes) {
    const pen = PENS[st.t] || PENS.ball, d = strokePath(st);
    if (!d) continue;
    (pen.back ? hl : fg).push(`<path fill="${pen.back ? st.c : displayColor(st.c, dark)}"${pen.alpha ? ` fill-opacity="${pen.alpha}"` : ""} d="${d}"/>`);
  }
  const json = JSON.stringify({ app: "ErgoNote", v: 1, w: doc.w, h: doc.h, strokes: doc.strokes });
  return `<?xml version="1.0" encoding="UTF-8"?>\n<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${doc.w} ${doc.h}" width="${doc.w}" height="${doc.h}" data-ergo-ink="1">\n<title>필기 칸</title>\n`
    + `<metadata id="${META}">${esc(json)}</metadata>\n`
    + (hl.length ? `<g opacity="${HL_OPACITY}">\n${hl.join("\n")}\n</g>\n` : "")
    + `<g>\n${fg.join("\n")}\n</g>\n</svg>\n`;
}

const COLOR_RE = /^#[0-9a-fA-F]{6}$/;
export const LIMITS = { strokes: 20000, points: 3000000, bytes: 40 * 1024 * 1024 };

/** SVG 글 → 필기 문서. 필기 칸 파일이 아니거나 모양이 틀리면 null(믿지 않는 입력 — 값은 하나하나 검사하고 SVG 마크업은 화면에 넣지 않는다) */
export function svgToInk(text) {
  if (typeof text !== "string" || text.length > LIMITS.bytes) return null;
  const m = new RegExp(`<metadata[^>]*\\bid="${META}"[^>]*>([\\s\\S]*?)</metadata>`).exec(text);
  if (!m) return null;
  let j;
  try { j = JSON.parse(unesc(m[1])); } catch { return null; }
  if (!j || j.v !== 1 || !num(j.w, 100, 100000) || !num(j.h, 50, MAX_H * 2) || !Array.isArray(j.strokes) || j.strokes.length > LIMITS.strokes) return null;
  const strokes = []; let total = 0;
  for (const st of j.strokes) {
    if (!st || typeof st.t !== "string" || !Object.hasOwn(PENS, st.t) || !COLOR_RE.test(st.c) || !num(st.s, 0.5, 80) || !Array.isArray(st.p) || !st.p.length) return null;
    total += st.p.length; if (total > LIMITS.points) return null;
    const p = [];
    for (const pt of st.p) {
      if (!Array.isArray(pt) || (pt.length !== 3 && pt.length !== 5) || !num(pt[0], -1000, j.w + 1000) || !num(pt[1], -1000, j.h + 1000) || !num(pt[2], 0, 1)) return null;
      if (pt.length === 5 && (!num(pt[3], -90, 90) || !num(pt[4], -90, 90))) return null;
      p.push(pt.slice());
    }
    strokes.push({ t: st.t, c: st.c.toLowerCase(), s: st.s, p });
  }
  return { w: j.w, h: j.h, strokes };
}

/** 첫 2KB 안에 필기 표식이 있나(그림 끼움에서 필기 칸을 가려내는 값싼 검사) */
export function sniffInk(bytes) {
  const head = new TextDecoder("utf-8").decode(bytes.subarray ? bytes.subarray(0, 2048) : bytes);
  return head.includes('data-ergo-ink="1"');
}

// ---------- 지우개 ----------

const segDist = (px, py, ax, ay, bx, by) => {
  const dx = bx - ax, dy = by - ay, l2 = dx * dx + dy * dy;
  const t = l2 ? clamp(((px - ax) * dx + (py - ay) * dy) / l2, 0, 1) : 0;
  return Math.hypot(px - (ax + t * dx), py - (ay + t * dy));
};

/** 이 획이 (x,y) 반지름 r 안에 닿나(획 굵기 절반 포함) */
export function hitStroke(st, x, y, r) {
  const slack = r + (st.s * (PENS[st.t].mul || 1)) / 2;
  const p = st.p;
  if (p.length === 1) return Math.hypot(p[0][0] - x, p[0][1] - y) <= slack;
  for (let i = 1; i < p.length; i++) if (segDist(x, y, p[i - 1][0], p[i - 1][1], p[i][0], p[i][1]) <= slack) return true;
  return false;
}

/** 획 지우개: 닿은 획을 통째로 뺀 새 배열(닿은 게 없으면 같은 배열) */
export function eraseWhole(strokes, x, y, r) {
  const keep = strokes.filter((st) => !hitStroke(st, x, y, r));
  return keep.length === strokes.length ? strokes : keep;
}

/** 긴 선분에 중간 점을 넣어(필압·기울기도 이어서) 부분 지우개가 선분 가운데를 자를 수 있게 한다 */
function densify(p, step) {
  const out = [p[0]];
  for (let i = 1; i < p.length; i++) {
    const a = p[i - 1], b = p[i], d = Math.hypot(b[0] - a[0], b[1] - a[1]), k = Math.floor(d / step);
    for (let j = 1; j <= k; j++) {
      const t = j / (k + 1), q = [r1(a[0] + (b[0] - a[0]) * t), r1(a[1] + (b[1] - a[1]) * t), r2(a[2] + (b[2] - a[2]) * t)];
      if (a.length === 5 && b.length === 5) q.push(Math.round(a[3] + (b[3] - a[3]) * t), Math.round(a[4] + (b[4] - a[4]) * t));
      out.push(q);
    }
    out.push(b);
  }
  return out;
}

/** 부분 지우개: 반지름 r 안의 점을 빼 획을 둘로 가른다(양쪽 조각은 같은 펜·색·굵기). 닿은 게 없으면 같은 배열 */
export function erasePart(strokes, x, y, r) {
  let changed = false;
  const out = [];
  for (const st of strokes) {
    if (!hitStroke(st, x, y, r)) { out.push(st); continue; }
    changed = true;
    const pts = densify(st.p, Math.max(1, r / 2));
    let run = [];
    const flush = () => { if (run.length) out.push({ t: st.t, c: st.c, s: st.s, p: run }); run = []; };
    for (const pt of pts) { if (Math.hypot(pt[0] - x, pt[1] - y) <= r) flush(); else run.push(pt); }
    flush();
  }
  return changed ? out : strokes;
}

// ---------- 되돌리기 ----------

/** 획 배열 상태 기록(획은 한 번 만들면 바꾸지 않아 상태끼리 획 객체를 같이 쓴다). 되돌리기·다시 하기 */
export class InkHistory {
  constructor(strokes, max = 200) { this.max = max; this.past = []; this.future = []; this.cur = strokes; }
  push(next) { if (next === this.cur) return; this.past.push(this.cur); if (this.past.length > this.max) this.past.shift(); this.cur = next; this.future = []; }
  undo() { if (!this.past.length) return null; this.future.push(this.cur); this.cur = this.past.pop(); return this.cur; }
  redo() { if (!this.future.length) return null; this.past.push(this.cur); this.cur = this.future.pop(); return this.cur; }
  get canUndo() { return this.past.length > 0; }
  get canRedo() { return this.future.length > 0; }
}

/** 필기 파일 이름: 필기-YYYYMMDD-HHmmss.svg */
export function inkName(date = new Date()) {
  const z = (n, w = 2) => String(n).padStart(w, "0");
  return `필기-${z(date.getFullYear(), 4)}${z(date.getMonth() + 1)}${z(date.getDate())}-${z(date.getHours())}${z(date.getMinutes())}${z(date.getSeconds())}.svg`;
}
