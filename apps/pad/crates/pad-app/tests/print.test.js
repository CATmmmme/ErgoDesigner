// web/print.js 시험(design-plan 8.5): 문서 요약의 모든 영역(수식·글·못 바꾸는 식·읽을 수 없는 글·모르는 영역)과 결과가 가상화 없이 정적으로 그려지는지.
// 동봉 ProseMirror(model)로 글을 직렬화하고, DOM 만 흉내 낸 가짜 document 를 쓴다. 실제 WebView2·Edge 는 아니다(Edge 는 print_smoke.mjs).
// 실행: node --test crates/pad-app/tests/print.test.js
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");

class Dom {
  constructor(tag) {
    this.tag = tag;
    this.children = [];
    this.attrs = {};
    this.className = "";
    this.innerHTML = "";
    this.own = "";
  }
  get nodeType() {
    return 1;
  }
  append(...xs) {
    for (const x of xs) for (const c of x.tag === "#frag" ? x.children : [x]) (c.parent = this), this.children.push(c);
  }
  remove() {
    this.parent?.children.splice(this.parent.children.indexOf(this), 1);
  }
  getElementsByTagName(tag) {
    return this.find(tag);
  }
  appendChild(x) {
    this.append(x);
    return x;
  }
  setAttribute(k, v) {
    this.attrs[k] = v;
  }
  set textContent(v) {
    this.own = v;
    this.children = [];
  }
  get textContent() {
    return this.own + this.children.map((c) => c.textContent).join("");
  }
  find(tag, out = []) {
    for (const c of this.children) {
      if (c.tag === tag) out.push(c);
      c.find?.(tag, out);
    }
    return out;
  }
}
require("./common/readonly_guard.cjs").guardReadonly(Dom);
const document = {
  createElement: (tag) => new Dom(tag),
  createDocumentFragment: () => new Dom("#frag"),
  createTextNode: (t) => Object.assign(new Dom("#text"), { own: t }),
};

const web = path.join(__dirname, "..", "web");
let render, layout, applyPrintStyles, fitPreview;
test.before(async () => {
  globalThis.padKinds = require("../web/kinds.js"); // print.html 이 print.js 앞에 kinds.js 를 올리는 것과 같다
  ({ render, layout, applyPrintStyles, fitPreview } = await import(`file:///${path.join(web, "print.js").replaceAll("\\", "/")}`));
});

const para = (...texts) => ({ type: "paragraph", content: texts.map((text) => ({ type: "text", text })) });
const math = (id, source, latex) => ({ section: "s", id, kind: "math", source, latex });
const text = (id, body) => ({ section: "s", id, kind: "text", source: "", body });
const rich = {
  type: "doc",
  content: [
    { type: "heading", attrs: { level: 2 }, content: [{ type: "text", text: "제목" }] },
    { type: "bullet_list", content: [{ type: "list_item", content: [{ type: "paragraph", content: [{ type: "text", marks: [{ type: "strong" }], text: "굵게" }] }] }] },
  ],
};
const markup = (latex) => `<m>${latex}</m>`;
const draw = (regions, results = {}, deps = { document, markup }) => {
  const root = new Dom("main");
  const count = render({ id: "d1", regions, results }, root, deps);
  return { root, count };
};

