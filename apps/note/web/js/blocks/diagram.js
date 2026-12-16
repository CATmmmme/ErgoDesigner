// 도식(3차 B): ```diagram 짧은 문법과 ```mermaid(흐름도·순서도·상태도 등 일부)를 직접 읽어 SVG 로 그린다. AI·바깥 주소 없음.
// 디자인 출처: diagram-design 2.6.98 (MIT, Copyright (c) 2025 Cathryn Lavery — web/vendor/diagram-design-LICENSE).
//   옮긴 것은 디자인 규칙(색 역할·글 역할·선 굵기·직각 연결선·이름표 틈·종류별 배치 관례)뿐이고 코드는 옮기지 않았다.
// 왜 직접: 진짜 Mermaid 는 그릴 때 인라인 style·<style>·이벤트 속성을 넣어 이 앱의 CSP(style-src 'self')에 막힌다.
// 모듈: diagram-parse(글 → 모형) · diagram-layout(층 배치·순서도) · diagram-charts(타임라인 등) · diagram-export(CSS·내보내기) · diagram-geom(공용).
// 그리기는 createElementNS + setAttribute + textContent 만(innerHTML 글 조립 없음). 색·글꼴은 클래스 → theme.css 의 --dg-* 변수.
import { parseDiagram } from "./diagram-parse.js";
import { layoutFlow, layoutState, layoutEr, layoutSequence, EYEBROW } from "./diagram-layout.js";
import { layoutTimeline, layoutTree, layoutLayers, layoutQuadrant, layoutSwimlane, layoutPie, layoutBar } from "./diagram-charts.js";
import { lineH, rd } from "./diagram-geom.js";

export { parseDiagram };

const SVG_NS = "http://www.w3.org/2000/svg";
const SCALE = 1.25; // 12 단위 글이 화면에서 15 로 보이게
let uid = 0;

const LAYOUTS = {
  flow: layoutFlow, state: layoutState, er: layoutEr, sequence: layoutSequence, timeline: layoutTimeline, tree: layoutTree,
  layers: layoutLayers, quadrant: layoutQuadrant, swimlane: layoutSwimlane, pie: layoutPie, bar: layoutBar,
};
/** 그릴 거리가 있나 */
function hasContent(d) {
  switch (d.type) {
    case "flow": case "state": return d.nodes.length > 0;
    case "sequence": return d.parts.length > 0;
    case "er": return d.entities.length > 0;
    case "timeline": return d.events.length > 0;
    case "tree": return d.roots.length > 0;
    case "layers": return d.layers.length > 0;
    case "quadrant": return d.points.length > 0 || d.names.some(Boolean);
    case "swimlane": return d.lanes.length > 0;
    case "pie": return d.slices.length > 0;
    case "bar": return d.bars.length > 0;
    default: return false;
  }
}

/** 모형 → 그림 항목 {width, height, items}. 그릴 수 없으면 null */
export function layoutDiagram(d) {
  const f = LAYOUTS[d && d.type];
  if (!f || !hasContent(d)) return null;
  return f(d);
}

export const KIND_NAMES = { flow: "흐름도", state: "상태도", sequence: "순서도", er: "데이터 모델", timeline: "타임라인", tree: "트리", layers: "레이어 스택", quadrant: "사분면", swimlane: "스윔레인", pie: "원 그래프", bar: "막대 그래프" };

