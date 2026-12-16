// 객체 스냅. 비트 값은 AutoCAD OSMODE 공개 문서(help.autodesk.com OSMODE)의 정의를 따른다.
// 후보 = {kind, point, id}. point 가 null 이면 둘째 점이 정해져야 풀리는 지연 후보(수직·접선).
import {
  add, angleOf, circleCircle, dist, dot, inSpan, lineCircle, lineLine, mul, paramOn, polar, same, sub,
} from './geom.js';
import { arcEnds } from './shapes.js';

export const SNAP_BITS = {
  END: 1, MID: 2, CEN: 4, NOD: 8, QUA: 16, INT: 32, PER: 128, TAN: 256, NEA: 512, APP: 2048, EXT: 4096, PAR: 8192,
};
export const SNAP_OFF = 16384;

/** "END MID" / "end,mid" / 숫자 문자열 → 비트마스크. 모르는 이름은 오류. */
export function snapModes(text) {
  const t = String(text).trim();
  if (/^\d+$/.test(t)) {
    const n = Number(t);
    if (n > 32767) throw new Error(`모르는 스냅 값: ${text}`);
    return n;
  }
  if (!t) throw new Error('빈 스냅 이름');
  let mask = 0;
  for (const w of t.split(/[\s,]+/)) {
    const k = w.slice(0, 3).toUpperCase();
    if (k === 'NON') continue;
    if (!(k in SNAP_BITS)) throw new Error(`모르는 스냅 이름: ${w}`);
    mask |= SNAP_BITS[k];
  }
  return mask;
}

const entries = (shapes) => (shapes instanceof Map ? [...shapes.entries()] : Object.entries(shapes));

// 지지 도형: 선분 또는 원(호 범위 포함)
function support(s) {
  if (s.type === 'line') return { kind: 'seg', a: s.p1, b: s.p2, s };
  if (s.type === 'circle') return { kind: 'circ', c: s.c, r: s.r, start: 0, sweep: 360, s };
  if (s.type === 'arc') return { kind: 'circ', c: s.c, r: s.r, start: s.start, sweep: s.sweep, s };
  return null;
}
const degenerate = (sp) => (sp.kind === 'seg' ? dist(sp.a, sp.b) === 0 : !(sp.r > 0));

function onSupport(sp, p, extended) {
  if (extended) return true;
  if (sp.kind === 'seg') {
    const t = paramOn(sp.a, sp.b, p);
    return t !== null && t >= -1e-9 && t <= 1 + 1e-9;
  }
  return inSpan(angleOf(sub(p, sp.c)), sp.start, sp.sweep);
}

function supportIntersections(s1, s2, extended) {
  let pts;
  if (s1.kind === 'seg' && s2.kind === 'seg') {
    const p = lineLine(s1.a, sub(s1.b, s1.a), s2.a, sub(s2.b, s2.a));
    pts = p ? [p] : [];
  } else if (s1.kind === 'seg') pts = lineCircle(s1.a, sub(s1.b, s1.a), s2.c, s2.r);
  else if (s2.kind === 'seg') pts = lineCircle(s2.a, sub(s2.b, s2.a), s1.c, s1.r);
  else pts = circleCircle(s1.c, s1.r, s2.c, s2.r);
  return pts.filter((p) => onSupport(s1, p, extended) && onSupport(s2, p, extended));
}

function nearestOn(sp, q) {
  if (sp.kind === 'seg') {
    const t = Math.min(1, Math.max(0, paramOn(sp.a, sp.b, q)));
    return add(sp.a, mul(sub(sp.b, sp.a), t));
  }
  if (dist(q, sp.c) === 0) return null;
  const ang = angleOf(sub(q, sp.c));
  if (inSpan(ang, sp.start, sp.sweep)) return add(sp.c, polar(sp.r, ang));
  const [e1, e2] = arcEnds(sp.s);
  return dist(q, e1) <= dist(q, e2) ? e1 : e2;
}

// 원 c,r 에서 base 로 그은 접점 0~2개. 접점 조건 p·(base-p)=0, |p|=r.
// 매우 큰 원에서 r² 가 넘치지 않게 (r/d)·r 로 계산한다.
function tangentPoints(c, r, base) {
  const d = dist(base, c);
  if (d < r * (1 - 1e-12)) return [];
  const u = mul(sub(base, c), 1 / d);
  const n = [-u[1], u[0]];
  const a = (r / d) * r;
  const h = d <= r ? 0 : r * Math.sqrt(1 - (r / d) * (r / d));
  const pts = [add(c, add(mul(u, a), mul(n, h)))];
  if (h > 0) pts.push(add(c, add(mul(u, a), mul(n, -h))));
  return pts;
}

const inArc = (sp, p) => inSpan(angleOf(sub(p, sp.c)), sp.start, sp.sweep);

function perpPoints(sp, base) {
  if (sp.kind === 'seg') {
    const t = paramOn(sp.a, sp.b, base);
    if (t === null || t < 0 || t > 1) return [];
    return [add(sp.a, mul(sub(sp.b, sp.a), t))];
  }
  const d = dist(base, sp.c);
  if (d === 0) return [];
  const u = mul(sub(base, sp.c), 1 / d);
  return [add(sp.c, mul(u, sp.r)), add(sp.c, mul(u, -sp.r))].filter((p) => inArc(sp, p));
}

