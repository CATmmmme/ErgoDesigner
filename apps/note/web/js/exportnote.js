// 내보내기(SPEC 5절): 읽기 화면을 정화한 HTML 한 파일로. 저장 형식은 없음(노트는 그대로 md).
// 화면 DOM 을 허용 목록(태그·속성)으로만 다시 써서 글은 모두 escape 한다 — 스크립트·이벤트 속성·바깥 그림은 나가지 않는다.
// 파일 안 CSP 는 default-src 'none' (그림은 data: 만, 스크립트 없음). 순수 함수(node 시험) + 화면에서 쓰는 도우미.
import { escapeHtml, safeUrl } from "./sanitize.js";
import { serializeDiagramSvg } from "./blocks/diagram-export.js"; // 도식 SVG 만 별도 허용 목록으로 내보낸다
import { mathmlString } from "./blocks/tex.js"; // 수식은 KaTeX MathML 로 다시 쓴다(4차 ①)

const KEEP = new Set(["a", "abbr", "article", "b", "blockquote", "br", "caption", "cite", "code", "dd", "del", "details", "div", "dl", "dt",
  "em", "figcaption", "figure", "h1", "h2", "h3", "h4", "h5", "h6", "hr", "i", "img", "ins", "kbd", "li", "mark", "ol", "p", "pre", "q",
  "s", "samp", "section", "small", "span", "strong", "sub", "summary", "sup", "table", "tbody", "td", "tfoot", "th", "thead", "time", "tr",
  "u", "ul", "var", "label"]);
const AS_SPAN = new Set(["button"]);
const DROP = new Set(["script", "style", "iframe", "object", "embed", "template", "noscript", "svg", "math", // math: 화면 DOM 의 MathML 은 빼고 위 KaTeX 글만
  "select", "option", "textarea", "link", "meta", "base", "form"]);