/** 읽는 이를 위한 한 문장(그림 모양 말고 내용) */
function describe(d) {
  const names = (list) => list.slice(0, 4).join(", ") + (list.length > 4 ? ` 외 ${list.length - 4}` : "");
  switch (d.type) {
    case "flow": case "state": return `${KIND_NAMES[d.type]}: ${names(d.nodes.map((n) => n.label).filter(Boolean))} 사이 화살표 ${d.edges.length}개.`;
    case "sequence": return `순서도: ${names(d.parts.map((p) => p.label))} 사이 메시지 ${d.steps.filter((s) => s.kind === "msg").length}개.`;
    case "er": return `데이터 모델: ${names(d.entities.map((e) => e.name))}, 관계 ${d.rels.length}개.`;
    case "timeline": return `타임라인: ${names(d.events.map((e) => `${e.when} ${e.name}`))}.`;
    case "tree": return `트리: ${names(d.roots.map((r) => r.name))} 아래 갈래.`;
    case "layers": return `레이어 스택(위에서 아래): ${names(d.layers.map((l) => l.name))}.`;
    case "quadrant": return `사분면: ${names(d.points.map((p) => p.name))}.`;
    case "swimlane": return `스윔레인: ${names(d.lanes.map((l) => l.name))} 줄, 단계 ${d.steps.length}개.`;
    case "pie": return `원 그래프: ${names(d.slices.map((s) => `${s.label} ${s.value}`))}.`;
    case "bar": return `막대 그래프: ${names(d.bars.map((b) => `${b.label} ${b.value}`))}.`;
    default: return "";
  }
}

// ---------- 그리기(DOM) ----------
const num = (v) => String(rd(v));
function mk(doc, tag, attrs = {}, cls) {
  const e = doc.createElementNS(SVG_NS, tag);
  for (const [k, v] of Object.entries(attrs)) if (v !== undefined && v !== null) e.setAttribute(k, typeof v === "number" ? num(v) : String(v));
  if (cls) e.setAttribute("class", cls);
  return e;
}

function markers(doc, id) {
  const defs = mk(doc, "defs");
  const m = (name, child, refX = 7) => {
    const mm = mk(doc, "marker", { id: `${id}-${name}`, markerWidth: 8, markerHeight: 6, refX, refY: 3, orient: "auto-start-reverse" });
    mm.append(child);
    defs.append(mm);
  };
  m("arrow", mk(doc, "polygon", { points: "0 0, 8 3, 0 6" }, "dg-head"));
  m("accent", mk(doc, "polygon", { points: "0 0, 8 3, 0 6" }, "dg-head is-accent"));
  m("link", mk(doc, "polygon", { points: "0 0, 8 3, 0 6" }, "dg-head is-link"));
  m("open", mk(doc, "polyline", { points: "0 0, 8 3, 0 6" }, "dg-head-line"));
  m("cross", mk(doc, "path", { d: "M2,0.5 L7,5.5 M7,0.5 L2,5.5" }, "dg-head-line"), 5);
  m("dot", mk(doc, "circle", { cx: 4, cy: 3, r: 2.5 }, "dg-head"), 5);
  return defs;
}

function drawItem(doc, it, id) {
  const e = drawItem0(doc, it, id);
  // 도식 고치기 창이 고를 때 쓰는 표시(내보내기 허용 목록에는 없어 빠진다)
  if (it.nid !== undefined && it.nid !== null) e.setAttribute("data-nid", String(it.nid));
  if (it.ei !== undefined) e.setAttribute("data-ei", String(it.ei));
  return e;
}
function drawItem0(doc, it, id) {
  const ends = (attrs) => {
    if (it.end) attrs["marker-end"] = `url(#${id}-${it.end})`;
    if (it.start) attrs["marker-start"] = `url(#${id}-${it.start})`;
    return attrs;
  };
  switch (it.k) {
    case "g": { const g = mk(doc, "g", {}, it.c); for (const x of it.items) g.append(drawItem(doc, x, id)); return g; }
    case "rect": return mk(doc, "rect", { x: it.x, y: it.y, width: Math.max(0, it.w), height: Math.max(0, it.h), rx: it.rx || undefined }, it.c);
    case "line": return mk(doc, "line", ends({ x1: it.x1, y1: it.y1, x2: it.x2, y2: it.y2 }), it.c);
    case "path": return mk(doc, "path", ends({ d: it.d }), it.c);
    case "circle": return mk(doc, "circle", { cx: it.cx, cy: it.cy, r: it.r }, it.c);
    case "poly": return mk(doc, "polygon", { points: it.pts.map((p) => `${num(p[0])},${num(p[1])}`).join(" ") }, it.c);
    case "text": {
      const t = mk(doc, "text", { x: it.x, y: it.y, "text-anchor": it.anchor || "middle" }, `dg-t dg-t-${it.role}${it.c ? " " + it.c : ""}`);
      if (it.lines.length <= 1) { t.textContent = it.lines[0] ?? ""; return t; }
      const lh = lineH(it.role);
      const y0 = it.y - ((it.lines.length - 1) * lh) / 2;
      it.lines.forEach((line, i) => { const s = mk(doc, "tspan", { x: it.x, y: y0 + i * lh }); s.textContent = line; t.append(s); });
      return t;
    }
    default: return mk(doc, "g");
  }
}

