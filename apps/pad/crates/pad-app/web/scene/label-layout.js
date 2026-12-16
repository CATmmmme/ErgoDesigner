// 원본: OdysseySelector 2973f202 webapp/scene/label-layout.js — 내용 그대로
// 라벨 자리 찾기(순수 함수). 화면 좌표(px)만 다룬다 — 서로·화면 끝과 겹치지 않는 자리를 앵커 가까이에서 찾고,
// 앵커에서 멀어지면 지시선이 필요하다고 알려 준다. 깜빡이지 않도록 지난번 자리를 먼저 시험한다(이력).
//
// items : [{ id, ax, ay, w, h, priority?, prev?: {dx, dy} }]   ax·ay = 앵커의 화면 좌표, w·h = 라벨 크기, prev = 지난 오프셋
// bounds: { w, h }                       gap: 라벨 사이 간격, edge: 화면 끝 여백, leaderMin: 지시선이 생기는 최소 떨어짐
// 돌려주는 것: Map(id → { x, y, w, h, dx, dy, leader, overlap, shrunk })
//   x·y = 왼쪽 위, w·h = 놓은 크기(화면 안쪽 칸보다 큰 라벨은 줄인다 - shrunk, 호출부가 말줄임으로 맞춘다), dx·dy = 앵커→라벨 중심 오프셋
//   overlap = 다른 라벨과 겹치지 않는 자리가 정말 없을 때만 참(학술 E6: 빈 자리가 있으면 반드시 찾는다 - 모서리 후보 전수 탐색)
// 간격 gap 은 두 라벨 사이 최소 거리다(왼쪽·오른쪽, 위·아래 모두 같게).

const ANGLES = [-90, 90, 0, 180, -45, -135, 45, 135];       // 위·아래·오른쪽·왼쪽·대각선 순서로 시험(위가 가장 읽기 좋다)
const RINGS = 14;
const EPS = 1e-6;                                           // 간격만큼 딱 붙인 자리를 부동소수 오차로 겹침이라 세지 않게

function overlapArea(a, b, gap) {
  const w = Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x) + gap;
  const h = Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y) + gap;
  return w > EPS && h > EPS ? w * h : 0;
}

function pointInside(px, py, r, pad) {
  return px >= r.x - pad && px <= r.x + r.w + pad && py >= r.y - pad && py <= r.y + r.h + pad;
}

export function layoutLabels(items, bounds, opts = {}) {
  const gap = opts.gap ?? 6;
  const edge = opts.edge ?? 6;
  const leaderMin = opts.leaderMin ?? 18;
  const obstacles = opts.obstacles || [];
  const innerW = Math.max(1, bounds.w - 2 * edge);
  const innerH = Math.max(1, bounds.h - 2 * edge);
  const order = [...items].sort((a, b) => (b.priority ?? 0) - (a.priority ?? 0));
  const placed = [];
  const out = new Map();

  for (const it of order) {
    const w = Math.min(it.w, innerW), h = Math.min(it.h, innerH);            // E7: 칸보다 큰 라벨은 칸 안쪽 크기로 줄인다
    const shrunk = w < it.w || h < it.h;
    const clampRect = (x, y) => ({
      x: Math.min(Math.max(x, edge), bounds.w - edge - w),
      y: Math.min(Math.max(y, edge), bounds.h - edge - h),
      w, h,
    });
    const evaluate = (r, isPrev) => {
      let ov = 0;
      for (const p of placed) { ov += overlapArea(r, p, gap); }
      let soft = 0;
      for (const o of obstacles) { soft += overlapArea(r, o, 0); }          // 누르는 고리 같은 고정 물체는 덮지 않는다(약한 벌점)
      let cover = 0;                                                         // 다른 라벨의 앵커(치수선 한가운데)를 덮지 않는다
      for (const o of items) { if (o !== it && pointInside(o.ax, o.ay, r, 2)) { cover += 1; } }
      const far = Math.hypot(r.x + r.w / 2 - it.ax, r.y + r.h / 2 - it.ay);
      // 라벨끼리 겹치지 않는 자리가 겹치는 자리보다 늘 먼저다(E6: 지난 자리의 아주 작은 겹침이 빈 자리를 이기지 못하게)
      const cost = (ov > 0 ? 1e9 + ov * 100 : 0) + soft * 60 + cover * 400 + far * (isPrev ? 0.4 : 0.5);
      return { cost, ov, r };
    };
    let best = null;
    const consider = (x, y, isPrev) => {
      const c = evaluate(clampRect(x, y), isPrev);
      if (!best || c.cost < best.cost - 1e-9) { best = c; }
    };

    if (it.prev) { consider(it.ax + it.prev.dx - w / 2, it.ay + it.prev.dy - h / 2, true); }
    for (let k = 0; k < RINGS; k++) {
      const stepX = k * (w * 0.35 + gap);
      const stepY = k * (h * 0.7 + gap);
      for (const deg of ANGLES) {
        const a = (deg * Math.PI) / 180;
        const dx = Math.cos(a) * (w / 2 + gap + stepX) * (Math.abs(Math.cos(a)) < 0.01 ? 0 : 1);
        const dy = Math.sin(a) * (h / 2 + gap + stepY) * (Math.abs(Math.sin(a)) < 0.01 ? 0 : 1);
        consider(it.ax + dx - w / 2, it.ay + dy - h / 2, false);
      }
    }
    if (best.ov > 0) {                                                       // 고리 후보로 못 찾았으면: 놓인 라벨 가장자리에 붙인 자리를 모두 시험(빈 자리가 있으면 여기서 반드시 나온다)
      const xs = new Set([edge, bounds.w - edge - w]);
      const ys = new Set([edge, bounds.h - edge - h]);
      for (const p of placed) { xs.add(p.x + p.w + gap); xs.add(p.x - gap - w); ys.add(p.y + p.h + gap); ys.add(p.y - gap - h); }
      for (const x of xs) {
        for (const y of ys) {
          const r = clampRect(x, y);
          if (placed.some((p) => overlapArea(r, p, gap) > 0)) { continue; }      // 여기서는 겹치지 않는 자리만 본다(빠른 걸러내기)
          consider(x, y, false);
        }
      }
    }
    placed.push(best.r);
    const cx = Math.min(Math.max(it.ax, best.r.x), best.r.x + best.r.w);
    const cy = Math.min(Math.max(it.ay, best.r.y), best.r.y + best.r.h);
    const dist = Math.hypot(it.ax - cx, it.ay - cy);
    out.set(it.id, {
      x: best.r.x, y: best.r.y, w, h, dx: best.r.x + w / 2 - it.ax, dy: best.r.y + h / 2 - it.ay,
      leader: dist > leaderMin, overlap: best.ov > 0, shrunk,
    });
  }
  return out;
}

/** 검사용: 사각형들끼리 겹치는 쌍의 수(간격 gap 안쪽도 겹침으로 센다). */
export function countOverlaps(rects, gap = 0) {
  let n = 0;
  for (let i = 0; i < rects.length; i++) { for (let j = i + 1; j < rects.length; j++) { if (overlapArea(rects[i], rects[j], gap) > 0) { n++; } } }
  return n;
}
