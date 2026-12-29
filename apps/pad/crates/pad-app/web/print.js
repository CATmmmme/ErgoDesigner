// 인쇄 화면(design-plan 8.5): 숨은 인쇄 창이 Rust 가 심은 문서 요약(window.__PAD_PRINT__ — 영역 순서·수식 latex·글 body·결과)을
// 가상화 없이 정적 HTML 로 모두 그린다. 수식은 MathLive 정적 마크업(window.padMath.markup), 글은 ProseMirror 스키마 직렬화.
// 다 그린 뒤(도식 그림·글꼴까지) doc_print_ready 로 알리면 Rust 가 PrintToPdf 로 찍는다. 못 그리면 error 를 실어 알린다.
import { DOMSerializer, Node } from "./vendor/prosemirror/prosemirror-model/index.js";
import { isErgoLink, parseLink, schema } from "./textmodel.js";
import { apply as applyStyles, parse as parseStyles, styleFor } from "./styles.js";
import { BREAK_TAG, TOC_TAG, MARGIN_MM, bodyHeightPx, expand, headingsOf, hfFor, FREE_W_MM, layoutCanvas, mmToPx, paginate, resolveHF, savedDate, stackFree } from "./toc.js";

const el = (document, tag, cls, text) => {
  const e = document.createElement(tag);
  e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
};

// 결과 한 칸 글: 편집 화면의 setResult 와 같은 글이다.
function resultText(id, r) {
  if (!r) return "";
  return r.error ? `${r.error}${r.origin && r.origin !== id ? ` (원인 영역 ${r.origin})` : ""}` : r.text;
}

function drawMath(document, region, results, markup) {
  const row = el(document, "div", "pregion math");
  const body = el(document, "div", "mathview");
  if (typeof region.latex === "string") {
    const latex = region.latex_shown ?? region.latex; // 키워드 숨김 영역은 접은 식(S7)
    if (latex) {
      if (!markup) throw new Error("MathLive 가 올라오지 않아 수식을 그리지 못했습니다");
      body.innerHTML = markup(latex);
    }
  } else {
    body.className = "src"; // 수식으로 못 바꾸는 식은 편집 화면처럼 패드 글 그대로
    body.textContent = region.source;
  }
  const r = results[region.id];
  const out = el(document, "div", r && r.error ? "result error" : "result", resultText(region.id, r));
  row.append(body, out);
  return row;
}

// 셀렉터 영역: 머리띠·입력 식 목록·항목 표(출처 칩 포함)·주의 목록을 정적으로. selView 는 selectorview.js(편집 화면과 같은 그리기), tools 는 요약의 도구 명세.
function drawSelector(document, region, results, selView, tools, sceneImage, wb) {
  if (!selView) throw new Error("selectorview.js 가 올라오지 않아 선정기 영역을 그리지 못했습니다");
  const row = el(document, "div", "pregion selector");
  const spec = region.selector || { tool_id: "", inputs: [] };
  const tool = tools.find((t) => t.id === spec.tool_id) || null;
  const r = results[region.id];
  const shown = r && r.error ? { ...r, error: resultText(region.id, r) } : r;
  row.append(selView.drawBand(document, tool, spec.tool_id, shown));
  // 도식 → 조건 → 결과 차례(화면과 같다, 사용자 2026-12-18)
  if (sceneImage) { // 화면에서 펼쳐 둔 3D 도식의 정지 그림(지시선·치수 글은 안 담긴다)
    const img = document.createElement("img");
    img.className = "sel3d-print";
    img.alt = "3D 도식";
    img.src = sceneImage;
    row.append(img);
  }
  // 작업대 절이 있는 도구(R0716 ②-C): 조건 표·검토 표(안 봄 포함)·닫을 때의 후보 수·고른 형번을 표로 찍는다. 인쇄는 후보를 다시 부르지 않고 영역에 저장된 snapshot 만 쓴다.
  const ev = wb && wb.state.evidenceOf(spec, tool, r);
  if (ev) row.append(...wb.evidence.drawPrint(document, ev));
  for (const part of [selView.drawInputs(document, spec, tool), ...selView.drawResult(document, r, { evidence: { used: spec.used, reason: spec.reason }, labels: selView.labelsOf(tool) })]) { // 쓴 값·선정 이유는 증빙이라 인쇄에 찍힌다(입력 칸·단추 없음)
    if (part) row.append(part);
  }
  return row;
}