/** 그림 항목 → <svg> 요소 */
export function drawDiagram(doc, d, L) {
  const id = "dg" + ++uid;
  const svg = mk(doc, "svg", { viewBox: `0 0 ${num(L.width)} ${num(L.height)}`, width: Math.round(L.width * SCALE), height: Math.round(L.height * SCALE), role: "img", "aria-labelledby": `${id}-title ${id}-desc` }, "dg-svg dg-k-" + d.type); // dg-k-: 종류 표시(.dg-tree·.dg-bar 같은 모양 클래스와 겹치지 않게)
  const title = mk(doc, "title", { id: `${id}-title` });
  title.textContent = d.title || KIND_NAMES[d.type] || "도식";
  const desc = mk(doc, "desc", { id: `${id}-desc` });
  desc.textContent = describe(d);
  svg.append(title, desc, markers(doc, id), mk(doc, "rect", { x: 0, y: 0, width: L.width, height: L.height, rx: 8 }, "dg-bg"));
  for (const it of L.items) svg.append(drawItem(doc, it, id));
  return svg;
}

/** 지원 종류 안내(모르는 종류일 때) */
export const SUPPORTED = "흐름도(graph·flowchart)·순서도(sequenceDiagram)·상태도(stateDiagram)·타임라인·트리·조직도·mindmap·레이어·사분면·스윔레인·ER·원(pie)·막대(bar)";

/**
 * el 안에 도식을 그린다. 그리지 못하면 원문을 글로 보여 준다.
 * 돌려줌 {ok, type, notes}. 그렸으면 el 에 dg-ok 클래스(내보내기가 원문 줄을 뺄 때 쓴다).
 */
export function renderDiagram(el, src) {
  const doc = el.ownerDocument;
  el.replaceChildren();
  el.className = String(el.className || "").replace(/\s*\bdg-ok\b/g, "");
  const d = parseDiagram(src);
  let L = null;
  try { L = layoutDiagram(d); } catch (e) { (d.notes || (d.notes = [])).push("그리다 멈췄어요: " + String(e && e.message || e).slice(0, 80)); L = null; }
  if (!L) {
    const msg = doc.createElement("div");
    msg.className = "dg-unsupported";
    msg.textContent = d.type === "unknown" ? `이 도식 종류(${d.head})는 아직 그리지 못해요 — ${SUPPORTED} 을 그려요.` : d.notes && d.notes.length ? d.notes[d.notes.length - 1] : "그릴 내용이 없어요.";
    const pre = doc.createElement("pre");
    pre.className = "dg-src";
    pre.textContent = String(src || "");
    el.append(msg, pre);
    return { ok: false, type: d.type, notes: d.notes || [] };
  }
  el.append(drawDiagram(doc, d, L));
  el.className = (String(el.className || "") + " dg-ok").trim();
  if (d.notes && d.notes.length) {
    const n = doc.createElement("div");
    n.className = "dg-notes";
    n.textContent = d.notes.slice(0, 3).join(" · ") + (d.notes.length > 3 ? ` 외 ${d.notes.length - 3}` : "");
    el.append(n);
  }
  return { ok: true, type: d.type, notes: d.notes || [] };
}

export { EYEBROW };
