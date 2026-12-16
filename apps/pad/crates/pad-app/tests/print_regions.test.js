// 인쇄 화면이 P2·P3 영역 11종(도면·그림·컨트롤·검증·프로그램·솔브·기구·블록·해석·포함·정적)을 '지원 전' 자리표시가 아니라 내용으로 찍는지.
// print.html 이 올리는 regions/*.js 를 그대로 올리고(print.js 보다 먼저), DOM 만 흉내 낸 가짜 document 로 render 를 돌린다. 실제 Chromium 모습은 print_smoke.mjs·캡처.
// 실행: node --test crates/pad-app/tests/print_regions.test.js
const path = require("node:path");
const test = require("node:test");
const assert = require("node:assert/strict");

class Dom {
  constructor(tag) {
    Object.assign(this, { tag, children: [], attrs: {}, className: "", innerHTML: "", own: "", style: {} });
  }
  append(...xs) {
    for (const x of xs) for (const c of x.tag === "#frag" ? x.children : [x]) ((c.parent = this), this.children.push(c));
  }
  appendChild(x) {
    this.append(x);
    return x;
  }
  addEventListener() {} // 갤러리 카드가 부른다(인쇄는 정지라 안 쓴다)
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
    for (const c of this.children) (c.tag === tag && out.push(c), c.find(tag, out));
    return out;
  }
}
require("./common/readonly_guard.cjs").guardReadonly(Dom);
const document = {
  createElement: (tag) => new Dom(tag),
  createElementNS: (_ns, tag) => new Dom(tag),
  createDocumentFragment: () => new Dom("#frag"),
  createTextNode: (t) => Object.assign(new Dom("#text"), { own: t }),
};

const web = path.join(__dirname, "..", "web");
let render;
test.before(async () => {
  globalThis.padKinds = require("../web/kinds.js");
  // print.html 의 올리는 순서 그대로
  for (const n of ["control", "verify", "image", "drawing", "program", "solve", "mechanism", "block", "analysis", "include", "frozen"]) {
    const mod = require(`../web/regions/${n}.js`);
    if (n === "drawing") mod.register(globalThis.padKinds); // 도면은 CommonJS 일 때 스스로 등록하지 않는다
  }
  ({ render } = await import(`file:///${path.join(web, "print.js").replaceAll("\\", "/")}`));
});

const fourBar = { ok: true, mechanism: "four_bar", input: { ground_mm: 100, crank_mm: 40, coupler_mm: 120, rocker_mm: 80, theta_deg: 40, branch: "plus" }, values: [{ key: "rocker_angle_deg", unit: "deg", value: 57.33 }, { key: "transmission_angle_deg", unit: "deg", value: 37.03 }], source: {}, notes: [] };
// 실제로 디코딩되는 1x1 PNG(IHDR·IDAT·IEND 의 CRC 가 맞다 — 시험 'PIXEL 은 진짜 PNG' 가 확인). Rust 시험(tests/print.rs)의 PNG_1X1 과 같은 바이트.
const PIXEL = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGNQWPAfAAKjAcAQADY0AAAAAElFTkSuQmCC";
// kind → [영역, 결과, 글에 있어야 하는 것, 있어야 하는 요소 태그]
const CASES = {
  drawing: [{ spec: { shapes: [{ id: "S1", type: "circle", c: [10, 20], r: 5 }] } }, {}, null, "svg"],
  image: [{ spec: { alt: "단면도" }, image_src: PIXEL }, {}, null, "img"],
  control: [{ spec: { kind: "slider", bind: "load", value: 2, min: 0, max: 10, step: 1 } }, {}, /load: 2/],
  verify: [{ spec: { reference: "1 m", tol: "1 mm", tol_source: "표 3" } }, {}, /기준값[\s\S]*1 m[\s\S]*허용치 근거[\s\S]*표 3/],
  program: [{ spec: { source: "total <- 7\nreturn total" } }, { text: "7" }, /total[\s\S]*return[\s\S]*7/],
  solve: [{ spec: { source: "find(x)" } }, { text: "x = 3 m" }, /find[\s\S]*x = 3 m/],
  mechanism: [{ spec: { kind: "four_bar" } }, { mechanism: fourBar }, /57\.33/, "svg"],
  block: [{ spec: { def: "bd", inputs: { a: "4 m" } } }, { block: { ok: true, fields: [{ name: "area", text: "12 m²" }] } }, /블록 정의: bd[\s\S]*area[\s\S]*12 m²/],
  analysis: [{ spec: { kind: "beam", model: {}, result: { data: { summary: { max_displacement_mm: 1.52123 }, mesh: { element: "C3D10", nodes: 100, elements: 40 } } } } }, {}, /해석[\s\S]*1\.52/],
  include: [{ spec: { path: "base.odpad", mode: "values" } }, {}, /포함: base\.odpad/],
  frozen: [{ spec: { kind: "math", result: { text: "5 m" } } }, { text: "5 m" }, /5 m/],
};