// 판(보드) 파일의 선정기 영역·거른 표 카드: Rust 가 내보내기와 같은 항목(export::items_json)으로 실어 준 것을 그대로 그린다 — 보일 줄·열·★·'본 줄(n줄 중 m줄)'·부품 표·쓴 줄 이름이 md·docx 와 같다.
// 거르기를 여기서 다시 셈하지 않는다(결함 찾기 1회차 2). 글 조각 {text,bold,italic}·{math}, 블록 p·h·list, 표 {columns[{header}],cells}, svg 는 목록에 있는 요소만 옮긴다(selectorview.sanitizeSvg).
function drawBoardItems(document, region, selView) {
  const row = el(document, "div", `pregion boardx ${region.kind === "selector" || region.selector ? "selector" : "table"}`);
  const inline = (parent, list) => {
    for (const i of list || []) {
      if (typeof i.math === "string") { parent.append(el(document, "span", "math-inline", i.math)); continue; }
      let node = document.createTextNode(String(i.text ?? ""));
      if (i.bold) { const b = document.createElement("strong"); b.append(node); node = b; }
      if (i.italic) { const e = document.createElement("em"); e.append(node); node = e; }
      parent.append(node);
    }
  };
  const block = (b) => {
    if (b.t === "h") { const h = document.createElement(`h${Math.min(6, Math.max(1, b.level | 0))}`); inline(h, b.inl); return h; }
    if (b.t === "list") {
      const list = document.createElement(b.ordered ? "ol" : "ul");
      if (b.ordered && b.start > 1) list.setAttribute("start", String(b.start));
      for (const it of b.items || []) { const li = document.createElement("li"); for (const x of it) li.append(block(x)); list.append(li); }
      return list;
    }
    const p = document.createElement("p");
    inline(p, b.inl);
    return p;
  };
  for (const it of region.board_items || []) {
    if (it.t === "blocks") for (const b of it.blocks || []) row.append(block(b));
    else if (it.t === "table") {
      const table = el(document, "table", "hb-grid");
      const head = el(document, "tr", "sel-head");
      for (const c of it.columns || []) { const th = el(document, "th", "", c.header ?? c.name); th.scope = "col"; head.append(th); }
      table.append(head);
      for (const r of it.cells || []) { const tr = el(document, "tr", ""); for (const c of r) tr.append(el(document, "td", "", String(c ?? ""))); table.append(tr); }
      row.append(table);
    } else if (it.t === "svg") {
      // 화면과 같은 그림 상자(.hb-fig.mf: 이름표 + 그림, 크기 제한은 print.css)에 담는다 — 치수 그림이 쪽 너비로 커지지 않게(결함 찾기 2회차 6).
      const svg = selView?.sanitizeSvg ? selView.sanitizeSvg(document, it.svg, it.name) : null;
      if (svg) {
        const fig = el(document, "div", "hb-fig mf");
        fig.append(el(document, "div", "hb-fig-cap", it.name), svg);
        row.append(fig);
      } else row.append(el(document, "p", "", `[그림: ${it.name}]`));
    } else if (it.t === "math") {
      row.append(el(document, "p", "", [it.source, it.result].filter(Boolean).join(" = ")));
    } else row.append(el(document, "p", "", `[그림: ${it.name ?? ""}]`));
  }
  return row;
}

