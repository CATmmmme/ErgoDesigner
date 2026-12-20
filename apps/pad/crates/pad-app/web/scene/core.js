// 원본: OdysseySelector 2973f202 webapp/scene/core.js — 고친 곳: import 경로, formatValue 의 읽기 전용 키(감사 2612 지적 21)
// 장면 자료 계산 규칙(순수 함수, 브라우저·node 어디서나). 엔진은 계산을 모른다 — 여기 있는 것은 오직
// "기준점 + 키 값 × 방향" 으로 점의 위치를 구하는 규칙, 장면 키 → 기호 값 사상(파생 값, note-0300), 문구 채우기뿐이다(식·카탈로그 값 없음).
// 점 하나 = { id, from?: 점 id, at?: [x,y,z], by?: [{ key, dir:[x,y,z] }] }
//   위치 = (from 의 위치 또는 원점) + at + Σ dir × 키 값.   dir 은 키 단위 1 당 움직이는 거리(장면 단위, mm).

// 숫자 표시·증감·입력 확정은 ui/number-format.js 한 곳(md-number 와 같은 계약). 여기서는 장면 쪽 이름으로 다시 내보낸다.
import { MAX_DECIMALS, MIN_STEP, decimalsOfNumber, formatNumber, formatShown, stepBy, parseEntry } from "./number-format.js";
export { MAX_DECIMALS, MIN_STEP, decimalsOfNumber, stepBy, parseEntry };

/** 평면 끌기 두 축의 독립 하한: |A×B| / (|A||B|) (= 두 축 사이 각의 sin). 이보다 작으면 거의 평행이라 좌표를 풀 수 없다(학술 N4). [사용자 2026-10-14] */
export const PLANE_MIN_SIN = 0.01;

/** 키 값 모음: 장면의 keys[*].value 를 기본으로, overrides 가 덮는다. */
export function valuesOf(scene, overrides = {}) {
  const v = {};
  for (const [k, spec] of Object.entries(scene.keys || {})) { v[k] = Number.isFinite(overrides[k]) ? overrides[k] : spec.value; }
  return v;
}

/** 모든 점의 위치. 순환 참조·없는 점은 오류를 던진다(검사기가 먼저 거른다). */
export function resolvePoints(scene, values) {
  const defs = new Map((scene.points || []).map((p) => [p.id, p]));
  const out = new Map();
  const busy = new Set();
  const get = (id) => {
    if (out.has(id)) { return out.get(id); }
    const p = defs.get(id);
    if (!p) { throw new Error(`없는 기준점: ${id}`); }
    if (busy.has(id)) { throw new Error(`기준점이 서로를 가리킨다: ${id}`); }
    busy.add(id);
    const base = p.from ? get(p.from) : [0, 0, 0];
    const r = [base[0] + (p.at ? p.at[0] : 0), base[1] + (p.at ? p.at[1] : 0), base[2] + (p.at ? p.at[2] : 0)];
    for (const b of p.by || []) {
      const val = values[b.key];
      if (!Number.isFinite(val)) { throw new Error(`기준점 ${id} 의 키 ${b.key} 값이 없다`); }
      r[0] += b.dir[0] * val; r[1] += b.dir[1] * val; r[2] += b.dir[2] * val;
    }
    busy.delete(id);
    out.set(id, r);
    return r;
  };
  for (const id of defs.keys()) { get(id); }
  return out;
}

/** 참조(점 id 또는 [x,y,z]) → 좌표. */
export function refPos(pts, r) {
  if (typeof r === "string") {
    const p = pts.get(r);
    if (!p) { throw new Error(`없는 기준점: ${r}`); }
    return p;
  }
  return r;
}

/** 상자의 중심·크기: lo·hi(두 맞모서리 참조)가 있으면 그 둘에서(키를 따라 크기가 바뀐다), 없으면 center·size. */
export function boxOf(pts, sh) {
  if (sh.lo === undefined) { return { c: refPos(pts, sh.center), size: sh.size }; }
  const a = refPos(pts, sh.lo), b = refPos(pts, sh.hi);
  return { c: a.map((x, i) => (x + b[i]) / 2), size: a.map((x, i) => Math.max(Math.abs(b[i] - x), 1e-6)) };
}