for (const [kind, [region, result, want, tag]] of Object.entries(CASES)) {
  test(`${kind}: '지원 전' 자리표시가 아니라 내용이 찍힌다`, () => {
    const root = new Dom("main");
    render({ id: "d", regions: [{ section: "s", id: "r1", kind, ...region }], results: { r1: result } }, root, { document, markup: (l) => l });
    const row = root.children[0];
    const flat = row.textContent;
    assert.doesNotMatch(flat, /지원 전|인쇄하지 않음/);
    assert.ok(!row.className.includes("unknown"));
    assert.match(row.className, new RegExp(`pregion ${kind}`));
    if (want) assert.match(flat, want);
    if (tag) assert.ok(row.find(tag).length >= 1, `<${tag}> 가 있어야 한다`);
    if (kind === "image") assert.equal(row.find("img")[0].src, PIXEL);
  });
}

// 결함 찾기 1회차 2: 판(보드) 파일의 선정기 영역·거른 표 카드는 Rust 가 실은 내보내기 항목(board_items)을 그대로 그린다 — 거르기를 JS 가 다시 셈하지 않는다.
test("board_items: 선정기 영역은 실린 항목(제목·본 줄 표·안내)을 그대로 찍고, 선정기 그리기(selView)를 부르지 않는다", () => {
  const board_items = [
    { t: "blocks", blocks: [{ t: "h", level: 3, inl: [{ text: "베어링", bold: false, italic: false }] }, { t: "p", inl: [{ text: "본 줄(3줄 중 2줄)", bold: true, italic: false }] }] },
    { t: "table", columns: [{ name: "쓴 줄", unit: null, header: "쓴 줄" }, { name: "d", unit: "mm", header: "d (mm)" }], cells: [["★", "10"], ["", "12"]] },
    { t: "blocks", blocks: [{ t: "p", inl: [{ text: "표 전체 3줄은 싣지 않았습니다", bold: false, italic: false }] }, { t: "list", ordered: false, start: 1, items: [[{ t: "p", inl: [{ text: "A2: 근거", bold: false, italic: false }] }]] }] },
  ];
  const root = new Dom("main");
  let drawn = 0;
  const selView = new Proxy({}, { get: () => () => { drawn += 1; throw new Error("선정기 그리기를 부르면 안 된다"); } });
  render({ id: "d", regions: [{ section: "s", id: "r1", kind: "selector", selector: { tool_id: "partbook", inputs: [] }, board_items }], results: {}, tools: [] }, root, { document, markup: (l) => l, selView });
  const row = root.children[0];
  assert.match(row.className, /pregion boardx selector/);
  assert.equal(drawn, 0);
  assert.equal(row.find("h3")[0].textContent, "베어링");
  const [table] = row.find("table");
  const trs = table.find("tr");
  assert.deepEqual(trs[0].children.map((c) => c.textContent), ["쓴 줄", "d (mm)"], "열 머리는 단위까지 Rust 가 만든 글");
  assert.equal(trs.length, 3, "머리 + 실린 줄 둘 — 더 거르지도 더하지도 않는다");
  assert.deepEqual(trs[1].children.map((c) => c.textContent), ["★", "10"]);
  assert.match(row.textContent, /본 줄\(3줄 중 2줄\)[\s\S]*표 전체 3줄은 싣지 않았습니다[\s\S]*A2: 근거/);
});

