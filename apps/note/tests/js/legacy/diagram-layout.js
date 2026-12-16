// 옛 JS 구현 보관본(R0625 3단계 넷째 묶음 시작 때 web/js/blocks/diagram-layout.js 그대로, import 경로만 이 폴더 기준, isotonic 은 아래에 같이 둠) — Rust 층 배치와 같은 입력에 같은 출력인지 견주는 데만 쓴다(tests/js/core_layered_parity.test.mjs). 웹 판은 싣지 않는다. 3단계가 끝나 차이 시험을 접을 때 지운다.
// 도식 배치(순수, DOM 없음): 층 배치 엔진(흐름도·상태도·ER)과 순서도(시퀀스).
// 결과는 그림 항목 목록 {width, height, items} — 그리기는 diagram.js 가 DOM API 로 한다.
// 규칙 출처: diagram-design 2.6.98(MIT, Cathryn Lavery) primitives-core.md·type-flowchart/state/er/sequence.md —
// 코드는 옮기지 않고 규칙만 옮겼다(직각 연결선 r=8, 이름표 6px 틈, 같은 변 연결점 L·k/(N+1), 선은 상자보다 먼저, 4px 격자).
import { I, textW, wrap, lineH, roleFor, r4, g4, rd, roundPath, cleanPts, overlap, nameBlockH, nameItems, labelSize, maskedLabel } from "../../../web/js/blocks/diagram-geom.js";

export 

/** 단조 회귀(PAV): t 에 가장 가깝게, 앞보다 작지 않게 — 옛 diagram-geom.js 의 isotonic(웹 판에서는 Rust 로 옮겨 지움) */
function isotonic(t) {
  const blocks = [];
  for (let i = 0; i < t.length; i++) {
    blocks.push({ sum: t[i], n: 1 });
    while (blocks.length > 1 && blocks[blocks.length - 2].sum / blocks[blocks.length - 2].n > blocks[blocks.length - 1].sum / blocks[blocks.length - 1].n) {
      const b = blocks.pop();
      blocks[blocks.length - 1].sum += b.sum;
      blocks[blocks.length - 1].n += b.n;
    }
  }
  const out = [];
  for (const b of blocks) for (let k = 0; k < b.n; k++) out.push(b.sum / b.n);
  return out;
}

const PAD = 32;
const GAP_X = 40;     // 같은 층 상자 사이
const GAP_DUMMY = 16; // 긴 화살표가 지나는 자리 사이
const TRACK = 12;     // 나란한 선 사이(규칙: 12 이상)

// ---------- 상자 크기·모양 ----------

/** 흐름도·상태도 상자 크기(실제 좌표 w·h)와 이름 줄 */
export function sizeNode(n, kind) {
  const sh = n.shape;
  if (sh === "start") return { w: 12, h: 12, lines: [], role: "name" };
  if (sh === "end") return { w: 16, h: 16, lines: [], role: "name" };
  if (sh === "choice") return { w: 28, h: 28, lines: [], role: "name" };
  if (sh === "bar") return { w: 56, h: 8, lines: [], role: "name" };
  const role = "name";
  if (sh === "diamond") {
    const lines = wrap(n.label, role, 112, 3);
    const lw = Math.max(...lines.map((l) => textW(l, role)), 24);
    const bh = nameBlockH(lines, n.sub, role);
    return { w: Math.min(280, Math.max(160, r4(lw * 2 + 24))), h: Math.max(80, r4(bh * 2 + 24)), lines, role };
  }
  if (sh === "circle") {
    const lines = wrap(n.label, role, 96, 2);
    const lw = Math.max(...lines.map((l) => textW(l, role)), 16);
    const d = Math.max(56, r4(Math.max(lw + 28, nameBlockH(lines, n.sub, role) + 28)));
    return { w: d, h: d, lines, role };
  }
  const lines = wrap(n.label, role, 168, 3);
  const lw = Math.max(...lines.map((l) => textW(l, role)), n.sub ? textW(n.sub, roleFor(n.sub, "sub")) : 0, 24);
  const minW = kind === "state" ? 104 : 128;
  return { w: Math.max(minW, r4(lw + 40)), h: Math.max(kind === "state" ? 40 : 48, r4(nameBlockH(lines, n.sub, role) + 24)), lines, role };
}

/** 상자 처리(원본 노드 처리 6가지) → 클래스 */
export function treatOf(n) {
  if (n.focal) return "is-focal";
  if (n.optional) return "is-opt";
  switch (n.shape) {
    case "round": case "stadium": case "circle": return "is-ext";
    case "cylinder": return "is-store";
    case "para": case "flag": return "is-input";
    default: return "is-node";
  }
}