/** 원기둥 반지름: radius + Σ k×키 값(radius_by — 형번·입력을 따라 굵기가 바뀐다). */
export function radiusOf(sh, values) {
  let r = sh.radius;
  for (const t of sh.radius_by || []) { r += t.k * values[t.key]; }
  return Math.max(r, 1e-6);
}

/** 키 값을 칸 수(소수 자리)에 맞춰 글자로. decimals 가 없으면 step 에서 센다. decimals 는 0..MAX_DECIMALS 정수만 받는다(검사기가 거르고, 여기서는 안전하게 맞춘다). */
export function decimalsOf(spec) {
  if (Number.isFinite(spec.decimals)) { return Math.min(MAX_DECIMALS, Math.max(0, Math.round(spec.decimals))); }
  return decimalsOfNumber(spec.step ?? 1);
}

/** 값을 그대로(필요 자릿수까지) 글자로: 칸 기본 자릿수와 값 자신의 자릿수 중 큰 쪽(학술 N1). 읽기 전용 키(readonly)는 칸 자릿수에서 끊는다(formatShown). */
export function formatValue(spec, v) {
  return spec.readonly === true ? formatShown(decimalsOf(spec), v) : formatNumber(decimalsOf(spec), v);
}

/** 문구 채우기: {value} → 이 키의 값, {unit} → 이 키의 단위. */
export function fillText(tpl, spec, v) {
  return String(tpl).replace(/\{value\}/g, spec ? formatValue(spec, v) : "").replace(/\{unit\}/g, spec ? spec.unit || "" : "");
}

// ---------------------------------------------------------------- 파생 값: 장면 키(질량 중심 좌표) → 카탈로그 기호 값 (note-0300 D4·D5)
// scene.derived = [{ id, of: 키, label, unit, step, min, max, abs?, scale?, offset?, valid_min?, side?: {pos, neg, pos_code, neg_code}, calc_key?, side_key? }]
//   값 = (abs ? |키| : 키) × scale + offset.  valid_min 보다 작으면 '미확정'(null) — 숫자를 만들어 내지 않는다.
//   side = 키의 부호로 정하는 방향 글자(abs 일 때): 양수 → pos, 음수 → neg, 0 → 없음.
// 이 함수들이 '웹 도식 좌표 → 기호' 변환의 유일한 자리다. 1-5 의 계산 연결도 symbolInputs 를 부른다.

/** 파생 값 하나. x = of 키의 값. 돌려주는 것: { id, value|null, side, side_code, unit }. */
export function deriveOne(d, x) {
  const raw = d.abs ? Math.abs(x) : x;
  const exact = raw * (d.scale ?? 1) + (d.offset ?? 0);
  const val = Number(exact.toFixed(9)) + 0;                      // + 0: -0 을 0 으로
  // 미확정 판정은 반올림 전 값으로(학술 N3: C−1e−10 이 0 으로 반올림돼 확정되면 안 된다). 부동소수 잡음(상대 1e-12)만 봐 준다.
  const eps = 1e-12 * Math.max(1, Math.abs(d.valid_min ?? 0), Math.abs(d.offset ?? 0));
  const known = Number.isFinite(val) && !(Number.isFinite(d.valid_min) && exact < d.valid_min - eps);
  let side = "", code = null;
  if (d.side && d.abs && x !== 0) {
    side = x > 0 ? d.side.pos : d.side.neg;
    code = x > 0 ? d.side.pos_code ?? null : d.side.neg_code ?? null;
  }
  return { id: d.id, value: known ? val : null, side, side_code: code, unit: d.unit || "" };
}

/** 모든 파생 값: { id → deriveOne 결과 }. */
export function deriveAll(scene, values) {
  const out = {};
  for (const d of scene.derived || []) { out[d.id] = deriveOne(d, values[d.of]); }
  return out;
}