// 결함 찾기 2회차 6: 그림 항목은 화면처럼 이름표가 붙은 그림 상자(.hb-fig.mf) 안에 둔다(크기 제한이 이 상자·print.css 에 있다). 정화에 실패하면 '[그림: 이름]' 한 줄.
test("board_items: 그림 항목은 이름표 + svg 가 든 .hb-fig 상자에 담기고, 못 읽는 그림은 글 한 줄", () => {
  const root = new Dom("main");
  const selView = { sanitizeSvg: (doc, text, label) => (text.startsWith("<svg") ? doc.createElement("svg") : null) };
  const board_items = [{ t: "svg", name: "베어링 치수", svg: "<svg/>" }, { t: "svg", name: "깨진 그림", svg: "nope" }];
  render({ id: "d", regions: [{ section: "s", id: "r1", kind: "selector", selector: { tool_id: "partbook", inputs: [] }, board_items }], results: {}, tools: [] }, root, { document, markup: (l) => l, selView });
  const row = root.children[0];
  const [fig, lost] = row.children;
  assert.match(fig.className, /hb-fig mf/);
  assert.equal(fig.children[0].className, "hb-fig-cap");
  assert.equal(fig.children[0].textContent, "베어링 치수");
  assert.equal(fig.children[1].tag, "svg");
  assert.equal(lost.textContent, "[그림: 깨진 그림]");
});

test("결과 글: 프로그램·솔브는 오류도 빨간 결과로 붙고, 결과 없는 영역에는 빈 결과 상자가 안 붙는다", () => {
  const root = new Dom("main");
  render({ id: "d", regions: [{ id: "p1", kind: "program", spec: { source: "x <- 1" } }, { id: "s1", kind: "solve", spec: { source: "find(x)" } }], results: { p1: { error: "0 으로 나눔" } } }, root, { document, markup: (l) => l });
  const [p, s] = root.children;
  assert.equal(p.children.at(-1).className, "result error");
  assert.equal(p.children.at(-1).textContent, "0 으로 나눔");
  assert.ok(!s.children.some((c) => c.className.startsWith("result")));
});

test("그림 시험 자료는 실제 PNG: 모든 청크의 CRC 가 맞고 IHDR 1x1·IEND 로 끝난다", () => {
  const zlib = require("node:zlib");
  const png = Buffer.from(PIXEL.split(",")[1], "base64");
  assert.equal(png.subarray(0, 8).toString("hex"), "89504e470d0a1a0a");
  let at = 8;
  const types = [];
  while (at < png.length) {
    const len = png.readUInt32BE(at);
    const type = png.subarray(at + 4, at + 8).toString("latin1");
    assert.equal(png.readUInt32BE(at + 8 + len), zlib.crc32(png.subarray(at + 4, at + 8 + len)), `${type} CRC`);
    types.push(type);
    at += 12 + len;
  }
  assert.deepEqual(types, ["IHDR", "IDAT", "IEND"]);
  assert.equal(at, png.length);
  assert.deepEqual([png.readUInt32BE(16), png.readUInt32BE(20)], [1, 1]);
});

const printed = (regions, results = {}, markup = (l) => l) => {
  const root = new Dom("main");
  render({ id: "d", regions, results }, root, { document, markup });
  return root.children;
};

test("결함 1: 미지원 도형이 든 도면 하나가 문서를 멈추지 않고 그 영역만 사유 한 줄로 찍힌다", () => {
  const rows = printed([
    { id: "a", kind: "program", spec: { source: "x <- 1" } },
    { id: "d1", kind: "drawing", spec: { shapes: [{ id: "S1", type: "spline" }] } },
    { id: "b", kind: "solve", spec: { source: "find(x)" } },
  ]);
  assert.equal(rows.length, 3);
  assert.match(rows[1].textContent, /drawing 영역을 인쇄하지 못했습니다 — 도형 S1 의 모양을 지원하지 않습니다/);
  assert.equal(rows[1].attrs["data-region"], "d1");
  assert.match(rows[0].textContent, /x/);
  assert.match(rows[2].textContent, /find/);
});

test("결함 1: 다른 종류의 던짐도 그 영역만, 수식 영역의 던짐(MathLive 없음)은 그대로 전체 실패", () => {
  const rows = printed([{ id: "m", kind: "mechanism", spec: { kind: "four_bar" }, result: { mechanism: 1 } }, { id: "i", kind: "include", spec: { path: "a" } }]);
  assert.equal(rows.length, 2);
  assert.throws(() => printed([{ id: "x", kind: "math", source: "a", latex: "a" }], {}, null), /MathLive/);
});

