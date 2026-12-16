// 교재 인용 그림 퍼저(S4 결함 찾기 2회차 보안 세션의 fuzz 를 시험으로 가져옴): 고정 시드로 같은 입력 묶음을 만든다.
// 쓰는 곳: cite_svg_parity.test.js(웹 정화 출력 → svg_web_out.json → Rust 시험) · books_screen.mjs(크롬 DOMParser 로 같은 입력).
"use strict";
function makeGen(startSeed) {
let seed = startSeed;
const rnd = () => { seed ^= seed << 13; seed ^= seed >>> 17; seed ^= seed << 5; return ((seed >>> 0) % 1e9) / 1e9; };
const pick = (a) => a[Math.floor(rnd() * a.length)];
const TAGS = ["g", "path", "rect", "circle", "text", "tspan", "defs", "clipPath", "clippath", "linearGradient", "stop", "marker", "title", "desc", "symbol", "G", "Rect", "use", "image", "style", "a", "foreignObject", "animate", "set", "s:rect", "svg"];
const WS = [" ", "", "\t", "\n", " ", "﻿", " ", "　", "\u000b", "\u0085", "\r", "&#32;", "&#9;", "&#10;", "&#xA0;", "&#xFEFF;"];
const VALFRAG = () => pick([
  () => `url(${pick(WS)}${pick(["#a", "'#a'", '"#a"', "&quot;#a&quot;", "#", "#a.b:c-d_e", "http://x", "/**/#a", "#a/**/", "&#35;a", "data:x", "#ä"])}${pick(WS)})`,
  () => pick(["red", "0 0 10 10", "M0 0L1 1", "1.5", "none", "a&amp;b", "a&lt;b", "&gt;", "&#106;avascript:x", "javascript:x", "JaVaScRiPt:x", "java\tscript:x", "java&#9;script:x", "\\", "&#92;", "u\\72l(x)", "URL(#a)", "uRl(#a)", "Url(http://x)", "expression(x)", "@import", "@IMPORT", "image-set('x' 1x)", "&#1;", "\u0080", " ", "&amp;#106;", "&#x75;rl(x)", "u&#114;l(#a)", "'", "\"", "&apos;", ""]),
])();
const ATTR = ["fill", "stroke", "style", "d", "x", "id", "class", "clip-path", "mask", "filter", "marker-end", "title", "xml:space", "xml:base", "xlink:title", "xlink:href", "href", "HREF", "src", "onload", "ONclick", "f:on", "data-x", "data-onion", "x:y:z", "transform", "font-family", "Fill", "a.b", "1x", "-x", "_x"];
const attr = () => { const n = pick(ATTR); let v = ""; const k = 1 + Math.floor(rnd() * 3); for (let i = 0; i < k; i++) v += (n === "style" && rnd() < 0.7 ? pick(["fill:", "background:", "mask:", "stroke:"]) : "") + VALFRAG() + (rnd() < 0.3 ? ";" : " "); const q = rnd() < 0.85 ? '"' : "'"; v = v.replaceAll(q, q === '"' ? "&quot;" : "&apos;"); return ` ${n}=${q}${v}${q}`; };
const el = (d) => { const t = pick(TAGS); let a = ""; const n = Math.floor(rnd() * 3); for (let i = 0; i < n; i++) a += attr(); if (d > 3 || rnd() < 0.4) return `<${t}${a}/>`; let inner = ""; const m = Math.floor(rnd() * 3); for (let i = 0; i < m; i++) inner += rnd() < 0.3 ? pick(["txt", "a&amp;b", "&#1;", "&#xFFFE;", "]]>", " ", "&lt;", "<!--c-->", "<![CDATA[x]]>"]) : el(d + 1); return `<${t}${a}>${inner}</${t}>`; };
const decl = () => pick(["", " xmlns:xlink=\"http://www.w3.org/1999/xlink\"", " xmlns:f=\"urn:f\"", " xmlns:s=\"http://www.w3.org/2000/svg\"", " xmlns:x=\"http://www.w3.org/1999/xlink\""]);
const gen = () => {
  let inner = ""; const n = 1 + Math.floor(rnd() * 4); for (let i = 0; i < n; i++) inner += el(1);
  let s = `${pick(["", "", "", " ", " ", "\n"])}<svg${rnd() < 0.92 ? ' xmlns="http://www.w3.org/2000/svg"' : ""}${decl()}${rnd() < 0.3 ? attr() : ""}>${inner}</svg>`;
  if (rnd() < 0.25) { const i = Math.floor(rnd() * s.length); s = s.slice(0, i) + pick(["", "/", ">", "<", "\"", "&", " ", "=", "#", "("]) + s.slice(i + 1); }
  return s;
};
  return gen;
}
/** `count` 개의 입력(고정 시드). 같은 시드·개수는 늘 같은 글을 낸다. */
function fuzzInputs(seed, count) { const gen = makeGen(seed); return Array.from({ length: count }, gen); }
module.exports = { fuzzInputs };