/** 상자 그림 항목(가림 바탕 + 모양 + 글), x·y 는 왼쪽 위 */
export function nodeItems(n, x, y, w, h, sz) {
  const t = treatOf(n);
  const cx = x + w / 2, cy = y + h / 2;
  const out = [];
  const box = "dg-box " + t;
  switch (n.shape) {
    case "start": out.push(I.circle(cx, cy, 6, "dg-dot" + (n.focal ? " is-accent" : ""))); break;
    case "end": out.push(I.circle(cx, cy, 8, "dg-ring" + (n.focal ? " is-accent" : "")), I.circle(cx, cy, 5, "dg-dot" + (n.focal ? " is-accent" : ""))); break;
    case "bar": out.push(I.rect(x, y, w, h, 2, "dg-dot")); break;
    case "choice": case "diamond": {
      const pts = [[cx, y], [x + w, cy], [cx, y + h], [x, cy]];
      out.push(I.poly(pts, "dg-under"), I.poly(pts, box));
      break;
    }
    case "circle": out.push(I.circle(cx, cy, w / 2, "dg-under"), I.circle(cx, cy, w / 2, box)); break;
    case "hexagon": {
      const k = Math.min(16, w / 6);
      const pts = [[x + k, y], [x + w - k, y], [x + w, cy], [x + w - k, y + h], [x + k, y + h], [x, cy]];
      out.push(I.poly(pts, "dg-under"), I.poly(pts, box));
      break;
    }
    case "para": {
      const k = 10;
      const pts = [[x + k, y], [x + w, y], [x + w - k, y + h], [x, y + h]];
      out.push(I.poly(pts, "dg-under"), I.poly(pts, box));
      break;
    }
    case "flag": {
      const pts = [[x, y], [x + w, y], [x + w, y + h], [x, y + h], [x + 12, cy]];
      out.push(I.poly(pts, "dg-under"), I.poly(pts, box));
      break;
    }
    case "cylinder": {
      const e = 6;
      const d = `M${rd(x)},${rd(y + e)} A${rd(w / 2)},${e} 0 0 1 ${rd(x + w)},${rd(y + e)} L${rd(x + w)},${rd(y + h - e)} A${rd(w / 2)},${e} 0 0 1 ${rd(x)},${rd(y + h - e)} Z`;
      out.push(I.path(d, "dg-under"), I.path(d, box), I.path(`M${rd(x)},${rd(y + e)} A${rd(w / 2)},${e} 0 0 0 ${rd(x + w)},${rd(y + e)}`, "dg-inner"));
      break;
    }
    default: {
      const rx = n.shape === "round" ? 20 : n.shape === "stadium" ? h / 2 : n.shape === "state" ? 8 : 6;
      out.push(I.rect(x, y, w, h, rx, "dg-under"), I.rect(x, y, w, h, rx, box));
      if (n.shape === "subroutine") out.push(I.line(x + 8, y, x + 8, y + h, "dg-inner"), I.line(x + w - 8, y, x + w - 8, y + h, "dg-inner"));
    }
  }
  if (sz.lines.length) out.push(...nameItems(cx, cy, sz.lines, n.sub, sz.role));
  return out;
}

/** 모양 가장자리 위 연결점(논리 좌표, 가운데에서 dx 떨어진 곳의 주축 거리) */
function edgeDepth(shape, dx, cs, ms) {
  const hc = cs / 2, hm = ms / 2;
  if (shape === "diamond" || shape === "choice") return Math.max(0, hm * (1 - Math.abs(dx) / hc));
  if (shape === "circle") return hm * Math.sqrt(Math.max(0, 1 - (dx / hc) ** 2));
  return hm;
}

// ---------- 층 배치 엔진 ----------

/**
 * nodes: [{id, w, h, shape}], edges: [{from, to}] → {pos: Map(id → {x, y}) 왼쪽 위, paths: [점 목록|null], W, H}
 * dir: TB·BT·LR·RL, opt.labelW·labelH: 이름표가 들어갈 채널 크기
 */