test("결함 3: 기구·블록의 계산 오류가 '연결 전' 으로 바뀌지 않고 오류 글이 찍힌다", () => {
  const rows = printed(
    [{ id: "m", kind: "mechanism", spec: { kind: "four_bar" } }, { id: "b", kind: "block", spec: { def: "bd", inputs: {} } }, { id: "d", kind: "drawing", spec: { shapes: [] } }, { id: "c", kind: "control", spec: { kind: "slider", bind: "q", value: 1, min: 0, max: 2, step: 1 } }],
    { m: { error: "미정의 이름 foo", code: "undefined_name" }, b: { error: "0 으로 나눔", code: "div0", origin: "z" }, d: { error: "도면 식 오류", code: "e" }, c: { error: "묵은 값", code: "e" } },
  );
  assert.match(rows[0].textContent, /undefined_name: 미정의 이름 foo/);
  assert.doesNotMatch(rows[0].textContent, /연결 전/);
  assert.match(rows[1].textContent, /div0: 0 으로 나눔 \(원인 영역 z\)/);
  assert.match(rows[2].textContent, /도면 식 오류/);
  assert.match(rows[3].textContent, /묵은 값/);
  assert.equal(rows[3].children.at(-1).className, "result error");
});

test("결함 4·5: 인쇄 문서는 종이(data-paper) 표시로 어두운 판 규칙이 막히고 프로그램·솔브 조판은 줄바꿈", () => {
  const fs = require("node:fs");
  assert.match(fs.readFileSync(path.join(web, "print.html"), "utf8"), /<html[^>]*data-paper/);
  // 브라우저에는 require 가 없다 — 기구 도식 틀·메커니즘북이 기구 영역보다 먼저 올라와야 PDF 에 기구가 찍히고, 음영 스타일이 없으면 검은 덩어리로 찍힌다
  assert.match(fs.readFileSync(path.join(web, "print.html"), "utf8"), /mechanism_figure\.css[\s\S]*mechanism_figure\.js[\s\S]*mechanism_book\.js[\s\S]*regions\/mechanism\.js/);
  assert.match(fs.readFileSync(path.join(web, "index.html"), "utf8"), /mechanism_figure\.css/);
  const css = fs.readFileSync(path.join(web, "print.css"), "utf8");
  assert.match(css, /color-scheme:\s*light/);
  assert.match(css, /\.program-typeset,\s*\.solve-typeset\s*\{[^}]*white-space:\s*pre-wrap\s*!important[^}]*overflow:\s*visible\s*!important/);
  assert.match(fs.readFileSync(path.join(web, "regions/mechanism_figure.css"), "utf8"), /:root:not\(\[data-paper\]\) \.mf/, "기구 그림의 어두운 판 규칙이 이 속성으로 막힌다는 전제");
  assert.doesNotMatch(fs.readFileSync(path.join(web, "tokens.css"), "utf8"), /prefers-color-scheme|data-theme/, "tokens.css 는 어두운 판 하나");
});

test("R0660·R0662 인쇄 화면은 tokens.css 를 불러오지 않는다: 표·시트 CSS 에 @import 가 없고, tokens.css 의 이름 전부를 종이 블록이 정한다", () => {
  const fs = require("node:fs");
  assert.doesNotMatch(fs.readFileSync(path.join(web, "print.html"), "utf8"), /tokens\.css/);
  for (const f of ["regions/table.css", "regions/sheet.css"]) assert.doesNotMatch(fs.readFileSync(path.join(web, f), "utf8"), /@import/, `${f} 가 다시 불러오면 어두운 화면의 deep.css 뿌리 값을 덮는다`);
  const names = [...fs.readFileSync(path.join(web, "tokens.css"), "utf8").matchAll(/^\s*(--[\w-]+):/gm)].map((m) => m[1]);
  const paper = fs.readFileSync(path.join(web, "print.css"), "utf8").match(/^:root\[data-paper\]\s*\{([^}]*)\}/m)?.[1] ?? "";
  assert.ok(names.length >= 29, `tokens.css 이름 ${names.length}개`);
  const missing = names.filter((n) => !new RegExp(`${n}\\s*:`).test(paper));
  assert.deepEqual(missing, [], `종이 블록에 없는 tokens.css 이름: ${missing.join(", ")}`);
});