/** 계산 쪽으로 넘길 기호 입력: { <calc_key>: 값|null, <side_key>: 코드|null }. calc_key 가 없는 파생 값은 id 를 쓴다. */
export function symbolInputs(scene, values) {
  const out = {};
  for (const d of scene.derived || []) {
    const r = deriveOne(d, values[d.of]);
    out[d.calc_key || d.id] = r.value;
    if (d.side_key) { out[d.side_key] = r.value === null ? null : r.side_code; }
  }
  return out;
}

/**
 * 기호 값 → 장면 키 값(조건 칸에서 값을 넣을 때). d = 파생 정의, symbolValue = 칸의 값.
 * abs 파생이면 부호는 sideSign(-1·1)이 정하고, 없으면 지금 키 값 currentX 의 부호를 따른다(0 이면 +).
 */
export function toKeyValue(d, symbolValue, currentX, sideSign) {
  const raw = (symbolValue - (d.offset ?? 0)) / (d.scale ?? 1);
  if (!d.abs) { return raw; }
  const sign = sideSign === -1 || sideSign === 1 ? sideSign : currentX < 0 ? -1 : 1;
  return sign * raw;
}

/** 치수·라벨 하나의 글자. item.derived 가 있으면 파생 값(미확정이면 text_unknown), 없으면 item.key 의 값. */
export function labelText(scene, item, values) {
  const d = item.derived ? (scene.derived || []).find((x) => x.id === item.derived) : null;
  if (d) {
    const r = deriveOne(d, values[d.of]);
    if (r.value === null) { return item.text_unknown || `${d.label || d.id} 미확정`; }
    return fillText(item.text, d, r.value).replace(/\{side\}/g, r.side).replace(/\s{2,}/g, " ").trim();
  }
  const spec = item.key ? scene.keys[item.key] : null;
  return fillText(item.text, spec, spec ? values[item.key] : NaN).replace(/\s{2,}/g, " ").trim();
}

/**
 * 몸체(질량·하중 물체)의 위치를 정하는 키와 1 단위당 이동 방향: 몸체 기준점과 그 부모 사슬의 by 를 모은다.
 * 같은 키가 사슬에 여러 번 나오면 방향을 더한다(실제 위치 변화 방향 = P(L+1) - P(L)). 합이 0 이면(서로 상쇄) 움직이지 않는 키라 뺀다.
 * body.keys 가 있으면 그 키만 남긴다(높이 손잡이처럼 한 키만 고치는 몸체).
 */
export function bodyAxes(scene, body) {
  const defs = new Map((scene.points || []).map((p) => [p.id, p]));
  const sum = new Map();
  for (let id = body.at, guard = 0; id && defs.get(id) && guard < 1000; id = defs.get(id).from, guard++) {
    for (const b of defs.get(id).by || []) {
      if (!sum.has(b.key)) { sum.set(b.key, [0, 0, 0]); }
      const s = sum.get(b.key);
      s[0] += b.dir[0]; s[1] += b.dir[1]; s[2] += b.dir[2];
    }
  }
  let axes = [...sum.entries()].map(([key, dir]) => ({ key, dir })).filter((a) => Math.hypot(a.dir[0], a.dir[1], a.dir[2]) > 1e-12);
  if (Array.isArray(body.keys)) { axes = axes.filter((a) => body.keys.includes(a.key)); }
  return axes;
}

const dot3 = (p, q) => p[0] * q[0] + p[1] * q[1] + p[2] * q[2];
const cross3 = (p, q) => [p[1] * q[2] - p[2] * q[1], p[2] * q[0] - p[0] * q[2], p[0] * q[1] - p[1] * q[0]];

/** 두 방향 사이 각의 sin = |A×B| / (|A||B|). 어느 한쪽이 0 벡터이면 0. */
export function planeSin(A, B) {
  const n = Math.hypot(...A) * Math.hypot(...B);
  return n > 0 ? Math.hypot(...cross3(A, B)) / n : 0;
}