export function layered(nodes, edges, dir = "TB", opt = {}) {
  const horiz = dir === "LR" || dir === "RL";
  const N = nodes.length;
  const idx = new Map(nodes.map((n, i) => [n.id, i]));
  const V = nodes.map((n) => ({ real: true, n, cs: horiz ? n.h : n.w, ms: horiz ? n.w : n.h, shape: n.shape, rank: 0, x: 0 }));
  const E = [];
  edges.forEach((e, i) => { const a = idx.get(e.from), b = idx.get(e.to); if (a !== undefined && b !== undefined && a !== b) E.push({ i, a, b, rev: false }); });
  // 1) 되돌이 끊기(깊이 우선)
  const outs = Array.from({ length: N }, () => []);
  E.forEach((e, k) => outs[e.a].push(k));
  const st = new Array(N).fill(0);
  const dfs = (u) => { st[u] = 1; for (const k of outs[u]) { const v = E[k].b; if (st[v] === 1) E[k].rev = true; else if (!st[v]) dfs(v); } st[u] = 2; };
  for (let u = 0; u < N; u++) if (!st[u]) dfs(u);
  for (const e of E) if (e.rev) [e.a, e.b] = [e.b, e.a];
  // 2) 층(가장 긴 길), 시작점은 다음 층 바로 위로 당김
  const preds = Array.from({ length: N }, () => []), succs = Array.from({ length: N }, () => []);
  for (const e of E) { preds[e.b].push(e.a); succs[e.a].push(e.b); }
  const indeg = preds.map((p) => p.length);
  const topo = [];
  const q = [];
  for (let u = 0; u < N; u++) if (!indeg[u]) q.push(u);
  while (q.length) { const u = q.shift(); topo.push(u); for (const v of succs[u]) if (--indeg[v] === 0) q.push(v); }
  for (const u of topo) for (const v of succs[u]) V[v].rank = Math.max(V[v].rank, V[u].rank + 1);
  for (let k = topo.length - 1; k >= 0; k--) { const u = topo[k]; if (!preds[u].length && succs[u].length) V[u].rank = Math.min(...succs[u].map((v) => V[v].rank)) - 1; }
  // 3) 긴 화살표는 층마다 빈 자리(dummy)
  const adjUp = Array.from({ length: N }, () => []), adjDn = Array.from({ length: N }, () => []);
  for (const e of E) {
    e.chain = [e.a];
    let prev = e.a;
    for (let r = V[e.a].rank + 1; r < V[e.b].rank; r++) {
      const d = V.length;
      V.push({ real: false, cs: 0, ms: 0, rank: r, x: 0 });
      adjUp.push([]); adjDn.push([]);
      adjDn[prev].push(d); adjUp[d].push(prev);
      e.chain.push(d);
      prev = d;
    }
    adjDn[prev].push(e.b); adjUp[e.b].push(prev);
    e.chain.push(e.b);
  }
  const R = Math.max(0, ...V.map((v) => v.rank)) + 1;
  const layers = Array.from({ length: R }, () => []);
  // 처음 순서: 원래 순서, 빈 자리는 출발점 뒤
  for (let u = 0; u < N; u++) layers[V[u].rank].push(u);
  for (let d = N; d < V.length; d++) layers[V[d].rank].push(d);
  const posIn = new Array(V.length).fill(0);
  const reindex = () => layers.forEach((L) => L.forEach((v, i) => { posIn[v] = i; }));
  reindex();
  // 4) 겹침 줄이기: 무게중심 왕복
  const crossings = () => {
    let c = 0;
    for (let r = 0; r < R - 1; r++) {
      const segs = [];
      for (const u of layers[r]) for (const v of adjDn[u]) segs.push([posIn[u], posIn[v]]);
      for (let i = 0; i < segs.length; i++) for (let j = i + 1; j < segs.length; j++) if ((segs[i][0] - segs[j][0]) * (segs[i][1] - segs[j][1]) < 0) c++;
    }
    return c;
  };
  let best = layers.map((L) => L.slice()), bestC = crossings();
  for (let it = 0; it < 12 && bestC > 0; it++) {
    const down = it % 2 === 0;
    const order = down ? [...Array(R).keys()].slice(1) : [...Array(R).keys()].reverse().slice(1);
    for (const r of order) {
      const nb = down ? adjUp : adjDn;
      const bc = new Map(layers[r].map((v) => { const ns = nb[v]; return [v, ns.length ? ns.reduce((s, w) => s + posIn[w], 0) / ns.length : posIn[v]]; }));
      layers[r].sort((a, b) => bc.get(a) - bc.get(b) || posIn[a] - posIn[b]);
      layers[r].forEach((v, i) => { posIn[v] = i; });
    }
    const c = crossings();
    if (c < bestC) { bestC = c; best = layers.map((L) => L.slice()); }
  }
  for (let r = 0; r < R; r++) layers[r] = best[r];
  reindex();
  // 5) 가로(교차축) 자리: 이웃 평균 + 최소 간격(단조 회귀)
  const sep = (a, b) => (V[a].cs + V[b].cs) / 2 + (V[a].real && V[b].real ? GAP_X : GAP_DUMMY);
  for (const L of layers) { let x = 0; L.forEach((v, i) => { if (i) x += sep(L[i - 1], v); V[v].x = x; }); }
  const place = (L, nb) => {
    if (!L.length) return;
    const off = [0];
    for (let i = 1; i < L.length; i++) off.push(off[i - 1] + sep(L[i - 1], L[i]));
    const t = L.map((v) => { const ns = nb(v); return ns.length ? ns.reduce((s, w) => s + V[w].x, 0) / ns.length : V[v].x; });
    const z = isotonic(t.map((x, i) => x - off[i]));
    L.forEach((v, i) => { V[v].x = z[i] + off[i]; });
  };
  for (let it = 0; it < 10; it++) {
    if (it % 3 === 0) for (let r = 1; r < R; r++) place(layers[r], (v) => adjUp[v]);
    else if (it % 3 === 1) for (let r = R - 2; r >= 0; r--) place(layers[r], (v) => adjDn[v]);
    else for (let r = 0; r < R; r++) place(layers[r], (v) => [...adjUp[v], ...adjDn[v]]);
  }
  const minX = Math.min(...V.map((v) => v.x - v.cs / 2));
  for (const v of V) v.x = v.real ? g4(v.x - minX - v.cs / 2) + v.cs / 2 : g4(v.x - minX);
  const crossMax = Math.max(...V.map((v) => v.x + v.cs / 2));
  // 6) 연결점: 같은 변은 L·k/(N+1), 마름모는 멀리 가는 선 하나씩 옆 꼭짓점
  const portsOut = new Map(), portsIn = new Map(); // key 'k' → {x, side}
  const nextX = (e) => V[e.chain[1]].x, prevX = (e) => V[e.chain[e.chain.length - 2]].x;
  for (let u = 0; u < N; u++) {
    const v = V[u];
    const outE = E.map((e, k) => k).filter((k) => E[k].a === u).sort((p, q2) => nextX(E[p]) - nextX(E[q2]) || p - q2);
    let fan = outE;
    if ((v.shape === "diamond") && outE.length > 1) {
      const sameRank = layers[v.rank].filter((w) => w !== u && V[w].real);
      const clear = (x1, x2) => sameRank.every((w) => V[w].x + V[w].cs / 2 < Math.min(x1, x2) - 4 || V[w].x - V[w].cs / 2 > Math.max(x1, x2) + 4);
      const L0 = outE[0], R0 = outE[outE.length - 1];
      const side = [];
      if (nextX(E[L0]) < v.x - v.cs / 2 - 8 && clear(v.x - v.cs / 2, nextX(E[L0]))) { portsOut.set(L0, { x: v.x - v.cs / 2, side: -1 }); side.push(L0); }
      if (R0 !== L0 && nextX(E[R0]) > v.x + v.cs / 2 + 8 && clear(v.x + v.cs / 2, nextX(E[R0]))) { portsOut.set(R0, { x: v.x + v.cs / 2, side: 1 }); side.push(R0); }
      fan = outE.filter((k) => !side.includes(k));
    }
    const span = (v.shape === "round" || v.shape === "stadium") && fan.length > 1 ? v.cs - 40 : v.cs;
    fan.forEach((k, j) => portsOut.set(k, { x: v.x - span / 2 + (span * (j + 1)) / (fan.length + 1), side: 0 }));
  }
  const srcPortX = (k) => (E[k].chain.length > 2 ? V[E[k].chain[1]].x : portsOut.get(k).x);
  for (let u = 0; u < N; u++) {
    const v = V[u];
    const inE = E.map((e, k) => k).filter((k) => E[k].b === u).sort((p, q2) => (E[p].chain.length > 2 ? prevX(E[p]) : srcPortX(p)) - (E[q2].chain.length > 2 ? prevX(E[q2]) : srcPortX(q2)) || p - q2);
    const span = (v.shape === "round" || v.shape === "stadium") && inE.length > 1 ? v.cs - 40 : v.cs;
    inE.forEach((k, j) => portsIn.set(k, { x: v.x - span / 2 + (span * (j + 1)) / (inE.length + 1) }));
  }
  // 곧게 갈 수 있으면 곧게: 한 칸짜리 선의 양 끝이 서로의 변 안이면 같은 x 로
  for (const [k, e] of E.entries()) {
    if (e.chain.length !== 2) continue;
    const po = portsOut.get(k), pi = portsIn.get(k);
    if (po.side) continue;
    const A = V[e.a], B = V[e.b];
    const outs2 = E.filter((f) => f.a === e.a).length, ins2 = E.filter((f) => f.b === e.b).length;
    if (outs2 === 1 && ins2 === 1) {
      const lo = Math.max(A.x - A.cs / 2 + 8, B.x - B.cs / 2 + 8), hi = Math.min(A.x + A.cs / 2 - 8, B.x + B.cs / 2 - 8);
      if (lo <= hi && A.shape !== "diamond" && B.shape !== "diamond") { const x = Math.min(hi, Math.max(lo, (A.x + B.x) / 2)); po.x = x; pi.x = x; }
    }
  }
  // 7) 층 띠·채널
  const M = Array.from({ length: R }, (_, r) => Math.max(8, ...layers[r].map((v) => V[v].ms)));
  // 채널마다 꺾는 선(가로 구간)을 줄(track)에 나눠 담는다
  const segsIn = Array.from({ length: R }, () => []); // 채널 r = 층 r 과 r+1 사이
  const legs = []; // {k, r, x1, x2}
  for (const [k, e] of E.entries()) {
    for (let j = 0; j < e.chain.length - 1; j++) {
      const a = e.chain[j], b = e.chain[j + 1];
      const x1 = j === 0 ? (portsOut.get(k).side ? null : portsOut.get(k).x) : V[a].x;
      const x2 = j === e.chain.length - 2 ? portsIn.get(k).x : V[b].x;
      if (x1 === null) continue; // 옆 꼭짓점에서 나가는 선은 층 안에서 꺾는다
      if (Math.abs(x1 - x2) < 0.5) continue;
      const leg = { k, j, r: V[a].rank, x1, x2, t: 0 };
      legs.push(leg);
      segsIn[V[a].rank].push(leg);
    }
  }
  const tracks = new Array(R).fill(0);
  for (let r = 0; r < R; r++) {
    // 오른쪽으로 가는 선은 위 줄부터, 왼쪽으로 가는 선은 아래 줄부터 — 엇갈림 줄이기
    const L = segsIn[r].sort((a, b) => Math.min(a.x1, a.x2) - Math.min(b.x1, b.x2));
    const ends = [];
    for (const g of L) {
      const lo = Math.min(g.x1, g.x2), hi = Math.max(g.x1, g.x2);
      let t = ends.findIndex((e) => e < lo - TRACK);
      if (t < 0) { t = ends.length; ends.push(hi); } else ends[t] = hi;
      g.t = t;
    }
    tracks[r] = ends.length;
  }
  const hasLab = new Array(R).fill(false);
  for (const e of E) if (edges[e.i].label) for (let j = 0; j < e.chain.length - 1; j++) hasLab[V[e.chain[j]].rank] = true;
  const labMain = horiz ? (opt.labelW || 0) + 32 : (opt.labelH || 12) + 40;
  const gapOf = (r) => r4(Math.max(48, hasLab[r] ? labMain + Math.max(0, tracks[r] - 1) * TRACK : 0, 32 + tracks[r] * TRACK));
  const Y = [0];
  for (let r = 1; r < R; r++) Y.push(Y[r - 1] + M[r - 1] + gapOf(r - 1));
  const mainMax = Y[R - 1] + M[R - 1];
  const trackY = (r, t) => { const top = Y[r] + M[r], g = gapOf(r); return g4(top + g / 2 - ((tracks[r] - 1) * TRACK) / 2 + t * TRACK); };
  // 8) 길(논리 좌표)
  const center = (v) => Y[V[v].rank] + M[V[v].rank] / 2;
  const legOf = new Map(legs.map((g) => [g.k + ":" + g.j, g]));
  const paths = edges.map(() => null);
  for (const [k, e] of E.entries()) {
    const A = V[e.a], B = V[e.b];
    const po = portsOut.get(k), pi = portsIn.get(k);
    const pts = [];
    const cA = center(e.a), cB = center(e.b);
    if (po.side) {
      pts.push([po.x, cA]);
      const nx = e.chain.length > 2 ? V[e.chain[1]].x : pi.x;
      pts.push([nx, cA]);
    } else pts.push([po.x, cA + edgeDepth(A.shape, po.x - A.x, A.cs, A.ms)]);
    for (let j = 0; j < e.chain.length - 1; j++) {
      const a = e.chain[j], b = e.chain[j + 1];
      const bx = j === e.chain.length - 2 ? pi.x : V[b].x;
      if (j > 0) pts.push([V[a].x, Y[V[a].rank] + M[V[a].rank]]);
      const g = legOf.get(k + ":" + j);
      if (g) { const ty = trackY(V[a].rank, g.t); pts.push([pts[pts.length - 1][0], ty], [bx, ty]); }
      if (j < e.chain.length - 2) pts.push([bx, Y[V[b].rank]]);
    }
    pts.push([pi.x, cB - edgeDepth(B.shape, pi.x - B.x, B.cs, B.ms)]);
    const clean = cleanPts(pts);
    paths[e.i] = e.rev ? clean.reverse() : clean;
  }
  // 9) 논리 → 실제 좌표
  const tf = (x, y) => (dir === "TB" ? [x, y] : dir === "BT" ? [x, mainMax - y] : dir === "LR" ? [y, x] : [mainMax - y, x]);
  const pos = new Map();
  for (let u = 0; u < N; u++) {
    const v = V[u];
    const [cx, cy] = tf(v.x, center(u));
    pos.set(nodes[u].id, { x: cx - nodes[u].w / 2, y: cy - nodes[u].h / 2 });
  }
  const W = horiz ? mainMax : crossMax, H = horiz ? crossMax : mainMax;
  return { pos, paths: paths.map((p) => (p ? p.map(([x, y]) => tf(x, y)) : null)), W, H, rev: E.filter((e) => e.rev).map((e) => e.i) };
}

