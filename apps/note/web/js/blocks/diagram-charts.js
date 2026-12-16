// 도식 배치(순수, DOM 없음): 타임라인·트리(조직도·mindmap)·레이어 스택·사분면·스윔레인·원·막대.
// 규칙 출처: diagram-design 2.6.98(MIT, Cathryn Lavery) type-timeline/tree/org-chart/layers/quadrant/swimlane/bar.md —
// 코드는 옮기지 않고 규칙만 옮겼다(정직한 시간 눈금, 위아래 번갈아 이름표, 버스 연결선, 한 가지 강조색, 바닥 범례 띠 등).
import { I, textW, wrap, lineH, roleFor, r4, g4, rd, roundPath, overlap, nameBlockH, nameItems, labelSize, maskedLabel } from "./diagram-geom.js";
import { PAD, titleItems, placeLabel } from "./diagram-layout.js";

const topOf = (d) => PAD + (d.title ? 48 : 0);
const maxW = (lines, role) => Math.max(0, ...lines.map((l) => textW(l, roleFor(l, role))));
const keepFocal = (list, n, notes, what) => {
  const f = list.filter((x) => x.focal);
  if (f.length > n) { notes.push(`${what} 강조(!)는 ${n === 1 ? "한" : "두"} 곳까지만 칠해요`); f.slice(n).forEach((x) => { x.focal = false; }); }
};

// ---------- 타임라인 ----------
function timeValue(s) {
  const t = String(s).trim();
  let m = /^(\d{4})(?:[-./](\d{1,2})(?:[-./](\d{1,2}))?)?$/.exec(t);
  if (m) return { v: Date.UTC(Number(m[1]), m[2] ? Number(m[2]) - 1 : 0, m[3] ? Number(m[3]) : 1) / 864e5, date: true };
  m = /^-?\d+(?:\.\d+)?$/.exec(t);
  if (m) return { v: Number(t), date: false };
  return null;
}