test("golden: 영역 종류마다 하나씩 흐름 순서대로 그려지고 수 = 문서 영역 수", () => {
  const regions = [
    math("r1", "a := 2 m", "a:=2\\,\\mathrm{m}"),
    text("r2", rich),
    math("r3", "x := [1,2;3,4]", null),
    text("r4", { type: "doc", content: [{ type: "mystery" }] }),
    { section: "s", id: "r5", kind: "unknown", source: "", body: "" },
  ];
  const results = { r1: { text: "2 (SI 단위)" }, r3: { error: "정의되지 않음", origin: "r9" } };
  const { root, count } = draw(regions, results);
  assert.equal(count, 5);
  assert.deepEqual(root.children.map((r) => r.attrs["data-region"]), ["r1", "r2", "r3", "r4", "r5"]);
  const [r1, r2, r3, r4, r5] = root.children;
  // 수식: 정적 마크업 + 결과
  assert.equal(r1.children[0].innerHTML, "<m>a:=2\\,\\mathrm{m}</m>");
  assert.equal(r1.children[1].textContent, "2 (SI 단위)");
  assert.equal(r1.children[1].className, "result");
  // 글: 제목·목록·굵게가 정적 요소로
  assert.equal(r2.find("h2")[0].textContent, "제목");
  assert.equal(r2.find("ul").length, 1);
  assert.equal(r2.find("strong")[0].textContent, "굵게");
  // 수식으로 못 바꾸는 식은 패드 글 그대로, 오류 결과는 빨간 글과 원인 영역
  assert.equal(r3.children[0].className, "src");
  assert.equal(r3.children[0].textContent, "x := [1,2;3,4]");
  assert.equal(r3.children[1].className, "result error");
  assert.equal(r3.children[1].textContent, "정의되지 않음 (원인 영역 r9)");
  // 읽을 수 없는 글·모르는 영역은 자리표시 한 줄(영역 수는 그대로)
  assert.match(r4.textContent, /인쇄하지 않음/);
  assert.match(r5.textContent, /인쇄하지 않음/);
});

test("regression: 편집 화면이 '그대로 보존'으로 두는 body(붙은 같은 서식 글 조각, 모르는 키)도 스키마로 읽히면 찍는다", () => {
  const split = { type: "doc", extra: 1, content: [para("안녕", "하세요")] };
  const { root } = draw([text("r1", split)]);
  assert.equal(root.children[0].find("p")[0].textContent, "안녕하세요");
});

test("regression: 보이는 영역만이 아니라 전부 그린다(가상화 없음)", () => {
  const regions = Array.from({ length: 2000 }, (_, i) => (i % 2 ? text(`t${i}`, { type: "doc", content: [para(`글 ${i}`)] }) : math(`m${i}`, "x", "x")));
  const { root, count } = draw(regions);
  assert.equal(count, 2000);
  assert.equal(root.children.length, 2000);
  assert.equal(root.children.at(-1).textContent, "글 1999");
});

test("edge: 빈 문서·빈 수식·빈 글·결과 없는 영역은 비어 있어도 영역 하나로 그려진다", () => {
  assert.equal(draw([]).count, 0);
  let called = 0;
  const { root } = draw([math("r1", "", ""), text("r2", null)], {}, { document, markup: (l) => (called++, l) });
  assert.equal(called, 0, "빈 latex 는 마크업을 부르지 않는다");
  assert.equal(root.children.length, 2);
  assert.equal(root.children[0].children[0].innerHTML, "");
  assert.equal(root.children[0].children[1].textContent, "");
  assert.equal(root.children[1].textContent, "", "빈 글 = 빈 문단");
});

test("edge: MathLive 없이 latex 가 있는 수식을 만나면 조용히 비우지 않고 오류를 던진다", () => {
  assert.throws(() => draw([math("r1", "x", "x")], {}, { document, markup: undefined }), /MathLive/);
  assert.doesNotThrow(() => draw([math("r1", "x", null)], {}, { document, markup: undefined }), "latex 가 null 이면 마크업이 필요 없다");
});

const inline = (...latex) => ({ type: "doc", content: [{ type: "paragraph", content: [{ type: "text", text: "힘 " }, ...latex.map((l) => ({ type: "math_inline", attrs: { latex: l } }))] }] });

