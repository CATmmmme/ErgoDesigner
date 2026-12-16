// 로컬 PDF.js 로 현재 쪽만 그린다. 원본 저장·PDF 링크 실행은 하지 않는다.
import { h } from "./ui.js";
import { HIGHLIGHT_COLORS, validHighlight } from "./pdfhighlights.js";
import { pdfRangeTransport } from "./pdfrange.js";

const vendor = new URL("../vendor/pdfjs-6.5.438/", import.meta.url);
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
/** 쪽 번호: 소수는 버리고 1..max 로 자른다(`| 0` 은 2³² 이상을 작은 쪽으로 감아서 쓰지 않음), 숫자 아님은 1쪽 */
export const pageNumber = (n, max = Number.MAX_SAFE_INTEGER) => clamp(Math.trunc(Number(n)) || 1, 1, max);

/** env: bytes 또는 {size, readRange}, marks(), change(value|null,key), openMemo(), pageChanged(n,count) */
export function pdfRenderer(env) {
  let dead = false, doc, task, renderTask, textTask, currentPage, textLayer, markLayer, pageBox;
  let page = env.page || 1, zoom = 1, serial = 0, selected = null, selectedKey = null;
  let chain = Promise.resolve();
  const status = h("p", { class: "muted small fv-pdf-status", role: "status", text: "PDF를 여는 중이에요…" });
  const stage = h("div", { class: "fv-pdf-stage", tabindex: "0", "aria-label": "PDF 쪽 — 글자를 골라 강조" }, status);
  const popup = h("div", { class: "fv-highlight-tools", role: "toolbar", "aria-label": "PDF 강조", hidden: true });
  const el = h("div", { class: "fv-pdf-reader" }, stage, popup);
  const hide = () => { popup.hidden = true; selected = null; selectedKey = null; };
  const fail = (error) => {
    if (dead) return;
    hide();
    status.textContent = error?.name === "PasswordException" ? "암호가 있는 PDF예요. 원본을 다른 PDF 앱으로 열어 주세요." :
      error?.name === "UnsupportedPDFEnvironment" ? "이 기기의 PDF 강조 보기를 지원하지 않아요. 브라우저·WebView2를 업데이트하거나 원본을 다른 PDF 앱으로 열어 주세요." : "PDF를 읽지 못했어요. 원본을 다른 PDF 앱으로 열거나 다시 열어 주세요.";
    stage.replaceChildren(status);
  };
  const action = (label, fn, attrs = {}) => h("button", { type: "button", class: "btn small", text: label, ...attrs,
    on: { pointerdown: (e) => e.preventDefault(), click: fn } });
  const save = async (color) => {
    if (!selected || popup.dataset.busy === "true") return;
    popup.dataset.busy = "true";
    try { if (await env.change(color ? { ...selected, color } : null, selectedKey) !== false) { hide(); window.getSelection()?.removeAllRanges(); } }
    finally { popup.dataset.busy = "false"; }
  };
  const erase = action("지우기", () => save(null), { "aria-label": "강조 지우기" });
  const memo = action("메모로 이동", () => env.openMemo(selected?.line));
  popup.append(...Object.entries(HIGHLIGHT_COLORS).map(([color, label]) => action(label, () => save(color), { "data-color": color, "aria-label": label + " 강조" })), erase, memo,
    action("닫기", () => { hide(); window.getSelection()?.removeAllRanges(); stage.focus(); }, { "aria-label": "강조 도구 닫기" }));
  const reveal = (item, key = null) => { selected = item; selectedKey = key; erase.disabled = !key; memo.hidden = !key; popup.hidden = false; };
  const selectText = () => {
    if (dead || !textLayer || popup.contains(document.activeElement)) return;
    const s = window.getSelection();
    if (!s || s.isCollapsed || !s.rangeCount || !textLayer.contains(s.anchorNode) || !textLayer.contains(s.focusNode)) {
      if (!selectedKey) hide();
      return;
    }
    const box = pageBox.getBoundingClientRect();
    if (!box.width || !box.height) return;
    const rects = [...s.getRangeAt(0).getClientRects()].filter((r) => r.width > 0.5 && r.height > 0.5).map((r) => {
      const x = clamp((r.left - box.left) / box.width, 0, 1), y = clamp((r.top - box.top) / box.height, 0, 1);
      return [x, y, Math.min(r.width / box.width, 1 - x), Math.min(r.height / box.height, 1 - y)];
    });
    const item = validHighlight({ page, color: "yellow", text: s.toString(), rects }, doc.numPages);
    if (item) reveal(item);
  };
  document.addEventListener("selectionchange", selectText);
  stage.addEventListener("pointerup", selectText);
  stage.addEventListener("keyup", selectText);
  const escape = (e) => { if (e.key === "Escape" && !popup.hidden) { e.stopPropagation(); hide(); window.getSelection()?.removeAllRanges(); stage.focus(); } };
  el.addEventListener("keydown", escape);
  const activate = (item) => { window.getSelection()?.removeAllRanges(); reveal(item, item.key); };
  // 글자층이 강조 위에 있으므로 마우스·손가락은 쪽 좌표로 찾고, Tab·Enter 는 강조 단추로 접근한다.
  stage.addEventListener("click", (e) => {
    if (!pageBox || !window.getSelection()?.isCollapsed) return;
    const b = pageBox.getBoundingClientRect(), x = (e.clientX - b.left) / b.width, y = (e.clientY - b.top) / b.height;
    const item = env.marks().find((m) => m.page === page && m.rects.some(([a, c, w, t]) => x >= a && x <= a + w && y >= c && y <= c + t));
    if (item) activate(item); else hide();
  });
  function redraw() {
    if (!markLayer || dead) return;
    markLayer.replaceChildren(...env.marks().filter((m) => m.page === page).flatMap((m) => m.rects.map(([x, y, w, ht], i) => {
      const b = h("button", { type: "button", class: "fv-highlight", "data-color": m.color, "aria-label": HIGHLIGHT_COLORS[m.color] + " 강조: " + m.text,
        tabindex: i ? "-1" : "0", on: { click: (e) => { e.stopPropagation(); activate(m); } } });
      Object.assign(b.style, { left: x * 100 + "%", top: y * 100 + "%", width: w * 100 + "%", height: ht * 100 + "%" });
      return b;
    })));
  }
  async function draw(id) {
    if (dead || id !== serial || !doc) return;
    currentPage?.cleanup(); currentPage = null;
    const p = await doc.getPage(page);
    if (dead || id !== serial) { p.cleanup(); return; }
    currentPage = p;
    const base = p.getViewport({ scale: 1 });
    // 과도하게 큰 쪽도 canvas 1,600만 픽셀 안에서만 만든다.
    const scale = Math.min(zoom * Math.min(1.5, Math.max(0.2, (stage.clientWidth - 32) / base.width)), Math.sqrt(16000000 / (base.width * base.height)));
    const viewport = p.getViewport({ scale });
    const canvas = h("canvas", { "aria-label": page + "쪽" });
    canvas.width = Math.ceil(viewport.width); canvas.height = Math.ceil(viewport.height);
    pageBox = h("div", { class: "fv-pdf-page", "data-page": page });
    Object.assign(pageBox.style, { width: viewport.width + "px", height: viewport.height + "px" });
    pageBox.style.setProperty("--total-scale-factor", String(scale));
    pageBox.style.setProperty("--scale-round-x", "1px"); pageBox.style.setProperty("--scale-round-y", "1px");
    textLayer = h("div", { class: "textLayer", tabindex: "0", "aria-label": page + "쪽 글자" });
    markLayer = h("div", { class: "fv-highlight-layer" });
    pageBox.append(canvas, markLayer, textLayer); stage.replaceChildren(pageBox); stage.scrollTop = 0;
    renderTask = p.render({ canvasContext: canvas.getContext("2d"), viewport });
    await renderTask.promise;
    if (dead || id !== serial) return;
    textTask = new env.pdfjs.TextLayer({ textContentSource: p.streamTextContent(), container: textLayer, viewport });
    await textTask.render();
    if (dead || id !== serial) return;
    stage.dataset.ready = "true"; redraw();
  }
  function go(n = page) {
    if (dead) return;
    page = pageNumber(n, doc?.numPages || Number.MAX_SAFE_INTEGER);
    hide(); renderTask?.cancel(); textTask?.cancel();
    const id = ++serial; stage.dataset.ready = "false";
    if (doc) env.pageChanged(page, doc.numPages);
    chain = chain.catch(() => {}).then(() => draw(id)).catch((e) => { if (!dead && id === serial && e?.name !== "RenderingCancelledException" && e?.name !== "AbortException") fail(e); });
  }
  (async () => {
    // 일반 배포본이 쓰는 최신 표준 내장이 없는 WebView 는 기본 보기로 안내한다.
    if (!Uint8Array.prototype.toHex || !Map.prototype.getOrInsertComputed || !WeakMap.prototype.getOrInsertComputed || !Math.sumPrecise) {
      const error = new Error("PDF.js 에 필요한 브라우저 표준 내장이 없어요."); error.name = "UnsupportedPDFEnvironment"; throw error;
    }
    const lib = await import(new URL("pdf.min.mjs", vendor));
    if (dead) return;
    env.pdfjs = lib;
    lib.GlobalWorkerOptions.workerSrc = new URL("pdf.worker.min.mjs", vendor).href;
    // 자동 미리 받기 중단에는 스트림 중단도 필요하다. 조각 크기는 64KB로 고정한다.
    // https://mozilla.github.io/pdf.js/api/draft/module-pdfjsLib.html
    const options = { isEvalSupported: false, useWasm: false, rangeChunkSize: 65536, cMapUrl: new URL("cmaps/", vendor).href, cMapPacked: true,
      standardFontDataUrl: new URL("standard_fonts/", vendor).href, disableAutoFetch: true, disableStream: true };
    if (env.readRange) options.range = pdfRangeTransport(lib.PDFDataRangeTransport, env.size, env.readRange, (e) => { fail(e); task?.destroy().catch(() => {}); });
    else options.data = env.bytes.slice(); // worker 가 버퍼를 가져가도 내장 보기용 원본은 보존
    task = lib.getDocument(options);
    doc = await task.promise;
    if (dead) return;
    await env.loaded(doc.numPages);
    if (!dead) go(page);
  })().catch(fail);
  return { el, go, redraw, zoom(factor) { zoom = clamp(zoom * factor, 0.3, 4); go(); },
    destroy() { dead = true; ++serial; renderTask?.cancel(); textTask?.cancel(); document.removeEventListener("selectionchange", selectText); task?.destroy().catch(() => {}); } };
}