// 문서 안 링크(textmodel.js linkHref)의 목적지: 영역은 `region-<영역 id>`, 제목은 `heading-<영역 id>?heading=<본문 자식 경로>`.
// 접두어가 영역·제목·화면 고정 id(`doc` 등)를 서로 못 겹치게 한다. 인쇄 화면에 같은 id 가 있어야 Chromium 이 PDF 에서 눌리는 이동 링크(Link 주석)로 낸다.
// id(요소에 다는 글자)와 href(링크의 # 주소)를 한 함수에서 같이 만들어 어긋나지 않게 한다.
function dest(region, path = null) {
  const kind = path === null ? "region" : "heading";
  const tail = path === null ? "" : `?heading=${path.join(".")}`;
  return { id: `${kind}-${region}${tail}`, href: `#${encodeURIComponent(`${kind}-${region}`)}${tail}` };
}

// 제목 요소에 목적지 id 를 단다. 제목은 블록 아래에만 있어 DOM 자식 순서가 노드 순서와 같다.
function markHeadings(node, dom, base, path = []) {
  if (node.type.name === "heading") dom.setAttribute("id", dest(base, path).id);
  else if (!node.isTextblock) node.forEach((child, _offset, i) => dom.children[i] && markHeadings(child, dom.children[i], base, [...path, i]));
}

// 읽기만 하므로 편집 화면의 canon(저장 때 값을 잃을 body 를 가리는 엄격한 판정)을 쓰지 않는다: 스키마로 읽히면 찍는다. 못 읽는 서식은 자리표시 한 줄.
function drawText(document, region, serializer) {
  const row = el(document, "div", "pregion text");
  let doc = null;
  try {
    if (region.body != null) {
      doc = Node.fromJSON(schema, region.body);
      doc.check();
    }
  } catch {
    row.append(el(document, "div", "keep", "(글 영역 — 이 화면이 못 읽는 서식이라 인쇄하지 않음)"));
    return row;
  }
  const body = el(document, "div", "text-body");
  if (doc) {
    body.append(serializer.serializeFragment(doc.content, { document }));
    markHeadings(doc, body, region.id);
  }
  row.append(body);
  return row;
}

// 영역 종류 등록표(kinds.js, print.html 이 먼저 올린다)에 인쇄 조각을 건다. 종류가 없거나 print 가 없으면 render 가 '지원 전' 자리 한 줄을 둔다.
const kinds = globalThis.padKinds;
kinds.register("math", { print: (document, region, ctx) => drawMath(document, region, ctx.results, ctx.markup) });
kinds.register("text", { print: (document, region, ctx) => drawText(document, region, ctx.serializer) });
kinds.register("selector", { print: (document, region, ctx) => Array.isArray(region.board_items) ? drawBoardItems(document, region, ctx.selView) : drawSelector(document, region, ctx.results, ctx.selView, ctx.tools, Object.hasOwn(ctx.sceneImages, region.id) ? ctx.sceneImages[region.id] : null, ctx.wb) }); // constructor·toString 같은 상속 속성을 그림으로 읽지 않게

// 결과 보고를 읽는 종류(기구·블록): 계산 오류 결과 {error, code} 는 조각이 못 읽어 '연결 전' 으로 보이므로, 조각이 아는 실패 보고({ok:false, code, message})로 바꿔 건넨다.
const REPORT_KEY = { mechanism: "mechanism", block: "block" };
// 나머지 조각은 식·글만 조판하거나 결과를 안 읽는다(검증은 results 의 verify 를 스스로 읽는다) — 편집 화면의 결과 칸(row.out)과 같은 결과 글(오류, 프로그램·솔브는 글도)을 뒤에 붙인다.
const WITH_TEXT = new Set(["program", "solve"]);
for (const kind of ["program", "solve", "verify", "drawing", "control", "analysis", "include", "mechanism", "block"]) {
  const own = kinds.get(kind)?.print;
  if (!own) continue;
  kinds.register(kind, { print: (document, region, ctx) => {
    const r = ctx.results[region.id];
    const key = REPORT_KEY[kind];
    if (key && r?.error) return own(document, region, { ...ctx, results: { ...ctx.results, [region.id]: { [key]: { ok: false, code: r.code ?? "error", message: resultText(region.id, r) } } } });
    const row = own(document, region, ctx);
    if (!key && r && (r.error || (WITH_TEXT.has(kind) && r.text))) row.append(el(document, "div", r.error ? "result error" : "result", resultText(region.id, r)));
    return row;
  } });
}