export function layoutTimeline(d) {
  const ev = d.events;
  keepFocal(ev, 2, d.notes, "타임라인");
  const vals = ev.map((e) => timeValue(e.when));
  const honest = ev.length > 1 && vals.every(Boolean) && vals.every((v) => v.date === vals[0].date);
  const blocks = ev.map((e) => {
    const nameRole = e.focal ? "name14" : "name";
    const lines = wrap(e.name, nameRole, 136, 2);
    const whenRole = roleFor(e.when, "eyebrow");
    const subRole = e.sub ? roleFor(e.sub, "sub") : "sub";
    const w = r4(Math.max(textW(e.when, whenRole), maxW(lines, nameRole), e.sub ? textW(e.sub, subRole) : 0) + 8);
    const h = r4((whenRole === "ko" ? 16 : 12) + 4 + lines.length * lineH(nameRole) + (e.sub ? (subRole === "ko" ? 16 : 13) : 0));
    return { e, lines, nameRole, whenRole, subRole, w, h };
  });
  const minGap = 112;
  let W = Math.max(560, ev.length * minGap);
  let xs;
  if (honest) {
    const lo = Math.min(...vals.map((v) => v.v)), hi = Math.max(...vals.map((v) => v.v));
    xs = vals.map((v) => (hi > lo ? ((v.v - lo) / (hi - lo)) * W : W / 2));
  } else {
    xs = ev.map((_, i) => (ev.length > 1 ? (i / (ev.length - 1)) * W : W / 2));
    if (vals.some(Boolean) && !vals.every(Boolean)) d.notes.push("때(날짜·숫자)가 섞여 있어 같은 간격으로 놓았어요");
  }
  const left = PAD + Math.max(blocks.length ? blocks[0].w / 2 : 0, 24);
  xs = xs.map((x) => g4(left + x));
  // 위아래 번갈아, 같은 쪽에서 부딪치면 한 단 더 멀리
  const tiers = { up: [], down: [] };
  const TIER = Math.max(48, ...blocks.map((b) => b.h + 12));
  blocks.forEach((b, i) => {
    b.side = i % 2 === 0 ? "up" : "down";
    const lo = xs[i] - b.w / 2, hi = xs[i] + b.w / 2;
    const T = tiers[b.side];
    let t = T.findIndex((end) => end + 12 <= lo);
    if (t < 0) { t = T.length; T.push(hi); } else T[t] = hi;
    b.tier = t;
  });
  const upH = tiers.up.length * TIER, downH = tiers.down.length * TIER;
  const top = topOf(d);
  const axisY = g4(top + upH + 24);
  const items = [...titleItems(d)];
  const x0 = xs.length ? Math.min(...xs) - 24 : PAD, x1 = xs.length ? Math.max(...xs) + 24 : PAD + W;
  items.push(I.line(x0, axisY, x1, axisY, "dg-base"));
  const dots = [], labels = [];
  blocks.forEach((b, i) => {
    const x = xs[i];
    const r = b.e.focal ? 6 : 4;
    const near = 16 + b.tier * TIER;
    const by = b.side === "up" ? axisY - near - b.h : axisY + near + (honest ? 4 : 0);
    items.push(I.line(x, b.side === "up" ? axisY - r - 2 : axisY + r + 2, x, b.side === "up" ? by + b.h + 2 : by - 2, "dg-drop"));
    dots.push(I.circle(x, axisY, r, "dg-dot" + (b.e.focal ? " is-accent" : " is-muted")));
    let yy = by;
    const wh = b.whenRole === "ko" ? 16 : 12;
    labels.push(I.text(x, yy + wh / 2, [b.e.when], b.whenRole, b.e.focal ? "is-accent" : "is-muted"));
    yy += wh + 4;
    const lh = lineH(b.nameRole);
    labels.push(I.text(x, yy + (b.lines.length * lh) / 2, b.lines, b.nameRole));
    yy += b.lines.length * lh;
    if (b.e.sub) labels.push(I.text(x, yy + 6.5, [b.e.sub], b.subRole, "is-muted"));
  });
  const width = r4(Math.max(x1 + PAD, ...blocks.map((b, i) => xs[i] + b.w / 2 + PAD)));
  const height = r4(axisY + 24 + downH + PAD);
  if (ev.length > 12) d.notes.push(`사건 ${ev.length}개 — 많으면 나눠 그리는 게 읽기 쉬워요`);
  return { width, height, items: [...items, ...dots, ...labels] };
}