/** 평면 위의 변위 w 를 두 축 방향 A·B 의 좌표 (a, b)로: w = a·A + b·B (직각이 아니어도 풀린다). 두 축이 거의 평행(PLANE_MIN_SIN 미만)이거나 결과가 유한하지 않으면 null(학술 N4: NaN 을 키 값에 퍼뜨리지 않는다). */
export function planeCoords(w, A, B) {
  if (!(planeSin(A, B) >= PLANE_MIN_SIN)) { return null; }
  const aa = dot3(A, A), bb = dot3(B, B), ab = dot3(A, B), wa = dot3(w, A), wb = dot3(w, B);
  const det = aa * bb - ab * ab;
  const a = (wa * bb - wb * ab) / det, b = (wb * aa - wa * ab) / det;
  return Number.isFinite(a) && Number.isFinite(b) ? { a, b } : null;
}

/** 값 범위 안으로, 단계(step) 단위로 맞춤. 결과는 늘 min ≤ 값 ≤ max (min=max, 단계보다 촘촘한 끝값 포함). */
export function snap(spec, v) {
  const lo = Number.isFinite(spec.min) ? spec.min : -Infinity;
  const hi = Number.isFinite(spec.max) ? spec.max : Infinity;
  const base = Number.isFinite(spec.min) ? spec.min : 0;
  let r = v;
  if (spec.step > 0) { r = Math.round((v - base) / spec.step) * spec.step + base; }
  r = Math.min(hi, Math.max(lo, r));
  let d = decimalsOf(spec);
  if (Number.isFinite(lo)) { d = Math.max(d, decimalsOfNumber(lo)); }
  if (Number.isFinite(hi)) { d = Math.max(d, decimalsOfNumber(hi)); }
  r = Number(r.toFixed(Math.min(MAX_DECIMALS, d + 2)));
  return Math.min(hi, Math.max(lo, r));
}

// ---------------------------------------------------------------- 부착 자세(바닥/벽) — 장면 자료 변환의 유일한 자리(note-0310 "바닥 부착이랑 벽에 부착이랑 자세를 나누면")
// 질량 중심은 자세와 상관없이 본체 좌표 그대로다: u = 행정 방향(끝단 바깥 +), s = 폭 방향(본체 중심선부터), h = 테이블 면 법선 거리.
// 자세마다 이 좌표에서 카탈로그 거리를 새로 구한다 — 바닥에서 쓰던 숫자를 다른 축의 거리로 재해석하지 않는다.
//
//   칸   | 바닥(기존 장면 자료 그대로)          | 벽(행정 수평·테이블 면이 옆)
//   Lp1  | Lp1 = |u| (정적 Pitch, 안쪽/바깥)    | Ly 정적 = u (정적 Yaw 상행 Ly, 행정 방향 끝단 거리). u < 0(끝단 안쪽)은 벽 규약이 없어 미확정(null)
//   Lp2  | Lp2 = h (테이블 윗면 높이)            | Lp2 = h (테이블 면 법선 거리, 동적 Pitch)
//   Ly   | Ly = |s| − C (동적 Yaw, 음수 허용)        | Ly = s − C (폭 방향, 동적 Yaw — 바닥과 같은 정의: |s| − C, 안쪽은 음수·가운데 −C, note-0311 이 note-0307 을 대신함)
//   Lr   | Lr = |s| − C (정적 Roll, C 경로)        | Lr = h (테이블 면 법선 거리, Rolling 하행)
// 도식: 벽이면 본체(점·도형·치수 눈금·라벨)를 행정축(x) 둘레로 +90° 돌려 테이블 면(+z)이 옆(−y, 보는 쪽)을 보게 한다.
//   중력 W 화살표의 점(WALL_POSTURE.keep_world)은 질량 중심에서의 오프셋을 돌리지 않아 세계 아래(−z) 그대로다.

export const POSTURE_FLOOR = "floor";
export const POSTURE_WALL = "wall";