// 그림: 스냅샷이 자산을 한 번만 싣는 표(image_assets: 자산 id → data URL)를 영역이 asset_id 로 가리킨다. 표에 없으면 조각이 대체 글을 찍는다(동적 선택식 영역도 여기 해당).
const imagePrint = kinds.get("image")?.print;
if (imagePrint) kinds.register("image", { print: (document, region, ctx) => {
  const id = region.spec?.asset_id;
  const select = region.spec?.select; // 선택식이 있으면 어느 그림인지는 엔진 계산이 정한다 — 같은 자산을 쓰는 다른 영역 때문에 표에 있어도 싣지 않는다
  const selects = select != null && (typeof select !== "string" || select.trim() !== "");
  const src = !selects && typeof id === "string" && Object.hasOwn(ctx.imageAssets, id) ? ctx.imageAssets[id] : region.image_src;
  return imagePrint(document, { ...region, image_src: src }, ctx);
} });

// 표 카드가 거른 상태면(Rust 가 항목을 실었다) 내보내기와 같은 '본 줄' 모습으로, 거르지 않았으면 지금 그리기 그대로.
const tablePrint = kinds.get("table")?.print;
if (tablePrint) kinds.register("table", { print: (document, region, ctx) => (Array.isArray(region.board_items) ? drawBoardItems(document, region, ctx.selView) : tablePrint(document, region, ctx)) });

// 조각 하나가 예외를 내도 문서 전체 PDF 를 멈추지 않는다: 그 영역만 사유 한 줄로 찍는다. 수식·글·셀렉터는 제외 —
// MathLive 가 없어 수식을 못 그리는 것은 조용히 비우지 않고 전체를 실패로 알리는 것이 뜻이다.
const FATAL_KINDS = new Set(["math", "text", "selector"]);
function printRegion(document, region, ctx) {
  const kind = kinds.kindOf(region);
  const def = kinds.get(kind);
  if (!def?.print) {
    const row = el(document, "div", "pregion unknown");
    row.append(kinds.unsupported(document, "print"));
    return row;
  }
  try {
    return def.print(document, region, ctx);
  } catch (e) {
    if (FATAL_KINDS.has(kind)) throw e;
    const row = el(document, "div", `pregion unknown ${kind}`);
    row.append(el(document, "div", "keep", `(${kind} 영역을 인쇄하지 못했습니다 — ${String(e?.message ?? e)})`));
    return row;
  }
}

// summary.regions 를 흐름 순서대로 root 에 모두 붙인다(영역 하나당 .pregion 하나). document·markup 은 시험에서 바꿔 끼운다.
export function render(summary, root, { document, markup, selView, wb = null }) {
  const styles = parseStyles(summary.meta_styles ?? ""); // 문서 스타일(X4b): 영역 줄에 data-pst 를 건다(규칙은 applyPrintStyles 가 낸다)
  const base = DOMSerializer.fromSchema(schema);
  // 인라인 수식은 편집 화면 노드뷰처럼 MathLive 정적 마크업으로. 수식 영역과 같이 MathLive 가 없으면 조용히 비우지 않고 던진다.
  const inlineMath = (node) => {
    const span = el(document, "span", "math-inline");
    const { latex } = node.attrs;
    if (latex && !markup) throw new Error("MathLive 가 올라오지 않아 글 속 수식을 그리지 못했습니다");
    if (latex) span.innerHTML = markup(latex);
    return span;
  };
  // 문서 안 링크의 # 주소를 목적지 id(dest)에 맞게 바꿔 낸다(저장값은 그대로).
  const link = (mark, inline) => {
    if (isErgoLink(mark.attrs.href)) return ["span", {}, 0]; // 앱 사이 링크(R0726)는 종이에서 따라갈 곳이 없다 — 이름만 글자로
    const t = parseLink(mark.attrs.href);
    return base.marks.link(t ? { ...mark, attrs: { ...mark.attrs, href: dest(t.region, t.path).href } } : mark, inline);
  };
  const serializer = new DOMSerializer({ ...base.nodes, math_inline: inlineMath }, { ...base.marks, link });
  const results = summary.results || {};
  const ctx = { results, markup, serializer, selView, wb, tools: summary.tools || [], mechInfo: summary.mech_info || {}, sceneImages: summary.scene_images || {}, imageAssets: summary.image_assets || {} };
  const frag = document.createDocumentFragment();
  for (const region of summary.regions) {
    // 영역 하나가 덩어리 여럿(배열)을 낼 수 있다(LM 계산서): 첫 덩어리가 영역 줄이고 나머지는 이어지는 덩어리(`printCont`) — paginateDoc 이 덩어리마다 쪽을 나눈다.
    const made = printRegion(document, region, ctx);
    const pst = styleFor(styles, region);
    for (const [k, row] of (Array.isArray(made) ? made : [made]).entries()) {
      row.setAttribute("data-region", region.id);
      if (k) row.printCont = true;
      else row.setAttribute("id", dest(region.id).id); // 영역으로 가는 문서 안 링크의 목적지
      if (pst !== null) row.setAttribute("data-pst", pst);
      frag.append(row);
    }
  }
  root.append(frag);
  return summary.regions.length;
}