// ---------- 트리·조직도·mindmap ----------
export function layoutTree(d) {
  const horiz = d.variant === "mindmap";
  const all = [];
  let cut = false;
  const walk = (n, depth) => { n.depth = depth; if (depth >= 3 && n.children.length) { cut = true; n.children = []; } all.push(n); n.children.forEach((c) => walk(c, depth + 1)); };
  d.roots.forEach((r) => walk(r, 0));
  if (cut) d.notes.push("깊이는 4단까지만 그려요 — 더 깊은 칸은 뺐어요");
  if (all.some((n) => n.children.length > 5)) d.notes.push("한 칸 아래가 5개를 넘으면 묶음 칸을 두는 게 읽기 쉬워요");
  keepFocal(all, 1, d.notes, "트리");
  const textMax = Math.max(0, ...all.map((n) => Math.max(...wrap(n.name, "name", 148, 2).map((l) => textW(l, "name")), n.sub ? textW(n.sub, roleFor(n.sub, "sub")) : 0)));
  const BW = Math.min(180, Math.max(120, r4(textMax + 32)));
  const sz = all.map((n) => { const lines = wrap(n.name, "name", BW - 24, 2); return { lines, h: nameBlockH(lines, n.sub, "name") }; });
  all.forEach((n, i) => { n._lines = sz[i].lines; });
  const BH = Math.max(40, r4(Math.max(...sz.map((s) => s.h)) + 20));
  const cs = horiz ? BH : BW, ms = horiz ? BW : BH; // 교차축·주축 크기
  const SIB = horiz ? 16 : 24, LEVEL = horiz ? 64 : 56;
  let cursor = 0;
  const place = (n) => {
    if (!n.children.length) { n.cx = cursor + cs / 2; cursor += cs + SIB; return; }
    n.children.forEach(place);
    n.cx = (n.children[0].cx + n.children[n.children.length - 1].cx) / 2;
  };
  d.roots.forEach((r) => { place(r); cursor += SIB; });
  const top = topOf(d);
  const depthMax = Math.max(0, ...all.map((n) => n.depth));
  const tf = (c, m) => (horiz ? [PAD + m, top + c] : [PAD + c, top + m]);
  const mainOf = (depth) => depth * (ms + LEVEL);
  const lines = [], nodes = [];
  for (const n of all) {
    const m0 = mainOf(n.depth);
    const [x, y] = tf(n.cx - cs / 2, m0);
    const w = horiz ? ms : cs, h = horiz ? cs : ms;
    const treat = n.focal ? "is-focal" : n.optional ? "is-opt" : n.children.length || n.depth === 0 ? "is-node" : "is-store";
    nodes.push({ k: "g", c: "dg-n", nid: n._key, items: [I.rect(x, y, w, h, 6, "dg-under"), I.rect(x, y, w, h, 6, "dg-box " + treat), ...nameItems(x + w / 2, y + h / 2, n._lines, n.sub, "name")] });
    if (!n.children.length) continue;
    const bus = m0 + ms + LEVEL / 2;
    lines.push(I.line(...tf(n.cx, m0 + ms), ...tf(n.cx, bus), "dg-tree"));
    const c0 = n.children[0].cx, c1 = n.children[n.children.length - 1].cx;
    if (n.children.length > 1 || Math.abs(c0 - n.cx) > 0.5) lines.push(I.line(...tf(Math.min(c0, n.cx), bus), ...tf(Math.max(c1, n.cx), bus), "dg-tree"));
    for (const c of n.children) lines.push(I.line(...tf(c.cx, bus), ...tf(c.cx, mainOf(c.depth)), "dg-tree"));
  }
  const crossMax = Math.max(cs, ...all.map((n) => n.cx + cs / 2));
  const mainMax = mainOf(depthMax) + ms;
  const [W, H] = horiz ? [mainMax, crossMax] : [crossMax, mainMax];
  return { width: r4(PAD * 2 + W), height: r4(top + H + PAD), items: [...titleItems(d), ...lines, ...nodes] };
}

// ---------- 레이어 스택 ----------
export function layoutLayers(d) {
  const L = d.layers;
  keepFocal(L, 1, d.notes, "레이어");
  const tagW = r4(Math.max(48, ...L.map((l) => textW(l.tag, roleFor(l.tag, "eyebrow")))) + 24);
  const rows = L.map((l) => ({ l, lines: wrap(l.name, "name16", 280, 2), note: wrap(l.note, roleFor(l.note, "sub"), 220, 2) }));
  const nameW = Math.max(160, ...rows.map((r) => maxW(r.lines, "name16")));
  const noteW = Math.max(0, ...rows.map((r) => maxW(r.note, "sub")));
  const W = Math.max(560, r4(tagW + nameW + 48 + noteW + 32));
  const arrowM = d.up || d.down ? 40 : 0;
  const top = topOf(d) + (d.up ? 24 : 0);
  const x = PAD + arrowM;
  const items = [...titleItems(d)];
  const bands = [], deco = [];
  let y = top;
  const ys = [];
  for (const r of rows) {
    const h = Math.max(64, r4(r.lines.length * lineH("name16") + 32));
    ys.push({ y, h, r });
    y += h;
  }
  const H = y - top;
  bands.push(I.rect(x, top, W, H, 6, "dg-under"), I.rect(x, top, W, H, 6, "dg-stack"));
  ys.forEach(({ y: yy, h, r }, i) => {
    if (r.l.focal) bands.push(I.rect(x, yy, W, h, i === 0 || i === ys.length - 1 ? 6 : 0, "dg-box is-focal"));
    if (i > 0) deco.push(I.line(x, yy, x + W, yy, "dg-rule"));
    const cy = yy + h / 2;
    deco.push(I.text(x + 16, cy, [r.l.tag], roleFor(r.l.tag, "eyebrow"), r.l.focal ? "is-accent" : "is-muted", "start"));
    deco.push(I.text(x + tagW + 8, cy, r.lines, "name16", "", "start"));
    if (r.note.length) deco.push(I.text(x + W - 16, cy, r.note, roleFor(r.l.note, "sub"), "is-muted", "end"));
  });
  if (d.up || d.down) {
    const ax = PAD + 12;
    deco.push(I.line(ax, d.down ? top + 8 : top + H - 8, ax, d.down && !d.up ? top + H - 8 : top + 8, "dg-edge", d.up ? "arrow" : "arrow"));
    if (d.up && d.down) deco.push(I.line(ax, top + H / 2, ax, top + H - 8, "dg-edge", "arrow"));
    if (d.up) deco.push(I.text(PAD, top - 12, ["↑ " + d.up], roleFor(d.up, "eyebrow"), "is-muted", "start"));
    if (d.down) deco.push(I.text(PAD, top + H + 16, ["↓ " + d.down], roleFor(d.down, "eyebrow"), "is-muted", "start"));
  }
  if (L.length > 6) d.notes.push(`레이어 ${L.length}개 — 4~6개가 읽기 쉬워요`);
  return { width: r4(x + W + PAD), height: r4(top + H + (d.down ? 28 : 0) + PAD), items: [...items, ...bands, ...deco] };
}

