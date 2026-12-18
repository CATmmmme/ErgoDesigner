// S펜 필기 칸 그림 읽기(사용자 2026-12-01 "안드로이드 버전은 갤럭시탭s9의 펜 필기도 가능하게 해줘"): 필기 칸 쓰기·지우개·되돌리기는 안드로이드와 함께 R0752 로 걷었고,
// 이미 노트에 끼워진 `필기-….svg` 를 화면용 SVG 로 다시 그려 보여 주는 읽기 부분(획 모양 계산·SVG 쓰기/읽기·어둡게 색 보정)만 남겼다. 화면·볼트를 모른다(node 로 시험).
//
// 저장 형식: 볼트 첨부 폴더의 `필기-YYYYMMDD-HHmmss.svg` 한 파일. 눈에 보이는 그림은 획마다 채운 <path>(펜 종류마다 모양이 달라도 어느 앱에서나 그림으로 보임)이고,
// 다시 고칠 획 자료(점 x·y·필압·기울기, 펜·색·굵기)는 같은 파일 <metadata id="ergo-ink-data"> 안 JSON 이다. 이어 쓰기는 이 JSON 만 읽는다 — path 는 읽지 않고 다시 만든다.
// 좌표는 폭 1000 짜리 가상 칸 기준이라 화면 크기·페이지 폭이 달라도 같은 모양이다.
//
// 획 모양 계산은 직접 짰다(perfect-freehand 같은 의존성 없음 — 펜 다섯 종·SVG 쓰기에 필요한 건 '점마다 반지름 + 양쪽 가장자리 + 둥근 끝' 뿐이라 100줄 남짓).

const MAX_H = 8000;
export const MIN_R = 0.35; // 가장 가는 곳 반지름(가상 좌표) — 너무 얇아져 끊겨 보이지 않게
const HL_OPACITY = 0.35;

/** 펜 종류. width(필압 0~1, 기울기 0~1) → 굵기 배수. 필압이 없는 입력은 0.5 로 저장돼 배수가 1 이 된다 */
export const PENS = {
  ball:     { pressure: (p) => 0.8 + 0.4 * p, tilt: 0, taper: 0, round: 1 },
  fountain: { pressure: (p) => 0.25 + 1.5 * p, tilt: 0.5, taper: 1, round: 1 },
  pencil:   { pressure: (p) => 0.7 + 0.6 * p, tilt: 1.2, taper: 0, round: 1, rough: 0.14, alpha: 0.82 },
  hl:       { pressure: () => 1, tilt: 0, taper: 0, round: 0, mul: 4, back: true },
};

const num = (v, lo, hi) => typeof v === "number" && Number.isFinite(v) && v >= lo && v <= hi;
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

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
const LIMITS = { strokes: 20000, points: 3000000, bytes: 40 * 1024 * 1024 };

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
