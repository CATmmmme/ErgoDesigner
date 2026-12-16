// 극좌표 추적·객체 스냅 추적·직교. 판단 순서는 resolvePointer 한 곳.
// 동작 설명 근거: AutoCAD 공개 도움말 '극좌표 추적/객체 스냅 추적'(help.autodesk.com GUID-C689F165-7C9E-4F09-96C3-BCA91DC4297C).
import { add, dist, dot, lineLine, mul, norm360, polar, same, sub } from './geom.js';
import { snapPointer } from './snap.js';

/** 증분(도)의 배수 각 목록 + 추가 각. angles(90) → [0,90,180,270]. */
export function angles(increment = 90, extra = []) {
  const n = Math.round(360 / increment);
  const out = [];
  for (let k = 0; k < n; k++) out.push(k * increment);
  for (const a of extra) out.push(norm360(Number(a)));
  return out;
}

/** 기준점 base 에서 angleList 각 중 raw 가 tol 안에 있으면 그 각의 직선 위로 투영. 없으면 null. */
export function polarTrack(raw, base, tol, angleList = angles()) {
  if (!base) return null;
  const v = sub(raw, base);
  let best = null;
  for (const a of angleList) {
    const u = polar(1, a);
    const t = dot(v, u);
    if (t <= 0) continue;
    const off = Math.abs(v[0] * u[1] - v[1] * u[0]);
    if (off <= tol && (!best || off < best.off)) best = { off, angle: a, point: add(base, mul(u, t)) };
  }
  return best && { point: best.point, angle: best.angle };
}

/**
 * 획득한 점들에서 뻗은 추적선. 서로 다른 두 점의 추적선 교점이 tol 안이면 'intersection',
 * 아니면 가장 가까운 추적선 위 투영 'projection'. 없으면 null.
 */
export function objectTrack(raw, acquired, tol, angleList = angles()) {
  const paths = [];
  acquired.forEach((p, i) => angleList.forEach((a) => paths.push({ from: i, origin: p, angle: a })));
  let best = null;
  for (let i = 0; i < paths.length; i++) {
    for (let j = i + 1; j < paths.length; j++) {
      if (paths[i].from === paths[j].from) continue;
      const x = lineLine(paths[i].origin, polar(1, paths[i].angle), paths[j].origin, polar(1, paths[j].angle));
      if (x && dist(x, raw) <= tol && (!best || dist(x, raw) < dist(best.point, raw))) {
        best = { kind: 'intersection', point: x, paths: [paths[i], paths[j]] };
      }
    }
  }
  if (best) return best;
  for (const path of paths) {
    const u = polar(1, path.angle);
    const v = sub(raw, path.origin);
    const off = Math.abs(v[0] * u[1] - v[1] * u[0]);
    if (off <= tol && (!best || off < best.off)) {
      best = { kind: 'projection', point: add(path.origin, mul(u, dot(v, u))), paths: [path], off };
    }
  }
  if (!best) return null;
  delete best.off;
  return best;
}

/** 점 획득: 같은 점에 seconds 이상 머물면 획득, 이미 획득한 점에 다시 머물면 해제. 최대 maxPoints. */
export class Acquisition {
  constructor(seconds = 0.5, maxPoints = 7) { // 체류 0.5 초 [사용자 2026-11-09], 7점 상한은 드래프트 사례 동작
    this.seconds = seconds;
    this.maxPoints = maxPoints;
    this.points = [];
    this.cand = null;
    this.since = 0;
    this.latched = false;
  }
  /** 커서가 p 에 now(초) 에 있다. 이번 호출에서 획득/해제가 일어나면 true. */
  dwell(p, now) {
    if (!p) { this.cand = null; this.latched = false; return false; }
    if (!this.cand || !same(this.cand, p)) { this.cand = p; this.since = now; this.latched = false; return false; }
    if (this.latched || now - this.since < this.seconds) return false;
    this.latched = true;
    const i = this.points.findIndex((q) => same(q, p));
    if (i >= 0) this.points.splice(i, 1);
    else { this.points.push(p); if (this.points.length > this.maxPoints) this.points.shift(); }
    return true;
  }
  remainingSeconds(now) {
    return !this.cand || this.latched ? null : Math.max(0, this.seconds - (now - this.since));
  }
  clear() { this.points = []; this.cand = null; this.latched = false; }
}

/** 직교: base 에서 가로·세로 중 큰 쪽 축으로 고정. */
export function orthoPoint(raw, base) {
  const v = sub(raw, base);
  return Math.abs(v[0]) >= Math.abs(v[1]) ? [raw[0], base[1]] : [base[0], raw[1]];
}

/** 격자 스냅: unit 간격 [ux, uy] 의 가장 가까운 격자점. */
export const gridPoint = (raw, unit) => [Math.round(raw[0] / unit[0]) * unit[0], Math.round(raw[1] / unit[1]) * unit[1]];

/** 추적 결과의 방향으로 길이만 입력했을 때의 점. */
export const lengthAlong = (base, trackAngle, len) => add(base, polar(len, trackAngle));

/**
 * 커서 → 확정 점. 우선순위: 객체 스냅 > 객체 추적 > 극좌표/직교(둘은 배타) > 격자.
 * modes: {osnap(bitmask,0=끔), otrack, polar, ortho, grid(unit|null), polarIncrement, polarExtra, shiftInvert}
 * shiftInvert 이면 직교를 반대로(Shift 임시 반전). 반환 {point, by}.
 */
export function resolvePointer(raw, ctx) {
  const { shapes, base, aperture, acquired = [], modes } = ctx;
  const ortho = modes.shiftInvert ? !modes.ortho : modes.ortho;
  if (modes.osnap) {
    const p = snapPointer(raw, shapes, modes.osnap, aperture, base);
    if (p !== raw) return { point: p, by: 'osnap' };
  }
  const list = angles(modes.polarIncrement ?? 90, modes.polarExtra);
  if (modes.otrack && acquired.length) {
    const t = objectTrack(raw, acquired, aperture, list);
    if (t) return { point: t.point, by: `otrack-${t.kind}`, paths: t.paths };
  }
  if (base && ortho) return { point: orthoPoint(raw, base), by: 'ortho' };
  if (base && modes.polar && !modes.shiftInvert) {
    const t = polarTrack(raw, base, aperture, list);
    if (t) return { point: t.point, by: 'polar', angle: t.angle };
  }
  if (modes.grid) return { point: gridPoint(raw, modes.grid), by: 'grid' };
  return { point: raw, by: 'none' };
}