/** 벽 자세 변환 명세. derived = 칸 id → 바닥 파생 정의 중 무엇에서 키(of)·범위를 가져와 무엇으로 바꾸는가. */
export const WALL_POSTURE = {
  keep_world: ["w_tail", "w_tip"],                               // 중력 화살표 꼬리·머리(질량 중심 기준 세계 위쪽 오프셋)
  derived: {
    Lp1: { from: "Lp1", label: "Ly 정적", calc_key: "Ly_static_mm", web_key: "Ly_static", signed: true },   // of = u, 부호 그대로·0 미만 미확정
    Lp2: { from: "Lp2" },                                                                                 // of = h
    Ly: { from: "Ly" },                                                                                   // of = s, abs, offset −C (음수 허용, note-0311)
    Lr: { from: "Lp2", label: "Lr", calc_key: "Lr_mm" },                                                  // of = h (테이블 면 법선)
  },
  dims: {
    dim_Lp1: { text: "Ly 정적 {value} {unit}", text_unknown: "Ly 정적 미확정 (끝단 안쪽)", sub: "끝단→중심, 행정 방향" },
    dim_Lp2: { text: "Lr = Lp2 {value} {unit}", text_unknown: "Lr = Lp2 미확정", sub: "테이블 면 법선" },
    dim_Lr: { text: "Ly {value} {unit}", derived: "Ly", text_unknown: "Ly 미확정", sub: "C 선→중심, 폭 방향" },
  },
  keys: { h: { label: "면 법선 거리 h" } },
  bodies: { h_grip: { label: "면 거리 고치기" } },
};

/** 행정축(x) 둘레 +90°: (x, y, z) → (x, −z, y). 테이블 면 법선 +z 가 −y 로 간다. */
export const rotWall = (v) => [v[0], -v[2] + 0, v[1] + 0];

const isVec = (v) => Array.isArray(v) && v.length === 3;
const rotRef = (r) => (isVec(r) ? rotWall(r) : r);

/** 자세에 맞춘 장면 자료(새 객체, 원본은 그대로). 바닥·없는 자세 = 원본 그대로 돌려준다. */
export function postureScene(scene, posture, spec = WALL_POSTURE) {
  if (posture !== POSTURE_WALL) { return scene; }
  const sc = JSON.parse(JSON.stringify(scene));
  const keep = new Set(spec.keep_world || []);
  sc.posture = POSTURE_WALL;
  for (const p of sc.points || []) {
    if (p.at && !(keep.has(p.id) && p.from)) { p.at = rotWall(p.at); }
    for (const b of p.by || []) { b.dir = rotWall(b.dir); }
  }
  for (const sh of sc.shapes || []) {
    for (const k of ["center", "lo", "hi"]) { if (sh[k] !== undefined) { sh[k] = rotRef(sh[k]); } }
    if (isVec(sh.size)) { sh.size = [sh.size[0], sh.size[2], sh.size[1]]; }
    for (const k of ["p0", "p1", "from", "to"]) { if (sh[k] !== undefined) { sh[k] = rotRef(sh[k]); } }
  }
  for (const d of sc.dims || []) {
    d.a = rotRef(d.a); d.b = rotRef(d.b);
    if (isVec(d.tick)) { d.tick = rotWall(d.tick); }
    Object.assign(d, (spec.dims || {})[d.id] || {});
  }
  for (const l of sc.labels || []) { if (l.anchor !== undefined) { l.anchor = rotRef(l.anchor); } }
  for (const b of sc.bodies || []) { Object.assign(b, (spec.bodies || {})[b.id] || {}); }
  for (const [k, o] of Object.entries(spec.keys || {})) { if (sc.keys && sc.keys[k]) { Object.assign(sc.keys[k], o); } }
  if (sc.camera && isVec(sc.camera.target)) { sc.camera.target = rotWall(sc.camera.target); }
  const floor = new Map((scene.derived || []).map((d) => [d.id, d]));
  sc.derived = (scene.derived || []).map((d) => {
    const m = (spec.derived || {})[d.id];
    if (!m) { return { ...d }; }
    const base = floor.get(m.from) || d;
    const out = { ...base, id: d.id, label: m.label || base.label, calc_key: m.calc_key || base.calc_key };
    if (m.web_key) { out.web_key = m.web_key; }
    if (m.signed) { delete out.abs; delete out.side; delete out.side_key; out.valid_min = 0; }       // 부호 있는 거리: 0 미만 = 미확정
    return out;
  });
  return sc;
}

/** 칸 id → 계산 다리(bridge)로 보낼 웹 키. 파생 정의의 web_key, 없으면 id. */
export function webKeyOf(d) { return d.web_key || d.id; }