const VOID = new Set(["br", "hr", "img"]);
const CLASS_RE = /^[A-Za-z0-9 _-]{1,200}$/;
const ID_RE = /^[^\s"'<>&`\\]{1,200}$/u;
const IMG_DATA = /^data:image\/(png|jpeg|gif|webp|avif|bmp);base64,[A-Za-z0-9+/=]+$/;

function attr(name, value) { return ` ${name}="${escapeHtml(value)}"`; }

/**
 * 화면 DOM → 안전한 HTML 글. node: {nodeType, tagName, childNodes, nodeValue, getAttribute, type, checked, value}
 * opts.imgSrc(img) → data: 주소 또는 null(그림은 data:image 만 남긴다)
 * opts.skip(el) → true 면 그 요소를 통째로 뺀다(단추 줄·복사 단추 등)
 */
export function serializeSafe(node, opts = {}) {
  if (!node) return "";
  if (node.nodeType === 3) return escapeHtml(node.nodeValue ?? "");
  if (node.nodeType !== 1 && node.nodeType !== 11) return "";
  const kids = () => [...(node.childNodes || [])].map((c) => serializeSafe(c, opts)).join("");
  if (node.nodeType === 11) return kids();
  const tag = String(node.tagName || "").toLowerCase();
  const cls0 = String((node.getAttribute && node.getAttribute("class")) || "");
  // 도식: 앱이 그린 svg.dg-svg 만 도식 허용 목록(태그·속성·숫자 모양)으로 다시 쓴다. 다른 svg 는 그대로 뺀다.
  if (tag === "svg" && /(^|\s)dg-svg(\s|$)/.test(cls0) && !(opts.skip && opts.skip(node))) return serializeDiagramSvg(node);
  // 그린 도식 옆의 원문(nb-src)은 겹치므로 뺀다 — 그리지 못했으면 원문이 남는다
  if (/(^|\s)nb-src(\s|$)/.test(cls0) && node.parentNode && node.parentNode.querySelector && (node.parentNode.querySelector(":scope > .dg-ok") || node.parentNode.querySelector(":scope > .nb-math[data-tex]"))) return "";
  // 수식: 앱이 그린 .nb-math 는 원문(data-tex)을 KaTeX MathML 글로 다시 낸다(노트 글은 KaTeX 가 escape, trust:false). 오류 수식은 원문 글 그대로
  if (/(^|\s)nb-math(\s|$)/.test(cls0) && !/(^|\s)math-error(\s|$)/.test(cls0) && node.getAttribute("data-tex") !== null) {
    const m = mathmlString(node.getAttribute("data-tex"), node.getAttribute("data-display") === "1");
    if (m) return m;
  }
  if (DROP.has(tag) || (opts.skip && opts.skip(node))) return "";
  if (tag === "input") {
    if (node.type === "checkbox") return node.checked ? "☑ " : "☐ ";
    return node.type === "hidden" ? "" : escapeHtml(node.value ?? "");
  }
  const name = AS_SPAN.has(tag) ? "span" : KEEP.has(tag) ? tag : null;
  if (!name) return kids(); // 모르는 태그는 벗기고 글만
  let a = "";
  const cls = node.getAttribute && node.getAttribute("class");
  if (cls && CLASS_RE.test(cls)) a += attr("class", cls);
  const id = node.getAttribute && node.getAttribute("id");
  if (id && ID_RE.test(id)) a += attr("id", id); // 같은 문서 #링크(목차·각주)의 대상
  if (name === "a") {
    const href = node.getAttribute("href");
    const u = href ? safeUrl(href) : null;
    if (u && /^(https?:|mailto:)/i.test(u)) a += attr("href", u) + ' rel="noopener noreferrer"';
    else if (href && href[0] === "#" && ID_RE.test(href.slice(1))) a += attr("href", href);
  }
  if (name === "td" || name === "th") for (const k of ["align", "colspan", "rowspan"]) { const v = node.getAttribute(k); if (v && /^[a-z0-9]+$/i.test(v)) a += attr(k, v); }
  if (name === "ol") { const v = node.getAttribute("start"); if (v && /^\d+$/.test(v)) a += attr("start", v); }
  if (name === "time") { const v = node.getAttribute("datetime"); if (v && /^[0-9T:+\-.Z]+$/.test(v)) a += attr("datetime", v); }
  if (name === "details" && node.getAttribute("open") !== null) a += " open";
  if (name === "img") {
    const src = opts.imgSrc ? opts.imgSrc(node) : null;
    const alt = node.getAttribute("alt") || "";
    if (!src || !IMG_DATA.test(src)) return `<span class="export-missing-image">[그림: ${escapeHtml(alt)}]</span>`;
    return `<img${a}${attr("src", src)}${attr("alt", alt)}>`;
  }
  if (VOID.has(name)) return `<${name}${a}>`;
  return `<${name}${a}>${kids()}</${name}>`;
}

/** 내보낼 HTML 문서 한 장. vars: 테마 변수 {"--bg": "#fff", …}(화면의 theme.css 값을 그대로 넘긴다) */
export function exportDocument({ title, bodyHtml, vars = {}, css = "" }) {
  const root = Object.entries(vars).filter(([k, v]) => /^--[a-z0-9-]+$/i.test(k) && typeof v === "string" && !/[<>{};]/.test(v))
    .map(([k, v]) => `${k}: ${v.trim()};`).join(" ");
  const safeCss = String(css).replace(/</g, ""); // CSS 에는 < 가 필요 없다 — </style> 탈출 막기
  return "<!doctype html>\n<html lang=\"ko\">\n<head>\n<meta charset=\"utf-8\">\n"
    + "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'\">\n"
    + "<meta name=\"referrer\" content=\"no-referrer\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n"
    + `<title>${escapeHtml(title)}</title>\n<style>:root { ${root} }\n${safeCss}</style>\n</head>\n<body>\n`
    + `<article class="export-page">\n<h1 class="export-title">${escapeHtml(title)}</h1>\n${bodyHtml}\n</article>\n</body>\n</html>\n`;
}

/** 내보낸 파일 안 CSS — 이름만 쓰고 값은 위 :root(테마 변수)에서 받는다 */
export const EXPORT_CSS = `
body { margin: 0; background: var(--bg); color: var(--text); font: var(--w-body) var(--fs-body)/var(--lh) var(--font); }
.export-page { max-width: var(--page-w); margin: 0 auto; padding: var(--s12) var(--s8); }
.export-title { font-size: var(--fs-title); font-weight: var(--w-title); margin: 0 0 var(--s8); line-height: 1.25; }
h1 { font-size: var(--fs-h1); } h2 { font-size: var(--fs-h2); } h3 { font-size: var(--fs-h3); }
a { color: var(--accent); }
code { font-family: var(--font-mono); background: var(--code-bg); padding: var(--s1) var(--s2); border-radius: var(--r); font-size: 0.85em; }
pre { background: var(--code-bg); padding: var(--s6); border-radius: var(--r); overflow: auto; font-size: var(--fs-small); }
pre code { background: none; padding: 0; }
blockquote { margin: var(--s2) 0 var(--s4); padding: var(--s2) var(--s6); border-left: var(--s1) solid var(--text); background: var(--quote-bg); }
.callout { background: var(--callout-bg); padding: var(--s6); border-radius: var(--r); margin: var(--s2) 0 var(--s4); }
.callout-title { font-weight: var(--w-title); }
table { border-collapse: collapse; font-size: var(--fs-ui); margin: var(--s2) 0 var(--s4); }
th, td { border: var(--line-w) solid var(--line-strong); padding: var(--s3) var(--s4); text-align: left; vertical-align: top; }
th { color: var(--text-2); }
mark { background: var(--mark); color: inherit; }
img { max-width: 100%; }
.frontmatter { display: grid; grid-template-columns: max-content 1fr; gap: var(--s2) var(--s6); font-size: var(--fs-ui); color: var(--text-2); margin-bottom: var(--s8); }
.odb-summary, .odb-status { color: var(--text-3); font-size: var(--fs-small); margin: var(--s2) 0; }
.odb-board { display: flex; gap: var(--s4); flex-wrap: wrap; }
.odb-column { flex: 1 1 200px; background: var(--hover); padding: var(--s3); border-radius: var(--r-lg); }
.odb-card, .odb-list-item { border: var(--line-w) solid var(--line-strong); border-radius: var(--r-lg); padding: var(--s4); margin-bottom: var(--s3); }
.odb-gallery, .odb-list { list-style: none; padding: 0; }
.odb-properties { display: grid; grid-template-columns: max-content 1fr; gap: var(--s1) var(--s4); font-size: var(--fs-small); margin: var(--s2) 0 0; }
.odb-properties dd { margin: 0; }
.embed-note { border-left: var(--s1) solid var(--line-strong); padding-left: var(--s6); margin: var(--s4) 0; }
.export-missing-image { color: var(--text-3); }
@media print { body { background: none; } .export-page { padding: 0; } }
`;

/** 내보내기 용지(사용자 2026-11-21 "html 내보내기는 용지 색상을 고르게 해"): 흰 종이(기본)·어두운 판(앱 화면 색).
 * 흰 종이 값은 인쇄가 쓰는 :root[data-print](theme.css·tokens.css)를 그대로 읽어 쓴다 — 같은 색을 두 곳에 적지 않는다. 마지막 고른 값은 이 기기 localStorage. */
export const EXPORT_PAPER_KEY = "odyssey.exportPaper";
export const EXPORT_PAPERS = [["white", "흰 종이"], ["dark", "어두운 판"]];
export function readExportPaper(store) {
  try { return store && store.getItem(EXPORT_PAPER_KEY) === "dark" ? "dark" : "white"; } catch { return "white"; }
}
export function saveExportPaper(store, paper) {
  try { store && store.setItem(EXPORT_PAPER_KEY, paper === "dark" ? "dark" : "white"); } catch { /* 저장소 못 써도 내보내기는 한다 */ }
}

/** 파일 이름에 못 쓰는 글자 빼기 */
export function exportFileName(name) {
  return (String(name).replace(/[\\/:*?"<>|\u0000-\u001f]/g, " ").trim() || "노트") + ".html";
}