// ---------- 이름표 자리 ----------

/** 선 구간들 → 가는 네모(겹침 검사용) */
function segBoxes(pts, pad = 1) {
  const out = [];
  for (let i = 0; i < pts.length - 1; i++) {
    const [x1, y1] = pts[i], [x2, y2] = pts[i + 1];
    out.push({ x: Math.min(x1, x2) - pad, y: Math.min(y1, y2) - pad, w: Math.abs(x2 - x1) + pad * 2, h: Math.abs(y2 - y1) + pad * 2 });
  }
  return out;
}

/**
 * 화살표 이름표 자리 고르기: 가로 구간은 위(아래), 세로 구간은 옆, 선과 6px 틈. 상자·다른 이름표·다른 선과 안 겹치는 첫 자리.
 * 돌려줌 {cx, cy} 또는 null
 */
export function placeLabel(pts, size, avoid) {
  const G = 6;
  const cands = [];
  for (let i = 0; i < pts.length - 1; i++) {
    const [x1, y1] = pts[i], [x2, y2] = pts[i + 1];
    const len = Math.hypot(x2 - x1, y2 - y1);
    const mx = (x1 + x2) / 2, my = (y1 + y2) / 2;
    if (Math.abs(y1 - y2) < 0.5 && len >= size.w + 20) {
      cands.push({ cx: mx, cy: y1 - G - size.h / 2, len }, { cx: mx, cy: y1 + G + size.h / 2, len });
    } else if (Math.abs(x1 - x2) < 0.5 && len >= size.h + 20) {
      cands.push({ cx: x1 + G + size.w / 2, cy: my, len }, { cx: x1 - G - size.w / 2, cy: my, len });
    }
  }
  const own = segBoxes(pts, G - 1);
  const ok = (c) => {
    const b = { x: c.cx - size.w / 2, y: c.cy - size.h / 2, w: size.w, h: size.h };
    if (b.x < 0 || b.y < 0) return false;
    if (avoid.nodes.some((n) => overlap(b, n, 4))) return false;
    if (avoid.labels.some((l) => overlap(b, l, 4))) return false;
    if (avoid.lines.some((l) => overlap(b, l, 2))) return false;
    if (own.some((s) => overlap(b, s, 0))) return false;
    return true;
  };
  for (const c of cands) if (ok(c)) return c;
  // 다른 선과는 겹쳐도 상자와는 안 겹치게
  for (const c of cands) {
    const b = { x: c.cx - size.w / 2, y: c.cy - size.h / 2, w: size.w, h: size.h };
    if (!avoid.nodes.some((n) => overlap(b, n, 4)) && !own.some((s) => overlap(b, s, 0)) && b.x >= 0 && b.y >= 0) return c;
  }
  return null;
}

