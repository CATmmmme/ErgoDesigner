// 그래프 자료 만들기와 힘 배치(force layout) — 화면과 무관한 순수 코드.

/**
 * notes: Map(경로 → {links:[{resolved, target}], tags:[이름]}) — 노트(.md)와 캔버스
 * files: 볼트 파일 경로 배열(첨부 포함)
 * opts: {showUnresolved, showTags, showAttachments, showOrphans, filter, center, depth}
 */
export function buildGraph(notes, files, opts = {}) {
  const o = { showUnresolved: false, showTags: false, showAttachments: false, showOrphans: true, filter: "", center: null, depth: 1, ...opts };
  const nodes = new Map();
  const edges = new Map();
  const fileSet = new Set(files);
  const label = (p) => p.replace(/\.md$/i, "").split("/").pop();
  const addNode = (id, kind, lbl) => { if (!nodes.has(id)) nodes.set(id, { id, kind, label: lbl, degree: 0 }); return nodes.get(id); };
  // 선은 하나로 합치되 방향(링크한 쪽 → 받은 쪽)은 남긴다 — 서로 걸면 both(화살표 양쪽)
  const addEdge = (a, b) => {
    if (a === b) return;
    const key = a < b ? a + "\u0000" + b : b + "\u0000" + a;
    const e = edges.get(key);
    if (!e) edges.set(key, { source: a, target: b });
    else if (e.source !== a) e.both = true;
  };
  for (const [p, info] of notes) addNode(p, p.toLowerCase().endsWith(".canvas") ? "canvas" : "note", label(p)).tags = (info.tags || []).map((t) => t.toLowerCase());
  for (const [p, info] of notes) {
    for (const l of info.links || []) {
      if (l.resolved && fileSet.has(l.resolved)) {
        if (notes.has(l.resolved)) addEdge(p, l.resolved);
        else if (o.showAttachments) { addNode(l.resolved, "attachment", l.resolved.split("/").pop()); addEdge(p, l.resolved); }
      } else if (!l.resolved && l.target && o.showUnresolved) {
        const id = "?" + l.target.toLowerCase();
        addNode(id, "unresolved", l.target);
        addEdge(p, id);
      }
    }
    if (o.showTags) for (const t of info.tags || []) { const id = "#" + t.toLowerCase(); addNode(id, "tag", "#" + t); addEdge(p, id); }
  }
  for (const e of edges.values()) { nodes.get(e.source).degree++; nodes.get(e.target).degree++; }
  // 없는 노트 링크는 대소문자만 달라도 같은 폴더 — 층 폴더 철자는 볼트의 실제 폴더(보기 옵션과 무관하게 노트·파일 전부),
  // 실제 폴더가 없으면 그 폴더를 가리킨 링크 철자 가운데 가장 앞선 것으로 맞춘다(노트 순서·옵션에 따라 숨김 키가 바뀌지 않게) [AI 제안]
  const spell = new Map(), guess = new Map();
  const least = (m, d) => { const k = d.toLowerCase(); if (!m.has(k) || d < m.get(k)) m.set(k, d); };
  for (const [p] of notes) least(spell, topDir(p));
  for (const f of files) least(spell, topDir(f));
  for (const n of nodes.values()) if (n.kind === "unresolved") least(guess, topDir(n.label));
  for (const n of nodes.values()) if (n.kind === "unresolved") { const k = topDir(n.label).toLowerCase(); n.dir = spell.get(k) ?? guess.get(k); }
  let keep = new Set(nodes.keys());
  if (o.center) {
    const adj = new Map();
    for (const e of edges.values()) {
      if (!adj.has(e.source)) adj.set(e.source, []);
      if (!adj.has(e.target)) adj.set(e.target, []);
      adj.get(e.source).push(e.target);
      adj.get(e.target).push(e.source);
    }
    keep = new Set(nodes.has(o.center) ? [o.center] : []); // 지운 노트·링크 없는 첨부가 중심이면 빈 그래프(전체 그래프 아님)
    let frontier = [...keep];
    for (let d = 0; d < Math.max(1, Math.min(5, o.depth)); d++) {
      const next = [];
      for (const n of frontier) for (const m of adj.get(n) || []) if (!keep.has(m)) { keep.add(m); next.push(m); }
      frontier = next;
    }
  }
  const match = compileQuery(o.filter);
  if (match) for (const id of [...keep]) if (id !== o.center && !match(nodes.get(id))) keep.delete(id);
  if (!o.showOrphans && !o.center) for (const id of [...keep]) if (nodes.get(id).degree === 0) keep.delete(id);
  const outNodes = [...keep].map((id) => nodes.get(id));
  const outEdges = [...edges.values()].filter((e) => keep.has(e.source) && keep.has(e.target));
  return { nodes: outNodes, links: outEdges };
}