test("golden: 글 속 인라인 수식은 MathLive 정적 마크업으로, 빈 수식은 빈 칸으로 찍힌다", () => {
  const { root } = draw([text("r1", inline("F=ma", ""))]);
  const spans = root.children[0].find("span");
  assert.equal(spans.length, 2);
  assert.ok(spans.every((s) => s.className === "math-inline"));
  assert.equal(spans[0].innerHTML, "<m>F=ma</m>");
  assert.equal(spans[1].innerHTML, "");
  assert.match(root.children[0].textContent, /^힘 /);
});

test("edge: MathLive 없이 글 속 수식을 만나면 수식 영역처럼 오류를 던진다(빈 수식만이면 괜찮다)", () => {
  assert.throws(() => draw([text("r1", inline("x"))], {}, { document, markup: undefined }), /MathLive/);
  assert.doesNotThrow(() => draw([text("r1", inline(""))], {}, { document, markup: undefined }));
});

// ---- 셀렉터 영역(P1 G3): 머리띠·입력 식·항목 표·출처 줄·주의 목록이 정적으로 찍힌다 ----
const selView = require("../web/selectorview.js");
const walk = (n, out = []) => (out.push(n), (n.children || []).forEach((c) => walk(c, out)), out);
const cls = (n, c) => walk(n).filter((e) => e.className.split(" ").includes(c)).map((e) => e.textContent);
const TOOLS = [{ id: "ballscrew", title: "볼나사", status: "검증 완료", inputs: [{ key: "load", label: "축방향 하중", unit: "N" }] }];
const selRegion = { section: "s", id: "r1", kind: "selector", selector: { tool_id: "ballscrew", inputs: [{ pin: "load", text: "2000 N" }], options: {}, selection: null, pins: {} } };
const selResult = {
  text: "적합",
  selector: {
    validity: "complete",
    verdict: "pass",
    complete: true,
    verdict_label: "적합",
    verdict_color: "ok",
    report: {
      items: [{ key: "life", name: "수명", status: "pass", status_label: "통과", unit: "h", value_state: "finite", value_text: "12000", comparison: "ge", allowed_text: "10000", source_refs: [{ formula_id: "A15-43-(35)", page_pdf: 61, page_printed: "57" }] }],
      cautions: ["주의 한 줄"],
    },
  },
};
const drawSel = (tools, deps = { document, markup, selView }) => {
  const root = new Dom("main");
  render({ id: "d1", regions: [selRegion], results: { r1: selResult }, tools }, root, deps);
  return root.children[0];
};

test("golden: 셀렉터 영역은 머리띠·입력 식·표(값 단위·허용값)·출처 줄·주의 목록으로 찍힌다", () => {
  const row = drawSel(TOOLS);
  assert.equal(row.attrs["data-region"], "r1");
  assert.equal(row.className, "pregion selector");
  assert.deepEqual(cls(row, "sel-title"), ["볼나사"]);
  assert.ok(walk(row).some((e) => e.className === "chip c-ok" && e.textContent === "적합"));
  assert.deepEqual(row.find("li").map((li) => li.textContent), ["축방향 하중 (load): 2000 N", "주의 한 줄"]);
  assert.deepEqual(cls(row, "sel-value"), ["12,000 h"]);
  assert.deepEqual(cls(row, "sel-allowed"), ["≥10,000 h"]);
  assert.deepEqual(cls(row, "ref"), ["A15-43-(35) · p.57(PDF 61)"]);
});

test("출처 접기(R-sel-refs-fold): 인쇄는 출처 칩을 접지 않고 다 찍는다", () => {
  const row = drawSel(TOOLS);
  assert.equal(cls(row, "sel-ref-fold").length, 0);
  assert.equal(cls(row, "sel-ref-sum").length, 0);
  assert.deepEqual(cls(row, "ref"), ["A15-43-(35) · p.57(PDF 61)"]);
});

test("edge: 도구 명세가 요약에 없으면 id 를 이름으로 쓰고 입력 핀 이름만 보인다", () => {
  const row = drawSel(undefined);
  assert.deepEqual(cls(row, "sel-title"), ["ballscrew"]);
  assert.equal(row.find("li")[0].textContent, "load: 2000 N");
});

