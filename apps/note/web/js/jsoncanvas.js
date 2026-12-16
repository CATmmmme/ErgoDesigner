// JSON Canvas 1.0(jsoncanvas.org, MIT 공개 규격) 읽기·쓰기. 모르는 키도 그대로 남긴다(왕복 보존).

export const SIDES = ["top", "right", "bottom", "left"];
export const ENDS = ["none", "arrow"];

export class CanvasFormatError extends Error {}

function num(v, name) {
  if (!Number.isInteger(v)) throw new CanvasFormatError(`${name} 값이 정수가 아닙니다`); // 규격 1.0: x·y·width·height 는 integer
  return v;
}

/** 글 → 문서 {nodes, edges, ...그 밖}. 빈 글은 빈 문서. 규격에 어긋나면 CanvasFormatError. */
export function parseCanvas(text) {
  if (!String(text || "").trim()) return { nodes: [], edges: [] };
  let doc;
  try { doc = JSON.parse(text); } catch (e) { throw new CanvasFormatError("JSON 을 읽지 못했어요: " + e.message); }
  if (!doc || typeof doc !== "object" || Array.isArray(doc)) throw new CanvasFormatError("캔버스 맨 위는 객체여야 합니다");
  const nodes = doc.nodes === undefined ? [] : doc.nodes;
  const edges = doc.edges === undefined ? [] : doc.edges;
  if (!Array.isArray(nodes) || !Array.isArray(edges)) throw new CanvasFormatError("nodes·edges 는 배열이어야 합니다");
  const ids = new Set();
  for (const n of nodes) {
    if (!n || typeof n !== "object") throw new CanvasFormatError("노드가 객체가 아닙니다");
    if (typeof n.id !== "string" || !n.id) throw new CanvasFormatError("노드 id 가 없습니다");
    if (ids.has(n.id)) throw new CanvasFormatError("같은 노드 id 가 두 번 있습니다: " + n.id);
    ids.add(n.id);
    if (typeof n.type !== "string") throw new CanvasFormatError("노드 종류가 없습니다");
    for (const k of ["x", "y", "width", "height"]) num(n[k], `노드 ${n.id} 의 ${k}`);
    if (n.type === "text" && typeof n.text !== "string") throw new CanvasFormatError(`텍스트 노드 ${n.id} 에 text 가 없습니다`);
    if (n.type === "file" && typeof n.file !== "string") throw new CanvasFormatError(`파일 노드 ${n.id} 에 file 이 없습니다`);
    if (n.type === "file" && n.subpath !== undefined && typeof n.subpath !== "string") throw new CanvasFormatError(`파일 노드 ${n.id} 의 subpath 가 글이 아닙니다`);
    if (n.type === "link" && typeof n.url !== "string") throw new CanvasFormatError(`링크 노드 ${n.id} 에 url 이 없습니다`);
  }
  const eids = new Set();
  for (const e of edges) {
    if (!e || typeof e !== "object" || typeof e.id !== "string") throw new CanvasFormatError("선 id 가 없습니다");
    if (eids.has(e.id)) throw new CanvasFormatError("같은 선 id 가 두 번 있습니다: " + e.id);
    eids.add(e.id);
    if (typeof e.fromNode !== "string" || typeof e.toNode !== "string") throw new CanvasFormatError(`선 ${e.id} 의 양 끝이 없습니다`);
    for (const k of ["fromNode", "toNode"]) if (!ids.has(e[k])) throw new CanvasFormatError(`선 ${e.id} 이 없는 노드를 가리킵니다: ${e[k]}`);
    for (const k of ["fromSide", "toSide"]) if (e[k] !== undefined && !SIDES.includes(e[k])) throw new CanvasFormatError(`선 ${e.id} 의 ${k} 가 올바르지 않습니다`);
    for (const k of ["fromEnd", "toEnd"]) if (e[k] !== undefined && !ENDS.includes(e[k])) throw new CanvasFormatError(`선 ${e.id} 의 ${k} 가 올바르지 않습니다`);
  }
  return { ...doc, nodes, edges };
}

/** 문서 → 글(탭 들여쓰기). 키 순서는 들어온 그대로. */
export function serializeCanvas(doc) {
  return JSON.stringify(doc, null, "\t");
}

export function newId() {
  const b = new Uint8Array(8);
  globalThis.crypto.getRandomValues(b);
  return [...b].map((x) => x.toString(16).padStart(2, "0")).join("");
}

/** 선 끝점(노드 변 가운데) */
export function anchor(node, side) {
  const { x, y, width: w, height: h } = node;
  switch (side) {
    case "top": return { x: x + w / 2, y };
    case "bottom": return { x: x + w / 2, y: y + h };
    case "left": return { x, y: y + h / 2 };
    default: return { x: x + w, y: y + h / 2 };
  }
}

/** 점에서 가장 가까운 변 */
export function nearestSide(node, p) {
  let best = "right", bd = Infinity;
  for (const s of SIDES) {
    const a = anchor(node, s);
    const d = (a.x - p.x) ** 2 + (a.y - p.y) ** 2;
    if (d < bd) { bd = d; best = s; }
  }
  return best;
}

/** 두 노드 사이에 알맞은 변 한 쌍 */
export function autoSides(a, b) {
  const ca = { x: a.x + a.width / 2, y: a.y + a.height / 2 };
  const cb = { x: b.x + b.width / 2, y: b.y + b.height / 2 };
  return { fromSide: nearestSide(a, cb), toSide: nearestSide(b, ca) };
}

export function removeNodes(doc, ids) {
  const set = new Set(ids);
  return { ...doc, nodes: doc.nodes.filter((n) => !set.has(n.id)), edges: doc.edges.filter((e) => !set.has(e.fromNode) && !set.has(e.toNode)) };
}

/** 그룹 안에 완전히 들어간 노드들 */
export function nodesInGroup(doc, group) {
  return doc.nodes.filter((n) => n.id !== group.id && n.x >= group.x && n.y >= group.y
    && n.x + n.width <= group.x + group.width && n.y + n.height <= group.y + group.height);
}

export function bounds(doc) {
  if (!doc.nodes.length) return { x: 0, y: 0, width: 0, height: 0 };
  let x0 = Infinity, y0 = Infinity, x1 = -Infinity, y1 = -Infinity;
  for (const n of doc.nodes) {
    x0 = Math.min(x0, n.x); y0 = Math.min(y0, n.y);
    x1 = Math.max(x1, n.x + n.width); y1 = Math.max(y1, n.y + n.height);
  }
  return { x: x0, y: y0, width: x1 - x0, height: y1 - y0 };
}

/** 캔버스가 가리키는 볼트 파일(그래프·백링크용) */
export function canvasFileRefs(doc) {
  return doc.nodes.filter((n) => n.type === "file" && n.file).map((n) => ({ file: n.file, subpath: n.subpath || null }));
}