/**
 * 찾기 조건(옵시디언 찾기 꼴의 일부): 낱말은 모두 맞아야 하고(그리고), 앞에 - 를 붙이면 뺀다.
 * path:폴더 = 경로에 든 것, file:이름 = 이름에 든 것, tag:#태그 = 그 태그(하위 태그 a/b 도), "따옴표" = 띄어쓰기 포함 한 낱말.
 * 빈 조건이면 null. 돌려주는 함수는 노드 {id, kind, label, tags} 를 받는다.
 */
export function compileQuery(q) {
  const terms = [];
  for (const m of String(q || "").matchAll(/(-?)(?:(path|file|tag):)?(?:"([^"]*)"?|(\S+))/gi)) {
    const op = (m[2] || "").toLowerCase();
    let v = (m[3] ?? m[4] ?? "").toLowerCase();
    if (op === "tag") v = v.replace(/^#/, "");
    if (!v || (!op && /^-?(path|file|tag):$/.test(v))) continue; // 치는 중인 'path:' 는 아직 조건 아님
    terms.push({ neg: !!m[1], op, v });
  }
  if (!terms.length) return null;
  const tagHit = (t, v) => t === v || t.startsWith(v + "/");
  const hit = (n, t) => {
    const id = n.id.toLowerCase();
    if (t.op === "path") return n.kind !== "tag" && n.kind !== "unresolved" && id.includes(t.v);
    if (t.op === "file") return n.label.toLowerCase().includes(t.v);
    if (t.op === "tag") return n.kind === "tag" ? tagHit(id.slice(1), t.v) : (n.tags || []).some((x) => tagHit(x, t.v));
    return n.label.toLowerCase().includes(t.v) || id.includes(t.v);
  };
  return (n) => terms.every((t) => hit(n, t) !== t.neg);
}

/** 무리 색: 노드마다 처음 맞는 무리 번호를 n.group 에(없으면 -1). 무리별 노드 수를 돌려준다. */
export function applyGroups(nodes, groups) {
  const tests = (groups || []).map((g) => compileQuery(g.query));
  const counts = tests.map(() => 0);
  for (const n of nodes) {
    n.group = -1;
    for (let i = 0; i < tests.length; i++) if (tests[i] && tests[i](n)) { n.group = i; counts[i]++; break; }
  }
  return counts;
}

const TAG_LAYER = "#태그";
const topDir = (path) => (path.includes("/") ? path.split("/")[0] : "");

/** 맨 위 폴더가 층 기준이다. 없는 노트는 링크 대상 폴더(buildGraph 가 n.dir 로 철자를 맞춤)로 나눈다.
 *  #태그 라는 실제 폴더는 태그 층과 안 합쳐지게 앞에 "/" 를 붙인 키를 쓴다(폴더 이름에는 "/" 가 없다). */
export function layerKey(n) {
  if (n.kind === "tag") return TAG_LAYER;
  const dir = n.kind === "unresolved" ? (n.dir ?? topDir(n.label ?? n.id.slice(1))) : topDir(n.id);
  return dir === TAG_LAYER ? "/" + dir : dir;
}

/** 층 목록과 노드 수. 루트 → 한국어 폴더 이름 순 → 태그. 입력 노드는 바꾸지 않는다. */
export function buildLayers(nodes) {
  const counts = new Map();
  for (const n of nodes) { const key = layerKey(n); counts.set(key, (counts.get(key) || 0) + 1); }
  const dirName = (key) => key.replace(/^\//, "");
  return [...counts].sort(([a], [b]) => a === b ? 0 : a === "" || b === TAG_LAYER ? -1 : b === "" || a === TAG_LAYER ? 1 : dirName(a).localeCompare(dirName(b), "ko"))
    .map(([key, count]) => ({ key, name: key === "" ? "루트" : key === TAG_LAYER ? "태그" : dirName(key), count }));
}

/** ForceSim의 원래 노드 번호(s·t)는 유지하며 숨긴 층과 그 층에 닿는 선을 뺀다. */
export function visibleLayerGraph(nodes, links, hiddenLayers) {
  const hidden = new Set(hiddenLayers);
  const visible = nodes.map((n) => !hidden.has(layerKey(n)));
  return { nodes: nodes.filter((_, i) => visible[i]), links: links.filter((l) => visible[l.s] && visible[l.t]) };
}

/** 사용자가 간격을 정하기 전 처음 간격: 층 수가 많으면 쌓은 높이가 일정하도록 줄인다. 막대 최소 40 아래로는 안 간다.
 *  [AI 제안] 쌓은 높이 상한 1000, 최대 간격 160(기존 기본값) — 사용자 확인 전 값. */
export function autoLayerGap(count) {
  const [min, , step] = GRAPH_RANGES.layerGap;
  return count < 2 ? GRAPH_DEFAULTS.layerGap : Math.max(min, Math.min(GRAPH_DEFAULTS.layerGap, Math.floor(1000 / (count - 1) / step) * step));
}

// 보기 각도는 도 단위. pitch 0은 위에서 내려다보기이며 85에서도 역투영이 가능하다.
export function normalizeCamera(cam = {}) {
  return { yaw: Number.isFinite(cam.yaw) ? cam.yaw : -30, pitch: Number.isFinite(cam.pitch) ? Math.max(0, Math.min(85, cam.pitch)) : 55 };
}

/** z축 회전 뒤 기울이는 직교 투영. depth가 클수록 눈에 가까워 뒤에서 앞으로 그린다. */
export function project(x, y, z, cam) {
  const { yaw, pitch } = normalizeCamera(cam), a = yaw * Math.PI / 180, b = pitch * Math.PI / 180;
  const u = x * Math.cos(a) - y * Math.sin(a), v = x * Math.sin(a) + y * Math.cos(a);
  return { sx: u, sy: v * Math.cos(b) - z * Math.sin(b), depth: v * Math.sin(b) + z * Math.cos(b) };
}

/** 화면 이동·확대를 벗긴 투영 좌표를 지정한 층 평면 위 x·y로 되돌린다. */
export function unprojectOnPlane(sx, sy, z, cam) {
  const { yaw, pitch } = normalizeCamera(cam), a = yaw * Math.PI / 180, b = pitch * Math.PI / 180;
  const v = (sy + z * Math.sin(b)) / Math.cos(b);
  return { x: sx * Math.cos(a) + v * Math.sin(a), y: -sx * Math.sin(a) + v * Math.cos(a) };
}

// 그래프 설정(사용자 2026-10-25 "그래프뷰 설정도 추가해줘" — 옵시디언 그래프 설정 기준). 막대 범위는 [최소, 최대, 눈금].
export const GRAPH_RANGES = {
  textFade: [0, 2, 0.05], nodeSize: [0.3, 3, 0.1], linkWidth: [0.3, 5, 0.1],
  centerForce: [0, 1, 0.01], repelForce: [0, 20, 0.5], linkForce: [0, 1, 0.01], linkDistance: [20, 400, 5],
  layerGap: [40, 600, 10],
};
const BOOLS = ["showUnresolved", "showTags", "showAttachments", "showOrphans", "showHidden", "arrows", "motion", "panelOpen", "layers3d", "layerGapSet"];
export const GROUP_COLORS = ["#e0a050", "#b070e0", "#50b0e0", "#e06080", "#60c080", "#d0d050"];
export const GRAPH_DEFAULTS = Object.freeze({
  filter: "", showUnresolved: false, showTags: false, showAttachments: false, showOrphans: true, showHidden: false, depth: 1,
  groups: [], arrows: false, textFade: 0.55, nodeSize: 1, linkWidth: 1, motion: true,
  centerForce: 0.5, repelForce: 10, linkForce: 0.5, linkDistance: 70, panelOpen: false,
  layers3d: false, layerGap: 160, layerGapSet: false, hiddenLayers: [],
});

/** 숫자 설정 하나를 범위·눈금에 맞춘다. 숫자가 아니면 fallback(빈 칸·글자). */
export function clampSetting(key, v, fallback = GRAPH_DEFAULTS[key]) {
  const [min, max, step] = GRAPH_RANGES[key];
  const x = v === "" || v === null || v === undefined ? NaN : Number(v);
  if (!Number.isFinite(x)) return fallback;
  return Number(Math.min(max, Math.max(min, min + Math.round((x - min) / step) * step)).toFixed(4));
}

/** 저장된 설정(옛 판·손댄 파일 포함)을 믿지 않고 꼴을 맞춘다. base 는 사용자 기본값. 무리는 새 배열(공유 안 함). */
export function normalizeSettings(s = {}, base = GRAPH_DEFAULTS) {
  const b = { ...GRAPH_DEFAULTS, ...(base || {}) };
  const o = { ...b, ...(s || {}) };
  for (const k of Object.keys(GRAPH_RANGES)) o[k] = clampSetting(k, o[k], clampSetting(k, b[k]));
  for (const k of BOOLS) o[k] = !!o[k];
  o.filter = typeof o.filter === "string" ? o.filter : "";
  o.hiddenLayers = [...new Set((Array.isArray(o.hiddenLayers) ? o.hiddenLayers : []).filter((v) => typeof v === "string"))];
  o.depth = Math.max(1, Math.min(3, Math.round(Number(o.depth)) || 1));
  o.groups = (Array.isArray(o.groups) ? o.groups : []).filter((g) => g && typeof g.query === "string")
    .map((g, i) => ({ query: g.query, color: /^#[0-9a-f]{6}$/i.test(g.color) ? g.color : GROUP_COLORS[i % GROUP_COLORS.length] }));
  return o;
}

/** 막대 값 → 힘 배치 값(기본 막대 값이 예전 고정값과 같다) */
export function forceOpts(s) {
  return { center: s.centerForce * 0.02, repel: s.repelForce * 6, linkStrength: s.linkForce * 0.16, linkDistance: s.linkDistance };
}

/** 이름 글자 비침: 확대 k 가 기준 t 이상이면 1, 기준의 60% 아래면 0, 그 사이는 서서히. t=0 이면 늘 보임. */
export function labelAlpha(k, t) {
  if (t <= 0) return 1;
  return Math.min(1, Math.max(0, (k / t - 0.6) / 0.4));
}

function rng(seed) {
  let s = seed >>> 0 || 1;
  return () => { s ^= s << 13; s ^= s >>> 17; s ^= s << 5; return ((s >>> 0) % 1e6) / 1e6; };
}

const EXACT_LIMIT = 600; // 이보다 많으면 사분 트리 근사

/** 큰 그래프의 걸음 상한(첫 배치) */
export function stepBudget(n) {
  return n > 5000 ? 150 : n > 2000 ? 220 : 300;
}

/**
 * 늘 출렁임(R0682, 사용자 2026-11-24 "항상 라이브로 움직이게 해줘"): 첫 배치가 식은 뒤(alpha <= rest)에는 힘 계산 없이
 * 노드마다 위상·속도가 다른 작은 타원 궤도만 더한다. 궤도 오프셋은 노드 기준 자리에서 |o| <= amp·√2 라 오래 돌려도 퍼지거나 떠내려가지 않는다.
 * 값은 모두 [AI 제안] — 실측·근거는 docs/설계도.md R0682 절.
 *   amp: 화면 기준 진폭(px, 확대로 나눠 세상 좌표로 바꿔 쓴다) · period: 평균 한 바퀴(ms) · ease: 오프셋이 목표를 따라가는 비율(바뀐 확대·놓은 노드가 튀지 않게)
 *   rest: 이 아래로 식으면 힘 계산을 건너뜀(첫 배치 runFor 의 멈춤값과 같다) · maxRatio: 진폭 상한 = 연결 거리의 이 배 · frameMs: 한 걸음의 최소 간격(주사율 무관)
 */
export const LIVE = Object.freeze({ amp: 3, period: 7000, ease: 0.15, rest: 0.01, maxRatio: 0.5, frameMs: 15 });

/** 늘 출렁임의 걸음 간격(프레임 수). 0 이면 이 크기에서는 늘 출렁이지 않는다(식으면 멈춤). 한 프레임 평균 8ms 안이 되게 층 보기 실측(2000개 7.9ms·3000개 11.7ms·5000개 19.3ms)으로 정했다 — 5000 넘는 크기는 재 보지 않아 끔. 표는 설계도 R0682. */
export function liveStride(n) {
  return n <= 2000 ? 1 : n <= 3000 ? 2 : n <= 5000 ? 4 : 0;
}

/** 힘 배치. 노드끼리 밀고, 선은 당기고, 가운데로 살짝 모은다. */
export class ForceSim {
  constructor(graph, opts = {}) {
    this.opts = { linkDistance: 70, linkStrength: 0.08, repel: 60, center: 0.01, decay: 0.55, ...opts };
    this.alpha = 1;
    const rand = rng(opts.seed || 7);
    this.nodes = graph.nodes.map((n, i) => {
      const prev = opts.prev && opts.prev.get(n.id);
      const r = 12 * Math.sqrt(i + 1), t = i * 2.399963;
      return { ...n, x: prev ? prev.x : r * Math.cos(t) + rand(), y: prev ? prev.y : r * Math.sin(t) + rand(), vx: 0, vy: 0, fx: null, fy: null };
    });
    this.index = new Map(this.nodes.map((n, i) => [n.id, i]));
    this.links = graph.links.map((l) => ({ s: this.index.get(l.source), t: this.index.get(l.target), both: !!l.both })).filter((l) => l.s !== undefined && l.t !== undefined);
  }

  /** 막대를 움직이면 배치를 새로 만들지 않고 힘 값만 바꾼다 */
  setForces(o) { Object.assign(this.opts, o); }

  step() {
    const { nodes, links, opts } = this;
    const n = nodes.length;
    const a = this.alpha;
    if (n > EXACT_LIMIT) this._repelTree(a);
    else {
      // 노드가 적으면 모든 쌍을 정확히 센다
      for (let i = 0; i < n; i++) {
        const p = nodes[i];
        for (let j = i + 1; j < n; j++) {
          const q = nodes[j];
          let dx = p.x - q.x, dy = p.y - q.y;
          let d2 = dx * dx + dy * dy;
          if (d2 < 0.01) { dx = (i - j) * 0.1 || 0.1; dy = 0.1; d2 = dx * dx + dy * dy; }
          const f = (opts.repel * a) / d2; // 힘은 거리에 반비례
          const fx = dx * f, fy = dy * f;
          p.vx += fx; p.vy += fy;
          q.vx -= fx; q.vy -= fy;
        }
      }
    }
    for (const l of links) {
      const p = nodes[l.s], q = nodes[l.t];
      const dx = q.x - p.x, dy = q.y - p.y;
      const d = Math.sqrt(dx * dx + dy * dy) || 1;
      const f = ((d - opts.linkDistance) / d) * opts.linkStrength * a;
      p.vx += dx * f; p.vy += dy * f;
      q.vx -= dx * f; q.vy -= dy * f;
    }
    for (const p of nodes) {
      p.vx -= p.x * opts.center * a;
      p.vy -= p.y * opts.center * a;
      if (p.fx !== null) { p.x = p.fx; p.y = p.fy; p.vx = p.vy = 0; continue; }
      p.vx *= opts.decay; p.vy *= opts.decay;
      const sp = Math.hypot(p.vx, p.vy);
      if (sp > 40) { p.vx *= 40 / sp; p.vy *= 40 / sp; }
      p.x += p.vx; p.y += p.vy;
    }
    this.alpha = Math.max(0, this.alpha * 0.985);
    this.steps = (this.steps || 0) + 1;
    return this.alpha;
  }

  /**
   * 밀기를 Barnes-Hut 사분 트리로 근사한다: 멀리 있는 칸은 칸의 무게 중심 하나로 본다.
   * O(n log n). theta 가 클수록 빠르고 거칠다.
   */
  _repelTree(a) {
    const nodes = this.nodes, n = nodes.length, opts = this.opts;
    const theta2 = (opts.theta || 0.9) ** 2;
    const X = this._X && this._X.length === n ? this._X : (this._X = new Float64Array(n));
    const Y = this._Y && this._Y.length === n ? this._Y : (this._Y = new Float64Array(n));
    const order = this._order && this._order.length === n ? this._order : (this._order = new Int32Array(n));
    const tmp = this._tmp && this._tmp.length === n ? this._tmp : (this._tmp = new Int32Array(n));
    let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
    for (let i = 0; i < n; i++) {
      const x = nodes[i].x, y = nodes[i].y;
      X[i] = x; Y[i] = y; order[i] = i;
      if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y;
    }
    const size0 = Math.max(x1 - x0, y1 - y0, 1) * 1.0001;
    // 칸 배열(넉넉히 잡고 모자라면 늘린다)
    let cap = this._cap || 0;
    if (cap < 4 * n + 8) { cap = 4 * n + 8; this._cap = cap; this._cS = new Int32Array(cap); this._cE = new Int32Array(cap); this._cC = new Int32Array(cap); this._cX = new Float64Array(cap); this._cY = new Float64Array(cap); this._cW = new Float64Array(cap); }
    let cS = this._cS, cE = this._cE, cC = this._cC, cX = this._cX, cY = this._cY, cW = this._cW;
    let used = 1;
    const grow = () => {
      const nc = cap * 2;
      const g = (A, T) => { const b = new T(nc); b.set(A); return b; };
      cS = this._cS = g(cS, Int32Array); cE = this._cE = g(cE, Int32Array); cC = this._cC = g(cC, Int32Array);
      cX = this._cX = g(cX, Float64Array); cY = this._cY = g(cY, Float64Array); cW = this._cW = g(cW, Float64Array);
      cap = this._cap = nc;
    };
    // 만들기: 칸 c 가 order[s..e) 를 맡는다. 자식 4개는 cC[c] 부터 붙어 있다(-1 이면 잎).
    const stack = [[0, 0, n, x0, y0, size0, 0]];
    while (stack.length) {
      const [c, s, e, bx, by, sz, depth] = stack.pop();
      cS[c] = s; cE[c] = e; cW[c] = sz;
      let sx = 0, sy = 0;
      for (let k = s; k < e; k++) { sx += X[order[k]]; sy += Y[order[k]]; }
      const cnt = e - s;
      cX[c] = cnt ? sx / cnt : 0; cY[c] = cnt ? sy / cnt : 0;
      if (cnt <= 1 || depth >= 24) { cC[c] = -1; continue; }
      const hf = sz / 2, mx = bx + hf, my = by + hf;
      const counts = [0, 0, 0, 0];
      for (let k = s; k < e; k++) { const i = order[k]; counts[(X[i] >= mx ? 1 : 0) + (Y[i] >= my ? 2 : 0)]++; }
      const at = [s, s + counts[0], s + counts[0] + counts[1], s + counts[0] + counts[1] + counts[2]];
      const pos = at.slice();
      for (let k = s; k < e; k++) { const i = order[k]; tmp[pos[(X[i] >= mx ? 1 : 0) + (Y[i] >= my ? 2 : 0)]++] = i; }
      for (let k = s; k < e; k++) order[k] = tmp[k];
      while (used + 4 > cap) grow();
      const base = used; used += 4;
      cC[c] = base;
      for (let q = 0; q < 4; q++) {
        const qs = at[q], qe = q < 3 ? at[q + 1] : e;
        stack.push([base + q, qs, qe, q & 1 ? mx : bx, q & 2 ? my : by, hf, depth + 1]);
      }
    }
    // 힘 계산
    const k0 = opts.repel * a;
    const st = new Int32Array(1024);
    for (let i = 0; i < n; i++) {
      const xi = X[i], yi = Y[i];
      let fx = 0, fy = 0, top = 0;
      st[top++] = 0;
      while (top) {
        const c = st[--top];
        const cnt = cE[c] - cS[c];
        if (!cnt) continue;
        let dx = xi - cX[c], dy = yi - cY[c];
        const d2 = dx * dx + dy * dy;
        if (cC[c] < 0) {
          for (let k = cS[c]; k < cE[c]; k++) {
            const j = order[k];
            if (j === i) continue;
            let ex = xi - X[j], ey = yi - Y[j];
            let e2 = ex * ex + ey * ey;
            if (e2 < 0.01) { ex = (i - j) * 0.1 || 0.1; ey = 0.1; e2 = ex * ex + ey * ey; }
            fx += (ex * k0) / e2; fy += (ey * k0) / e2;
          }
        } else if (cW[c] * cW[c] < theta2 * d2) {
          const f = (k0 * cnt) / Math.max(d2, 1);
          fx += dx * f; fy += dy * f;
        } else {
          // 깊이 24 상한이라 쌓이는 칸은 많아야 3×24+4 개 — 1024 칸이면 넘치지 않는다
          const b = cC[c];
          st[top++] = b; st[top++] = b + 1; st[top++] = b + 2; st[top++] = b + 3;
        }
      }
      nodes[i].vx += fx; nodes[i].vy += fy;
    }
  }

  /** 시간 예산(ms) 안에서 몇 걸음 돈다 — 화면이 멈추지 않게 프레임마다 나눠 부른다. 돈 걸음 수를 돌려준다. */
  runFor(ms, maxSteps = Infinity) {
    const t0 = (globalThis.performance || Date).now();
    let k = 0;
    while (k < maxSteps && this.alpha > 0.01) {
      this.step(); k++;
      if ((globalThis.performance || Date).now() - t0 >= ms) break;
    }
    return k;
  }

  run(maxSteps = 300) {
    for (let i = 0; i < maxSteps && this.alpha > 0.01; i++) this.step();
    return this;
  }

  reheat(v = 0.5) { this.alpha = Math.max(this.alpha, v); }

  /**
   * 늘 출렁임 한 걸음(LIVE 설명). t: 시각(ms, 걸음 간격과 무관하게 빠르기 일정), amp: 세상 좌표 진폭.
   * 노드는 기준 자리 + 오프셋(p.ox·p.oy)이다 — 목표 궤도를 ease 비율로 따라가고, 고정(fx)된 노드는 0 으로 둔다.
   */
  drift(t, amp) {
    const nodes = this.nodes, n = nodes.length;
    if (!this._ph || this._ph.length !== n) {
      const ph = (this._ph = new Float64Array(n)), wx = (this._wx = new Float64Array(n)), wy = (this._wy = new Float64Array(n));
      const w = (2 * Math.PI) / LIVE.period;
      for (let i = 0; i < n; i++) { ph[i] = i * 2.399963; wx[i] = w * (0.8 + 0.4 * ((i * 0.618034) % 1)); wy[i] = w * (0.8 + 0.4 * ((i * 0.754877) % 1)); }
    }
    const ph = this._ph, wx = this._wx, wy = this._wy;
    for (let i = 0; i < n; i++) {
      const p = nodes[i];
      if (p.fx !== null) { p.ox = p.oy = 0; continue; }
      const ox = p.ox || 0, oy = p.oy || 0;
      const nx = ox + (amp * Math.sin(wx[i] * t + ph[i]) - ox) * LIVE.ease;
      const ny = oy + (amp * Math.sin(wy[i] * t + 1.7 * ph[i]) - oy) * LIVE.ease;
      p.x += nx - ox; p.y += ny - oy; p.ox = nx; p.oy = ny;
    }
  }

  nodeAt(x, y, radius = 10, scale = 1) {
    let best = null, bd = Infinity;
    for (const p of this.nodes) {
      const d = (p.x - x) ** 2 + (p.y - y) ** 2;
      const r = nodeRadius(p, scale) + radius;
      if (d < r * r && d < bd) { bd = d; best = p; }
    }
    return best;
  }
}

export function nodeRadius(n, scale = 1) {
  return (5 + Math.min(10, Math.sqrt(n.degree || 0) * 2)) * scale;
}