test("golden: 펼쳐 둔 3D 도식의 정지 그림(scene_images)은 머리띠 아래 img 로, 없는 영역은 img 없이 찍힌다", () => {
  const url = "data:image/png;base64,iVBORw0KGgo=";
  const draw = (extra) => {
    const root = new Dom("main");
    render({ id: "d1", regions: [selRegion], results: { r1: selResult }, tools: TOOLS, ...extra }, root, { document, markup, selView });
    return walk(root.children[0]).filter((e) => e.className === "sel3d-print");
  };
  const [img, ...rest] = draw({ scene_images: { r1: url } });
  assert.deepEqual([img.src, img.alt, rest.length], [url, "3D 도식", 0]);
  assert.equal(draw({}).length, 0);
  assert.equal(draw({ scene_images: { other: url } }).length, 0);
});

test("검토 4: 영역 id 가 constructor·toString·__proto__ 여도 그림이 없으면 img 가 없고, 제 그림이 있으면 그 그림이다", () => {
  const url = "data:image/png;base64,iVBORw0KGgo=";
  const imgs = (id, sceneImages) => {
    const root = new Dom("main");
    render({ id: "d1", regions: [{ ...selRegion, id }], results: { [id]: selResult }, tools: TOOLS, scene_images: sceneImages }, root, { document, markup, selView });
    return walk(root.children[0]).filter((e) => e.className === "sel3d-print").map((e) => e.src);
  };
  for (const id of ["constructor", "toString", "__proto__"]) {
    assert.deepEqual(imgs(id, {}), [], `${id}: 그림 없음`);
    assert.deepEqual(imgs(id, JSON.parse(`{"${id}":"${url}"}`)), [url], `${id}: 제 그림`); // JSON.parse 는 __proto__ 도 제 속성으로 만든다
  }
});

// 인쇄 배치(layout): 도식 그림은 풀린(decode) 뒤에야 높이가 생긴다 — 가짜 img 의 decode 를 시험이 쥐고 있다가 푼다.
// 줄 높이 = 100 px + 그 안 그림 높이. 쪽 본문은 약 945 px(250 mm)이라, 그림(800 px)이 반영되면 두 줄이 두 쪽으로 나뉜다.
const laid = async (decode, opts = {}) => {
  const doc = {
    ...document,
    body: { offsetHeight: 0 },
    fonts: Object.assign([], { ready: Promise.resolve() }),
    documentElement: { style: { setProperty() {} } },
    createElement: (tag) => {
      const e = new Dom(tag);
      if (tag === "img") Object.assign(e, { h: 0, complete: false, naturalWidth: 0, decode: () => decode(e) });
      return e;
    },
  };
  const root = new Dom("main");
  const summary = { id: "d1", page: { width_mm: 210, height_mm: 297 }, regions: [selRegion, math("m", "x := 1", "x=1")], results: { r1: selResult }, tools: TOOLS, scene_images: { r1: "data:image/png;base64,iVBORw0KGgo=" } };
  await layout(summary, root, { document: doc, markup, selView, measure: (row) => walk(row).reduce((s, e) => s + (e.h ?? 0), 100), ...opts });
  return { pages: root.children.filter((p) => p.className === "ppage").length, imgs: root.find("img").length };
};

test("regression: 늦게 풀리는 도식 그림을 기다린 뒤 쪽을 나눈다(그림 높이가 쪽 나누기에 반영)", async () => {
  const late = (img) => new Promise((ok) => setTimeout(() => (Object.assign(img, { h: 800, complete: true, naturalWidth: 640 }), ok()), 30));
  assert.deepEqual(await laid(late), { pages: 2, imgs: 1 });
});

