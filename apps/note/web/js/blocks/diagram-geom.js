// 도식 공용 도구(순수): 글 역할·폭 어림·줄 나누기·4 격자·둥근 직각 길·그림 항목 만들기.
// 디자인 규칙 출처: diagram-design 2.6.98(MIT, Cathryn Lavery) references/style-guide.md·primitives-core.md — 코드는 옮기지 않고 규칙(크기·굵기·폭 어림·r=8 꺾임·6px 틈·4px 격자)만 옮겼다.

/** 글 역할(크기는 SVG 사용자 단위). CSS 클래스 dg-t-<역할> 과 짝 — 값은 theme.css --dg-fs-* 와 같아야 한다 */
export const ROLES = {
  name: { fs: 12, mono: false, track: 0 },     // 상자 이름(Geist 600)
  name14: { fs: 14, mono: false, track: 0 },   // 큰 이름(타임라인 큰 이정표·ER 머리)
  name16: { fs: 16, mono: false, track: 0 },   // 레이어 이름
  small: { fs: 12, mono: false, track: 0 },    // 점·범례 이름(500)
  sub: { fs: 9, mono: true, track: 0 },        // 보조 글(포트·종류)
  field: { fs: 10, mono: true, track: 0 },     // ER 칸
  card: { fs: 10, mono: true, track: 0 },      // ER 개수(1·N)
  eyebrow: { fs: 8, mono: true, track: 0.18 }, // 눈썹 글(대문자·자간)
  lab: { fs: 8, mono: true, track: 0.12 },     // 화살표 이름표(대문자·자간)
  ko: { fs: 12, mono: false, track: 0 },       // 한글이 든 작은 글 → 12 산세리프 500(원본 한글 규칙)
  title: { fs: 20, mono: false, track: 0 },    // 제목(세리프)
};

const WIDE = /[ᄀ-ᅟ⺀-〾ぁ-㏿㐀-䶿一-鿿ꥠ-꥿가-힣豈-﫿︰-﹏＀-｠￠-￦\u{1f300}-\u{1faff}\u{20000}-\u{2fffd}]/u;
const MARK = /[\p{Mn}\p{Me}]/u;
export const hasWide = (s) => WIDE.test(String(s));

/** 한글·한자가 든 12 미만 글은 12 산세리프로 바꾼다(원본: 한글은 12 아래로 내리지 않는다) */
export function roleFor(text, role) {
  const r = ROLES[role] || ROLES.name;
  return r.fs < 12 && hasWide(text) ? "ko" : role;
}

/** 글 폭 어림(원본 폭 규칙): 넓은 글자 1em, 나머지 0.60em(산세리프)·0.62em(고정폭), 결합 표시 0, 자간 더함 */
export function textW(text, role = "name") {
  const r = ROLES[role] || ROLES.name;
  let w = 0;
  for (const ch of String(text)) {
    if (MARK.test(ch)) continue;
    w += (WIDE.test(ch) ? 1 : r.mono ? 0.62 : 0.6) * r.fs + r.track * r.fs;
  }
  return w;
}
export const lineH = (role) => Math.round((ROLES[role] || ROLES.name).fs * 1.34);

/** maxW 안으로 줄 나누기(빈칸 기준, 긴 낱말은 글자 단위), 최대 maxLines 줄 — 넘치면 끝에 … */
export function wrap(text, role, maxW, maxLines = 3) {
  const out = [];
  for (const para of String(text).split("\n")) {
    let cur = "";
    for (const word of para.split(/(\s+)/)) {
      if (!word) continue;
      if (textW((cur + word).trim(), role) <= maxW) { cur += word; continue; }
      if (/^\s+$/.test(word)) { out.push(cur.trim()); cur = ""; continue; }
      if (cur.trim()) { out.push(cur.trim()); cur = ""; }
      if (textW(word, role) <= maxW) { cur = word; continue; }
      let cw = textW(cur, role); // 폭을 누적(전엔 cur+ch 를 매번 처음부터 세어 결합문자 긴 라벨이 제곱 시간)
      for (const ch of word) { const w = textW(ch, role); if (cw + w > maxW && cur) { out.push(cur); cur = ""; cw = 0; } cur += ch; cw += w; } // 긴 낱말은 글자 단위
    }
    out.push(cur.trim());
  }
  const lines = out.filter((l, i, a) => l || a.length === 1);
  if (lines.length > maxLines) { lines.length = maxLines; lines[maxLines - 1] = lines[maxLines - 1].replace(/.?$/u, "…"); }
  return lines.length ? lines : [""];
}

export const r4 = (v) => Math.ceil(v / 4 - 1e-9) * 4;   // 4 의 배수로 올림
export const g4 = (v) => Math.round(v / 4) * 4;         // 4 의 배수로 반올림
export const rd = (v) => Math.round(v * 10) / 10;

/** 끝 표시 ' !'(강조)·' ?'(선택·점선)를 떼어 낸다 */
export function markOf(text) {
  let t = String(text ?? "").trim(), focal = false, optional = false;
  for (let i = 0; i < 2; i++) {
    const m = /\s+([!?])$/.exec(t);
    if (!m) break;
    if (m[1] === "!") focal = true; else optional = true;
    t = t.slice(0, m.index).trim();
  }
  return { text: t, focal, optional };
}
/** '이름 | 보조' → {name, sub} */
export function splitSub(text) {
  const s = String(text);
  const i = s.indexOf(" | ");
  return i < 0 ? { name: s.trim(), sub: "" } : { name: s.slice(0, i).trim(), sub: s.slice(i + 3).trim() };
}

