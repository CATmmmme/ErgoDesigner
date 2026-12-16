// 수식 표시(4차 ①): $…$·$$…$$ 를 KaTeX(MIT, web/vendor/katex 버전 고정)로 그린다. 읽기 화면·실시간 미리보기·HTML 내보내기 공용.
// trust:false — \href·\htmlClass 같은 명령은 막힌다. 오류 수식은 원문 글을 빨간 테두리(math-error)로 남긴다.
import katex from "../../vendor/katex/katex.mjs";

const OPTS = { throwOnError: true, trust: false, strict: "ignore", maxExpand: 500, maxSize: 50 };
const MAX_LEN = 4000;

/** 수식 검사: 오류면 이유 글, 괜찮으면 "" */
export function texError(src, display = false) {
  try {
    const s = String(src);
    if (s.length > MAX_LEN) throw new Error(`수식이 너무 길어요(${MAX_LEN}자까지)`);
    katex.renderToString(s, { ...OPTS, displayMode: display, output: "mathml" }); return "";
  }
  catch (e) { return String(e && e.message || e); }
}

/** el 안을 수식으로 채운다(DOM — 노트 글은 KaTeX 가 글자로만 넣는다) */
export function renderMath(el, src, display = true) {
  const s = String(src);
  try {
    if (s.length > MAX_LEN) throw new Error(`수식이 너무 길어요(${MAX_LEN}자까지)`);
    katex.render(s, el, { ...OPTS, displayMode: display });
    // CSP(style-src 'self')는 setAttribute("style") 을 막는다 — KaTeX 가 SVG 에 단 몇 곳을 CSSOM 으로 옮긴다
    for (const n of el.querySelectorAll("svg[style]")) {
      const css = n.getAttribute("style");
      n.removeAttribute("style");
      for (const d of css.split(";")) { const i = d.indexOf(":"); if (i > 0) n.style.setProperty(d.slice(0, i).trim(), d.slice(i + 1).trim()); }
    }
    el.classList.remove("math-error");
    el.removeAttribute("title");
  } catch (e) {
    el.textContent = s;
    el.classList.add("math-error");
    el.title = "수식 오류: " + String(e && e.message || e).replace(/^KaTeX parse error:\s*/, "");
  }
  el.dataset.tex = s; // 내보내기가 MathML 로 다시 쓴다(exportnote)
  el.dataset.display = display ? "1" : "0";
  return el;
}

/** 내보내기용 MathML 글(KaTeX output:"mathml", 바깥 CSS·글꼴 없이 읽힘). 오류면 null */
export function mathmlString(src, display = false) {
  const s = String(src);
  if (s.length > MAX_LEN) return null;
  try { return katex.renderToString(s, { ...OPTS, displayMode: display, output: "mathml" }); } catch { return null; }
}