// ---------- 사분면 ----------
export function layoutQuadrant(d) {
  keepFocal(d.points, 2, d.notes, "사분면");
  const S = 400;
  const tipRole = (t) => roleFor(t, "lab");
  const leftM = d.x[0] ? r4(textW(d.x[0], tipRole(d.x[0])) + 16) : 8;
  const rightM = d.x[1] ? r4(textW(d.x[1], tipRole(d.x[1])) + 16) : 8;
  const L = PAD + Math.max(leftM, 8), T = topOf(d) + (d.y[1] ? 24 : 8);
  const cx = L + S / 2, cy = T + S / 2;
  const items = [...titleItems(d)];
  const grid = [I.rect(L, T, S, S, 4, "dg-plot"), I.line(L, cy, L + S, cy, "dg-axis", "arrow"), I.line(cx, T + S, cx, T, "dg-axis", "arrow")];
  if (d.x[0]) grid.push(I.text(L - 8, cy, [d.x[0]], tipRole(d.x[0]), "is-muted", "end"));
  if (d.x[1]) grid.push(I.text(L + S + 8, cy, [d.x[1]], tipRole(d.x[1]), "is-muted", "start"));
  if (d.y[1]) grid.push(I.text(cx, T - 12, [d.y[1]], tipRole(d.y[1]), "is-muted"));
  if (d.y[0]) grid.push(I.text(cx, T + S + 14, [d.y[0]], tipRole(d.y[0]), "is-muted"));
  // 1 오른쪽 위 · 2 왼쪽 위 · 3 왼쪽 아래 · 4 오른쪽 아래(Mermaid 와 같은 번호)
  const corners = [[L + S - 12, T + 16, "end"], [L + 12, T + 16, "start"], [L + 12, T + S - 16, "start"], [L + S - 12, T + S - 16, "end"]];
  const placed = [];
  d.names.forEach((nm, i) => {
    if (!nm) return;
    const [x, y, a] = corners[i];
    const role = roleFor(nm, "eyebrow");
    grid.push(I.text(x, y, [nm], role, "is-muted", a));
    const w = textW(nm, role);
    placed.push({ x: a === "end" ? x - w : x, y: y - 8, w, h: 16 });
  });
  const pts = d.points.map((p) => ({ p, x: L + p.x * S, y: T + (1 - p.y) * S, r: p.focal ? 6 : 4 }));
  const dots = [], labels = [];
  const axisBoxes = [{ x: L, y: cy - 1, w: S, h: 2 }, { x: cx - 1, y: T, w: 2, h: S }];
  for (const q of pts) placed.push({ x: q.x - q.r - 2, y: q.y - q.r - 2, w: q.r * 2 + 4, h: q.r * 2 + 4 });
  for (const q of pts) {
    dots.push({ ...I.circle(q.x, q.y, q.r, "dg-dot" + (q.p.focal ? " is-accent" : "")), nid: "p" + d.points.indexOf(q.p) });
    const role = "small";
    const w = textW(q.p.name, role), h = 16;
    const cands = [[q.x + q.r + 6, q.y - h / 2, "start"], [q.x - q.r - 6 - w, q.y - h / 2, "start"], [q.x - w / 2, q.y - q.r - 6 - h, "start"], [q.x - w / 2, q.y + q.r + 6, "start"]];
    let pick = cands[0];
    for (const c of cands) {
      const b = { x: c[0], y: c[1], w, h };
      if (b.x < L + 2 || b.x + w > L + S - 2 || b.y < T + 2 || b.y + h > T + S - 2) continue;
      if (placed.some((o) => overlap(b, o, 2)) || axisBoxes.some((o) => overlap(b, o, 2))) continue;
      pick = c;
      break;
    }
    const b = { x: pick[0], y: pick[1], w, h };
    placed.push(b);
    labels.push(I.rect(b.x - 2, b.y, w + 4, h, 2, "dg-mask"), I.text(b.x, b.y + h / 2, [q.p.name], role, q.p.focal ? "is-strong" : "", "start"));
  }
  if (d.points.length > 12) d.notes.push(`점 ${d.points.length}개 — 많으면 이름이 겹칠 수 있어요`);
  return { width: r4(L + S + rightM + PAD), height: r4(T + S + (d.y[0] ? 24 : 8) + PAD), items: [...items, ...grid, ...dots, ...labels], frame: { x: L, y: T, s: S } }; // frame: 점 끌어 옮기기(도식 고치기 창)
}