/** 화살표 끝 표시 클래스·머리 */
function edgeLook(e) {
  const accent = e.kind === "thick" || e.focal;
  const c = "dg-edge" + (accent ? " is-accent" : "") + (e.kind === "dotted" ? " is-dash" : "") + (e.link ? " is-link" : "");
  const head = e.arrow === "none" ? null : e.arrow === "cross" ? "cross" : e.arrow === "circle" ? "dot" : e.arrow === "open" ? "open" : accent ? "accent" : e.link ? "link" : "arrow";
  return { c, head, accent };
}

/** 그래프 그림(흐름도·상태도 공용): 선 → 이름표 → 상자 */
function drawGraph(d, kind) {
  const notes = d.notes;
  const focalIds = d.nodes.filter((n) => n.focal).map((n) => n.id);
  if (focalIds.length > 2) { notes.push(`강조(!)는 두 곳까지만 칠해요 — ${focalIds.length}곳을 골랐어요`); for (const n of d.nodes) if (n.focal && !focalIds.slice(0, 2).includes(n.id)) n.focal = false; }
  if (d.nodes.length > 9 || d.edges.length > 12) notes.push(`상자 ${d.nodes.length}개·화살표 ${d.edges.length}개 — 9개·12개를 넘으면 나눠 그리는 게 읽기 쉬워요`);
  const sizes = new Map(d.nodes.map((n) => [n.id, sizeNode(n, kind)]));
  const labs = d.edges.map((e) => (e.label ? labelSize(e.label) : null));
  const labelW = Math.max(0, ...labs.map((s) => (s ? s.w : 0)));
  const labelH = Math.max(12, ...labs.map((s) => (s ? s.h : 0)));
  const loops = d.edges.filter((e) => e.from === e.to);
  const G = layered(d.nodes.map((n) => ({ id: n.id, w: sizes.get(n.id).w, h: sizes.get(n.id).h, shape: n.shape })), d.edges, d.dir, { labelW, labelH });
  const loopExtra = loops.length ? 40 + Math.max(0, ...loops.map((e) => (e.label ? labelSize(e.label).w : 0))) : 0;
  return finishGraph(d, G, sizes, labs, loopExtra);
}