test("edge: 못 읽는 그림·상한까지 안 풀리는 그림은 빼고 인쇄한다(인쇄가 멈추지 않는다)", async () => {
  const broken = (img) => (Object.assign(img, { complete: true }), Promise.reject(new Error("decode")));
  assert.deepEqual(await laid(broken), { pages: 1, imgs: 0 });
  const never = () => new Promise(() => {});
  assert.deepEqual(await laid(never, { imageWaitMs: 50 }), { pages: 1, imgs: 0 });
});

test("golden: 문서 안 링크 목적지 — 영역 줄 id 는 영역 id, 제목 id 는 `<영역>?heading=<본문 자식 경로>`(목록 안 제목 포함, textmodel.js linkHref 와 같은 글자)", async () => {
  const { linkHref } = await import(`file:///${path.join(web, "textmodel.js").replaceAll("\\", "/")}`);
  const h = (level, t) => ({ type: "heading", attrs: { level }, content: [{ type: "text", text: t }] });
  const body = { type: "doc", content: [h(1, "가"), para("본문"), { type: "bullet_list", content: [{ type: "list_item", content: [para("항목"), h(2, "나")] }] }, h(3, "다")] };
  const { root } = draw([math("m1", "a := 1", "a:=1"), text("r2", body)]);
  assert.deepEqual(root.children.map((r) => r.attrs.id), ["region-m1", "region-r2"]);
  const heads = [];
  const walkH = (e) => (e.attrs?.id && e.tag !== "div" && heads.push([e.tag, e.attrs.id]), e.children.forEach(walkH));
  walkH(root.children[1]);
  assert.deepEqual(heads, [["h1", "heading-r2?heading=0"], ["h2", "heading-r2?heading=2.0.1"], ["h3", "heading-r2?heading=3"]]);
  // 편집 화면이 만드는 링크 주소 모양(# 뒤)을 브라우저가 풀면 목적지 id 와 글자가 같다(접두어는 인쇄 화면이 붙인다)
  assert.equal(decodeURIComponent(linkHref("heading-r2", [2, 0, 1]).slice(1)), "heading-r2?heading=2.0.1");
});

test("regression: 영역 id·제목 id·화면 고정 id(doc)가 서로 겹치지 않는다(영역 r2 의 첫 제목 vs 영역 `r2?heading=0`, 영역 doc vs <main id=doc>)", () => {
  const h = { type: "doc", content: [{ type: "heading", attrs: { level: 1 }, content: [{ type: "text", text: "가" }] }] };
  const main = new Dom("main");
  main.setAttribute("id", "doc");
  render({ id: "d1", regions: [text("r2", h), math("r2?heading=0", "a := 1", "a:=1"), math("doc", "b := 2", "b:=2")], results: {} }, main, { document, markup });
  const ids = [];
  const walk = (e) => (e.attrs?.id && ids.push(e.attrs.id), e.children.forEach(walk));
  walk(main);
  assert.equal(ids.length, 5);
  assert.equal(new Set(ids).size, ids.length, ids.join(" | "));
});

test("golden: 글 속 문서 안 링크의 # 주소는 같은 목적지 id 로 풀린다(영역·제목 둘 다)", async () => {
  const { linkHref } = await import(`file:///${path.join(web, "textmodel.js").replaceAll("\\", "/")}`);
  const link = (href) => ({ type: "link", attrs: { href, title: null } });
  const body = { type: "doc", content: [{ type: "paragraph", content: [{ type: "text", text: "영역", marks: [link(linkHref("r a"))] }, { type: "text", text: "제목", marks: [link(linkHref("r a", [1]))] }] }] };
  const target = { type: "doc", content: [para("x"), { type: "heading", attrs: { level: 1 }, content: [{ type: "text", text: "y" }] }] };
  const { root } = draw([text("r1", body), text("r a", target)]);
  const hrefs = root.find("a").map((a) => decodeURIComponent(a.attrs.href.slice(1)));
  assert.deepEqual(hrefs, ["region-r a", "heading-r a?heading=1"]);
  const ids = [];
  const walk = (e) => (e.attrs?.id && ids.push(e.attrs.id), e.children.forEach(walk));
  walk(root);
  for (const h of hrefs) assert.ok(ids.includes(h), h);
});

