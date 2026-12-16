// 4차 ①② 시험: KaTeX 수식(읽기 화면 자리·코드 안 $ 무시·오류·XSS·내보내기 MathML), ```calc 계산식(단위 변환·차원 오류·한글 변수·
// 3단 표시·use [[노트]]·순환 오류·위험 함수 차단·nonce 자리·DOM 그리기).
import assert from "node:assert/strict";
import { test, run, web } from "./harness.mjs";
const { renderMarkdown } = await import(web("markdown.js"));
const T = await import(web("blocks/tex.js"));
const C = await import(web("blocks/calc.js"));
const V = await import(web("blocks/calcview.js"));
const L = await import(web("blocks/livescan.js"));
const { serializeSafe } = await import(web("exportnote.js"));

// ---------- 아주 작은 DOM 대역(글은 textContent 로만) ----------
class N {
  constructor(tag, doc) { this.tagName = tag.toUpperCase(); this.ownerDocument = doc; this.children = []; this.attrs = {}; this.className = ""; this._t = ""; this.dataset = {}; }
  append(...k) { for (const c of k) { c.parentNode = this; this.children.push(c); } }
  replaceChildren(...k) { this.children = []; this._t = ""; this.append(...k); }
  set textContent(v) { this.children = []; this._t = String(v); }
  get textContent() { return this._t + this.children.map((c) => c.textContent).join(""); }
  setAttribute(k, v) { this.attrs[k] = String(v); }
  getAttribute(k) { return k === "class" ? this.className || null : this.attrs[k] ?? null; }
  removeAttribute(k) { delete this.attrs[k]; }
  addEventListener() {}
  get classList() { const n = this; return { add: (c) => { if (!n.className.split(" ").includes(c)) n.className = (n.className + " " + c).trim(); }, remove: (c) => { n.className = n.className.split(" ").filter((x) => x !== c).join(" "); }, contains: (c) => n.className.split(" ").includes(c) }; }
  all() { return [this, ...this.children.flatMap((c) => (c.all ? c.all() : []))]; }
}
class TextN { constructor(t) { this.nodeType = 3; this.nodeValue = t; } get textContent() { return this.nodeValue; } }
const doc = { createElement: (t) => new N(t, doc), createTextNode: (t) => new TextN(t) };