function finishGraph(d, G, sizes, labs, loopExtra, extra = {}) {
  const top = PAD + (d.title ? 48 : 0);
  const ox = PAD, oy = top;
  const nodeRects = d.nodes.map((n) => { const p = G.pos.get(n.id), s = sizes.get(n.id); return { x: p.x + ox, y: p.y + oy, w: s.w, h: s.h, n, s }; });
  const byId = new Map(nodeRects.map((r) => [r.n.id, r]));
  const lineItems = [], labelItems = [], placed = [];
  const allPaths = G.paths.map((p) => (p ? p.map(([x, y]) => [x + ox, y + oy]) : null));
  const lines = [], loopN = new Map(), loopX = new Map();
  let loopW = 0;
  allPaths.forEach((p) => { if (p) lines.push(segBoxes(p, 1)); else lines.push([]); });
  d.edges.forEach((e, i) => {
    const look = edgeLook(e);
    let pts = allPaths[i];
    if (e.from === e.to) {
      const r = byId.get(e.from);
      if (!r) return;
      // 같은 노드의 자기 연결은 바깥으로 겹겹이: 앞 고리의 라벨 폭만큼 비켜 경로·라벨이 겹치지 않게
      const k = loopN.get(e.from) || 0, off = loopX.get(e.from) || 0;
      const x = r.x + r.w, cy = r.y + r.h / 2, lx = x + 24 + off, dy = 10 + 6 * k;
      loopN.set(e.from, k + 1);
      loopX.set(e.from, off + 12 + (labs[i] ? labs[i].w : 0));
      pts = [[x, cy - dy], [lx, cy - dy], [lx, cy + dy], [x, cy + dy]];
      loopW = Math.max(loopW, lx);
      allPaths[i] = pts;
      lines[i] = segBoxes(pts, 1);
    }
    if (!pts) return;
    const dash = extra.dashed && extra.dashed(e);
    lineItems.push({ ...I.path(roundPath(pts, 8), look.c + (dash ? " is-dash" : ""), look.head, e.back ? look.head : null), ei: i }); // ei·nid: 도식 고치기 창이 고르기에 씀(data-*)
    if (extra.ends) labelItems.push(...extra.ends(e, pts, placed));
    if (!labs[i]) return;
    const avoid = { nodes: nodeRects, labels: placed, lines: lines.filter((_, j) => j !== i).flat() };
    let c = e.from === e.to ? { cx: pts[1][0] + 6 + labs[i].w / 2, cy: (pts[1][1] + pts[2][1]) / 2 } : placeLabel(pts, labs[i], avoid);
    if (!c) { const m = Math.floor((pts.length - 1) / 2); c = { cx: (pts[m][0] + pts[m + 1][0]) / 2, cy: (pts[m][1] + pts[m + 1][1]) / 2 - 6 - labs[i].h / 2 }; }
    const ml = maskedLabel(c.cx, c.cy, e.label, "lab", look.accent ? "is-accent" : "is-muted");
    placed.push(ml.box);
    labelItems.push(...ml.items);
  });
  const nodeItemsAll = nodeRects.map((r) => ({ k: "g", c: "dg-n", nid: r.n.id, items: (extra.node ? extra.node(r) : nodeItems(r.n, r.x, r.y, r.w, r.h, r.s)) }));
  let W = Math.max(G.W + PAD * 2 + loopExtra, loopW + PAD / 2), H = G.H + top + PAD;
  for (const b of placed) { W = Math.max(W, b.x + b.w + PAD / 2); H = Math.max(H, b.y + b.h + PAD / 2); }
  return { width: r4(W), height: r4(H), items: [...titleItems(d), ...lineItems, ...labelItems, ...nodeItemsAll] };
}

/** 제목(세리프) + 종류 눈썹 */
export function titleItems(d) {
  if (!d.title) return [];
  return [I.text(PAD, PAD + 4, [EYEBROW[d.type] || ""], "eyebrow", "is-muted", "start"), I.text(PAD, PAD + 26, [d.title], "title", "", "start")];
}
export const EYEBROW = { flow: "Flowchart", state: "State machine", sequence: "Sequence", er: "Data model", timeline: "Timeline", tree: "Tree", layers: "Layer stack", quadrant: "Quadrant", swimlane: "Swimlane", pie: "Pie", bar: "Bar chart" };

export function layoutFlow(d) { return drawGraph(d, "flow"); }
export function layoutState(d) {
  for (const n of d.nodes) if (n.shape === "bar" && (d.dir === "LR" || d.dir === "RL")) n.vertical = true;
  const kind = "state";
  const sizes = new Map(d.nodes.map((n) => { const s = sizeNode(n, kind); if (n.vertical) return [n.id, { ...s, w: s.h, h: s.w }]; return [n.id, s]; }));
  const focal = d.nodes.filter((n) => n.focal);
  if (focal.length > 2) { d.notes.push(`강조(!)는 두 곳까지만 칠해요 — ${focal.length}곳을 골랐어요`); focal.slice(2).forEach((n) => { n.focal = false; }); }
  if (d.nodes.length > 9 || d.edges.length > 12) d.notes.push(`상태 ${d.nodes.length}개·전이 ${d.edges.length}개 — 9개·12개를 넘으면 나눠 그리는 게 읽기 쉬워요`);
  const labs = d.edges.map((e) => (e.label ? labelSize(e.label) : null));
  const G = layered(d.nodes.map((n) => ({ id: n.id, w: sizes.get(n.id).w, h: sizes.get(n.id).h, shape: n.shape === "choice" ? "diamond" : n.shape })), d.edges, d.dir,
    { labelW: Math.max(0, ...labs.map((s) => (s ? s.w : 0))), labelH: Math.max(12, ...labs.map((s) => (s ? s.h : 0))) });
  const loops = d.edges.filter((e) => e.from === e.to);
  return finishGraph(d, G, sizes, labs, loops.length ? 40 + Math.max(0, ...loops.map((e) => (e.label ? labelSize(e.label).w : 0))) : 0);
}