// 자동 목차(toc.js headingsOf): 제목마다 한 줄. 쪽 번호 칸은 쪽 나누기가 끝난 뒤 채운다(칸 폭이 정해져 있어 채워도 높이가 안 변한다).
function drawToc(document, entries) {
  const box = el(document, "div", "toc");
  box.append(el(document, "div", "toc-title", "목차"));
  const nums = entries.map((h) => {
    const row = el(document, "div", `toc-row l${Math.min(h.level, 6)}`);
    const num = el(document, "span", "toc-num", "");
    row.append(el(document, "span", "toc-text", h.text), num);
    box.append(row);
    return num;
  });
  return { box, nums };
}

function hfBand(document, cls, slots, vars) {
  const band = el(document, "div", `phf ${cls}`);
  for (const k of ["left", "center", "right"]) band.append(el(document, "span", `phf-${k}`, expand(slots[k], vars)));
  return band;
}

// render 가 붙인 영역 줄들을 쪽 상자(.ppage: 머리 띠·본문·바닥 띠)로 나눠 담는다. 쪽 번호·전체 쪽 수·목차 쪽 번호가 모두 이 나눔에서 나온다.
// measure(row) 는 줄 높이(px) — 시험에서 바꿔 끼운다. 연속 보기(header_footer.continuous)는 나누지 않고 한 흐름으로 둔다.
export function paginateDoc(summary, root, { document, measure, now = Date.now }) {
  const cfg = resolveHF(summary.header_footer);
  const regions = summary.regions;
  const rows = [];
  const more = new Map(); // 영역 번호 → 이어지는 덩어리들(덩어리 여럿을 낸 영역만)
  for (const e of [...root.children]) {
    if (!e.printCont) rows.push(e);
    else {
      const i = rows.length - 1;
      if (!more.has(i)) more.set(i, []);
      more.get(i).push(e);
    }
  }
  const entries = headingsOf(regions);
  const tocAt = regions.findIndex((r) => (r.tags || []).includes(TOC_TAG));
  const toc = tocAt >= 0 ? drawToc(document, entries) : null;
  if (toc) {
    rows[tocAt].textContent = "";
    rows[tocAt].append(toc.box);
  }
  const fill = (pageOf) => toc && entries.forEach((h, i) => (toc.nums[i].textContent = pageOf ? String(pageOf(h.regionId)) : ""));
  // 자유 배치 구역의 영역은 구역마다 한 덩이로 묶어 화면 자리(구역 안 mm) 그대로 놓는다(덩이는 구역의 첫 영역 자리). 자리 없는 영역은 화면과 같은 순수 함수(toc.js stackFree)로 맨 아래 빈 자리에 쌓는다.
  // 쪽보다 큰 영역은 절대 위치로는 쪽을 넘겨 이어 찍을 수 없어(머리·바닥글을 덮는다) 덩이에서 빼 구역 바로 뒤에 흐름 영역으로 찍는다(세로 자리는 잃고 x·w 만 남는다). 연속 보기는 쪽이 없어 그대로 둔다.
  const kinds = new Map((summary.sections || []).map((s) => [s.id, s.kind]));
  const hasCanvas = (c) => !!c && [c.x, c.y, c.w, c.h].every(Number.isFinite) && c.w >= 0 && c.h >= 0;
  const units = [];
  const boxes = new Map();
  regions.forEach((r, i) => {
    if (kinds.get(r.section) !== "canvas") {
      // 흐름 구역 영역이 정한 크기(canvas 의 w·h): 폭은 쪽 폭을 넘지 않게(max-width 100%)·최소 높이로만, 위치는 흐름 그대로(겹치지 않는다).
      if (hasCanvas(r.canvas) && r.canvas.w > 0) Object.assign(rows[i].style, { boxSizing: "border-box", width: `${r.canvas.w}mm`, maxWidth: "100%", minHeight: `${r.canvas.h}mm` });
      units.push({ rows: [i] });
      for (const part of more.get(i) ?? []) units.push({ rows: [], part, of: i });
      return;
    }
    if (!boxes.has(r.section)) { boxes.set(r.section, { rows: [], canvas: true, after: [] }); units.push(boxes.get(r.section)); }
    // 덩어리 여럿(LM 계산서)은 자리에 놓으면 쪽을 넘겨 빈 쪽이 생긴다 — 구역 바로 뒤에 흐름 영역으로, 쪽 폭 그대로 찍는다
    if (more.has(i)) boxes.get(r.section).after.push({ rows: [i] }, ...more.get(i).map((part) => ({ rows: [], part, of: i })));
    else boxes.get(r.section).rows.push(i);
  });
  const pxMm = mmToPx(1);
  const avail = bodyHeightPx(summary.page?.height_mm || 297);
  const tops = new Map(); // 덩이 안 영역 → 놓을 top(mm)
  for (const u of boxes.values()) {
    for (const i of u.rows) { // 폭·최소 높이를 먼저 줘야 쪽 폭에서 잰 높이가 된다(자리 없는 영역은 기본 폭·높이 0 으로 먼저 잰다)
      const c = hasCanvas(regions[i].canvas) ? regions[i].canvas : { x: 0, w: FREE_W_MM, h: 0 };
      Object.assign(rows[i].style, { position: "absolute", boxSizing: "border-box", left: `${c.x}mm`, width: `${c.w}mm`, minHeight: `${c.h}mm` });
    }
    const hs = u.rows.map((i) => measure(rows[i]) / pxMm);
    const free = stackFree(u.rows.map((i, k) => ({ id: i, canvas: regions[i].canvas, h: hs[k] })));
    u.cs = u.rows.map((i) => free.get(i) ?? regions[i].canvas);
    u.rows.forEach((i, k) => { if (free.has(i)) rows[i].style.minHeight = `${u.cs[k].h}mm`; });
    u.items = u.rows.map((_, k) => ({ y: u.cs[k].y, h: Math.max(u.cs[k].h, hs[k]) }));
    u.big = [];
    if (!cfg.continuous) {
      const big = u.rows.filter((_, k) => u.items[k].h > avail / pxMm);
      for (const i of big) {
        const k = u.rows.indexOf(i);
        Object.assign(rows[i].style, { position: "", left: "", top: "", marginLeft: `${u.cs[k].x}mm`, width: `${u.cs[k].w}mm` });
        u.big.push({ rows: [i] });
        for (const key of ["rows", "cs", "items"]) u[key].splice(k, 1);
      }
    }
    for (const i of u.rows) rows[i].className += " pcanvas-item";
  }
  units.splice(0, units.length, ...units.flatMap((u) => (u.canvas ? [...(u.rows.length ? [u] : []), ...u.big, ...u.after] : [u])));
  if (cfg.continuous) {
    root.className = "continuous";
    fill(null);
    if (boxes.size) {
      const frag = document.createDocumentFragment();
      for (const u of units) {
        if (!u.canvas) { frag.append(u.part ?? rows[u.rows[0]]); continue; }
        const box = el(document, "div", "pcanvas");
        box.style.minHeight = `${Math.max(0, ...u.items.map((it) => it.y + it.h))}mm`;
        for (const [k, i] of u.rows.entries()) { rows[i].style.top = `${u.items[k].y}mm`; box.append(rows[i]); }
        frag.append(box);
      }
      root.textContent = "";
      root.append(frag);
    }
    return { pages: 0, start: [] };
  }
  for (const u of boxes.values()) {
    u.lay = layoutCanvas(u.items, avail / pxMm);
    u.rows.forEach((i, k) => tops.set(i, u.lay.at[k].top));
  }
  // 덩이는 쪽 수를 정수로 넘긴다(h 를 px 로 곱했다 다시 나누면 부동소수 오차로 빈 쪽이 붙는다)
  const flow = units.map((u) => {
    if (u.canvas) return { h: u.lay.pages * avail, pages: u.lay.pages, brk: true };
    if (u.part) return { h: measure(u.part), brk: !!u.part.printBreak };
    const i = u.rows[0];
    return { h: measure(rows[i]), brk: !!rows[i].printBreak || (i > 0 && (regions[i].tags || []).includes(BREAK_TAG)) };
  });
  const { start: unitStart, pages } = paginate(flow, avail);
  const start = [];
  const below = []; // 자유 배치 영역이 구역 시작 쪽에서 몇 쪽 아래인지
  const partPage = new Map();
  units.forEach((u, k) => {
    if (u.part) partPage.set(u.part, unitStart[k]);
    u.rows.forEach((i, j) => { start[i] = unitStart[k]; below[i] = u.canvas ? u.lay.at[j].page : 0; });
  });
  const vars = { title: summary.title || "", pages, saved: savedDate(summary.saved_ms ?? now()) };
  const bodies = [];
  const frag = document.createDocumentFragment();
  for (let p = 1; p <= pages; p++) {
    const hf = hfFor(cfg, p);
    const pv = { ...vars, page: p };
    const pg = el(document, "div", "ppage");
    const body = el(document, "div", "pbody");
    bodies.push(body);
    pg.append(hfBand(document, "phf-head", hf.header, pv), body, hfBand(document, "phf-foot", hf.footer, pv));
    frag.append(pg);
  }
  rows.forEach((row, i) => {
    if (tops.has(i)) row.style.top = `${tops.get(i)}mm`;
    bodies[start[i] - 1 + below[i]].append(row);
    for (const part of more.get(i) ?? []) bodies[partPage.get(part) - 1].append(part);
  });
  root.textContent = "";
  root.append(frag);
  const pageOf = new Map(regions.map((r, i) => [r.id, start[i] + below[i]]));
  fill((id) => pageOf.get(id));
  return { pages, start };
}