// ---------- 그림 항목(그리기는 diagram.js 가 DOM 으로) ----------
export const I = {
  rect: (x, y, w, h, rx, c) => ({ k: "rect", x, y, w, h, rx, c }),
  line: (x1, y1, x2, y2, c, end) => ({ k: "line", x1, y1, x2, y2, c, end }),
  path: (d, c, end, start) => ({ k: "path", d, c, end, start }),
  circle: (cx, cy, r, c) => ({ k: "circle", cx, cy, r, c }),
  poly: (pts, c) => ({ k: "poly", pts, c }),
  text: (x, y, lines, role, c = "", anchor = "middle") => ({ k: "text", x, y, lines: Array.isArray(lines) ? lines : [String(lines)], role, c, anchor }),
};

/** 화살표 이름표 크기(가림 바탕 포함) */
export function labelSize(text, role = "lab") {
  const rl = roleFor(text, role);
  return { role: rl, w: r4(textW(text, rl) + 8), h: rl === "ko" ? 16 : 12 };
}
/** 가려 주는 바탕 + 글(화살표 이름표). 바탕이 선에 닿지 않게 놓는 건 부르는 쪽 몫(6px 틈) */
export function maskedLabel(cx, cy, text, role = "lab", c = "") {
  const s = labelSize(text, role);
  const box = { x: cx - s.w / 2, y: cy - s.h / 2, w: s.w, h: s.h };
  return { items: [I.rect(box.x, box.y, s.w, s.h, 2, "dg-mask"), I.text(cx, cy, [text], s.role, c)], box };
}

/** 같은 점·한 줄 위 가운데 점 빼기 */
export function cleanPts(pts) {
  const out = [];
  for (const p of pts) {
    const q = out[out.length - 1];
    if (q && Math.abs(q[0] - p[0]) < 0.01 && Math.abs(q[1] - p[1]) < 0.01) continue;
    out.push(p);
  }
  for (let i = out.length - 2; i > 0; i--) {
    const a = out[i - 1], b = out[i], c = out[i + 1];
    const between = (k) => (b[k] - a[k]) * (b[k] - c[k]) <= 0; // 되돌아오는 꼭짓점은 남긴다
    if ((Math.abs(a[0] - b[0]) < 0.01 && Math.abs(b[0] - c[0]) < 0.01 && between(1)) || (Math.abs(a[1] - b[1]) < 0.01 && Math.abs(b[1] - c[1]) < 0.01 && between(0))) out.splice(i, 1);
  }
  return out;
}

/** 직각 꺾은선 → 꺾는 곳을 반지름 r(기본 8) 로 둥글린 path d */
export function roundPath(pts, r = 8) {
  const p = cleanPts(pts);
  if (!p.length) return "";
  let d = `M${rd(p[0][0])},${rd(p[0][1])}`;
  for (let i = 1; i < p.length - 1; i++) {
    const a = p[i - 1], b = p[i], c = p[i + 1];
    const l1 = Math.hypot(b[0] - a[0], b[1] - a[1]), l2 = Math.hypot(c[0] - b[0], c[1] - b[1]);
    const rr = Math.min(r, l1 / 2, l2 / 2);
    const s = [b[0] - ((b[0] - a[0]) / l1) * rr, b[1] - ((b[1] - a[1]) / l1) * rr];
    const e = [b[0] + ((c[0] - b[0]) / l2) * rr, b[1] + ((c[1] - b[1]) / l2) * rr];
    d += ` L${rd(s[0])},${rd(s[1])} Q${rd(b[0])},${rd(b[1])} ${rd(e[0])},${rd(e[1])}`;
  }
  const z = p[p.length - 1];
  return d + ` L${rd(z[0])},${rd(z[1])}`;
}

/** 두 네모가 겹치나(틈 gap 포함) */
export const overlap = (a, b, gap = 0) => a.x < b.x + b.w + gap && b.x < a.x + a.w + gap && a.y < b.y + b.h + gap && b.y < a.y + a.h + gap;

/** 이름(+보조) 높이 */
export function nameBlockH(nameLines, sub, nameRole = "name") {
  return nameLines.length * lineH(nameRole) + (sub ? (roleFor(sub, "sub") === "ko" ? 16 : 13) : 0);
}
/** 이름(+보조)을 (cx, cy) 가운데에 놓는 글 항목들 */
export function nameItems(cx, cy, nameLines, sub, nameRole = "name", c = "") {
  const lh = lineH(nameRole);
  const total = nameBlockH(nameLines, sub, nameRole);
  const top = cy - total / 2;
  const items = [I.text(cx, top + (nameLines.length * lh) / 2, nameLines, nameRole, c)];
  if (sub) {
    const sr = roleFor(sub, "sub");
    items.push(I.text(cx, top + nameLines.length * lh + (sr === "ko" ? 8 : 6.5), [sub], sr, "is-muted"));
  }
  return items;
}