// ---------- 스윔레인 ----------
export function layoutSwimlane(d) {
  const lanes = d.lanes, steps = d.steps;
  keepFocal(steps, 2, d.notes, "스윔레인");
  const byId = new Map(steps.map((s) => [s.id, s]));
  // 칸(열): 화살표 따라 가장 긴 길, 되돌이는 무시
  const col = new Map(steps.map((s) => [s.id, 0]));
  const fwd = d.edges.filter((e) => byId.has(e.from) && byId.has(e.to) && byId.get(e.from).order < byId.get(e.to).order);
  for (let it = 0; it < steps.length; it++) for (const e of fwd) col.set(e.to, Math.max(col.get(e.to), col.get(e.from) + 1));
  // 같은 줄 안 순서대로(화살표 없는 줄은 왼쪽부터)
  const used = new Set();
  for (const s of [...steps].sort((a, b) => col.get(a.id) - col.get(b.id) || a.order - b.order)) {
    let c = col.get(s.id);
    const laneSteps = steps.filter((t) => t.lane === s.lane && t.order < s.order);
    if (!fwd.some((e) => e.to === s.id) && laneSteps.length) c = Math.max(c, ...laneSteps.map((t) => col.get(t.id) + 1));
    while (used.has(s.lane + ":" + c)) c++;
    used.add(s.lane + ":" + c);
    col.set(s.id, c);
  }
  const textMax = Math.max(0, ...steps.map((s) => Math.max(...wrap(s.name, "name", 136, 2).map((l) => textW(l, "name")), s.sub ? textW(s.sub, roleFor(s.sub, "sub")) : 0)));
  const BW = Math.min(168, Math.max(112, r4(textMax + 32)));
  const sz = steps.map((s) => { const lines = wrap(s.name, "name", BW - 24, 2); return { lines, h: nameBlockH(lines, s.sub, "name") }; });
  const BH = Math.max(40, r4(Math.max(0, ...sz.map((x) => x.h)) + 20));
  const labRole = (t) => roleFor(t, "eyebrow");
  const LW = r4(Math.max(96, ...lanes.map((l) => textW(l.name, labRole(l.name)) + 32)));
  const labs = d.edges.map((e) => (e.label ? labelSize(e.label) : null));
  const COLG = Math.max(64, 32 + Math.max(0, ...labs.map((s) => (s ? s.w : 0))));
  const LANEH = BH + 48;
  const top = topOf(d);
  const ncol = Math.max(1, ...[...col.values()].map((c) => c + 1));
  const X0 = PAD + LW + 24;
  const W = X0 + ncol * BW + (ncol - 1) * COLG + 24 - PAD;
  const rect = new Map(steps.map((s, i) => [s.id, { x: X0 + col.get(s.id) * (BW + COLG), y: top + s.lane * LANEH + (LANEH - BH) / 2, w: BW, h: BH, s, lines: sz[i].lines }]));
  const items = [...titleItems(d)];
  const lanesG = [];
  lanes.forEach((l, i) => {
    const y = top + i * LANEH;
    if (i === 0) lanesG.push(I.line(PAD, y, PAD + W, y, "dg-lane"));
    lanesG.push(I.line(PAD, y + LANEH, PAD + W, y + LANEH, "dg-lane"));
    lanesG.push(I.text(PAD + 8, y + LANEH / 2, wrap(l.name, labRole(l.name), LW - 16, 2), labRole(l.name), "is-muted", "start"));
  });
  lanesG.push(I.line(PAD + LW, top, PAD + LW, top + lanes.length * LANEH, "dg-lane"));
  const nodeBoxes = [...rect.values()];
  const lineItems = [], labelItems = [], placed = [];
  const chan = new Map(); // 열 사이 세로 길 겹침 피하기
  const paths = d.edges.map((e) => {
    const a = rect.get(e.from), b = rect.get(e.to);
    if (!a || !b || a === b) return null;
    const ca = col.get(e.from), cb = col.get(e.to);
    if (cb > ca) {
      const y1 = a.y + a.h / 2, y2 = b.y + b.h / 2;
      if (Math.abs(y1 - y2) < 0.5 && cb === ca + 1) return [[a.x + a.w, y1], [b.x, y2]];
      const key = "c" + ca;
      const k = chan.get(key) || 0;
      chan.set(key, k + 1);
      const mx = g4(a.x + a.w + COLG / 2 + (k % 2 ? 1 : -1) * Math.ceil(k / 2) * 12);
      if (cb === ca + 1) return [[a.x + a.w, y1], [mx, y1], [mx, y2], [b.x, y2]];
      // 열을 건너뛰면 줄 경계(가장자리 길)로 돌아간다
      if (Math.abs(y1 - y2) < 0.5) {
        // 같은 줄에서 열을 건너뛰면 줄 아래 가장자리로 돌아간다
        const ye = g4(top + (byId.get(e.to).lane + 1) * LANEH - 8);
        return [[a.x + a.w / 2, a.y + a.h], [a.x + a.w / 2, ye], [b.x + b.w / 2, ye], [b.x + b.w / 2, b.y + b.h]];
      }
      // 다른 줄: 목표 줄 경계에서 꺾어 목표 앞 열 사이로 들어간다
      const laneEdge = g4(b.y > a.y ? top + byId.get(e.to).lane * LANEH + 8 : top + (byId.get(e.to).lane + 1) * LANEH - 8);
      const mx2 = g4(b.x - COLG / 2);
      return [[a.x + a.w, y1], [mx, y1], [mx, laneEdge], [mx2, laneEdge], [mx2, y2], [b.x, y2]];
    }
    if (cb === ca) {
      const down = b.y > a.y;
      return [[a.x + a.w / 2, down ? a.y + a.h : a.y], [b.x + b.w / 2, down ? b.y : b.y + b.h]];
    }
    // 뒤로 가는 화살표: 아래 가장자리로 돌아간다
    const yr = g4(Math.max(a.y + a.h, b.y + b.h) + 16);
    return [[a.x + a.w / 2 + 8, a.y + a.h], [a.x + a.w / 2 + 8, yr], [b.x + b.w / 2 - 8, yr], [b.x + b.w / 2 - 8, b.y + b.h]];
  });
  const segs = paths.map((p) => (p ? p.slice(1).map((q, i) => ({ x: Math.min(q[0], p[i][0]) - 1, y: Math.min(q[1], p[i][1]) - 1, w: Math.abs(q[0] - p[i][0]) + 2, h: Math.abs(q[1] - p[i][1]) + 2 })) : []));
  d.edges.forEach((e, i) => {
    const p = paths[i];
    if (!p) return;
    const accent = e.kind === "thick";
    lineItems.push({ ...I.path(roundPath(p, 8), "dg-edge" + (accent ? " is-accent" : "") + (e.kind === "dotted" ? " is-dash" : ""), accent ? "accent" : "arrow"), ei: i });
    if (!labs[i]) return;
    const c = placeLabel(p, labs[i], { nodes: nodeBoxes, labels: placed, lines: segs.filter((_, j) => j !== i).flat() });
    if (!c) return;
    const ml = maskedLabel(c.cx, c.cy, e.label, "lab", accent ? "is-accent" : "is-muted");
    placed.push(ml.box);
    labelItems.push(...ml.items);
  });
  const nodes = [...rect.values()].map((r) => {
    const t = r.s.focal ? "is-focal" : r.s.optional ? "is-opt" : "is-node";
    return { k: "g", c: "dg-n", nid: "s" + d.steps.indexOf(r.s), items: [I.rect(r.x, r.y, r.w, r.h, 6, "dg-under"), I.rect(r.x, r.y, r.w, r.h, 6, "dg-box " + t), ...nameItems(r.x + r.w / 2, r.y + r.h / 2, r.lines, r.s.sub, "name")] };
  });
  if (steps.length > 12) d.notes.push(`단계 ${steps.length}개 — 많으면 나눠 그리는 게 읽기 쉬워요`);
  return { width: r4(PAD * 2 + W), height: r4(top + lanes.length * LANEH + PAD), items: [...items, ...lanesG, ...lineItems, ...labelItems, ...nodes] };
}