// ---------- 수식 ----------
test("수식: 줄 안 $…$ 는 강조·이스케이프보다 먼저 자리로 — TeX 기호(\\{ _ *)가 그대로", () => {
  const h = renderMarkdown("값 $\\{a_i * b_j\\}$ 와 $x^2$ 끝").html;
  assert.match(h, /<span class="math-inline">\\\{a_i \* b_j\\\}<\/span>/);
  assert.match(h, /<span class="math-inline">x\^2<\/span>/);
  assert.doesNotMatch(h, /<em>/);
});
test("수식: 코드 블록·줄 안 코드·\\$·$5 와 $10 은 건드리지 않는다", () => {
  const h = renderMarkdown("`$x$` 는 코드\n\n```\n$y$ $$z$$\n```\n\n값 \\$5 와 $10 사이 $5 and $10").html;
  assert.doesNotMatch(h, /math-inline|math-block/);
  assert.match(h, /<code>\$x\$<\/code>/);
});
test("수식: $$…$$ 블록 자리, 실시간 미리보기는 줄 안 수식만 위젯(코드 안은 아님)", () => {
  assert.match(renderMarkdown("$$\n\\frac{a}{b}\n$$").html, /<pre class="math-block"[^>]*>\\frac\{a\}\{b\}<\/pre>/);
  const t = "가 $x^2$ 나 `$y$` 다";
  const o = L.lineOps(t);
  const w = o.widgets.filter((x) => x.type === "math-inline");
  assert.equal(w.length, 1);
  assert.equal(w[0].source, "x^2");
  assert.equal(t.slice(w[0].from, w[0].to), "$x^2$");
});
test("수식 KaTeX: MathML 글(분수·근호), 오류는 null·이유 글", () => {
  const m = T.mathmlString("\\frac{a}{b} + \\sqrt{x}", true);
  assert.match(m, /<math[^>]*display="block"/);
  assert.match(m, /<mfrac>/);
  assert.match(m, /<msqrt>/);
  assert.equal(T.mathmlString("\\frac{a", false), null);
  assert.ok(T.texError("\\frac{a").length > 0);
  assert.equal(T.texError("x^2"), "");
  // 4000자 상한을 넘으면 잘라 통과시키지 않고 길이 오류(그리기·내보내기와 같은 판정)
  assert.match(T.texError("x".repeat(4000) + "{"), /4000자/);
  assert.equal(T.texError("x".repeat(4000)), "");
});
test("수식 오류: 원문을 빨간 테두리(math-error)로, 원문은 글자로", () => {
  const box = doc.createElement("span");
  T.renderMath(box, "\\frac{<script>alert(1)</script>", false);
  assert.ok(box.classList.contains("math-error"));
  assert.equal(box.textContent, "\\frac{<script>alert(1)</script>");
  assert.equal(box.children.length, 0);
  assert.equal(box.dataset.tex, "\\frac{<script>alert(1)</script>");
});
test("수식 XSS: trust 끔 — \\href·\\htmlClass·\\url·태그 글은 링크·속성이 되지 않는다", () => {
  for (const s of ["\\href{javascript:alert(1)}{x}", "\\url{javascript:alert(1)}", "\\htmlClass{x}{y}", "\\htmlStyle{color:red}{y}", "\\text{<img src=x onerror=alert(1)>}", "\\includegraphics{x.png}"]) {
    const m = T.mathmlString(s, false);
    if (m === null) continue;
    assert.doesNotMatch(m, /<(a|img|script|style)\b|<[^>]*\s(href|on\w+|style)=/i, s + " → " + m); // 태그 속성만(글 속 escape 된 onerror= 는 글자)
  }
});
test("수식 내보내기: 그린 .nb-math 는 KaTeX MathML 로, 옆 원문(nb-src)은 뺀다, 오류는 원문 글", () => {
  const mkNode = (tag, cls, attrs = {}, kids = []) => {
    const n = { nodeType: 1, tagName: tag.toUpperCase(), childNodes: kids, getAttribute: (k) => (k === "class" ? cls : attrs[k] ?? null) };
    for (const k of kids) k.parentNode = n;
    n.querySelector = (sel) => (sel === ":scope > .nb-math[data-tex]" ? kids.find((k) => /nb-math/.test(k.getAttribute("class") || "") && k.getAttribute("data-tex") !== null) || null : null);
    return n;
  };
  const txt = (t) => ({ nodeType: 3, nodeValue: t });
  const ok = mkNode("pre", "math-block nb-rendered", {}, [mkNode("span", "nb-math", { "data-tex": "x^2", "data-display": "1" }, [txt("화면용")]), mkNode("span", "nb-src", {}, [txt("x^2")])]);
  const h = serializeSafe(ok);
  assert.match(h, /<math[^>]*display="block"/);
  assert.doesNotMatch(h, /nb-src|화면용/);
  const bad = mkNode("span", "math-inline nb-rendered", {}, [mkNode("span", "nb-math math-error", { "data-tex": "\\frac{" }, [txt("\\frac{")]), mkNode("span", "nb-src", {}, [txt("\\frac{")])]);
  const hb = serializeSafe(bad);
  assert.match(hb, /<span class="nb-math math-error">\\frac\{<\/span>/);
  assert.doesNotMatch(hb, /<math/);
});

// ---------- 계산식 ----------
const lines = (r, k = 0) => r.blocks[k].filter((l) => l.kind !== "blank");
test("calc: 명세 예 — 식·대입·결과 3단, 유효숫자 4, 펜스끼리 변수 이어짐", () => {
  const r = C.evalCalc(["F = 1 kN\nd = 10 mm", "A = pi*d^2/4\nσ = F/A -> MPa"]);
  const [F, d] = lines(r, 0), [A, s] = lines(r, 1);
  assert.deepEqual([F.name, F.steps], ["F", ["1 kN"]]);
  assert.deepEqual([d.name, d.steps], ["d", ["10 mm"]]);
  assert.deepEqual(A.steps, ["π·d²/4", "π · (10 mm)² / 4", "78.54 mm²"]);
  assert.deepEqual([s.name, s.steps], ["σ", ["F/A", "1 kN / 78.54 mm²", "12.73 MPa"]]);
});
test("calc: 단위 변환(SI·kgf·inch·psi)과 -> 표시 단위", () => {
  const r = C.evalCalc(["1 inch -> mm\n2 kgf -> N\n1 psi -> kPa\n3 kN * 2 m -> N*m\n1 N / 1 mm^2"]);
  assert.deepEqual(lines(r).map((l) => l.steps.at(-1)), ["25.4 mm", "19.61 N", "6.895 kPa", "6000 N m", "1 MPa"]);
});
test("calc: 차원이 안 맞으면 그 줄만 빨간 표시+이유, 다음 줄은 계속", () => {
  const r = C.evalCalc(["F = 1 kN\nx = F + 1 mm\ny = F -> kg\nz = 2 -> mm\nw = F * 2"]);
  const [, x, y, z, w] = lines(r);
  assert.equal(x.kind, "error"); assert.match(x.error, /단위 차원이 맞지 않아요/);
  assert.equal(y.kind, "error"); assert.match(y.error, /1 kN → kg/);
  assert.equal(z.kind, "error"); assert.match(z.error, /단위 없는 값/);
  assert.equal(w.kind, "calc"); assert.equal(w.steps.at(-1), "2 kN");
  assert.equal(C.evalCalc(["q = 1 zork"]).blocks[0][0].kind, "error");
});
test("calc: 한글 변수·sigma→σ(같은 변수)·아래첨자 이름·g(중력)와 5 g(그램)·주석", () => {
  const r = C.evalCalc(["# 축 하중\n하중 = 2 kN\nsigma = 하중 / (100 mm^2)\nsigma_allow = σ * 2\n질량 = 10 kg\n질량 * g -> N\n5 g -> kg\nsqrt(16) + 2^-1"]);
  const ls = lines(r);
  assert.equal(ls[0].kind, "comment"); assert.equal(ls[0].text, "축 하중");
  assert.deepEqual([ls[1].name, ls[1].steps], ["하중", ["2 kN"]]);
  assert.equal(ls[2].name, "σ"); assert.equal(ls[2].steps.at(-1), "20 MPa");
  assert.equal(ls[3].name, "σ_allow"); assert.deepEqual(ls[3].steps, ["σ·2", "20 MPa · 2", "40 MPa"]);
  assert.equal(ls[5].steps.at(-1), "98.07 N");
  assert.equal(ls[6].steps.at(-1), "0.005 kg");
  assert.deepEqual(ls[7].steps, ["√16 + 2⁻¹", "4.5"]);
  assert.equal(C.prettyName("psi"), "psi", "단위 이름은 그대로");
});
test("calc: use [[노트]] 로 다른 노트 변수 가져오기, 없는 노트·순환은 오류", () => {
  const notes = {
    "소재/SS400.md": "# SS400\n```calc\nsigma_y = 245 MPa\nE = 205 GPa\n```\n```\n```calc 가 아닌 코드\nx = 1\n```\n",
    "a.md": "```calc\nuse [[b]]\nx = 1\n```", "b.md": "```calc\nuse [[a]]\ny = 2\n```", "self.md": "```calc\nuse [[self]]\n```",
  };
  const resolve = (t) => { const p = t + ".md"; return notes[p] !== undefined ? { path: p, text: notes[p] } : null; };
  const r = C.evalCalc(["use [[소재/SS400]]\nF = 1 kN\nA = 10 mm^2\nn = sigma_y / (F/A)\nuse [[없음]]"], { path: "설계.md", resolve });
  const ls = lines(r);
  assert.equal(ls[0].kind, "use"); assert.deepEqual(ls[0].names, ["σ_y", "E"]);
  assert.equal(ls[3].steps.at(-1), "2.45");
  assert.equal(ls[4].kind, "error"); assert.match(ls[4].error, /없는 노트: 없음/);
  assert.deepEqual(C.calcFences(notes["소재/SS400.md"]), ["sigma_y = 245 MPa\nE = 205 GPa"]);
  const cyc = C.evalCalc(["use [[a]]"], { path: "c.md", resolve }).blocks[0][0];
  assert.equal(cyc.kind, "error"); assert.match(cyc.error, /순환 참조: a\.md → b\.md → a\.md/);
  assert.match(C.evalCalc(C.calcFences(notes["self.md"]), { path: "self.md", resolve }).blocks[0][0].error, /순환 참조/);
  assert.match(C.evalCalc(["use [[a]]"]).blocks[0][0].error, /다른 노트를 읽을 수 없어요/);
});
test("calc 안전: 위험 함수·배열·범위·함수 정의·속성 접근·여러 문장은 거절(eval 없음)", () => {
  const bad = ["import({x: 1})", "createUnit(\"foo\")", "evaluate(\"1+1\")", "parse(\"1\")", "compile(\"1\")", "simplify(\"x\")", "ones(1000, 1000)", "1:1000000",
    "f(x) = x^2", "a = [1, 2]", "x = sqrt.constructor", "a = 1; b = 2", "config({})", "chain(1)", "range(1, 9)", "unit.prototype", "typed()", "\"a\"[1]", "x = {a: 1}", "(cos)(1)"];
  for (const s of bad) {
    const l = C.evalCalc([s]).blocks[0][0];
    assert.equal(l.kind, "error", s + " → " + JSON.stringify(l));
  }
  assert.match(C.evalCalc(["import({})"]).blocks[0][0].error, /쓸 수 없는 함수: import/);
  assert.match(C.evalCalc(["x = 1:3"]).blocks[0][0].error, /범위/);
  assert.equal(C.evalCalc(["sin(30 deg) + max(1, 2)"]).blocks[0][0].steps.at(-1), "2.5");
  // 300줄 상한을 넘는 펜스는 잘라 계산하지 않고 오류 한 줄로(부분 결과·변수를 내지 않음)
  const big = C.evalCalc(["x=1\n".repeat(300) + "x=2", "y = 3"]);
  assert.equal(big.blocks[0].length, 1);
  assert.match(big.blocks[0][0].error, /300줄/);
  assert.deepEqual([...big.vars.keys()], ["y"]);
  assert.equal(C.evalCalc(["x=1\n".repeat(299) + "x=2"]).vars.get("x"), 2);
});
test("calc 자리: 읽기 화면은 nonce 로 묶인 widget-slot, 노트 HTML 로는 흉내 못 냄", () => {
  const r = renderMarkdown("```calc\nF = 1 kN\n```\n\n글\n\n```calc\nF * 2\n```\n\n<div class=\"widget-slot\" data-widget=\"calc\" data-slot=\"r1:0\">가짜</div>");
  assert.equal(r.calc.length, 2);
  assert.equal(r.calc[1].source, "F * 2");
  const slots = [...r.html.matchAll(/data-widget="calc" data-slot="([^"]+)"/g)].map((m) => m[1]);
  assert.deepEqual(slots, [r.nonce + ":0", r.nonce + ":1"]);
  assert.doesNotMatch(r.html, /data-slot="r1:0"/);
  assert.match(r.html, /<code class="lang-calc">/); // 앱 밖(내보내기 전·다른 앱)에선 식 코드 그대로
  assert.equal(L.WIDGET_LANGS.calc, "calc");
  const s = L.scanDoc("```calc\nx = 1\n```");
  assert.equal(s.regions.find((g) => g.type === "calc").source, "x = 1");
});
test("calc 그리기: 3단·오류 줄·아래첨자, 도구막대(분수·근호·제곱·그리스 문자)", () => {
  const r = C.evalCalc(["F = 1 kN\nA = 2 mm^2\nsigma_max = F/A\nbad = F + A\nuse [[x]]"]);
  const box = V.calcBoxDom(doc, r.blocks[0]);
  const rows = box.children;
  assert.equal(rows.length, 5);
  assert.equal(rows[2].textContent, "σmax = F/A = 1 kN / 2 mm² = 500 MPa"); // max 는 <sub>
  assert.ok(rows[2].all().some((n) => n.tagName === "SUB" && n.textContent === "max"));
  assert.ok(rows[3].className.includes("is-error"));
  assert.match(rows[3].textContent, /F \+ A.*단위 차원/);
  assert.ok(rows[4].className.includes("is-error"));
  for (const id of ["분수", "근호", "제곱", "그리스 문자 σ"]) assert.ok(V.CALC_TOOLS.some((t) => t.title === id), id);
  const bar = V.calcToolbarDom(doc, () => {});
  assert.equal(bar.children.length, V.CALC_TOOLS.length);
  assert.equal(V.calcBoxDom(doc, []).textContent.includes("식이 없어요"), true);
});
test("calc 값 손잡이: 수 한 개(+단위 한 낱말) 줄만, 소수 자리 간격", () => {
  assert.deepEqual(V.knobParts("σ=2"), ["σ=", "2", ""]);
  assert.deepEqual(V.knobParts("F = 1.5 kN"), ["F = ", "1.5", " kN"]);
  for (const s of ["x = 2*3", "y = F/A", "z = 1e3", "w = 2 mm^2", "3"]) assert.equal(V.knobParts(s), null, s);
  assert.equal(V.knobStep("2", 3), "5");
  assert.equal(V.knobStep("1.5", -2), "1.3");
  assert.equal(V.knobStep("0.10", 1), "0.11");
});

await run();