test("golden: 문서 제목이 PDF 정보 제목(document.title)이 되고, 제목이 없으면 건드리지 않는다", async () => {
  const run = async (title) => {
    const doc = { ...document, title: "기본", body: { offsetHeight: 0 }, fonts: Object.assign([], { ready: Promise.resolve() }), documentElement: { style: { setProperty() {} } } };
    await layout({ id: "d1", title, regions: [math("m", "x := 1", "x=1")] }, new Dom("main"), { document: doc, markup, selView, measure: () => 100 });
    return doc.title;
  };
  assert.equal(await run("보 계산서"), "보 계산서");
  assert.equal(await run(""), "기본");
});

test("edge: selectorview.js 가 없으면 조용히 비우지 않고 오류를 던진다", () => {
  assert.throws(() => drawSel(TOOLS, { document, markup }), /selectorview/);
});

// W7-10 X4b: 문서의 meta.styles 가 인쇄 문서에 든다 — 줄에 data-pst, 규칙은 스타일시트로.
const STYLES = JSON.stringify({ version: 1, text: [{ name: "강조", size: 16 }, { name: "작게", size: 10 }], label: { unit: { font: "mono", color: "ok-ink" } }, rules: { kind: { math: "강조" }, region: { r2: "작게" } } });
test("golden: 인쇄 줄에 스타일 규칙이 data-pst 로 걸린다(개별 > 종류, 스타일 없으면 속성 없음)", () => {
  const root = new Dom("main");
  render({ id: "d1", meta_styles: STYLES, regions: [math("r1", "a := 2", "a=2"), math("r2", "b := 3", "b=3"), text("r3", rich)], results: {} }, root, { document, markup });
  assert.deepEqual(root.children.map((r) => r.attrs["data-pst"]), ["강조", "작게", undefined]);
  const plain = new Dom("main");
  render({ id: "d1", regions: [math("r1", "a := 2", "a=2")], results: {} }, plain, { document, markup });
  assert.equal(plain.children[0].attrs["data-pst"], undefined, "스타일 없는 옛 문서는 그대로");
});