// ---------- 원 ----------
export function layoutPie(d) {
  const sl = d.slices;
  keepFocal(sl, 1, d.notes, "원 그래프");
  const big = Math.max(0, ...sl.map((x) => x.value)) || 1; // 최댓값으로 나눠 더한다: 큰 유한값끼리 합이 Infinity 로 넘치지 않게
  const total = sl.reduce((s, x) => s + x.value / big, 0) || 1;
  const R = 96;
  const top = topOf(d);
  const cx = PAD + R, cy = top + R;
  const items = [...titleItems(d)];
  const shapes = [];
  let a = -Math.PI / 2;
  sl.forEach((s, i) => {
    const frac = s.value / big / total;
    const cls = "dg-slice " + (s.focal ? "is-accent" : "dg-s" + ((i % 5) + 1));
    if (frac >= 0.9999) shapes.push(I.circle(cx, cy, R, cls));
    else {
      const b = a + frac * Math.PI * 2;
      const large = frac > 0.5 ? 1 : 0;
      shapes.push(I.path(`M${rd(cx)},${rd(cy)} L${rd(cx + R * Math.cos(a))},${rd(cy + R * Math.sin(a))} A${R},${R} 0 ${large} 1 ${rd(cx + R * Math.cos(b))},${rd(cy + R * Math.sin(b))} Z`, cls));
      a = b;
    }
  });
  const lx = cx + R + 40;
  const rowH = 24;
  const ly0 = cy - ((sl.length - 1) * rowH) / 2;
  const legend = [];
  let maxX = lx;
  sl.forEach((s, i) => {
    const y = ly0 + i * rowH;
    const pct = Math.round((s.value / big / total) * 1000) / 10;
    legend.push(I.rect(lx, y - 5, 10, 10, 2, "dg-slice " + (s.focal ? "is-accent" : "dg-s" + ((i % 5) + 1))));
    const nm = s.label;
    legend.push(I.text(lx + 18, y, [nm], "small", s.focal ? "is-strong" : "", "start"));
    const vx = lx + 18 + textW(nm, "small") + 8;
    const v = `${pct}%` + (d.showData ? ` · ${s.value}` : "");
    legend.push(I.text(vx, y, [v], "sub", "is-muted", "start"));
    maxX = Math.max(maxX, vx + textW(v, "sub"));
  });
  if (sl.length > 5) d.notes.push(`조각 ${sl.length}개 — 5개를 넘으면 색이 되풀이돼요, 막대가 더 읽기 쉬워요`);
  return { width: r4(maxX + PAD), height: r4(Math.max(cy + R, ly0 + sl.length * rowH) + PAD), items: [...items, ...shapes, ...legend] };
}

