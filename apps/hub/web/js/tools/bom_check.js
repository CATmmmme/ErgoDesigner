// BOM 검사 — 화면 본체. 원본 `ui/tabs/bom_check.py`(BomCheckTab)의 화면 동작을 옮겼다.
// 규칙(도면 글자 읽기·지시선 해석·판정표·ERP 읽기·규칙 파일·엑셀)은 모두 Rust(`drawbom-core` tools/bom_check, 명령 `bom_check_*`)이고 여기는 받은 모양을 그리기만 한다.
// 이 도구는 상태가 없다 — 화면이 입력(도면 경로·ERP 줄·머리정보)과 검사 결과를 들고 있다가 명령에 넘긴다(되돌리기·다시 그리기).
// 이 파일과 `css/tools/bom_check.css`·`js/tools/bom_kit/`·`crates/hub-plugin/src/tools/bom_check.rs`·`crates/core/src/tools/bom_check/` 만 고친다.
import { h } from "../dom.js";
import { invoke, pickFile, saveFile, shellOpen } from "../api.js";
import { info } from "../dialog.js";
import { toolRoot, dirname, btn, helpButton, combo, makePulse, makeTable, History, bindUndo, dropZones } from "./bom_kit/kit.js";
import { makePop } from "../pop_menu.js";
import { oneLine } from "../one_line.js";

const TITLE = "BOM 검사";
// 표 열(원본 TABLE_COLS) — 폭이 없으면 늘어나는 열
const COLS = [["판정", 120], ["품번", null], ["품명", null], ["규격", null], ["ERP 수량", 80], ["도면 수량", 80], ["비고", null]].map(([label, w]) => ({ label, w }));
const XLSX_FILTERS = [["엑셀 (*.xlsx)", "*.xlsx"]];
const DISCARDED = "입력이 바뀌어 이전 검사 결과를 버렸습니다";