// 글꼴 내려받기가 끝나길 기다린다: 레이아웃을 한 번 강제해 쓰는 글꼴의 내려받기를 시작시킨 뒤, 진행 중인 것이 없을 때까지.
async function fontsSettled(document) {
  void document.body.offsetHeight;
  await document.fonts.ready;
  const loading = [...document.fonts].filter((f) => f.status === "loading");
  await Promise.all(loading.map((f) => f.loaded.catch(() => {})));
}

// 도식 그림을 기다리는 상한(ms) `[AI 제안]` — data URL 이라 보통 곧 풀린다. Rust 의 인쇄 준비 상한(print.rs READY_TIMEOUT 60 s)보다 짧게.
const IMAGE_WAIT_MS = 10000;

// 도식 그림(<img>)이 풀릴 때까지 — 높이가 정해져야 쪽을 나눈다. 못 읽었거나 상한까지 안 풀린 그림은 빼고 인쇄한다(인쇄가 멈추지 않게).
async function imagesSettled(root, ms) {
  const imgs = [...root.getElementsByTagName("img")];
  if (!imgs.length) return;
  let timer;
  await Promise.race([Promise.all(imgs.map((img) => img.decode().catch(() => {}))), new Promise((ok) => (timer = setTimeout(ok, ms)))]);
  clearTimeout(timer);
  for (const img of imgs) if (!img.complete || !img.naturalWidth) img.remove();
}

