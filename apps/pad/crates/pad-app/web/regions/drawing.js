// P2-W1 도면 어댑터. D1 원본 web/drawing/*.js 를 아래 정적 클로저에 동봉한다.
// frontendDist 밖 import·eval·새 의존성 없음. 동봉 원문 지문은 각 모듈 머리.
(function(root) {
"use strict";
const B = {};
// D1 geom.js sha256 705b63b51b5c2bb3a12a0682a7b6140b3eb3b5926e3e6f6f9893dc9053442a9d
B.geom = (() => {
// 작도 기본 기하(순수 JS). 각도는 도(degree), 반시계 +. 점은 [x, y].
const EPS = 1e-9;
const D2R = Math.PI / 180;

const add = (a, b) => [a[0] + b[0], a[1] + b[1]];
const sub = (a, b) => [a[0] - b[0], a[1] - b[1]];
const mul = (a, k) => [a[0] * k, a[1] * k];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1];
const cross = (a, b) => a[0] * b[1] - a[1] * b[0];
const dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
const same = (a, b, tol = 1e-8) => dist(a, b) <= tol;

/** 길이 len, 각 deg 의 벡터. */
const polar = (len, deg) => [len * Math.cos(deg * D2R), len * Math.sin(deg * D2R)];
/** 벡터의 각도 [0, 360). */
const angleOf = (v) => norm360(Math.atan2(v[1], v[0]) / D2R);
const norm360 = (a) => ((a % 360) + 360) % 360;

/** 각 deg 가 (start, 부호 있는 sweep) 호 안에 있는가. sweep ≥ 360 이면 항상 참. */
function inSpan(deg, start, sweep) {
  if (Math.abs(sweep) >= 360) return true;
  const d = sweep >= 0 ? norm360(deg - start) : norm360(start - deg);
  return d <= Math.abs(sweep) + 1e-9;
}

/** 선분 a→b 에 대한 점 p 의 매개변수 t(0=a, 1=b). 길이 0 이면 null. */
function paramOn(a, b, p) {
  const d = sub(b, a);
  const L2 = dot(d, d);
  return L2 === 0 ? null : dot(sub(p, a), d) / L2;
}

/** 직선 두 개(점+방향)의 교점. 평행이면 null. */
function lineLine(p, d, q, e) {
  const den = cross(d, e);
  if (Math.abs(den) < 1e-12 * Math.max(1, Math.hypot(...d) * Math.hypot(...e))) return null;
  const t = cross(sub(q, p), e) / den;
  return add(p, mul(d, t));
}

/** 직선(점 p, 방향 d)과 원(c, r)의 교점 0~2개. */
function lineCircle(p, d, c, r) {
  const f = sub(p, c);
  const A = dot(d, d);
  const B = 2 * dot(f, d);
  const C = dot(f, f) - r * r;
  const disc = B * B - 4 * A * C;
  if (disc < 0) return [];
  if (disc === 0) return [add(p, mul(d, -B / (2 * A)))];
  const s = Math.sqrt(disc);
  return [(-B - s) / (2 * A), (-B + s) / (2 * A)].map((t) => add(p, mul(d, t)));
}

/** 원 두 개의 교점 0~2개. */
function circleCircle(c1, r1, c2, r2) {
  const d = dist(c1, c2);
  if (d === 0 || d > r1 + r2 || d < Math.abs(r1 - r2)) return [];
  const a = (r1 * r1 - r2 * r2 + d * d) / (2 * d);
  const h2 = r1 * r1 - a * a;
  const u = mul(sub(c2, c1), 1 / d);
  const m = add(c1, mul(u, a));
  if (h2 <= 0) return [m];
  const h = Math.sqrt(h2);
  const n = [-u[1], u[0]];
  return [add(m, mul(n, h)), add(m, mul(n, -h))];
}

return {EPS,add,sub,mul,dot,cross,dist,same,polar,angleOf,norm360,inSpan,paramOn,lineLine,lineCircle,circleCircle};
})();
// D1 hangul.js sha256 29a7c8540394ea2b8339af33b13eb2262d559c9e32d7ca944fdf564d0fcc8301
B.hangul = (() => {
// 한글 자판 상태로 친 명령을 두벌식 자판 위치의 영문으로 되돌린다(ㅣㅑㅜㄷ → line).
// 배열 근거: 두벌식 표준 배열(KS X 5002). 유니코드 한글 음절 = 0xAC00 + (초성×21 + 중성)×28 + 종성.
const INITIAL = 'r R s e E f a q Q t T d w W c z x v g'.split(' ');
const MEDIAL = 'k o i O j p u P h hk ho hl y n nj np nl b m ml l'.split(' ');
const FINAL = ['', ...'r R rt s sw sg e f fr fa fq ft fx fv fg a q qt t T d w c z x v g'.split(' ')];
const JAMO = new Map();
[...'ㄱㄲㄴㄷㄸㄹㅁㅂㅃㅅㅆㅇㅈㅉㅊㅋㅌㅍㅎ'].forEach((c, i) => JAMO.set(c, INITIAL[i]));
[...'ㅏㅐㅑㅒㅓㅔㅕㅖㅗㅘㅙㅚㅛㅜㅝㅞㅟㅠㅡㅢㅣ'].forEach((c, i) => JAMO.set(c, MEDIAL[i]));
Object.entries({ ㄳ: 'rt', ㄵ: 'sw', ㄶ: 'sg', ㄺ: 'fr', ㄻ: 'fa', ㄼ: 'fq', ㄽ: 'ft', ㄾ: 'fx', ㄿ: 'fv', ㅀ: 'fg', ㅄ: 'qt' })
  .forEach(([k, v]) => JAMO.set(k, v));

const hasHangul = (text) => [...text].some((ch) => JAMO.has(ch) || (ch >= '가' && ch <= '힣'));

function toLatin(text) {
  let out = '';
  for (const ch of text) {
    const code = ch.codePointAt(0) - 0xac00;
    if (code >= 0 && code < 11172) out += INITIAL[Math.floor(code / 588)] + MEDIAL[Math.floor((code % 588) / 28)] + FINAL[code % 28];
    else out += JAMO.get(ch) ?? ch;
  }
  return out.toLowerCase();
}

/** 명령 이름·별칭 표. 한글 동의어(선·원·호·치수 …)는 그대로 둔다. */
const COMMANDS = {
  line: { aliases: ['l'], ko: ['선'] },
  circle: { aliases: ['c'], ko: ['원'] },
  arc: { aliases: ['a'], ko: ['호'] },
  dimension: { aliases: ['dim', 'dimaligned', 'dal'], ko: ['치수'] },
  undo: { aliases: ['u'], ko: ['취소'] },
};

/** 글 → 명령 이름(없으면 null). 영문·별칭·한글 동의어 → 한글 자판 상태 영문 순으로 찾는다. */
function resolveCommand(text) {
  const t = text.trim();
  const find = (w) => Object.entries(COMMANDS).find(([name, c]) => name === w || c.aliases.includes(w) || c.ko.includes(w))?.[0] ?? null;
  return find(t.toLowerCase()) ?? (hasHangul(t) ? find(toLatin(t)) : null);
}

/** 옵션 입력(예: 한글 자판으로 친 'c' 'ㅊ')을 현재 프롬프트 옵션에 맞을 때만 영문으로 바꾼다. */
function latinOption(text, options) {
  if (!hasHangul(text)) return text;
  const latin = toLatin(text.trim());
  return latin && options.some((o) => String(o).toLowerCase().startsWith(latin)) ? latin : text;
}

return {hasHangul,toLatin,COMMANDS,resolveCommand,latinOption};
})();
// D1 input.js sha256 dc85bb9de2010064cdd40221566613daf1c1267b135f018fcc216d87b38f3658
B.input = (() => {
// 좌표·동적 입력 해석. 명령줄과 커서 옆 입력칸이 같은 함수를 쓴다.
// 형식 근거: AutoCAD 공개 도움말 '좌표 입력'(절대 x,y / 상대 @x,y / 극 d<a / 강제 절대 #).
const { add, angleOf, dist, polar, sub } = B.geom;

class InputError extends Error {}

const NUM = /^[+-]?(\d+\.?\d*|\.\d+)(e[+-]?\d+)?$/i;
const num = (s, what) => {
  const t = s.trim();
  if (!NUM.test(t)) throw new InputError(`입력 오류: ${what} '${s}'`);
  return Number(t);
};

/**
 * 좌표 글 → 점.
 *  "x,y" 절대(relative=true 이면 base 기준 상대), "@x,y" 상대, "#x,y" 절대 강제,
 *  "d<a" 극(relative 이면 base 기준), "@d<a" 상대 극. 접두 # @ 는 relative 기본값보다 우선.
 *  cursor 를 주면 "12," 처럼 한쪽을 비운 칸을 커서 값으로 채운다.
 */
function parseCoordinate(text, base = [0, 0], { relative = false, cursor = null } = {}) {
  let t = String(text).trim();
  let rel = relative;
  if (t.startsWith('@')) { rel = true; t = t.slice(1); } else if (t.startsWith('#')) { rel = false; t = t.slice(1); }
  const origin = rel ? base : [0, 0];
  if (t.includes('<')) {
    const [d, a] = t.split('<');
    return add(origin, polar(num(d, '길이'), num(a, '각도')));
  }
  if (t.includes(',')) {
    const parts = t.split(',');
    if (parts.length !== 2) throw new InputError(`입력 오류: '${text}'`);
    const [xs, ys] = parts;
    const x = xs.trim() === '' && cursor ? cursor[0] - origin[0] : num(xs, 'x');
    const y = ys.trim() === '' && cursor ? cursor[1] - origin[1] : num(ys, 'y');
    return add(origin, [x, y]);
  }
  throw new InputError(`입력 오류: '${text}'`);
}

/** 글이 좌표형(쉼표 또는 <)인가 — 아니면 길이·옵션·명령. */
const looksLikeCoordinate = (t) => /[,<]/.test(t);

/**
 * 동적 입력 칸(길이·각도). 잠근 칸은 입력값, 안 잠근 칸은 커서에서 얻는다.
 * lock: {length?: number, angle?: number(도)}. base 에서의 점을 돌려준다.
 */
function dynamicPoint(base, cursor, lock = {}) {
  const len = lock.length ?? dist(base, cursor);
  const ang = lock.angle ?? angleOf(sub(cursor, base));
  return add(base, polar(len, ang));
}

return {InputError,parseCoordinate,looksLikeCoordinate,dynamicPoint};
})();
// D1 shapes.js sha256 a526388d08a8a4b24f835e93314a26f48966e8a722a0520bad88bc4a31b272d7
B.shapes = (() => {
// 도형 저장소: 선·호·원·치수. 도형마다 안정 id(한 번 준 id 는 되돌리기로 지워져도 다시 쓰지 않는다).
const { add, angleOf, dist, polar, sub } = B.geom;

const line = (p1, p2) => ({ type: 'line', p1, p2 });
/** 호: 중심, 반지름, 시작각(도), 부호 있는 sweep(도, 반시계 +). */
const arc = (c, r, start, sweep) => ({ type: 'arc', c, r, start, sweep });
const circle = (c, r) => ({ type: 'circle', c, r });
/** 정렬 치수: 잰 두 점 p1,p2 와 치수선이 지나는 점 at. */
const dimension = (p1, p2, at) => ({ type: 'dim', p1, p2, at });

const arcEnds = (s) => [add(s.c, polar(s.r, s.start)), add(s.c, polar(s.r, s.start + s.sweep))];
/** 치수 값 = 잰 두 점 사이 거리(참조 치수의 측정값). */
const dimValue = (s) => dist(s.p1, s.p2);
/** 호 세 점(중심, 시작점, 끝점; 반시계)으로 만든 호. */
function arcFromPoints(c, s, e) {
  const a1 = angleOf(sub(s, c));
  let sweep = angleOf(sub(e, c)) - a1;
  if (sweep <= 0) sweep += 360;
  return arc(c, dist(c, s), a1, sweep);
}

class Drawing {
  constructor() {
    this.shapes = new Map();
    this.counter = 0;
    this.undoStack = [];
  }
  add(shape) {
    this.undoStack.push(new Map(this.shapes));
    const id = `S${++this.counter}`;
    this.shapes.set(id, Object.freeze({ ...shape }));
    return id;
  }
  remove(id) {
    if (!this.shapes.has(id)) return false;
    this.undoStack.push(new Map(this.shapes));
    this.shapes.delete(id);
    return true;
  }
  undo() {
    const prev = this.undoStack.pop();
    if (!prev) return false;
    this.shapes = prev;
    return true;
  }
  list() {
    return [...this.shapes.entries()].map(([id, shape]) => ({ id, ...shape }));
  }
}

return {line,arc,circle,dimension,arcEnds,dimValue,arcFromPoints,Drawing};
})();
// D1 snap.js sha256 d989002aabc3176cae919ab30807b203e1541ff527ea4f47412f6e8851396a5e
B.snap = (() => {
// 객체 스냅. 비트 값은 AutoCAD OSMODE 공개 문서(help.autodesk.com OSMODE)의 정의를 따른다.
// 후보 = {kind, point, id}. point 가 null 이면 둘째 점이 정해져야 풀리는 지연 후보(수직·접선).
const {
  add, angleOf, circleCircle, dist, dot, inSpan, lineCircle, lineLine, mul, paramOn, polar, same, sub,
} = B.geom;
const { arcEnds } = B.shapes;

const SNAP_BITS = {
  END: 1, MID: 2, CEN: 4, NOD: 8, QUA: 16, INT: 32, PER: 128, TAN: 256, NEA: 512, APP: 2048, EXT: 4096, PAR: 8192,
};
const SNAP_OFF = 16384;

/** "END MID" / "end,mid" / 숫자 문자열 → 비트마스크. 모르는 이름은 오류. */
function snapModes(text) {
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
function snapCandidates(shapes, modes, cursor = null, base = null) {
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
function resolveDeferred(shapes, cand, second) {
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
function snapPointer(raw, shapes, modes, aperture, base = null) {
  const near = snapCandidates(shapes, modes, raw, base)
    .filter((c) => c.point && dist(c.point, raw) <= aperture)
    .sort((x, y) => dist(x.point, raw) - dist(y.point, raw));
  const best = near.find((c) => c.kind !== 'NEAREST') ?? near[0];
  return best ? best.point : raw;
}

return {SNAP_BITS,SNAP_OFF,snapModes,snapCandidates,resolveDeferred,snapPointer};
})();
// D1 track.js sha256 b0703b22f765fab56331cd6c3b8056a86e1093d18c816e64d408ccb61703692f
B.track = (() => {
// 극좌표 추적·객체 스냅 추적·직교. 판단 순서는 resolvePointer 한 곳.
// 동작 설명 근거: AutoCAD 공개 도움말 '극좌표 추적/객체 스냅 추적'(help.autodesk.com GUID-C689F165-7C9E-4F09-96C3-BCA91DC4297C).
const { add, dist, dot, lineLine, mul, norm360, polar, same, sub } = B.geom;
const { snapPointer } = B.snap;

/** 증분(도)의 배수 각 목록 + 추가 각. angles(90) → [0,90,180,270]. */
function angles(increment = 90, extra = []) {
  const n = Math.round(360 / increment);
  const out = [];
  for (let k = 0; k < n; k++) out.push(k * increment);
  for (const a of extra) out.push(norm360(Number(a)));
  return out;
}

/** 기준점 base 에서 angleList 각 중 raw 가 tol 안에 있으면 그 각의 직선 위로 투영. 없으면 null. */
function polarTrack(raw, base, tol, angleList = angles()) {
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
function objectTrack(raw, acquired, tol, angleList = angles()) {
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
class Acquisition {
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
function orthoPoint(raw, base) {
  const v = sub(raw, base);
  return Math.abs(v[0]) >= Math.abs(v[1]) ? [raw[0], base[1]] : [base[0], raw[1]];
}

/** 격자 스냅: unit 간격 [ux, uy] 의 가장 가까운 격자점. */
const gridPoint = (raw, unit) => [Math.round(raw[0] / unit[0]) * unit[0], Math.round(raw[1] / unit[1]) * unit[1]];

/** 추적 결과의 방향으로 길이만 입력했을 때의 점. */
const lengthAlong = (base, trackAngle, len) => add(base, polar(len, trackAngle));

/**
 * 커서 → 확정 점. 우선순위: 객체 스냅 > 객체 추적 > 극좌표/직교(둘은 배타) > 격자.
 * modes: {osnap(bitmask,0=끔), otrack, polar, ortho, grid(unit|null), polarIncrement, polarExtra, shiftInvert}
 * shiftInvert 이면 직교를 반대로(Shift 임시 반전). 반환 {point, by}.
 */
function resolvePointer(raw, ctx) {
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


return {angles,polarTrack,objectTrack,Acquisition,orthoPoint,gridPoint,lengthAlong,resolvePointer};
})();
// D1 keys.js sha256 d15ad2337a7ca1f66c9877d9baeca4630ed9bd7ba0a70a3441f0e25f7df4cbd0
B.keys = (() => {
// F키·Ctrl 대체키. 도면 영역에 포커스가 있을 때만 AutoCAD 뜻이고, 밖(또는 모르는 키)은 handled:false 로 돌려
// 패드 단축키(F5 전체 다시 계산 등)가 받게 한다. 키 배치 근거: AutoCAD 공개 도움말 '기능 키'(F1~F12, Ctrl 대체키).
// Ctrl+글자는 한글 자판 상태(IME)에서도 같도록 event.code(물리 키)로 판별한다.

const F_KEYS = { F1: 'help', F2: 'history', F3: 'osnap', F7: 'grid', F8: 'ortho', F9: 'gridsnap', F10: 'polar', F11: 'otrack', F12: 'dynin' };
const CTRL_KEYS = { KeyF: 'osnap', KeyG: 'grid', KeyL: 'ortho', KeyB: 'gridsnap', KeyU: 'polar' };
const TOGGLES = new Set(['osnap', 'grid', 'ortho', 'gridsnap', 'polar', 'otrack', 'dynin']);

class DrawingModes {
  constructor() {
    Object.assign(this, { osnap: true, grid: true, ortho: false, gridsnap: false, polar: false, otrack: false, dynin: true });
    this.helpOpen = false;
    this.historyOpen = false;
  }
  toggle(name) {
    this[name] = !this[name];
    // 직교와 극좌표 추적은 배타: 하나를 켜면 다른 하나는 꺼진다.
    if (this[name] && name === 'ortho') this.polar = false;
    if (this[name] && name === 'polar') this.ortho = false;
  }
}

/**
 * 키 이벤트 → {handled, action}. state: DrawingModes, ctx: {drawingFocus, commandActive, hasSelection}.
 * Esc: 명령 중이면 명령 취소, 아니면 선택 해제(두 단계).
 */
function handleKey(e, state, ctx) {
  if (!ctx.drawingFocus) return { handled: false };
  let action = null;
  if (e.key === 'Escape') action = ctx.commandActive ? 'cancel' : ctx.hasSelection ? 'clear-selection' : null;
  else if (!e.altKey && !e.shiftKey && !e.ctrlKey && F_KEYS[e.key]) action = F_KEYS[e.key];
  else if (e.ctrlKey && !e.altKey && !e.shiftKey && CTRL_KEYS[e.code]) action = CTRL_KEYS[e.code];
  if (!action) return { handled: false };
  if (TOGGLES.has(action)) state.toggle(action);
  else if (action === 'help') state.helpOpen = !state.helpOpen;
  else if (action === 'history') state.historyOpen = !state.historyOpen;
  return { handled: true, action };
}

return {DrawingModes,handleKey};
})();
// D1 constraints.js sha256 0de6fd6d440b4a93a1e27b3c915f1fb2b3ba74b71575385a504356c9e776ae1b
B.constraints = (() => {
// 구속 UI 모델(순수 JS, 화면 없음): 고른 것 → 쓸 수 있는 구속 종류, 구속 추가·삭제, 풀이 보고 → 한국어 안내.
// 구속 JSON 모양과 풀이는 Rust `pad-core regions/drawing/solve.rs` 가 맡는다(여기서는 만들고 보여주기만).
// 참조: 선·원·호·치수는 도형 id("S1"), 점·숫자 슬롯은 "S1.p2"·"S3.c"·"S3.r".

/** 구속 종류: 고른 항목 유형 목록(순서 무관, `|` 는 택일)과 이름. */
const KINDS = {
  coincident: { label: '일치', needs: ['point', 'point'] },
  fix: { label: '고정', needs: ['point'] },
  horizontal: { label: '수평', needs: ['line'], alt: ['point', 'point'] },
  vertical: { label: '수직', needs: ['line'], alt: ['point', 'point'] },
  parallel: { label: '평행', needs: ['line', 'line'] },
  perpendicular: { label: '직교', needs: ['line', 'line'] },
  equal: { label: '같은 길이', needs: ['line', 'line'] },
  radius: { label: '반지름', needs: ['round'], value: true },
};

const asType = (t) => (t === 'circle' || t === 'arc' ? 'round' : t === 'dim' ? 'line' : t);
const key = (types) => types.map(asType).sort().join(',');

/** 고른 항목들({ref, type: point|line|circle|arc|dim})에 걸 수 있는 구속 종류 이름들. */
function applicable(selection) {
  const k = key(selection.map((s) => s.type));
  return Object.entries(KINDS)
    .filter(([, d]) => key(d.needs) === k || (d.alt && key(d.alt) === k))
    .map(([name]) => name);
}

/** 새 구속 id: 쓰인 K<n> 의 최댓값 + 1 (지운 id 를 다시 쓰지 않으려면 호출 쪽이 지운 목록을 같이 넘긴다). */
function nextId(constraints, retired = []) {
  const used = [...constraints.map((c) => c.id), ...retired];
  const max = used.map((id) => /^K(\d+)$/.exec(id ?? '')).filter(Boolean).reduce((m, r) => Math.max(m, +r[1]), 0);
  return `K${max + 1}`;
}

/** 구속을 더한 새 목록. 종류와 고른 항목이 안 맞거나 값이 필요한데 없으면 던진다. */
function addConstraint(constraints, kind, selection, { value, at } = {}, retired = []) {
  if (!applicable(selection).includes(kind)) throw new Error(`'${kind}' 구속은 고른 항목에 걸 수 없습니다`);
  if (KINDS[kind].value && !(Number.isFinite(value) && value > 0)) throw new Error('값은 양수여야 합니다');
  const c = { id: nextId(constraints, retired), kind, of: selection.map((s) => s.ref) };
  if (KINDS[kind].value) c.value = value;
  if (kind === 'fix' && at) c.at = at;
  return [...constraints, c];
}

function removeConstraint(constraints, id) {
  return constraints.filter((c) => c.id !== id);
}

/** 치수의 두 끝점을 도형 점에 붙이는 일치 구속 둘(치수 값은 구동 식 또는 참조로 따로). */
function attachDimension(constraints, dimId, p1Ref, p2Ref, retired = []) {
  let list = constraints;
  for (const [end, ref] of [['p1', p1Ref], ['p2', p2Ref]]) {
    list = addConstraint(list, 'coincident', [{ ref: `${dimId}.${end}`, type: 'point' }, { ref, type: 'point' }], {}, retired);
  }
  return list;
}

const names = (v) => v.join(', ');

/** Rust `Report::to_json()` → 화면에 띄울 {level: ok|warn|error, text, partial}. */
function diagnosisText(report) {
  const issues = (report.issues ?? []).length ? ` (건너뜀 ${report.issues.length}건)` : '';
  const partial = (report.exports ?? []).filter((e) => e.partial).map((e) => e.name);
  const base = {
    solved: ['ok', '완전 구속'],
    under: ['warn', `구속 부족: 자유도 ${report.dof}`],
    redundant: ['warn', `과잉 구속(겹침): ${names(report.involved ?? [])}`],
    conflict: ['error', `구속 충돌: ${names(report.involved ?? [])} — 마지막 해를 유지합니다`],
    no_convergence: ['error', '수렴하지 않음 — 마지막 해를 유지합니다'],
  }[report.status] ?? ['error', '알 수 없는 상태'];
  return { level: base[0], text: base[1] + issues, partial };
}

/** 풀이가 실패(충돌·미수렴)했는가: 이 때는 화면 좌표를 마지막 해로 두고 내보내기 값을 흐리게 보인다. */
const failed = (report) => report.status === 'conflict' || report.status === 'no_convergence';

return {KINDS,applicable,nextId,addConstraint,removeConstraint,attachDimension,diagnosisText,failed};
})();
// D1 session.js sha256 8fa2a05bed9eb52966330dd1b4d2e80702d3cc3d4d47362f7b7028b72401972a
B.session = (() => {
// 명령 진행기: LINE · CIRCLE · ARC · DIMENSION. 입력은 글(명령줄·동적 입력칸) 또는 {point}(클릭, 스냅·추적 적용 뒤).
// 같은 feed 하나를 명령줄과 커서 옆 입력칸이 함께 쓴다(결과 동일).
const { dist, polar, add } = B.geom;
const { resolveCommand } = B.hangul;
const { InputError, looksLikeCoordinate, parseCoordinate } = B.input;
const { arcFromPoints, circle, dimension, line } = B.shapes;

const PROMPTS = {
  line: ['첫 점', '다음 점 (Enter 로 끝)'],
  circle: ['중심', '반지름 또는 원 위의 점'],
  arc: ['중심', '시작점', '끝점 (반시계)'],
  dimension: ['첫 치수 위치', '둘째 치수 위치', '치수선 위치'],
};

class Session {
  /** relativeDefault: 동적 입력처럼 둘째 점부터 상대가 기본인가. */
  constructor(drawing, { relativeDefault = false } = {}) {
    this.drawing = drawing;
    this.relativeDefault = relativeDefault;
    this.command = null;
    this.points = [];
    this.lastPoint = null;
    this.lastCommand = null;
    this.trackAngle = null; // 추적 중인 방향(도). 길이만 입력하면 이 방향으로 간다.
    this.message = '';
    this.created = []; // 이번 명령 안에서 만든 도형 id
  }
  get prompt() { return this.command ? PROMPTS[this.command][Math.min(this.points.length, PROMPTS[this.command].length - 1)] : '명령'; }
  get active() { return this.command !== null; }

  cancel() { this.command = null; this.points = []; this.trackAngle = null; this.created = []; this.message = ''; }

  feed(input) {
    try {
      this.message = '';
      if (typeof input === 'string') return this.#text(input);
      return this.#point(input.point);
    } catch (err) {
      if (!(err instanceof InputError)) throw err;
      this.message = err.message; // 상태·도형은 바뀌지 않는다
      return null;
    }
  }

  #text(raw) {
    const t = raw.trim();
    if (!this.command) {
      if (t === '') return this.lastCommand ? this.#start(this.lastCommand) : null; // 빈 Enter = 직전 명령 반복
      const [head, ...rest] = t.split(/\s+/);
      const name = resolveCommand(head);
      if (!name) throw new InputError(`모르는 명령: ${head}`);
      if (name === 'undo') { this.drawing.undo(); return name; }
      this.#start(name);
      for (const tok of rest) this.feed(tok); // 한 줄에 이어 친 입력은 차례로
      return name;
    }
    if (t === '') return this.#finish();
    if (looksLikeCoordinate(t)) return this.#point(parseCoordinate(t, this.lastPoint ?? [0, 0], { relative: this.relativeDefault && this.lastPoint !== null }));
    const n = Number(t);
    if (!Number.isFinite(n) || n <= 0) throw new InputError(`입력 오류: '${raw}'`);
    // 숫자 하나: 원은 반지름, 선은 추적 방향으로 길이
    if (this.command === 'circle' && this.points.length === 1) return this.#commit(circle(this.points[0], n));
    if (this.command === 'line' && this.lastPoint && this.trackAngle !== null) return this.#point(add(this.lastPoint, polar(n, this.trackAngle)));
    throw new InputError(`입력 오류: '${raw}'`);
  }

  #start(name) { this.command = name; this.points = []; this.created = []; this.lastCommand = name; return name; }

  #finish() {
    const done = this.created;
    this.command = null; this.points = []; this.trackAngle = null; this.created = [];
    return done;
  }

  #commit(shape) {
    const id = this.drawing.add(shape);
    this.created.push(id);
    if (this.command !== 'line') this.#finish();
    return id;
  }

  #point(p) {
    if (!this.command) throw new InputError('명령을 먼저 입력하세요');
    const pts = this.points;
    if (this.command === 'circle' && pts.length === 1) this.#radius(pts[0], p); // 검증 먼저, 실패하면 상태 그대로
    this.lastPoint = p;
    if (this.command === 'line') {
      const id = pts.length ? this.#commit(line(pts[pts.length - 1], p)) : null;
      pts.push(p);
      return id;
    }
    if (this.command === 'circle' && pts.length === 1) return this.#commit(circle(pts[0], this.#radius(pts[0], p)));
    pts.push(p);
    if (this.command === 'arc' && pts.length === 3) return this.#commit(arcFromPoints(...pts));
    if (this.command === 'dimension' && pts.length === 3) return this.#commit(dimension(...pts));
    return null;
  }

  #radius(c, p) {
    const r = dist(c, p);
    if (!(r > 0)) throw new InputError('반지름은 0 보다 커야 합니다');
    return r;
  }
}

return {Session};
})();
// ---- W1 도면 화면. 계산식의 해석·계산은 context.evaluate(패드 엔진)만 맡는다. ----
const core = Object.assign({}, ...Object.values(B));
const copy = value => JSON.parse(JSON.stringify(value));
// F9 격자 스냅 간격 [x, y](도면 단위 mm): 본문 snap.grid(수 하나 또는 [x, y])가 있으면 그것, 없으면 5 [AI 제안 — 설계 문서에 간격이 없다].
const gridUnit = g => { const u = Array.isArray(g) ? g : [g, g]; return u.length === 2 && u.every(v => Number.isFinite(v) && v > 0) ? u : [5, 5]; };
function check(spec) {
  if (!spec || typeof spec !== 'object' || Array.isArray(spec)) throw Error('도면 본문이 객체가 아닙니다');
  if ('shapes' in spec && !Array.isArray(spec.shapes)) throw Error('shapes 는 배열이어야 합니다');
  const ids = new Set();
  const point = p => Array.isArray(p) && p.length === 2 && p.every(Number.isFinite);
  for (const s of spec.shapes ?? []) {
    if (!s || typeof s.id !== 'string' || !s.id || ids.has(s.id)) throw Error('도형 id 가 없거나 겹칩니다');
    ids.add(s.id);
    const valid = s.type === 'line' ? point(s.p1) && point(s.p2)
      : s.type === 'dim' ? point(s.p1) && point(s.p2) && point(s.at)
      : ['circle','arc'].includes(s.type) && point(s.c) && Number.isFinite(s.r) && s.r > 0
        && (s.type !== 'arc' || [s.start,s.sweep].every(Number.isFinite));
    if (!valid) throw Error(`도형 ${s.id} 의 모양을 지원하지 않습니다`);
    for (const k of ['label_expr','driving']) if (k in s && (typeof s[k] !== 'string' || !s[k].trim())) throw Error(`${s.id}.${k}: 빈 식`);
    if ('driving' in s && s.type !== 'dim') throw Error('구동 식은 치수에만 붙입니다');
  }
  return spec;
}
// 저장 op 는 기존 C1 set 하나. 미래 키를 포함한 본문은 전부 보존한다.
function setOp(region, spec) { check(spec); return {op:'kind', kind:'drawing', name:'set', region, spec:copy(spec)}; }
function controller(region, spec, save) {
  let current = copy(check(spec)), busy = false;
  return {
    get spec() { return copy(current); },
    get busy() { return busy; },
    load(value) { if (busy) throw Error('확정 응답 대기 중입니다'); current = copy(check(value)); },
    async place(next) {
      if (busy) throw Error('확정 응답 대기 중입니다');
      check(next);
      if (JSON.stringify(next) === JSON.stringify(current)) return false;
      if (!save) throw Error('도면 편집 연결 대기');
      const sent=copy(next);
      busy = true;
      try { const answer=await save(setOp(region,sent)); if(answer===false) throw Error('도면 저장 실패'); current = sent; return true; }
      finally { busy = false; }
    },
  };
}
const NS = 'http://www.w3.org/2000/svg';
function svg(document, spec, values = [], viewBox = null, sel = null) {
  check(spec);
  const make = (tag, attrs = {}, text) => {
    const e = document.createElementNS(NS,tag);
    for (const [k,v] of Object.entries(attrs)) e.setAttribute(k,String(v));
    if (text !== undefined) e.textContent = text;
    return e;
  };
  const drawing = make('svg',{xmlns:NS,role:'img','aria-label':'도면',width:'100%'});
  const points = [];
  const scalar = s => {
    if (s.c) { points.push([s.c[0]-s.r,s.c[1]-s.r],[s.c[0]+s.r,s.c[1]+s.r]); }
    else points.push(s.p1,s.p2,...(s.at ? [s.at] : []));
  };
  (spec.shapes ?? []).forEach(scalar);
  // 빈 도면의 작업 좌표 범위 [사용자 2026-11-09]. 실제 길이·계산 값에는 영향 없음.
  let bounds = viewBox;
  if (!bounds) {
    const xs=points.map(p=>p[0]), ys=points.map(p=>p[1]);
    const x=points.length ? Math.min(...xs) : 0, y=points.length ? Math.min(...ys) : 0;
    const w=points.length ? Math.max(...xs)-x : 100, h=points.length ? Math.max(...ys)-y : 60;
    const pad=Math.max(w,h,1)/10;
    bounds=[x-pad,y-pad,Math.max(w,1)+2*pad,Math.max(h,1)+2*pad];
    bounds[1]=-bounds[1]-bounds[3]; // D1 의 +Y 위쪽을 SVG 의 아래쪽 축에 맞춘다.
  }
  if(!bounds.every(Number.isFinite) || bounds[2]<=0 || bounds[3]<=0) throw Error('도면 범위를 표시할 수 없습니다');
  drawing.setAttribute('viewBox',bounds.join(' '));
  // SVG 는 화면에서 currentColor, 인쇄는 인쇄 문서의 글색을 따른다.
  const ink = {fill:'none',stroke:'currentColor','vector-effect':'non-scaling-stroke'};
  for (const s of spec.shapes ?? []) {
    const group=make('g',{'data-shape':s.id,transform:'scale(1,-1)',...(sel?.ids?.has(s.id) ? {color:'var(--primary)','stroke-width':2} : {})});
    const segment=(a,b)=>make('line',{...ink,x1:a[0],y1:a[1],x2:b[0],y2:b[1]});
    if (s.type==='line') group.append(segment(s.p1,s.p2));
    if (s.type==='circle') group.append(make('circle',{...ink,cx:s.c[0],cy:s.c[1],r:s.r}));
    if (s.type==='arc') {
      // 전체 원·음의 sweep 도 두 호로 표현해 SVG 의 같은 끝점 예외를 피한다.
      const sweep=Math.sign(s.sweep)*Math.min(Math.abs(s.sweep),360);
      const a=core.add(s.c,core.polar(s.r,s.start)), m=core.add(s.c,core.polar(s.r,s.start+sweep/2)), b=core.add(s.c,core.polar(s.r,s.start+sweep));
      const flag=sweep>=0?1:0;
      group.append(make('path',{...ink,d:`M ${a.join(' ')} A ${s.r} ${s.r} 0 0 ${flag} ${m.join(' ')} A ${s.r} ${s.r} 0 0 ${flag} ${b.join(' ')}`}));
    }
    let at=s.at || s.c || s.p2;
    if (s.type==='dim') {
      const d=core.sub(s.p2,s.p1), n=core.dist(s.p1,s.p2);
      const foot=n ? core.add(s.p1,core.mul(d,core.dot(core.sub(s.at,s.p1),d)/(n*n))) : s.p1;
      const offset=core.sub(s.at,foot), a=core.add(s.p1,offset), b=core.add(s.p2,offset);
      group.append(segment(s.p1,a),segment(s.p2,b),segment(a,b));
      at=core.mul(core.add(a,b),0.5);
    }
    const found=field=>values.find(v=>v.id===s.id && v.field===field);
    const shown=found('label_expr') || found('driving');
    const text=shown ? (shown.error || shown.text) : s.label_expr ? `${s.label_expr} (미평가)` : s.driving ? `${s.driving} (미평가)` : s.label ?? (s.type==='dim' ? String(core.dimValue(s)) : '');
    if (text) group.append(make('text',{x:at[0],y:-at[1],transform:'scale(1,-1)',fill:'currentColor','font-size':bounds[2]/40,'text-anchor':'middle'},text));
    drawing.append(group);
  }
  for (const m of sel?.marks ?? []) {
    const group=make('g',{transform:'scale(1,-1)'});
    group.append(make('circle',{cx:m.at[0],cy:m.at[1],r:m.r,fill:'var(--primary)',stroke:'none'}));
    drawing.append(group);
  }
  return drawing;
}
// 저장할 본문 = 저장된 spec(식·속성·구속 그대로) + 성공한 풀이(solved·under·redundant)의 좌표만. 화면·편집 바탕·인쇄·DXF(Rust shapes_with_solution)가 같은 규칙이다.
// 도형 객체를 통째로 덮어쓰지 않는다(식 `label_expr` 가 사라진다). 충돌·미수렴 풀이의 좌표와, 지금 저장 좌표에서 출발한 풀이가 아닌 낡은 결과(`from` 이 다름)는 얹지 않는다.
const SOLVED_FIELDS = ['p1', 'p2', 'c', 'r'];
const solvedSpec = (spec, result) => {
  const solve = result?.solve, out = solve?.shapes, own = spec.shapes ?? [];
  const aligned = list => Array.isArray(list) && list.length === own.length && list.every((x, i) => x.id === own[i].id);
  const fresh = !solve?.from || (aligned(solve.from) && solve.from.every((x, i) => SOLVED_FIELDS.every(f => JSON.stringify(x[f]) === JSON.stringify(own[i][f]))));
  if (!['solved', 'under', 'redundant'].includes(solve?.status) || !aligned(out) || !fresh) return spec;
  return {...spec, shapes: own.map((s, i) => ({...s, ...Object.fromEntries(SOLVED_FIELDS.filter(f => f in s).map(f => [f, out[i][f]]))}))};
};
// 영역 결과로 도면 영역이 보여 주는 그림 자료: 풀이 좌표를 얹은 본문과 라벨·구동 식 값(화면·인쇄·도면 위 그래프가 같이 쓴다).
const shown = (spec, result) => ({ spec: solvedSpec(spec, result), values: Array.isArray(result) ? result : result?.values || [] });
// 구속을 걸 수 있는 점 칸: 선·치수는 p1·p2, 원·호는 중심 c.
const handles = s => s.type === 'line' || s.type === 'dim' ? [['p1', s.p1], ['p2', s.p2]] : s.c ? [['c', s.c]] : [];
// 구동 치수를 단 치수의 두 끝이 도형의 점과 겹쳐 있으면 일치 구속으로 붙인다(구동 값이 도형을 움직이게).
const attachEnds = (spec, id) => {
  const C = B.constraints, dim = spec.shapes.find(x => x.id === id);
  let list = spec.constraints ?? [];
  for (const end of ['p1', 'p2']) {
    const ref = `${id}.${end}`;
    if (list.some(c => c.kind === 'coincident' && c.of?.includes(ref))) continue;
    for (const o of spec.shapes) {
      if (o.id === id || o.type === 'dim') continue;
      const slot = handles(o).find(([, q]) => core.dist(q, dim[end]) < 1e-6);
      if (slot) { list = C.addConstraint(list, 'coincident', [{ref, type: 'point'}, {ref: `${o.id}.${slot[0]}`, type: 'point'}]); break; }
    }
  }
  return list;
};

// context: {save(op):Promise, evaluate():Promise<[{id,field,text,error?}]>}.
// 앱(app.js makeRow)이 save 를 문서 편집 대기열(row.edit)에, evaluate 를 영역 결과(row.result.drawing.values)에 잇는다. 문맥이 없으면 읽기만 한다.
const canon = v => Array.isArray(v) ? `[${v.map(canon)}]` : v && typeof v === 'object' ? `{${Object.keys(v).sort().map(k => `${JSON.stringify(k)}:${canon(v[k])}`)}}` : JSON.stringify(v);
// 도형이 화면 범위 밖이면 범위를 도형에 맞춘다(범위 f 는 SVG 좌표 [x,y,w,h], 도형 y 는 위쪽이 +).
const inside = (spec, f) => (spec.shapes ?? []).every(s => (s.c ? [[s.c[0]-s.r,s.c[1]-s.r],[s.c[0]+s.r,s.c[1]+s.r]] : [s.p1,s.p2,...(s.at ? [s.at] : [])]).every(p => p[0]>=f[0] && p[0]<=f[0]+f[2] && -p[1]>=f[1] && -p[1]<=f[1]+f[3]));
function mount(document,parent,region,spec,context={}) {
  const state=controller(region,spec,context.save), modes=new core.DrawingModes();
  const box=document.createElement('div'), toolbar=document.createElement('div'), surface=document.createElement('div');
  const command=document.createElement('input'), status=document.createElement('output'), dyn=document.createElement('input');
  box.className='drawing'; toolbar.className='drawing-tools';
  toolbar.style.cssText='display:flex;flex-wrap:wrap;gap:var(--drawing-gap, .5em)';
  command.setAttribute('aria-label','도면 명령·좌표 입력'); command.placeholder='LINE · CIRCLE · ARC · DIMENSION';
  command.style.cssText='min-width:0;max-width:100%;min-height:var(--tap-min, 2.75em)';
  status.setAttribute('aria-live','polite'); surface.tabIndex=0; surface.setAttribute('aria-label','도면 작도 영역');
  surface.style.cssText='position:relative';
  dyn.setAttribute('aria-label','동적 입력(둘째 점부터 상대 좌표)'); dyn.hidden=true; dyn.className='drawing-dyn';
  dyn.style.cssText='position:absolute;width:9em;min-width:0;z-index:1;background:var(--bg);color:var(--text);border:1px solid var(--primary)';
  let store, session, values=[], drag=null, frame=[-10,-70,120,80], token=0, queued=null, result=null, sel=[], rev=0; // rev: 정본이 바뀐 횟수(끌기 응답이 늦게 와도 그 사이 되돌리기·다른 편집을 덮지 않게) // 빈 화면 작업 범위 [사용자 2026-11-09]
  const pick=document.createElement('select'), label=document.createElement('input'), driving=document.createElement('input'), apply=document.createElement('button');
  pick.setAttribute('aria-label','식 붙일 도형'); label.setAttribute('aria-label','라벨 식');driving.setAttribute('aria-label','구동 치수 식');
  label.placeholder='라벨 식';driving.placeholder='구동 치수 식';apply.textContent='식 적용';
  for(const e of [pick,label,driving,apply]) {e.disabled=!context.save;e.style.cssText='min-width:0;max-width:100%;min-height:var(--tap-min, 2.75em)';}
  const fields=()=>{const s=state.spec.shapes?.find(x=>x.id===pick.value);label.value=s?.label_expr || '';driving.value=s?.driving || '';driving.disabled=!context.save || s?.type!=='dim';};
  const choices=()=>{const id=pick.value;pick.replaceChildren();for(const s of state.spec.shapes ?? []) {const e=document.createElement('option');e.value=s.id;e.textContent=`${s.id} · ${s.type}`;pick.append(e);}if([...pick.options].some(x=>x.value===id))pick.value=id;fields();};
  pick.onchange=fields;
  const C=B.constraints, consbar=document.createElement('div'), valueInput=document.createElement('input'), consList=document.createElement('div');
  const diag=document.createElement('output'), names=document.createElement('output'), picked=document.createElement('div');
  consbar.className='drawing-cons';consbar.style.cssText=toolbar.style.cssText;consList.style.cssText=toolbar.style.cssText;
  diag.setAttribute('aria-live','polite');diag.style.cssText='display:block';names.style.cssText='display:block';
  valueInput.type='number';valueInput.min='0';valueInput.setAttribute('aria-label','구속 값(반지름)');valueInput.placeholder='반지름';valueInput.disabled=!context.save;
  valueInput.style.cssText='min-width:0;max-width:6em;min-height:var(--tap-min, 2.75em)';
  // 점 고르기·구속 걸기. 고른 항목은 도형 id("S1") 또는 점 칸("S1.p2"·"S3.c").
  const kindButtons=Object.entries(C.KINDS).map(([name,d])=>{
    const b=document.createElement('button');b.textContent=d.label;b.setAttribute('data-kind',name);b.style.cssText='min-height:var(--tap-min, 2.75em)';
    b.onclick=()=>{
      if(state.busy) return;
      try {
        const at=sel[0]?.type==='point' ? store.shapes.get(sel[0].ref.split('.')[0])?.[sel[0].ref.split('.')[1]] : undefined;
        const round=store.shapes.get(sel[0]?.ref)?.r;
        const typed=valueInput.value==='' ? round : Number(valueInput.value);
        const constraints=C.addConstraint(state.spec.constraints ?? [],name,sel,{value:typed,at});
        sel=[];valueInput.value='';
        commit(stage({constraints})).then(hydrate);
      } catch(e) {report(e);}
    };
    consbar.append(b);return [name,b];
  });
  consbar.append(valueInput,picked);
  const renderCons=()=>{
    sel=sel.filter(x=>store?.shapes.has(x.ref.split('.')[0]));
    const ok=new Set(C.applicable(sel));
    for(const [name,b] of kindButtons) b.disabled=!context.save || !ok.has(name);
    picked.textContent=sel.length ? `선택: ${sel.map(x=>x.ref).join(', ')}` : '선택 없음 — 도형·점을 눌러 고르세요';
    consList.replaceChildren(...(state.spec.constraints ?? []).filter(c=>c.id).map(c=>{
      const b=document.createElement('button');
      b.textContent=`${c.id} ${C.KINDS[c.kind]?.label ?? c.kind} ${(c.of ?? []).join('·')}${c.value!==undefined ? ` ${c.value}` : ''} ✕`;
      b.disabled=!context.save;b.setAttribute('aria-label',`구속 ${c.id} 지우기`);b.style.cssText='min-height:var(--tap-min, 2.75em)';
      b.onclick=()=>{if(!state.busy) commit(stage({constraints:C.removeConstraint(state.spec.constraints,c.id)})).then(hydrate);};
      return b;
    }));
  };
  const report=e=>{status.textContent=String(e?.message ?? e);};
  const shownSpec=()=>solvedSpec(state.spec,result);
  // 모든 편집(작도·끌기·식 적용·구속)이 저장할 본문을 만드는 한 곳: 화면이 보이는 도형(저장 식·속성 + 풀린 좌표)에 편집을 얹는다.
  const stage=(more={})=>({...state.spec,shapes:store.list().map(copy),...more});
  const hydrate=()=>{
    store=new core.Drawing();
    for (const s of shownSpec().shapes ?? []) {
      const {id,...shape}=s; store.shapes.set(id,Object.freeze(copy(shape)));
      const n=/^S(\d+)$/.exec(id); if(n) store.counter=Math.max(store.counter,Number(n[1]));
    }
    session=new core.Session(store);
  };
  // 입력 중인 도형의 고무줄 미리보기: 명령이 기다리는 다음 점이 p 일 때의 도형(만들 수 없으면 null).
  const rubber=p=>{
    if(!session.active || !session.points.length) return null;
    const pts=[...session.points,p], c=session.command;
    if(c==='line') return core.line(pts.at(-2),p);
    if(c==='circle') return core.dist(pts[0],p)>0 ? core.circle(pts[0],core.dist(pts[0],p)) : null;
    if(c==='arc') return pts.length===3 ? (core.dist(pts[0],pts[1])>0 ? core.arcFromPoints(...pts) : null) : core.line(pts[0],p);
    if(c==='dimension') return pts.length===3 ? core.dimension(...pts) : core.line(pts[0],p);
    return null;
  };
  const selView=()=>({
    ids:new Set(sel.filter(x=>x.type!=='point').map(x=>x.ref)),
    marks:sel.filter(x=>x.type==='point').flatMap(x=>{const [id,slot]=x.ref.split('.'),at=store.shapes.get(id)?.[slot];return at ? [{at,r:frame[2]/90}] : [];}),
  });
  const paint=(preview=shownSpec(),ghost=null)=>{
    const shown=ghost ? {...preview,shapes:[...(preview.shapes ?? []),{...ghost,id:'ghost'}]} : preview;
    const image=svg(document,shown,values,frame,selView());
    image.style.cssText='display:block;max-width:100%;background:var(--bg);color:var(--text);touch-action:none';
    surface.replaceChildren(image,dyn);
  };
  const syncDyn=()=>{dyn.hidden=!(modes.dynin && session.active && context.save);dyn.placeholder=session.prompt;};
  const refit=()=>{if(!inside(shownSpec(),frame)) frame=svg(document,shownSpec()).getAttribute('viewBox').split(' ').map(Number);};
  // 풀이 진단·내보낸 값 줄(구속이 걸린 도면에서만 진단을 보인다).
  const showDiag=r=>{
    if(!r?.constrained) {diag.textContent='';return;}
    const d=C.diagnosisText(r);
    diag.textContent=d.text+(d.partial.length ? ` · 부족 구속 값: ${d.partial.join(', ')}` : '');
    diag.setAttribute('data-level',d.level);diag.style.color=d.level==='ok' ? 'var(--ok-ink)' : d.level==='warn' ? 'var(--warn-ink)' : 'var(--error-ink)';
  };
  const showNames=r=>{names.textContent=(r?.names ?? []).map(n=>`${n.name} = ${n.error || n.text}${n.partial ? ' (부족 구속)' : ''}${n.stale ? ' (이전 값)' : ''}`).join(' · ');};
  const refresh=async()=>{
    const mine=++token;
    if(!context.evaluate) return;
    try {
      const next=await context.evaluate();
      if(mine!==token) return;
      values=next;result=context.report?.() ?? null;
      // 문서 재계산이 풀어 낸 좌표를 편집 바탕으로 삼는다(명령·끌기 중이 아닐 때만 — 입력 중 세션을 끊지 않는다).
      if(!session.active && !drag && !state.busy && canon(shownSpec().shapes ?? [])!==canon(store.list())) hydrate();
      refit();paint();showDiag(result?.solve);showNames(result);renderCons();
    } catch(e) {if(mine===token) report(e);}
  };
  // 정본이 우리 저장의 되돌림(같은 내용)이면 세션·끌기를 건드리지 않는다. 다른 내용(되돌리기·다른 경로 편집)일 때만 다시 만든다.
  const adopt=next=>{if(canon(next)!==canon(state.spec)) {rev++;state.load(next);hydrate();choices();refit();renderCons();}};
  const commit=async next=>{
    try { if(await state.place(next)) {rev++;status.textContent='도면 저장됨'; choices(); refit(); await refresh();} }
    catch(e) {report(e); hydrate();}
    if(queued) {const next=queued;queued=null;adopt(next);}
    paint();syncDyn();
  };
  const feed=async input=>{
    if(state.busy || !context.save) return;
    const before=JSON.stringify(store.list());
    session.feed(input);
    status.textContent=session.message || session.prompt;
    syncDyn();
    if(before!==JSON.stringify(store.list())) await commit(stage());
  };
  for(const [label,name] of [['선','LINE'],['원','CIRCLE'],['호','ARC'],['치수','DIMENSION']]) {
    const b=document.createElement('button'); b.textContent=label; b.disabled=!context.save;
    b.style.cssText='min-height:var(--tap-min, 2.75em);min-width:var(--tap-min, 2.75em)';
    b.onclick=()=>{if(state.busy)return;session.cancel();feed(name);surface.focus();}; toolbar.append(b);
  }
  command.disabled=!context.save;
  command.onkeydown=e=>{
    if(isImeKeyEvent(e)) return;
    if(e.key==='Enter') {e.preventDefault();e.stopPropagation();const text=command.value;command.value='';feed(text);}
  };
  // 동적 입력: 명령줄과 같은 feed 하나를 쓰되 둘째 점부터 상대 좌표가 기본이다(@ 없이 20,30).
  dyn.onkeydown=e=>{
    if(isImeKeyEvent(e)) return;
    if(e.key==='Enter') {
      e.preventDefault();e.stopPropagation();
      const text=dyn.value;dyn.value='';
      session.relativeDefault=true;const done=feed(text);session.relativeDefault=false; // feed 는 첫 await 전에 입력을 읽는다
      done.then(()=>surface.focus());
    }
  };
  const raw=e=>{
    const r=surface.getBoundingClientRect();
    // SVG preserveAspectRatio 에 따른 여백을 제거한다.
    const k=Math.min(r.width/frame[2],r.height/frame[3]);
    return [frame[0]+(e.clientX-r.left-(r.width-frame[2]*k)/2)/k,-(frame[1]+(e.clientY-r.top-(r.height-frame[3]*k)/2)/k)];
  };
  const resolved=e=>{
    const r=surface.getBoundingClientRect(), aperture=frame[2]/Math.max(r.width,1)*8; // 화면 적중 여유 [사용자 2026-11-09]
    // 시작 객체 스냅 END(1) [사용자 2026-11-09], 길이 값은 만들지 않는다.
    const p=core.resolvePointer(raw(e),{shapes:store.list(),base:session.lastPoint,aperture,modes:{osnap:modes.osnap?(state.spec.snap?.osnap ?? 1):0,ortho:modes.ortho,polar:modes.polar,grid:modes.gridsnap?gridUnit(state.spec.snap?.grid):null,shiftInvert:e.shiftKey}});
    if(p.angle!==undefined) session.trackAngle=p.angle;
    return p;
  };
  const near=(p,tol)=>{
    let best=null;
    for(const o of store.list()) for(const [slot,q] of handles(o)) {const d=core.dist(p,q);if(d<=tol && (!best || d<best.d)) best={ref:`${o.id}.${slot}`,type:'point',d};}
    return best;
  };
  const toggle=item=>{const i=sel.findIndex(x=>x.ref===item.ref);if(i>=0) sel.splice(i,1);else sel.push({ref:item.ref,type:item.type});renderCons();paint();};
  // 점 끌기: 풀이 명령 drag 를 부를 때마다 직전 해(d.next)를 넘겨 이어 푼다(warm start). 풀리지 않으면 마지막 해 그대로.
  const solveDrag=(d,target)=>{
    d.wanted=target;
    if(d.running) return;
    d.running=(async()=>{
      try {
        while(d.wanted) {
          const t=d.wanted;d.wanted=null;
          const r=await context.call('drag',{spec:d.next,driving:result?.solve?.driving ?? {},ref:d.point,target:t});
          if(rev!==d.rev) {d.wanted=null;break;} // 응답을 기다린 사이 정본이 바뀌었다(되돌리기·다른 편집): 이 끌기는 낡았다
          if(['solved','under','redundant'].includes(r.status)) d.next={...d.next,shapes:r.shapes};
          showDiag(r);paint(d.next);
        }
      } catch(e) {report(e);}
      d.running=null;
    })();
  };
  surface.onpointerdown=e=>{
    if(e.button!==0 || state.busy || !context.save) return;
    e.preventDefault(); surface.focus();
    if(session.active) {feed({point:resolved(e).point});return;}
    const r=surface.getBoundingClientRect(), pt=near(raw(e),frame[2]/Math.max(r.width,1)*10);
    const id=pt ? pt.ref.split('.')[0] : e.target.closest?.('[data-shape]')?.getAttribute('data-shape');
    if(!id) {sel=[];renderCons();paint();return;}
    const item=pt ?? {ref:id,type:store.shapes.get(id)?.type};
    drag={id,item,point:pt?.ref ?? null,from:raw(e),x:e.clientX,y:e.clientY,moved:false,rev,base:stage()};
    drag.next=copy(drag.base);
    surface.setPointerCapture(e.pointerId);
  };
  surface.onpointermove=e=>{
    if(!drag) {
      if(!session.active) return;
      const p=resolved(e), r=surface.getBoundingClientRect();
      dyn.style.left=`${e.clientX-r.left+14}px`;dyn.style.top=`${e.clientY-r.top+14}px`;
      status.textContent=`${session.prompt}${p.by && p.by!=='none' ? ` · ${p.by}` : ''}`;
      paint(undefined,rubber(p.point));syncDyn();
      return;
    }
    if(!drag.moved) {if(Math.hypot(e.clientX-drag.x,e.clientY-drag.y)<4) return;drag.moved=true;}
    if(drag.point && context.call && (state.spec.constraints ?? []).some(c=>c.id)) {solveDrag(drag,raw(e));return;}
    const delta=core.sub(raw(e),drag.from), next=copy(drag.base);
    const s=next.shapes.find(x=>x.id===drag.id);
    for(const k of ['p1','p2','c','at']) if(s[k]) s[k]=core.add(s[k],delta);
    drag.next=next;paint(next);
  };
  // 누르고 움직이지 않았으면 고르기(구속 걸 대상), 움직였으면 놓을 때 op 하나로 확정한다.
  surface.onpointerup=async()=>{
    if(!drag) return;
    const d=drag;drag=null;
    if(!d.moved) {toggle(d.item);return;}
    if(d.running) await d.running;
    if(rev!==d.rev) {hydrate();paint();return;} // 낡은 끌기는 저장하지 않는다 — 그 사이의 되돌리기를 덮지 않는다
    commit(d.next).then(hydrate);
  };
  surface.onpointercancel=()=>{drag=null;paint();};
  box.onkeydown=e=>{
    if(isImeKeyEvent(e)) return;
    const k=core.handleKey(e,modes,{drawingFocus:true,commandActive:session.active,hasSelection:!!drag});
    if(!k.handled) {
      // 작도 영역에서 글자를 치면 동적 입력칸으로 넘긴다(그 글자가 칸에 들어간다). Enter·Space 는 명령 끝.
      if(e.target===surface && session.active) {
        if(e.key==='Enter' || e.key===' ') {e.preventDefault();feed('');}
        else if(modes.dynin && e.key.length===1 && !e.ctrlKey && !e.altKey && !e.metaKey) {dyn.hidden=false;dyn.focus();}
      }
      return;
    }
    e.preventDefault();e.stopPropagation();
    if(k.action==='cancel'||k.action==='clear-selection'){session.cancel();drag=null;paint();}
    status.textContent=`${k.action}: ${k.action in modes ? modes[k.action] : session.prompt}`;
    syncDyn();
  };
  apply.onclick=()=>{if(state.busy)return;const next=stage(),s=next.shapes.find(x=>x.id===pick.value);if(!s)return;
    for(const [k,v] of [['label_expr',label.value],['driving',driving.value]]) {if(v.trim())s[k]=v.trim();else delete s[k];}
    if(s.type==='dim' && s.driving) next.constraints=attachEnds(next,s.id);
    commit(next).then(hydrate);
  };
  toolbar.append(command,pick,label,driving,apply);box.append(toolbar,surface,status,diag,names,consbar,consList);parent.append(box);
  hydrate();choices();renderCons();if(state.spec.shapes?.length) frame=svg(document,state.spec).getAttribute('viewBox').split(' ').map(Number);paint();refresh();
  if(!context.save) status.textContent='도면 편집 연결 대기 — 문서 어댑터 필요';
  return {
    state, feed, box, surface, dyn, command,
    get selection(){return sel.map(x=>x.ref);},
    update(next){check(next);if(state.busy){queued=copy(next);return;}adopt(next);paint();refresh();},
    setValues(next){values=next;paint();},
    fit(){const image=svg(document,shownSpec(),values);frame=image.getAttribute('viewBox').split(' ').map(Number);paint();},
  };
}
function register(kinds) {
  kinds.register('drawing',{
    order:60,label:'도면', // 넣기 메뉴 항목('도면 영역 더하기')은 판 5단계(보드-설계 15.1)에서 걷었다 — 도면은 판으로 가져오지 않는다. 옛 문서의 도면 영역을 읽는 그림(print)·풀이 길만 남는다.
    
    draw(row) {
      try { check(row.view.spec || {}); }
      catch { return false; }
      row.mode='drawing';
      row.drawing=mount(row.body.ownerDocument || root.document,row.body,row.view.id,row.view.spec || {},row.drawingContext);
    },
    // 앱이 새 저장 값·새 결과를 줄 때마다(확정·되돌리기·재계산) 칸·라벨을 맞춘다. 이 화면이 못 읽는 본문은 그대로 둔다.
    update(row) {
      try { row.drawing?.update(row.view.spec || {}); } catch (e) { void e; }
    },
    print(document,region,ctx={}) {
      const row=document.createElement('div');row.className='pregion drawing';
      const v=shown(region.spec || {},ctx.results?.[region.id]?.drawing);
      row.append(svg(document,v.spec,v.values));return row;
    },
  });
}
const api={core,check,setOp,controller,svg,shown,mount,register};
if(typeof module==='object' && module.exports) module.exports=api;
else {root.padDrawing=api;if(root.padKinds)register(root.padKinds);}
})(typeof window==='undefined'?globalThis:window);