test("R0662 밝게: 인쇄 문서는 밝게 값·큰 도형 파일을 불러오지 않고, 밝게 값은 data-theme=light 블록 안에만 있다", () => {
  const fs = require("node:fs");
  const print = fs.readFileSync(path.join(web, "print.html"), "utf8");
  assert.doesNotMatch(print, /theme-light\.css|deep\.css|appcolor\.js/, "종이는 화면 테마·대표색과 무관");
  assert.match(fs.readFileSync(path.join(web, "index.html"), "utf8"), /deep\.css[\s\S]*theme-light\.css/, "밝게 값이 어둡게(deep.css) 뒤에 와서 이긴다");
  const light = fs.readFileSync(path.join(web, "theme-light.css"), "utf8").replace(/\/\*[\s\S]*?\*\//g, "");
  const selectors = light.split("}").map((b) => b.split("{")[0].trim()).filter(Boolean);
  assert.ok(selectors.length >= 3 && selectors.every((x) => x.startsWith(':root[data-theme="light"]')), `밝게 파일의 모든 규칙이 밝게 블록: ${selectors.join(" | ")}`);
  const deep = fs.readFileSync(path.join(web, "deep.css"), "utf8");
  assert.match(deep, /--acc-ink:\s*var\(--primary-ink\)/, "어둡게의 --acc-ink 는 지금 쓰는 값(--primary-ink)을 가리켜 모양이 안 바뀐다");
});

test("결함 3: 그림 영역은 스냅샷의 자산 표(image_assets)를 asset_id 로 가리키고, 선택식 영역은 표에 있어도 안 쓴다", () => {
  const ID = "a".repeat(64);
  const root = new Dom("main");
  render({
    id: "d",
    regions: [
      { section: "s", id: "i1", kind: "image", spec: { asset_id: ID, alt: "하나" } },
      { section: "s", id: "i2", kind: "image", spec: { asset_id: ID, alt: "둘" } },
      { section: "s", id: "i3", kind: "image", spec: { asset_id: ID, alt: "선택", select: "picture" } },
      { section: "s", id: "i4", kind: "image", spec: { asset_id: "b".repeat(64), alt: "없음" } },
    ],
    results: {},
    image_assets: { [ID]: PIXEL },
  }, root, { document, markup: (l) => l });
  const [a, b, c, d] = root.children;
  assert.equal(a.find("img")[0].src, PIXEL);
  assert.equal(b.find("img")[0].src, PIXEL);
  assert.ok(!c.find("img")[0].src, "선택식 영역은 그림 없음");
  assert.match(c.textContent, /선택/);
  assert.ok(!d.find("img")[0].src, "표에 없으면 그림 없음");
  assert.match(d.textContent, /없음/);
});

test("BOOK 팩 기구 설명: 인쇄 요약의 mech_info 가 펼쳐보기 정지 카드에 찍히고, 없으면 그림·이름만(지어낸 글)", () => {
  const notes = (summary) => {
    const root = new Dom("main");
    render({ id: "d", regions: [{ id: "g", kind: "mechanism", spec: { figure: "gallery" } }], results: {}, ...summary }, root, { document, markup: (l) => l });
    return root.find("span").filter((s) => s.className === "mg-note").map((s) => s.textContent);
  };
  assert.deepEqual(notes({ mech_info: { worm: { summary: "웜 설명", source: "가짜책 3장" }, ghost: { summary: "없는 기구", source: "" } } }), ["웜 설명 — 가짜책 3장"]);
  assert.deepEqual(notes({}), []);
});

test("BOOK 팩 글이 공백 없이 길어도 인쇄 격자·카드를 늘리지 않는다: 세 칸은 minmax(0,1fr), 카드 min-width 0, 글은 어디서든 줄바꿈", () => {
  const css = require("node:fs").readFileSync(path.join(web, "regions", "mechanism_gallery.css"), "utf8");
  const rule = (sel) => css.split("\n").find((l) => l.startsWith(`${sel} {`)) || "";
  assert.match(rule(".mg-still .mg-grid"), /repeat\(3, minmax\(0, 1fr\)\)/);
  assert.match(rule(".mg-card"), /min-width: 0/);
  assert.match(rule(".mg-note"), /overflow-wrap: anywhere/);
});