// ---------- ER ----------
export function layoutEr(d) {
  const focal = d.entities.filter((e) => e.focal);
  if (focal.length > 1) { d.notes.push("ER 강조(!)는 한 곳만 칠해요"); focal.slice(1).forEach((e) => { e.focal = false; }); }
  const sizes = new Map();
  for (const e of d.entities) {
    const name = wrap(e.name, "name14", 200, 2);
    const rows = e.fields.map((f) => ({ left: (f.keys.includes("PK") ? "# " : f.keys.includes("FK") ? "→ " : "") + f.name, right: f.type }));
    const fw = Math.max(0, ...rows.map((r) => textW(r.left, roleFor(r.left, "sub")) + textW(r.right, roleFor(r.right, "sub")) + 24));
    const w = Math.max(160, r4(Math.max(fw, ...name.map((l) => textW(l, "name14"))) + 32));
    const headH = r4(16 + 12 + name.length * lineH("name14") + 4);
    const h = headH + (rows.length ? r4(rows.length * 16 + 16) : 0);
    sizes.set(e.id, { w, h, lines: name, role: "name14", headH, rows });
  }
  const edges = d.rels.map((r) => ({ from: r.from, to: r.to, label: r.label, kind: r.dashed ? "dotted" : "solid", arrow: "none", focal: r.focal, ca: r.ca, cb: r.cb }));
  const labs = edges.map((e) => (e.label ? labelSize(e.label) : null));
  const cardW = 40;
  const G = layered(d.entities.map((e) => ({ id: e.id, w: sizes.get(e.id).w, h: sizes.get(e.id).h, shape: "rect" })), edges, "LR",
    { labelW: Math.max(0, ...labs.map((s) => (s ? s.w : 0))) + cardW * 2, labelH: 12 });
  const model = { ...d, nodes: d.entities.map((e) => ({ id: e.id, label: e.name, sub: "", shape: "rect", focal: e.focal })), edges };
  return finishGraph(model, G, sizes, labs, 0, {
    node: (r) => {
      const s = r.s, x = r.x, y = r.y;
      const t = r.n.focal ? "is-focal" : "is-node";
      const out = [I.rect(x, y, r.w, r.h, 6, "dg-under"), I.rect(x, y, r.w, r.h, 6, "dg-box " + t)];
      out.push(I.text(x + 12, y + 14, ["Entity"], "eyebrow", r.n.focal ? "is-accent" : "is-muted", "start"));
      out.push(I.text(x + 12, y + 28 + (s.lines.length * lineH("name14")) / 2, s.lines, "name14", "", "start"));
      if (s.rows.length) {
        out.push(I.line(x, y + s.headH, x + r.w, y + s.headH, "dg-rule"));
        s.rows.forEach((row, i) => {
          const yy = y + s.headH + 16 + i * 16;
          out.push(I.text(x + 12, yy, [row.left], roleFor(row.left, "sub"), "", "start"), I.text(x + r.w - 12, yy, [row.right], roleFor(row.right, "sub"), "is-muted", "end"));
        });
      }
      return out;
    },
    ends: (e, pts, placed) => {
      const out = [];
      for (const [p, q, t] of [[pts[0], pts[1], e.ca], [pts[pts.length - 1], pts[pts.length - 2], e.cb]]) {
        if (!t || !q) continue;
        const s = labelSize(t, "lab");
        const horiz = Math.abs(p[1] - q[1]) < 0.5;
        const dx = Math.sign(q[0] - p[0]), dy = Math.sign(q[1] - p[1]);
        const c = horiz ? { cx: p[0] + dx * (10 + s.w / 2), cy: p[1] - 6 - s.h / 2 } : { cx: p[0] + 6 + s.w / 2, cy: p[1] + dy * (10 + s.h / 2) };
        const ml = maskedLabel(c.cx, c.cy, t, "lab", e.focal ? "is-accent" : "is-muted");
        placed.push(ml.box);
        out.push(...ml.items);
      }
      return out;
    },
  });
}

