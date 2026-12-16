// HTML 내보내기에 더하는 3차 B 모양(색 10가지·카드·목차·진행도·토글 제목·콜아웃 아이콘).
// 카드 바탕은 화면과 같은 --bg-card(= 양쪽 칸 색, 사용자 10-25) — 내보낼 때 지금 테마의 값이 그대로 :root 에 적힌다.
// 값은 모두 var() — 실제 값은 내보낼 때 app.js 가 지금 테마에서 읽어 :root 에 적는다.
// 내보내기는 SVG·MathML 을 빼므로 nb-src(원문)는 숨기지 않는다(예외: 도식은 아래, 수식은 KaTeX MathML 글로 다시 쓰고 원문을 뺀다 — 4차 ①).
// 도식은 예외: 허용 목록으로 다시 쓴 SVG 가 나가고(exportnote → serializeDiagramSvg), 그린 도식 옆 원문은 뺀다.
import { NC_COLORS } from "./notion.js";
import { DIAGRAM_CSS, DIAGRAM_EXPORT_VARS } from "./diagram-export.js";

const IDS = NC_COLORS.map((c) => c.id).filter((c) => c !== "default");

export const BLOCKS_EXPORT_VARS = [...IDS.flatMap((c) => [`--c-${c}`, `--c-${c}-bg`]), "--nb-card-h", "--bg-card", ...DIAGRAM_EXPORT_VARS,
  ...IDS.map((c) => `--cover-${c}`), "--cover-ink", "--fs-xs", "--lh-ui", "--err"]; // --err: 4차 수식·계산 오류 테두리. 홈 블록(그 시점 목록을 정적으로)·표지 색

// 홈 블록(사용자 2026-10-25 "홈블록은 다른노트에서도 쓰자"): 내보내기에는 그 시점 목록이 정적으로 나간다(카드·목록 단추는 span 으로, 누르는 단추 줄은 뺌)
export const HOME_EXPORT_CSS = `
.home-block{margin:var(--s2) 0 var(--s6);font-size:var(--fs-ui);line-height:var(--lh-ui)}
.home-greet{display:block;font-size:var(--fs-title);font-weight:var(--w-title);margin:0 0 var(--s6)}
.home-cards{display:grid;grid-template-columns:repeat(auto-fill,minmax(calc(var(--s12) * 4),1fr));gap:var(--s4)}
${[1, 2, 3, 4, 5, 6].map((n) => `.home-cols-${n}{grid-template-columns:repeat(${n},minmax(0,1fr))}`).join("")}
.home-card{display:flex;flex-direction:column;overflow:hidden;background:var(--bg-card);border:var(--line-w) solid var(--line-strong);border-radius:var(--r-lg);color:var(--text)}
.home-card-top{display:flex;align-items:flex-end;height:var(--s12);padding:0 var(--s5) var(--s1);background:var(--hover);color:var(--text-3)}
${IDS.map((c) => `.cover-${c}{--cover-c:var(--cover-${c})}`).join("")}
.home-card-top.cover-color{background:var(--cover-c);color:var(--cover-ink)}
.home-card-top{position:relative;overflow:hidden}.home-card-top .cover-img{position:absolute;inset:0;width:100%;height:100%;object-fit:cover}
.home-card-top .export-missing-image{display:none}
.home-card-body{display:flex;flex-direction:column;gap:var(--s2);padding:var(--s4) var(--s5) var(--s5);min-width:0}
.home-card-title{font-weight:var(--w-title)}
.home-card-snip{font-size:var(--fs-small);color:var(--text-2)}
.home-card-meta{font-size:var(--fs-xs);color:var(--text-3)}
.home-favs{display:flex;flex-direction:column;gap:var(--s1)}
.home-fav{display:flex;align-items:center;gap:var(--s3);padding:var(--s2) var(--s3)}
.home-fav-dir{margin-left:auto;font-size:var(--fs-small);color:var(--text-3)}
.home-empty{color:var(--text-3)}
`;

const colorCss =IDS.map((c) => `.nc-fg-${c}{color:var(--c-${c})}.nc-bg-${c}{background:var(--c-${c}-bg);border-radius:var(--r)}`).join("");

export const BLOCKS_EXPORT_CSS = colorCss + `
.callout-icon{margin-right:var(--s3)}
.toggle-heading.th1>summary{font-size:var(--fs-h1);font-weight:var(--w-title)}
.toggle-heading.th2>summary{font-size:var(--fs-h2);font-weight:var(--w-title)}
.toggle-heading.th3>summary{font-size:var(--fs-h3);font-weight:var(--w-title)}
.nb-card{margin:var(--s4) 0}
.nb-card .nb-page-card,.nb-card .nb-bookmark,.nb-card .nb-file-card{display:flex;align-items:center;gap:var(--s4);min-height:var(--nb-card-h);padding:0 var(--s6);border:var(--line-w) solid var(--line-strong);border-radius:var(--r-lg);color:var(--text);text-decoration:none}
.nb-bm-title{font-weight:var(--w-title)}
.nb-bm-url,.nb-file-size{color:var(--text-3);font-size:var(--fs-small);margin-left:auto}
.nb-w-25 img{width:25%}.nb-w-50 img{width:50%}.nb-w-75 img{width:75%}.nb-w-100 img{width:100%}
.nb-align-center{text-align:center}.nb-align-right{text-align:right}
.nb-widget .nb-src{font-family:var(--font-mono);font-size:var(--fs-small);background:var(--code-bg);padding:var(--s4);border-radius:var(--r)}
.nb-src:empty{display:none}
.math-block{background:none;text-align:center}.math-error{font-family:var(--font-mono);color:var(--err);border:var(--line-w) solid var(--err);border-radius:var(--r);padding:0 var(--s2)}
.nb-calc{margin:var(--s2) 0 var(--s4);padding:var(--s4) var(--s6);border-left:var(--s1) solid var(--line-strong);background:var(--code-bg);border-radius:var(--r)}
.nb-calc-line{padding:var(--s1) 0}.nb-calc-name,.nb-calc-val{font-weight:var(--w-title)}.nb-calc-eq,.nb-calc-step{color:var(--text-2)}
.nb-calc-note,.nb-calc-use{color:var(--text-3);font-size:var(--fs-small)}.nb-calc-line.is-error{border:var(--line-w) solid var(--err);border-radius:var(--r);padding:var(--s1) var(--s3);color:var(--err)}.nb-calc-src{font-family:var(--font-mono);margin-right:var(--s4)}
.columns{display:flex;align-items:flex-start;gap:var(--s8)}.column{flex:1 1 0;min-width:0}
.callout[data-callout="card"]{background:var(--bg-card);border:var(--line-w) solid var(--line-strong);border-radius:var(--r-lg)}
.callout[data-callout="card"] .callout-title:empty{display:none}
.nb-pagecard{background:var(--bg-card);display:inline-flex;flex-direction:column;gap:var(--s2);padding:var(--s4) var(--s5);border:var(--line-w) solid var(--line-strong);border-radius:var(--r-lg);color:var(--text);text-decoration:none}
.nb-pc-top,.nb-pc-body{display:flex;flex-direction:column;gap:var(--s2)}.nb-pc-title{font-weight:var(--w-title)}.nb-pc-snip,.nb-pc-meta{color:var(--text-3);font-size:var(--fs-small)}
` + Array.from({ length: 19 }, (_, k) => `.nb-cw-${(k + 1) * 5}{flex-grow:${(k + 1) * 5}}`).join("") + "\n" + DIAGRAM_CSS + HOME_EXPORT_CSS;
