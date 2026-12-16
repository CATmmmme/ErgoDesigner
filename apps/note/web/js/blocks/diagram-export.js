// 도식 모양(CSS 글)·내보내기용 SVG 글 만들기(허용 목록). 순수 — DOM 은 읽기만 한다.
// 화면 CSS(blocks.css 의 /* dg:start */ … /* dg:end */)와 내보내기 CSS 는 같은 글이어야 한다(시험이 비교).
// 값은 모두 var(--dg-*) — 실제 값은 theme.css 한 곳.
// 규칙 출처: diagram-design 2.6.98(MIT, Cathryn Lavery) style-guide.md — 코드는 옮기지 않고 색 역할·굵기·글 역할만 옮겼다.
import { escapeHtml } from "../sanitize.js";

export const DIAGRAM_CSS = `.nb-diagram{margin:var(--s4) 0}
.nb-diagram-box{overflow-x:auto}
.dg-svg{display:block;max-width:100%;height:auto;margin:0 auto}
.dg-bg{fill:var(--dg-paper)}
.dg-under,.dg-mask{fill:var(--dg-paper)}
.dg-box{fill:var(--dg-node);stroke:var(--dg-ink);stroke-width:var(--dg-sw-box)}
.dg-box.is-ext{fill:var(--dg-ext);stroke:var(--dg-ext-line)}
.dg-box.is-store{fill:var(--dg-store);stroke:var(--dg-muted)}
.dg-box.is-input{fill:var(--dg-input);stroke:var(--dg-soft)}
.dg-box.is-opt{fill:var(--dg-opt);stroke:var(--dg-opt-line);stroke-dasharray:var(--dg-dash-opt)}
.dg-box.is-focal{fill:var(--dg-accent-tint);stroke:var(--dg-accent)}
.dg-inner{fill:none;stroke:var(--dg-ink);stroke-width:var(--dg-sw-hair)}
.dg-edge{fill:none;stroke:var(--dg-muted);stroke-width:var(--dg-sw-edge)}
.dg-edge.is-accent{stroke:var(--dg-accent);stroke-width:var(--dg-sw-accent)}
.dg-edge.is-link{stroke:var(--dg-link)}
.dg-edge.is-dash{stroke-dasharray:var(--dg-dash)}
.dg-head{fill:var(--dg-muted)}
.dg-head.is-accent{fill:var(--dg-accent)}
.dg-head.is-link{fill:var(--dg-link)}
.dg-head-line{fill:none;stroke:var(--dg-muted);stroke-width:var(--dg-sw-box)}
.dg-dot{fill:var(--dg-ink)}
.dg-dot.is-muted{fill:var(--dg-muted)}
.dg-dot.is-accent{fill:var(--dg-accent)}
.dg-ring{fill:none;stroke:var(--dg-ink);stroke-width:var(--dg-sw-box)}
.dg-ring.is-accent{stroke:var(--dg-accent)}
.dg-rule,.dg-lane,.dg-plot{fill:none;stroke:var(--dg-rule);stroke-width:var(--dg-sw-box)}
.dg-stack{fill:none;stroke:var(--dg-muted);stroke-width:var(--dg-sw-box)}
.dg-life{stroke:var(--dg-life);stroke-width:var(--dg-sw-box);stroke-dasharray:var(--dg-dash-life)}
.dg-frame{fill:var(--dg-frame);stroke:var(--dg-frame-line);stroke-width:var(--dg-sw-box)}
.dg-tag{fill:var(--dg-paper);stroke:var(--dg-frame-line);stroke-width:var(--dg-sw-box)}
.dg-divider{stroke:var(--dg-opt-line);stroke-width:var(--dg-sw-box);stroke-dasharray:var(--dg-dash-opt)}
.dg-note{fill:var(--dg-note);stroke:var(--dg-rule-solid);stroke-width:var(--dg-sw-hair)}
.dg-base,.dg-axis{stroke:var(--dg-muted);stroke-width:var(--dg-sw-box)}
.dg-drop{stroke:var(--dg-drop);stroke-width:var(--dg-sw-box)}
.dg-tree{stroke:var(--dg-muted);stroke-width:var(--dg-sw-box)}
.dg-grid{stroke:var(--dg-grid);stroke-width:var(--dg-sw-box)}
.dg-bar{fill:var(--dg-bar)}
.dg-bar.is-accent{fill:var(--dg-accent)}
.dg-slice{stroke:var(--dg-paper);stroke-width:var(--dg-sw-accent)}
.dg-s1{fill:var(--dg-s1)}.dg-s2{fill:var(--dg-s2)}.dg-s3{fill:var(--dg-s3)}.dg-s4{fill:var(--dg-s4)}.dg-s5{fill:var(--dg-s5)}
.dg-slice.is-accent{fill:var(--dg-accent)}
.dg-t{fill:var(--dg-ink);font-family:var(--dg-sans);font-size:var(--dg-fs-name);dominant-baseline:central}
.dg-t.is-muted{fill:var(--dg-muted)}
.dg-t.is-accent{fill:var(--dg-accent)}
.dg-t.is-strong{fill:var(--dg-ink-strong);font-weight:var(--dg-w-name)}
.dg-t-name{font-weight:var(--dg-w-name)}
.dg-t-name14{font-size:var(--dg-fs-name14);font-weight:var(--dg-w-name)}
.dg-t-name16{font-size:var(--dg-fs-name16);font-weight:var(--dg-w-name)}
.dg-t-small,.dg-t-ko{font-weight:var(--dg-w-small)}
.dg-t-sub{font-family:var(--dg-mono);font-size:var(--dg-fs-sub)}
.dg-t-field{font-family:var(--dg-mono);font-size:var(--dg-fs-field)}
.dg-t-eyebrow{font-family:var(--dg-mono);font-size:var(--dg-fs-eyebrow);font-weight:var(--dg-w-eyebrow);letter-spacing:var(--dg-track-eyebrow);text-transform:uppercase}
.dg-t-lab{font-family:var(--dg-mono);font-size:var(--dg-fs-lab);letter-spacing:var(--dg-track-lab);text-transform:uppercase}
.dg-t.is-plain{text-transform:none}
.dg-t-title{font-family:var(--dg-serif);font-size:var(--dg-fs-title);font-weight:var(--dg-w-title);letter-spacing:var(--dg-track-title)}
.dg-unsupported,.dg-notes{padding:var(--s3) var(--s4);color:var(--text-3);font-size:var(--fs-small)}
.dg-src{margin:0;padding:var(--s4);border-radius:var(--r);background:var(--code-bg);font-family:var(--font-mono);font-size:var(--fs-small);white-space:pre-wrap}
`;