// 문서 스타일 규칙([data-pst]·.pad-label-*)을 인쇄 문서에 낸다. 스타일이 없으면 아무것도 하지 않는다.
export function applyPrintStyles(summary, document) {
  if (summary.meta_styles) applyStyles(document, parseStyles(summary.meta_styles));
}

// 그리기 → 그림 → 글꼴 → 쪽 폭 맞추기 → 쪽 나누기 → 글꼴. boot 와 시험이 같이 쓴다(measure 는 줄 높이 px).
export async function layout(summary, doc, { document, markup, selView, wb = null, measure, imageWaitMs = IMAGE_WAIT_MS }) {
  applyPrintStyles(summary, document);
  if (summary.title) document.title = summary.title; // PDF 문서 정보의 제목(없으면 print.html 의 <title>)
  if (selView && selView.setExplain) selView.setExplain(summary.explain !== false); // 팩 결과 설명 숨김(R0749): Rust 가 숨김일 때만 `explain:false` 를 싣는다 — 없으면 보임(예전과 같다)
  render(summary, doc, { document, markup, selView, wb });
  await imagesSettled(doc, imageWaitMs);
  await fontsSettled(document);
  // 높이는 인쇄 쪽 폭에서 재야 한다: 숨은 창 폭이 아니라 쪽 안쪽 폭(쪽 폭 - 좌우 여백)으로 맞춘다.
  const { width_mm: w, height_mm: h } = summary.page || {};
  if (w && h) {
    doc.setAttribute("style", `width:${w - 2 * MARGIN_MM}mm`);
    document.documentElement.style.setProperty("--page-body-h", `${h - 2 * MARGIN_MM - 1}mm`); // toc.js SLACK_MM 과 같은 1 mm
  }
  paginateDoc(summary, doc, { document, measure });
  await fontsSettled(document);
}