// ---------- 순서도(시퀀스) ----------
export function layoutSequence(d) {
  const parts = d.parts;
  const P = parts.length;
  const col = new Map(parts.map((p, i) => [p.id, i]));
  const heads = parts.map((p) => {
    const lines = wrap(p.label, "name", 152, 2);
    const w = Math.max(104, r4(Math.max(...lines.map((l) => textW(l, "name")), p.sub ? textW(p.sub, roleFor(p.sub, "sub")) : 0) + 32));
    return { lines, w, h: Math.max(40, r4(nameBlockH(lines, p.sub, "name") + 20)) };
  });
  const headH = Math.max(40, ...heads.map((h) => h.h));
  const gaps = Array.from({ length: Math.max(0, P - 1) }, (_, i) => Math.max(160, r4((heads[i].w + heads[i + 1].w) / 2 + 40)));
  const msgs = d.steps.filter((s) => s.kind === "msg");
  if (P > 5) d.notes.push(`참가자 ${P}명 — 5명을 넘으면 나눠 그리는 게 읽기 쉬워요`);
  if (msgs.length > 12) d.notes.push(`메시지 ${msgs.length}개 — 12개를 넘으면 나눠 그리는 게 읽기 쉬워요`);
  const focalMsgs = msgs.filter((m) => m.focal);
  if (focalMsgs.length > 2) { d.notes.push("강조 메시지(!)는 두 개까지만 칠해요"); focalMsgs.slice(2).forEach((m) => { m.focal = false; }); }
  for (const m of msgs) {
    const a = col.get(m.from), b = col.get(m.to);
    const lw = m.text ? labelSize(m.text).w : 0;
    if (a === b) { if (a < P - 1) gaps[a] = Math.max(gaps[a], r4(lw + 72)); continue; }
    const lo = Math.min(a, b), hi = Math.max(a, b);
    let have = 0;
    for (let i = lo; i < hi; i++) have += gaps[i];
    const need = lw + 48;
    if (have < need) { const add = r4((need - have) / (hi - lo)); for (let i = lo; i < hi; i++) gaps[i] += add; }
  }
  const top = PAD + (d.title ? 48 : 0);
  const X = [g4(PAD + heads[0].w / 2)];
  for (let i = 1; i < P; i++) X.push(X[i - 1] + gaps[i - 1]);
  const lineItems = [], labelItems = [], frameItems = [], noteItems = [];
  let y = top + headH + 32;
  const stack = [];
  const frames = [];
  const grow = (x0, x1) => { for (const f of stack) { f.minX = Math.min(f.minX, x0); f.maxX = Math.max(f.maxX, x1); } };
  let maxR = X[P - 1] + heads[P - 1].w / 2, minL = X[0] - heads[0].w / 2;
  const see = (x0, x1) => { minL = Math.min(minL, x0); maxR = Math.max(maxR, x1); grow(x0, x1); };
  // 묶음 닫기(end·입력 끝 공용) — 부르기 전에 stack 에서 빼 둔다(바깥 묶음만 넓힌다)
  const closeFrame = (f) => {
    f.y1 = y;
    y += 20;
    if (!Number.isFinite(f.minX)) { f.minX = X[0]; f.maxX = X[0]; }
    f.x0 = f.minX - 24; f.x1 = Math.max(f.maxX + 24, f.x0 + 160);
    for (const g of stack) { g.minX = Math.min(g.minX, f.x0 - 4); g.maxX = Math.max(g.maxX, f.x1 + 4); }
    see(f.x0, f.x1);
  };
  for (const s of d.steps) {
    if (s.kind === "open") {
      const f = { op: s.op, guard: s.guard, y0: y - 8, minX: Infinity, maxX: -Infinity, divs: [], depth: stack.length };
      stack.push(f); frames.push(f);
      y += f.guard ? 44 : 28;
      continue;
    }
    if (s.kind === "else") { const f = stack[stack.length - 1]; if (f) { f.divs.push({ y, guard: s.guard }); y += s.guard ? 36 : 20; } continue; }
    if (s.kind === "end") {
      const f = stack.pop();
      if (f) closeFrame(f);
      continue;
    }
    if (s.kind === "note") {
      const cs = s.ids.map((id) => col.get(id));
      const lines = wrap(s.text, roleFor(s.text, "small"), 168, 4);
      const w = r4(Math.max(...lines.map((l) => textW(l, "small"))) + 24);
      const h = r4(lines.length * lineH("small") + 16);
      let x, ww = w;
      if (s.where === "over") { const lo = Math.min(...cs), hi = Math.max(...cs); ww = Math.max(w, X[hi] - X[lo] + 48); x = (X[lo] + X[hi]) / 2 - ww / 2; }
      else if (s.where === "left of") x = X[cs[0]] - 12 - w;
      else x = X[cs[0]] + 12;
      noteItems.push(I.rect(x, y, ww, h, 4, "dg-note"), I.text(x + ww / 2, y + h / 2, lines, "small"));
      see(x, x + ww);
      y += h + 20;
      continue;
    }
    if (s.kind !== "msg") continue;
    const a = col.get(s.from), b = col.get(s.to);
    const accent = s.focal;
    const c = "dg-edge" + (accent ? " is-accent" : "") + (s.dashed ? " is-dash" : "");
    const head = s.arrow === "none" ? null : s.arrow === "cross" ? "cross" : s.arrow === "open" ? "open" : accent ? "accent" : "arrow";
    const ls = s.text ? labelSize(s.text) : null;
    if (a === b) {
      const x = X[a];
      lineItems.push(I.path(roundPath([[x, y], [x + 32, y], [x + 32, y + 20], [x, y + 20]], 6), c, head));
      let right = x + 32;
      if (ls) { const ml = maskedLabel(x + 32 + 6 + ls.w / 2, y + 10, s.text, "lab", (accent ? "is-accent" : "is-muted") + " is-plain"); labelItems.push(...ml.items); right = ml.box.x + ml.box.w; }
      see(x, right);
      y += 48;
      continue;
    }
    y += ls ? ls.h + 6 : 0;
    const x1 = X[a], x2 = X[b];
    lineItems.push(I.line(x1, y, x2, y, c, head));
    if (ls) { const ml = maskedLabel((x1 + x2) / 2, y - 6 - ls.h / 2, s.text, "lab", (accent ? "is-accent" : "is-muted") + " is-plain"); labelItems.push(...ml.items); }
    see(Math.min(x1, x2), Math.max(x1, x2));
    y += 28;
  }
  while (stack.length) closeFrame(stack.pop());
  if (frames.length > 2) d.notes.push("묶음(loop·alt·opt)은 하나, 많아야 둘이 읽기 쉬워요");
  const bottom = y + 8;
  for (const f of frames) {
    frameItems.push(I.rect(f.x0, f.y0, f.x1 - f.x0, f.y1 - f.y0, 4, "dg-frame"));
    const tagW = Math.max(40, r4(textW(f.op, "eyebrow") + 16));
    frameItems.push(I.rect(f.x0, f.y0, tagW, 16, 2, "dg-tag"), I.text(f.x0 + tagW / 2, f.y0 + 8, [f.op], "eyebrow", "is-muted"));
    if (f.guard) frameItems.push(I.text(f.x0 + 12, f.y0 + 28, ["[" + f.guard + "]"], roleFor(f.guard, "lab"), "is-muted is-plain", "start"));
    for (const dv of f.divs) {
      frameItems.push(I.line(f.x0 + 8, dv.y, f.x1 - 8, dv.y, "dg-divider"));
      if (dv.guard) frameItems.push(I.text(f.x0 + 12, dv.y + 16, ["[" + dv.guard + "]"], roleFor(dv.guard, "lab"), "is-muted is-plain", "start"));
    }
  }
  const life = X.map((x) => I.line(x, top + headH, x, bottom, "dg-life"));
  const headItems = parts.map((p, i) => {
    const h = heads[i];
    const n = { ...p, shape: p.actor ? "round" : "rect" };
    return { k: "g", c: "dg-n", nid: "q" + i, items: nodeItems(n, X[i] - h.w / 2, top + (headH - h.h) / 2, h.w, h.h, { lines: h.lines, role: "name" }) };
  });
  const all = { width: r4(maxR + PAD), height: r4(bottom + PAD), items: [...titleItems(d), ...frameItems, ...life, ...lineItems, ...labelItems, ...noteItems, ...headItems] };
  if (minL < PAD) shiftItems(all, PAD - minL);
  return all;
}

/** 그림 전체를 오른쪽으로 dx 옮김(왼쪽 메모·틀이 넘칠 때) */
export function shiftItems(L, dx) {
  dx = r4(dx);
  const mv = (it) => {
    if (it.k === "g") { it.items.forEach(mv); return; }
    if ("x" in it) it.x += dx;
    if ("cx" in it) it.cx += dx;
    if ("x1" in it) { it.x1 += dx; it.x2 += dx; }
    if (it.pts) it.pts = it.pts.map(([x, y]) => [x + dx, y]);
    if (it.d) it.d = it.d.replace(/([MLQ ])(-?\d+(?:\.\d+)?),(-?\d+(?:\.\d+)?)/g, (m, p, x, y) => `${p}${rd(Number(x) + dx)},${y}`);
  };
  for (const it of L.items) if (!(it.k === "text" && it.c && it.c.includes("dg-title-keep"))) mv(it);
  L.width += dx;
}