/** 내보낼 때 :root 에 함께 적을 변수 이름(DIAGRAM_CSS 가 쓰는 것 전부) */
export const DIAGRAM_EXPORT_VARS = [...new Set([...DIAGRAM_CSS.matchAll(/var\((--[a-z0-9-]+)\)/g)].map((m) => m[1]).concat(["--font", "--font-mono", "--font-serif"]))];

// ---------- SVG → 글(허용 목록) ----------
const TAGS = new Set(["svg", "g", "title", "desc", "defs", "marker", "rect", "line", "path", "circle", "ellipse", "polygon", "polyline", "text", "tspan"]);
const NUM = /^-?\d+(?:\.\d+)?(?:%)?$/;
const ATTRS = {
  class: /^[A-Za-z0-9 _-]{1,200}$/,
  id: /^dg\d+-[a-z]+$/,
  x: NUM, y: NUM, x1: NUM, y1: NUM, x2: NUM, y2: NUM, cx: NUM, cy: NUM, r: NUM, rx: NUM, ry: NUM, width: NUM, height: NUM,
  markerWidth: NUM, markerHeight: NUM, refX: NUM, refY: NUM,
  viewBox: /^-?[\d.]+(?: -?[\d.]+){3}$/,
  d: /^[MLQAZmlqaz0-9.,\s-]+$/,
  points: /^[\d.,\s-]+$/,
  role: /^img$/,
  "aria-labelledby": /^dg\d+-[a-z]+(?: dg\d+-[a-z]+)?$/,
  "text-anchor": /^(start|middle|end)$/,
  orient: /^(auto|auto-start-reverse)$/,
  "marker-end": /^url\(#dg\d+-[a-z]+\)$/,
  "marker-start": /^url\(#dg\d+-[a-z]+\)$/,
};
const kidsOf = (n) => (n.childNodes ? [...n.childNodes] : n.children || []);
const isText = (n) => n.nodeType === 3 || n.tagName === "#text";
const attrsOf = (n) => (n.attributes && typeof n.attributes.length === "number" ? [...n.attributes].map((a) => [a.name, a.value]) : Object.entries(n.attrs || {}));

/** 도식 SVG 요소 → 안전한 SVG 글(허용한 태그·속성만, 글은 escape). 모르는 태그는 통째로 뺀다 */
export function serializeDiagramSvg(node) {
  if (!node) return "";
  if (isText(node)) return escapeHtml(node.nodeType === 3 ? node.nodeValue ?? "" : node._text ?? "");
  const tag = String(node.tagName || "");
  const low = tag.toLowerCase();
  if (!TAGS.has(low)) return "";
  const name = low;
  let a = low === "svg" ? ' xmlns="http://www.w3.org/2000/svg"' : "";
  for (const [k, v] of attrsOf(node)) {
    const re = Object.hasOwn(ATTRS, k) && ATTRS[k];
    if (re && re.test(String(v))) a += ` ${k}="${escapeHtml(v)}"`;
  }
  const own = !node.childNodes && node._text ? escapeHtml(node._text) : "";
  return `<${name}${a}>${own}${kidsOf(node).map(serializeDiagramSvg).join("")}</${name}>`;
}