// 미리 보기(창이 쪽보다 좁을 때)만: 다 그린 뒤 쪽을 창 폭에 맞춰 줄여 보인다. 쪽 나누기는 이미 끝났고, 인쇄(@media print)는 print.css 가 zoom 을 1 로 되돌려 출력 크기는 그대로다.
export function fitPreview(document) {
  const wide = document.documentElement.scrollWidth, view = document.documentElement.clientWidth;
  if (view > 0 && wide > view) document.body.style.zoom = String(view / wide);
}

async function boot() {
  const invoke = window.__TAURI__?.core?.invoke;
  let told = false;
  const tell = (error) => {
    if (told) return;
    told = true;
    document.documentElement.dataset.ready = error ? "error" : "ready";
    document.documentElement.dataset.count = String(document.querySelectorAll(".pregion").length);
    if (invoke) invoke("doc_print_ready", error ? { error } : {}).catch(() => {});
  };
  window.addEventListener("error", (e) => tell(`인쇄 화면 오류: ${e.message}`));
  window.addEventListener("unhandledrejection", (e) => tell(`인쇄 화면 오류: ${e.reason}`));
  try {
    if (!window.__PAD_PRINT__) throw new Error("문서 요약이 없습니다");
    await layout(window.__PAD_PRINT__, document.getElementById("doc"), { document, markup: window.padMath?.markup, selView: window.padSelView, wb: window.padWbState && window.padWbEvidence ? { state: window.padWbState, evidence: window.padWbEvidence } : null, measure: (row) => row.getBoundingClientRect().height });
    tell(null);
    fitPreview(document);
  } catch (e) {
    tell(String(e?.message ?? e));
  }
}

if (typeof window !== "undefined" && typeof document !== "undefined") boot();