// ---------- 막대 ----------
function niceStep(span) {
  const raw = span / 4;
  const p = 10 ** Math.floor(Math.log10(raw || 1));
  const m = raw / p;
  return (m <= 1 ? 1 : m <= 2 ? 2 : m <= 2.5 ? 2.5 : m <= 5 ? 5 : 10) * p;
}
const fmt = (v) => (Math.abs(v) >= 1000 ? v.toLocaleString("en-US") : String(Math.round(v * 100) / 100));

export function layoutBar(d) {
  const bars = d.bars;
  keepFocal(bars, 1, d.notes, "막대");
  const vmax = Math.max(0, ...bars.map((b) => b.value)), vmin = Math.min(0, ...bars.map((b) => b.value));
  const step = niceStep(vmax - vmin || 1);
  const hi = Math.ceil(vmax / step) * step, lo = Math.floor(vmin / step) * step;
  const span = hi - lo || 1;
  const PH = 200;
  const ticks = [];
  for (let v = lo; v <= hi + step / 2; v += step) ticks.push(Math.round(v / step) * step);
  const tickW = Math.max(...ticks.map((t) => textW(fmt(t), "sub"))) + 12;
  const catLines = bars.map((b) => wrap(b.label, roleFor(b.label, "lab"), 88, 2));
  const BWID = 40;
  const slot = Math.max(64, r4(Math.max(0, ...catLines.map((l) => maxW(l, "lab"))) + 16));
  const top = topOf(d) + (d.yLabel ? 20 : 0) + 16;
  const L = PAD + r4(tickW);
  const W = Math.max(slot * bars.length, 240);
  const yOf = (v) => top + ((hi - v) / span) * PH;
  const items = [...titleItems(d)];
  const grid = [];
  if (d.yLabel) grid.push(I.text(L - tickW, top - 20, [d.yLabel + (d.unit ? ` (${d.unit})` : "")], roleFor(d.yLabel, "lab"), "is-muted", "start"));
  for (const t of ticks) {
    const y = rd(yOf(t));
    if (t !== 0) grid.push(I.line(L, y, L + W, y, "dg-grid"));
    grid.push(I.text(L - 8, y, [fmt(t)], "sub", "is-muted", "end"));
  }
  const zeroY = rd(yOf(0));
  const shapes = [], labels = [];
  bars.forEach((b, i) => {
    const x = L + i * slot + (slot - BWID) / 2;
    const y1 = yOf(Math.max(0, b.value)), y2 = yOf(Math.min(0, b.value));
    shapes.push(I.rect(x, rd(y1), BWID, rd(Math.max(1, y2 - y1)), 2, "dg-bar" + (b.focal ? " is-accent" : "")));
    const vt = fmt(b.value) + (d.unit && !d.yLabel ? d.unit : "");
    labels.push(I.text(x + BWID / 2, b.value >= 0 ? y1 - 10 : y2 + 10, [vt], roleFor(vt, "sub"), b.focal ? "is-accent" : "is-muted"));
    labels.push(I.text(x + BWID / 2, top + PH + 16 + (catLines[i].length - 1) * 6, catLines[i], roleFor(b.label, "lab"), b.focal ? "is-accent" : "is-muted"));
  });
  grid.push(I.line(L, zeroY, L + W, zeroY, "dg-base"));
  if (bars.length > 12) d.notes.push(`막대 ${bars.length}개 — 많으면 나눠 그리는 게 읽기 쉬워요`);
  const catH = Math.max(1, ...catLines.map((l) => l.length)) * 12 + 24;
  return { width: r4(L + W + PAD), height: r4(top + PH + catH + PAD), items: [...items, ...grid, ...shapes, ...labels] };
}