export async function build(parent, ctx) {
  const meta = await invoke("bom_check_meta");
  const sec = await ctx.section();
  let exportDir = String(sec.last_export_dir || "");
  let lastDrawing = String(sec.last_drawing || ""), lastExcel = String(sec.last_excel || ""); // 지난번 고른 도면·엑셀 — 고르기 창이 그 자리에서 열린다(R0714 상태 기억)
  // 입력·결과 — 통째로 갈아 끼운다(되돌리기가 참조로 견줌)
  let st = { drawing: "", source: "", erp: [], info: {}, result: null, filter: meta.filters.includes(sec.status_filter) ? sec.status_filter : "전체" };
  let generation = 0;   // 입력이 바뀔 때마다 올린다 — 검사가 도는 사이 입력이 바뀌면 늦게 온 결과를 버린다
  let checking = false;
  let closed = false;
  let seq = 0;

  const root = toolRoot(parent, "t-bom-check");

  // ---- 화면 만들기
  const pulse = makePulse();
  const inputEl = h("div", { class: "bk-sum bch-input", "aria-label": "입력" });
  // 도면·BOM 은 늘 빈 채로 시작하므로 처음부터 띄운다
  const pop = makePop(ctx, { root, title: "검사할 파일", text: "파일", tip: "도면·BOM 고르기·규칙 폴더", pinned: !!sec.menu_pinned, open: true, cls: "bk-pop", head: [helpButton(meta.help_title, meta.help)],
    body: [h("div", { class: "bk-menu" }, h("div", { class: "bk-bar" },
      btn("DWG 고르기", () => chooseDrawing()), btn("BOM 붙여넣기", () => paste()), btn("엑셀 고르기", () => chooseExcel()), btn("규칙 폴더 열기", () => openRules())))] });

  const filterBox = combo(meta.filters, st.filter, (v) => setFilter(v), "거르기");
  const exportBtn = btn("엑셀 내보내기", () => doExport());
  const bar = h("div", { class: "bk-top" }, inputEl, btn("검사", () => check(), "pri"), exportBtn, pulse.el, filterBox.el, h("span", { class: "grow" }), pop.btn);
  const sumEl = h("div", { class: "bk-sum" });
  const table = makeTable(ctx, { name: "result", columns: COLS, label: "검사 결과" });
  root.prepend(bar, sumEl, table.el);
  oneLine(ctx, bar, { fold: [exportBtn, filterBox.el], pop });
  dropZones(ctx, root, () => [], (paths) => onDrop(paths));

  // ---- 설정(내보내기 폴더·거르기)
  async function saveSettings() { await ctx.save({ last_export_dir: exportDir, status_filter: filterBox.value, last_drawing: lastDrawing, last_excel: lastExcel }); }
  const saveQuiet = () => saveSettings().catch((e) => ctx.say(`설정을 저장하지 못했습니다 — ${e}`, "error"));
  ctx.addExit("설정", saveSettings, { auto: true });

  // ---- 되돌리기(입력·결과·거르기)
  const hist = new History(() => ({ ...st }), restore);
  bindUndo(ctx, hist, "엑셀로 내보낸 파일은 되돌리지 않습니다");
  async function restore(prev) {
    if (["drawing", "source", "erp", "info"].some((k) => st[k] !== prev[k])) {
      generation += 1;
      if (checking) ctx.say(DISCARDED, "warn");
    }
    st = { ...prev };
    filterBox.set(st.filter);
    await refresh();
    saveQuiet();
  }

  // ---- 표·요약
  async function refresh() {
    const mine = ++seq;
    const v = await invoke("bom_check_view", { drawing: st.drawing, source: st.source, erpCount: st.erp.length, result: st.result, filter: filterBox.value });
    if (mine !== seq) return;
    inputEl.textContent = v.input; inputEl.title = v.input;
    sumEl.textContent = v.summary; sumEl.hidden = !v.summary;
    table.setRows(v.rows.map((r) => ({ cells: r.values, tone: r.bad ? "bad" : "dim" })));   // [사용자 2026-11-12] 걸린 줄은 공용 경고색, 그 밖은 흐린색
  }

  async function setFilter(v) {
    st = { ...st, filter: v };
    filterBox.set(v);
    await refresh();
    saveQuiet();
    hist.poll();
  }

  /** 입력이 바뀜 — 이전 결과는 버린다 */
  async function input(values) {
    generation += 1;
    if (checking) ctx.say(DISCARDED, "warn");
    st = { ...st, ...values, result: null };
    await refresh();
    hist.poll();
    const w = values.info?.경고;
    if (w && w.length) ctx.say(w[0], "warn");   // 모르는 열·머리글보다 칸이 많은 줄 — 읽되 알림(검사 결과 경고 줄에도 나옴)
  }

  async function failed(e) {
    pulse.stop("");
    ctx.say(String(e), "error");
    await info(TITLE, String(e), "error");
  }

  // ---- 입력
  async function paste() {
    let r;
    try { r = await invoke("bom_check_paste"); } catch (e) { await failed(e); return false; }
    if (!r) { ctx.say("클립보드에 글이 없습니다", "warn"); return false; }
    await input({ erp: r.erp, info: r.info, source: r.source });
    return true;
  }
  async function loadDrawing(path) { if (!path) return false; await input({ drawing: String(path) }); lastDrawing = String(path); saveQuiet(); return true; }
  async function chooseDrawing() { return loadDrawing(await pickFile({ title: "DWG 고르기", filters: [["도면 (*.dwg;*.dxf)", "*.dwg;*.dxf"]], initial: lastDrawing || undefined })); }
  async function loadExcel(path) {
    if (!path) return false;
    let r;
    try { r = await invoke("bom_check_read_excel", { path }); } catch (e) { await failed(e); return false; }
    await input({ erp: r.erp, info: r.info, source: r.source });
    lastExcel = String(path); saveQuiet();
    return true;
  }
  async function chooseExcel() { return loadExcel(await pickFile({ title: "BOM 엑셀 고르기", filters: [["엑셀 (*.xls;*.xlsx)", "*.xls;*.xlsx"]], initial: lastExcel || undefined })); }
  /** 끌어놓기 — DWG·DXF 는 도면으로, xls·xlsx 는 ERP 로(원본 on_drop) */
  async function onDrop(paths) {
    const kinds = await invoke("bom_check_drop_kinds", { paths });
    let accepted = false;
    for (let i = 0; i < paths.length; i++) {
      if (kinds[i] === "drawing") accepted = (await loadDrawing(paths[i])) || accepted;
      else if (kinds[i] === "erp") accepted = (await loadExcel(paths[i])) || accepted;
    }
    return accepted;
  }
  async function openRules() {
    try { return await shellOpen(await invoke("bom_check_rules_folder")); } catch (e) { await failed(e); return false; }
  }

  // ---- 검사
  async function check() {
    if (checking) { ctx.say("검사 중입니다"); return null; }
    if (!st.drawing || !st.erp.length) { ctx.say("DWG와 BOM을 넣은 뒤 검사하세요.", "warn"); return null; }
    const mine = generation;
    checking = true;
    pulse.pulse("검사 중…");
    try {
      const r = await invoke("bom_check_run", { drawing: st.drawing, erp: st.erp, info: st.info });
      if (closed) return null;
      pulse.stop("");
      if (mine !== generation) { ctx.say(DISCARDED, "warn"); return null; }
      st = { ...st, result: r.result };
      await refresh();
      hist.poll();
      ctx.say(r.status, r.warning ? "warn" : "ok");   // 규칙 파일을 못 읽어 기본 규칙을 썼으면 그 글이 우선
      return r;
    } catch (e) {
      if (closed) return null;
      if (mine === generation) await failed(e); else { pulse.stop(""); ctx.say(DISCARDED, "warn"); }
      return null;
    } finally { checking = false; }
  }

  // ---- 내보내기(자동 저장 없음)
  async function doExport() {
    if (!st.result) { ctx.say("먼저 검사하세요.", "warn"); return false; }
    const path = await saveFile({ title: "BOM 검사 결과 저장", filters: XLSX_FILTERS, initial: exportDir || null, default_name: await invoke("bom_check_default_name", { drawing: st.drawing }), default_ext: "xlsx" });
    if (!path) return false;
    exportDir = dirname(path);
    saveQuiet();
    try {
      const out = await invoke("bom_check_export", { result: st.result, path, source: st.source });
      if (!closed) ctx.say(`저장했습니다: ${out}`, "ok");
      return true;
    } catch (e) { if (!closed) await failed(e); return false; }
  }

  ctx.onDispose(() => { closed = true; generation += 1; });
  await refresh();
  return {};
}