/**
 * 스냅 후보 목록. cursor: 지금 가리키는 점(NEA·EXT·PAR 용), base: 직전 점(PER·TAN·PAR 용).
 * PER/TAN 은 base 가 없으면 point:null 지연 후보로 내보낸다(resolveDeferred 로 풀기).
 */
export function snapCandidates(shapes, modes, cursor = null, base = null) {
  if (modes & SNAP_OFF) return [];
  const out = [];
  const push = (kind, point, id) => out.push({ kind, point, id });
  const list = entries(shapes).map(([id, s]) => ({ id, s, sp: support(s) }));
  for (const { id, s, sp } of list) {
    if (!sp) {
      if (s.type === 'dim' && modes & SNAP_BITS.NOD) for (const p of [s.p1, s.p2]) push('NODE', p, id);
      continue;
    }
    if (degenerate(sp)) continue;
    if (modes & SNAP_BITS.END) {
      const ends = sp.kind === 'seg' ? [sp.a, sp.b] : s.type === 'arc' ? arcEnds(s) : [];
      for (const p of ends) push('ENDPOINT', p, id);
    }
    if (modes & SNAP_BITS.MID) {
      if (sp.kind === 'seg') push('MIDPOINT', mul(add(sp.a, sp.b), 0.5), id);
      else if (s.type === 'arc') push('MIDPOINT', add(s.c, polar(s.r, s.start + s.sweep / 2)), id); // 현 중점이 아니라 호 중간
    }
    if (modes & SNAP_BITS.CEN && sp.kind === 'circ') push('CENTER', sp.c, id);
    if (modes & SNAP_BITS.QUA && sp.kind === 'circ') {
      for (const a of [0, 90, 180, 270]) if (inSpan(a, sp.start, sp.sweep)) push('QUADRANT', add(sp.c, polar(sp.r, a)), id);
    }
    if (modes & SNAP_BITS.PER) {
      if (base) for (const p of perpPoints(sp, base)) push('PERPENDICULAR', p, id);
      else push('PERPENDICULAR', null, id);
    }
    if (modes & SNAP_BITS.TAN && sp.kind === 'circ') {
      if (base) for (const p of tangentPoints(sp.c, sp.r, base).filter((q) => inArc(sp, q))) push('TANGENT', p, id);
      else push('TANGENT', null, id);
    }
    if (modes & SNAP_BITS.NEA && cursor) {
      const p = nearestOn(sp, cursor);
      if (p) push('NEAREST', p, id);
    }
    if (modes & SNAP_BITS.EXT && cursor) {
      // 선: 끝점 밖으로 이어진 직선 위 투영. 호: 호 밖 각도의 같은 원 위 점.
      if (sp.kind === 'seg') {
        const t = paramOn(sp.a, sp.b, cursor);
        if (t !== null && (t < 0 || t > 1)) push('EXTENSION', add(sp.a, mul(sub(sp.b, sp.a), t)), id);
      } else if (s.type === 'arc' && dist(cursor, sp.c) > 0) {
        const ang = angleOf(sub(cursor, sp.c));
        if (!inSpan(ang, sp.start, sp.sweep)) push('EXTENSION', add(sp.c, polar(sp.r, ang)), id);
      }
    }
    if (modes & SNAP_BITS.PAR && base && cursor && sp.kind === 'seg') {
      const d = sub(sp.b, sp.a);
      push('PARALLEL', add(base, mul(d, dot(sub(cursor, base), d) / dot(d, d))), id);
    }
  }
  if (modes & (SNAP_BITS.INT | SNAP_BITS.APP)) {
    for (let i = 0; i < list.length; i++) {
      for (let j = i + 1; j < list.length; j++) {
        const a = list[i].sp, b = list[j].sp;
        if (!a || !b || degenerate(a) || degenerate(b)) continue;
        const key = `${list[i].id}&${list[j].id}`;
        const real = supportIntersections(a, b, false);
        if (modes & SNAP_BITS.INT) for (const p of real) push('INTERSECTION', p, key);
        if (modes & SNAP_BITS.APP) {
          // 연장 교점: 실교점은 INT 가 맡으므로 제외
          for (const p of supportIntersections(a, b, true)) if (!real.some((q) => same(p, q))) push('APPARENTINTERSECTION', p, key);
        }
      }
    }
  }
  return out;
}

/** 지연 후보(PER/TAN)를 둘째 점 second 로 푼다. */
export function resolveDeferred(shapes, cand, second) {
  if (cand.point !== null) throw new Error('지연 후보가 아님');
  const found = entries(shapes).find(([id]) => id === cand.id);
  if (!found) return [];
  const sp = support(found[1]);
  const pts = cand.kind === 'PERPENDICULAR' ? perpPoints(sp, second)
    : tangentPoints(sp.c, sp.r, second).filter((q) => inArc(sp, q));
  return pts.map((point) => ({ kind: cand.kind, point, id: cand.id }));
}

/**
 * 커서에 가장 알맞은 스냅점: 반경(aperture) 안 후보 중 가장 가까운 것, 단 NEAREST 는 다른 후보가 있으면 뒤로.
 * 없으면 raw 그대로.
 */
export function snapPointer(raw, shapes, modes, aperture, base = null) {
  const near = snapCandidates(shapes, modes, raw, base)
    .filter((c) => c.point && dist(c.point, raw) <= aperture)
    .sort((x, y) => dist(x.point, raw) - dist(y.point, raw));
  const best = near.find((c) => c.kind !== 'NEAREST') ?? near[0];
  return best ? best.point : raw;
}