test("golden: 문서 스타일 규칙이 인쇄 문서 스타일시트로 나가고, 없으면 아무것도 만들지 않는다", () => {
  const head = new Dom("head");
  const doc = { ...document, head, getElementById: () => null, createElement: (tag) => new Dom(tag) };
  applyPrintStyles({ meta_styles: STYLES }, doc);
  const css = head.children[0].textContent; // 가짜 DOM 에는 CSSOM 이 없어 <style> 로 대신한다
  assert.match(css, /\[data-pst="강조"\]\{[^}]*font-size:16px/);
  assert.match(css, /\.pad-label-unit\{font-family:var\(--font-mono\) !important/);
  const none = new Dom("head");
  applyPrintStyles({}, { ...doc, head: none });
  applyPrintStyles({ meta_styles: "" }, { ...doc, head: none });
  assert.equal(none.children.length, 0);
});

// ---- 편람 카드(report.card): 인쇄 화면에도 카드가 나오고, 고르기 목록은 안 나온다 ----
test("golden: 카드 응답의 셀렉터 영역은 입력 식·카드(제목·수치·표·어긋난 값·근거)로 찍히고 항목 표·고르기 목록은 없다", () => {
  const FX = require("./fixtures/handbook_card.json");
  const tools = [{ id: "matbook", title: "재료북", status: "검증 완료", inputs: [{ key: "card", label: "카드" }] }];
  const reg = { ...selRegion, selector: { ...selRegion.selector, tool_id: "matbook", inputs: [{ pin: "card", text: '"scm415"' }] } };
  const res = { text: FX.report.headline, selector: { validity: "complete", verdict: "info", verdict_label: "참고", verdict_color: "info", complete: true, report: FX.report } };
  const root = new Dom("main");
  render({ id: "d1", regions: [reg], results: { r1: res }, tools }, root, { document, markup, selView });
  const row = root.children[0];
  assert.deepEqual(cls(row, "hb-title"), [FX.report.card.title]);
  assert.deepEqual(cls(row, "hb-table-title"), [FX.report.card.tables[0].title]);
  assert.equal(cls(row, "hb-conflict-user").length, 1);
  assert.equal(cls(row, "hb-conflict-source").length, 1);
  for (const c of ["hb-nav", "hb-nav-col", "hb-two", "hb-pick-item", "hb-grp", "sel-find", "sel-cond", "sel-bar", "sel-more", "sel-kpis"]) assert.equal(cls(row, c).length, 0, `인쇄에 조작부 ${c} 없음`);
  assert.equal(walk(row).filter((e) => e.className === "sel-table").length, 0);
  assert.equal(row.find("li")[0].textContent, '카드 (card): "scm415"');
});

test("golden: 카드 안 모양이 틀린 값(표 줄 null·설명 {}·수치 null·근거 null)이 있어도 문서 인쇄가 끝까지 가고 나머지 카드가 찍힌다", () => {
  const FX = JSON.parse(JSON.stringify(require("./fixtures/handbook_card.json")));
  const c = FX.report.card;
  c.tables[0].rows = [null, ...c.tables[0].rows];
  c.body = {};
  c.facts = [null, ...c.facts];
  c.refs = [null, ...c.refs];
  const tools = [{ id: "matbook", title: "재료북", status: "검증 완료", inputs: [{ key: "card", label: "카드" }] }];
  const reg = { ...selRegion, selector: { ...selRegion.selector, tool_id: "matbook", inputs: [{ pin: "card", text: '"scm415"' }] } };
  const res = { text: FX.report.headline, selector: { validity: "complete", verdict: "info", verdict_label: "참고", verdict_color: "info", complete: true, report: FX.report } };
  const root = new Dom("main");
  render({ id: "d1", regions: [reg], results: { r1: res }, tools }, root, { document, markup, selView });
  assert.deepEqual(cls(root.children[0], "hb-title"), [c.title]);
});

test("인쇄 CSS: 미완료·지원 안 함·묵은 카드(.hb-card.unsure)는 항목 표처럼 흐리게(opacity 0.45)", () => {
  const css = require("node:fs").readFileSync(path.join(__dirname, "..", "web", "print.css"), "utf8");
  assert.match(css, /\.hb-card\.unsure\s*\{[^}]*opacity:\s*0\.45/);
});

// 작업대 증빙 인쇄(R0716 ②-C, 설계안 6.3 #6): 조건 표·검토 표('안 봄' 포함)·닫을 때의 후보 수(snapshot)·고른 형번. 후보를 다시 부르지 않으므로 숫자는 영역에 저장된 snapshot 에서만 온다. 자료는 지어낸 것.
test("작업대 증빙: 조건 표·검토 표(안 봄)·snapshot 줄·고른 형번을 찍고, 작업대 절 없는 도구는 그대로", () => {
  const wbDeps = { state: require("../web/workbench/state.js"), evidence: require("../web/workbench/evidence.js") };
  const TOOL = {
    id: "demo", title: "데모 가이드", inputs: [{ key: "mass", kind: "number", label: "질량", unit: "kg", value: 500 }],
    workbench: { kind: "pick", family: "직선 안내", pick_key: "model", facets: [{ key: "W", label: "레일 폭", type: "range", unit: "mm" }], groups: [{ id: "load", label: "하중", level: "basic", keys: ["mass"], enables: ["fs", "life"] }], checks: [{ id: "fs", label: "정적 안전율" }, { id: "life", label: "정격수명" }], near_by: ["W"] },
  };
  const region = {
    section: "s", id: "w1", kind: "selector",
    selector: { tool_id: "demo", inputs: [{ pin: "mass", text: "800 kg" }], options: {}, pins: {}, selection: { model: "DM-25" }, reason: "공간이 좁아 25 로 정함",
      workbench: { facets: [{ key: "W", op: "le", text: "30 mm", unit: "mm" }], checks: ["fs"], groups: ["load"], snapshot: { total: 40, left: 12, pass: 7, at: "2026-12-01 10:00" } } },
  };
  const res = { text: "적합", selector: { validity: "complete", verdict: "pass", complete: true, verdict_label: "적합", verdict_color: "ok", report: { items: [], workbench: { attrs: { W: 25 }, state: "pass", checks: { fs: { status: "pass", text: "6.1 ≥ 2" }, life: { status: "skipped" } }, skipped: ["life"], outside: [] } } } };
  const root = new Dom("main");
  render({ id: "d1", regions: [region], results: { w1: res }, tools: [TOOL] }, root, { document, markup, selView, wb: wbDeps });
  const text = walk(root).map((e) => e.textContent).join("|");
  assert.match(text, /레일 폭/);
  assert.match(text, /30 mm/);
  assert.match(text, /정적 안전율/);
  assert.match(text, /안 봄/, "켜지 않은 검토는 '안 봄' 줄로 찍힌다");
  assert.match(text, /후보 40개 가운데 조건에 맞는 12개, 충족 7개/);
  assert.match(text, /고른 형번: DM-25/);
  assert.match(text, /공간이 좁아 25 로 정함/, "선정 이유는 그대로");
  const plain = new Dom("main");
  render({ id: "d1", regions: [selRegion], results: { r1: selResult }, tools: TOOLS }, plain, { document, markup, selView, wb: wbDeps });
  assert.doesNotMatch(walk(plain).map((e) => e.textContent).join("|"), /안 봄|고른 형번/);
});

test("계산·조회 증빙 인쇄: 입력 표·쓴 줄이 찍히고 검토·조건·고른 형번은 없다", () => {
  const wbDeps = { state: require("../web/workbench/state.js"), evidence: require("../web/workbench/evidence.js") };
  const TOOL = {
    id: "calc_demo", title: "계산 데모", inputs: [{ key: "d", kind: "number", label: "선경", unit: "mm", value: 2 }],
    workbench: { kind: "calc", family: "스프링", groups: [{ id: "g1", label: "치수", level: "basic", keys: ["d"] }] },
  };
  const region = { section: "s", id: "w2", kind: "selector", selector: { tool_id: "calc_demo", inputs: [{ pin: "d", text: "3 mm" }], options: {}, pins: {}, selection: null } };
  const res = { text: "ok", selector: { validity: "complete", verdict_label: "계산됨", report: { items: [] } } };
  const root = new Dom("main");
  render({ id: "d1", regions: [region], results: { w2: res }, tools: [TOOL] }, root, { document, markup, selView, wb: wbDeps });
  const text = walk(root).map((e) => e.textContent).join("|");
  assert.match(text, /선경/);
  assert.match(text, /3 mm/);
  assert.doesNotMatch(text, /안 봄|고른 형번|후보 \d+개/);
});

test("미리 보기 폭 맞춤: 창이 쪽보다 좁을 때만 줄이고, 넉넉하면 그대로", () => {
  const mk = (wide, view) => ({ documentElement: { scrollWidth: wide, clientWidth: view }, body: { style: {} } });
  const narrow = mk(800, 400); fitPreview(narrow);
  assert.equal(narrow.body.style.zoom, "0.5");
  const roomy = mk(800, 1200); fitPreview(roomy);
  assert.equal(roomy.body.style.zoom, undefined);
});
