// BOM 비교 — 화면 본체. 원본 `ui/tabs/bom_check` 가 아니라 `ui/tabs/bom_compare.py`(BomCompareTab)의 화면 동작을 옮겼다.
// 규칙(머리글 찾기·읽기·짝짓기·표 줄 글·요약·엑셀)은 모두 Rust(`drawbom-core` tools/bom_compare, 명령 `bom_compare_*`)이고 여기는 받은 모양을 그리기만 한다.
// 이 도구는 상태가 없다 — 화면이 A·B 를 읽은 결과(parsed)를 들고 있다가 명령에 넘긴다(되돌리기·다시 그리기).
// 이 파일과 `css/tools/bom_compare.css`·`js/tools/bom_kit/`·`crates/hub-plugin/src/tools/bom_compare.rs`·`crates/core/src/tools/bom_compare/` 만 고친다.
import { h } from "../dom.js";
import { invoke, saveFile } from "../api.js";
import { info } from "../dialog.js";
import { toolRoot, dirname, btn, helpButton, combo, makePulse, makeTable, History, bindUndo, makeFold, unfoldButton, foldButton, makeSplit } from "./bom_kit/kit.js";

const TITLE = "BOM 비교";
const INFO_EMPTY = "BOM 표를 복사한 뒤 붙여넣으세요";
const SUMMARY_EMPTY = "아직 비교하지 않았습니다.";
const DETAIL_EMPTY = "왼쪽 표에서 행을 선택하면 상세 비교가 여기 표시됩니다.";
const DETAIL_EMPTY_STACKED = "위 표에서 행을 선택하면 상세 비교가 여기 표시됩니다.";   // 위아래로 쌓였을 때
const XLSX_FILTERS = [["엑셀 파일 (*.xlsx)", "*.xlsx"]];
const HELP_TITLE = "BOM 비교 사용법";
const HELP = "1. 비교할 BOM 표를 머리글 줄까지 복사하고 [A 붙여넣기]를 누릅니다.\n"
  + "2. 다른 BOM 표를 복사하고 [B 붙여넣기]를 누릅니다. 둘 다 들어가면 바로 비교합니다(다시 하려면 [비교]).\n"
  + "3. 품목은 리비전을 뗀 P/N 으로 짝짓습니다. 상태: 추가 = B에만, 삭제 = A에만, 변경 = 값이 다름, 동일. '상태 필터'로 거릅니다.\n"
  + "4. 자세히 보기: 표에서 줄을 누르면 옆(좁으면 아래) 칸에 항목별 A·B 값이 나오고, 바뀐 값은 굵게 표시됩니다. "
  + "[머리·비고 보기]는 문서의 품번·품명·규격과 꼬리 비고를 A·B로 보여 줍니다.\n"
  + "5. 읽기 경고가 있으면 붙여넣기 줄의 [자세히]로 봅니다. [A ↔ B 바꾸기]로 두 쪽을 맞바꾸고, [엑셀로 내보내기]로 결과를 저장합니다.\n"
  + "6. 비교가 끝나면 위쪽 메뉴가 접힙니다. [≡ 메뉴]를 누르면 다시 펼칩니다.";
// 표 열 폭(원본 TABLE_COLS) — 이름은 Rust `TABLE_HEAD`(meta.columns, 규격 포함)가 정하고, 여기 없는 열은 늘어나는 열
const COL_W = { 상태: 56, A순서: 54, B순서: 54, Rev: 90, 소요량: 70 };
// 규격 칸(1.46.0)이 생기기 전 판은 8열 폭을 기억했다 — 규격 자리(Part Name 바로 뒤)만 처음 폭(늘어남)으로 끼워 넣고 나머지는 살린다
const migrateWidths = (saved) => (saved.length === 8 ? [...saved.slice(0, 6), null, ...saved.slice(6)] : null);
// 표 행 색(원본 ROW_STATUS → 화면 톤) — Rust 가 '추가·삭제·변경·흐림' 으로 준다
const TONE = { 추가: "add", 삭제: "del", 변경: "chg", 흐림: "dim" };
const clean = (v) => (v == null ? "" : String(v).trim());   // 원본 `_clean`

export async function build(parent, ctx) {
  const meta = await invoke("bom_compare_meta");
  const sec = await ctx.section();
  let exportDir = String(sec.last_export_dir || "");
  let filterValue = meta.filters.includes(sec.status_filter) ? sec.status_filter : "전체";
  // 붙여넣은 쪽 — { parsed(명령이 읽은 결과), info(한 줄 안내), error(읽기 경고, 줄바꿈으로 이음) } | null. 통째로 갈아 끼운다(되돌리기가 참조로 견줌)
  let slot = { a: null, b: null };
  let result = null;                    // 비교 결과(명령이 준 result)
  let detailMode = "empty";             // empty · row · doc
  let seq = 0;                          // 표 그리기 순서표(늦게 온 답이 새 것을 덮지 않게)
  let stacked = false;

  const root = toolRoot(parent, "t-bom-compare");

  // ---- 화면 만들기
  const pasteBtn = {}, infoBtn = {}, infoEl = {}, nameEl = {};
  const fileRow = (w) => {
    pasteBtn[w] = btn(`${w.toUpperCase()} 붙여넣기`, () => paste(w));
    infoBtn[w] = btn("자세히", () => showFileDetail(w), "sm");
    infoBtn[w].hidden = true;
    infoEl[w] = h("span", { class: "bc-info", text: INFO_EMPTY });
    return h("div", { class: "bc-file" }, pasteBtn[w], infoBtn[w], infoEl[w]);
  };
  const pulse = makePulse();
  const swapBtn = btn("A ↔ B 바꾸기", () => swap());
  const compareBtn = btn("비교", () => compare(), "pri");
  const exportBtn = btn("엑셀로 내보내기", () => doExport());
  let fold;
  const foldRef = { set: (v) => fold.set(v) };
  const bar = h("div", { class: "bk-bar" }, swapBtn, compareBtn, exportBtn, pulse.el, h("span", { class: "grow" }), foldButton(foldRef), helpButton(HELP_TITLE, HELP));
  const menu = h("div", { class: "bk-menu" }, fileRow("a"), fileRow("b"), bar);
  nameEl.a = h("span", { class: "muted", text: "A: 0품목" });
  nameEl.b = h("span", { class: "muted", text: "B: 0품목" });
  const foldBar = h("div", { class: "bk-fold", hidden: true }, unfoldButton(foldRef), helpButton(HELP_TITLE, HELP), nameEl.a, nameEl.b);
  fold = makeFold(ctx, { parts: [menu], bar: foldBar, initial: !!sec.menu_hidden });

  const filterBox = combo(meta.filters, filterValue, (v) => setFilter(v), "상태 필터");
  const docBtn = btn("머리·비고 보기", () => showDocInfo());
  const sumEl = h("span", { class: "bk-sum", text: SUMMARY_EMPTY });
  const warnEl = h("div", { class: "bk-warn", hidden: true });
  const filterBar = h("div", { class: "bk-bar" }, h("span", { class: "bk-lbl", text: "상태 필터" }), filterBox.el, docBtn, sumEl);

  const table = makeTable(ctx, { name: "result", columns: meta.columns.map((label) => ({ label, w: COL_W[label] ?? null })), migrate: migrateWidths, label: "비교 결과", onSelect: (_i, rec) => showDetail(rec) });
  const detail = h("div", { class: "bc-detail", "aria-label": "상세 비교" });
  const split = h("div", {});
  root.append(
    h("div", { class: "bk-title" }, h("b", { text: TITLE }), h("span", { class: "faint", text: "리비전 뗀 P/N 으로 매칭" })),
    menu, foldBar, filterBar, warnEl, split);
  makeSplit(ctx, { host: split, a: table.el, b: detail, key: "table_detail", stackW: 1020, defaults: { h: 0.68, v: 0.56 }, mins: { h: [240, 200], v: [120, 120] },
    onLayout: (s) => { stacked = s; if (detailMode === "empty") showDetail(null); } });

  // ---- 설정(내보내기 폴더·상태 필터)
  async function saveSettings() { await ctx.save({ last_export_dir: exportDir, status_filter: filterBox.value }); }
  const saveQuiet = () => saveSettings().catch((e) => ctx.say(`설정을 저장하지 못했습니다 — ${e}`, "error"));
  ctx.addExit("설정", saveSettings, { auto: true });

  // ---- 되돌리기(A·B·거르기)
  const hist = new History(() => ({ a: slot.a, b: slot.b, filter: filterBox.value }), restore);
  bindUndo(ctx, hist, "엑셀로 내보낸 파일은 되돌리지 않습니다");
  async function restore(st) {
    if (slot.a === st.a && slot.b === st.b) { await setFilter(st.filter, false); return; }
    slot = { a: st.a, b: st.b };
    for (const w of ["a", "b"]) syncInfo(w);
    namesSync();
    filterBox.set(st.filter);
    saveQuiet();
    if (slot.a && slot.b) await compare(false);
    else {
      result = null;
      sumEl.textContent = SUMMARY_EMPTY; warnEl.textContent = ""; warnEl.hidden = true;
      await refreshTable(); showDetail(null);
    }
  }

  // ---- 파일 줄
  function namesSync() { for (const w of ["a", "b"]) nameEl[w].textContent = `${w.toUpperCase()}: ${slot[w] ? slot[w].parsed.items.length : 0}품목`; }
  function syncInfo(w) {
    const s = slot[w];
    infoEl[w].textContent = s ? s.info : INFO_EMPTY; infoEl[w].title = infoEl[w].textContent;
    infoEl[w].classList.toggle("warn", !!s?.error);
    infoBtn[w].hidden = !s?.error;
  }
  const showFileDetail = (w) => { const s = slot[w]; return info(TITLE, `${w.toUpperCase()} 붙여넣기\n\n${s?.error || s?.info || INFO_EMPTY}`, s?.error ? "warn" : ""); };

  async function paste(w) {
    const text = await invoke("bom_compare_clipboard");
    if (!text || !text.trim()) { ctx.say("클립보드가 비어 있습니다. BOM 표를 복사하세요.", "warn"); return false; }
    let r;
    try { r = await invoke("bom_compare_parse", { text }); } catch (e) { await info(TITLE, String(e), "error"); return false; }   // 열 이름 파일이 틀림
    if (!r.parsed.items.length) { await info(TITLE, `읽을 품목이 없습니다. 머리글을 포함한 BOM 표를 복사하세요.\n\n${r.error}`, "warn"); return false; }
    slot = { ...slot, [w]: { parsed: r.parsed, info: r.info, error: r.error } };
    syncInfo(w);
    namesSync();
    hist.poll();
    if (slot.a && slot.b) await compare();
    else ctx.say(`${w.toUpperCase()}: ${r.info}`, r.parsed.warnings.length ? "warn" : "");
    return true;
  }

  async function swap() {
    slot = { a: slot.b, b: slot.a };
    for (const w of ["a", "b"]) syncInfo(w);
    namesSync();
    hist.poll();
    if (slot.a && slot.b) await compare();
  }

  async function compare(announce = true) {
    if (!slot.a || !slot.b) { ctx.say("A와 B에 BOM 표를 모두 붙여넣으세요.", "warn"); return null; }
    const r = await invoke("bom_compare_compare", { a: slot.a.parsed, b: slot.b.parsed });
    result = r.result;
    sumEl.textContent = r.summary;
    warnEl.textContent = r.warn; warnEl.hidden = !r.warn;
    await refreshTable();
    showDocInfo();
    if (announce) ctx.say(`비교 완료 — ${r.summary}`, "ok");
    await fold.set(true, false);   // 표에 자리를 준다. 저장하지 않음 — 다음 실행은 붙여넣기 칸부터 [사용자 2026-11-05]
    return r;
  }

  // ---- 표·거르기
  async function setFilter(v, record = true) {
    filterBox.set(v);
    saveQuiet();
    await refreshTable();
    if (result) showDocInfo(); else showDetail(null);   // 선택이 지워졌으니 문서 정보로(옛 _on_select 의 빈 선택 처리)
    if (record) hist.poll();
  }

  async function refreshTable() {
    const mine = ++seq;
    if (!result) { table.setRows([]); return; }
    const v = await invoke("bom_compare_view", { result, filter: filterBox.value });
    if (mine !== seq) return;
    table.setRows(v.rows.map((r) => ({ cells: r.values, tone: TONE[r.color] || "", data: result.rows[r.i] })));
  }

  // ---- 상세란
  const detailEmptyText = () => (stacked ? DETAIL_EMPTY_STACKED : DETAIL_EMPTY);
  const tone = (el, name) => { el.classList.add(`tone-${name}`); return el; };
  function abTable(rows) {
    const g = h("div", { class: "bc-ab" }, ...["항목", "A", "B"].map((t) => h("div", { class: "hd", text: t })));
    for (const [label, va, vb, hi] of rows) g.append(h("div", { class: "k", text: label }), ...[va, vb].map((v) => h("div", { class: hi ? "hi" : "", text: v || "-" })));
    return g;
  }
  function showDetail(rec) {
    detail.replaceChildren();
    if (rec == null) { detailMode = "empty"; detail.append(h("p", { class: "faint", text: detailEmptyText() })); return; }
    detailMode = "row";
    const field = (k) => rec.fields.find((f) => f.key === k);
    detail.append(
      h("h3", { text: rec.base || "" }),
      tone(h("p", { class: "bc-st", text: `상태: ${rec.status}` }), TONE[rec.status] || "dim"),
      h("p", { class: "faint", text: `A 원본 행: ${rec.a_row || "-"}      B 원본 행: ${rec.b_row || "-"}` }),
      h("div", { class: "bk-sep" }),
      abTable(meta.fields.map(([k, label]) => [label, field(k)?.a ?? "", field(k)?.b ?? "", rec.changed.includes(k)])));
  }
  /** 머리정보(품번·품명·규격)와 꼬리 비고의 A/B 값 */
  function showDocInfo() {
    if (!result || !slot.a || !slot.b) { showDetail(null); return; }
    detail.replaceChildren();
    detailMode = "doc";
    table.select(null);
    const ha = slot.a.parsed.header, hb = slot.b.parsed.header, na = slot.a.parsed.notes || "", nb = slot.b.parsed.notes || "";
    detail.append(h("h3", { text: "문서 정보" }),
      abTable(["품번", "품명", "규격"].map((k) => [k, ha[k] || "", hb[k] || "", clean(ha[k]) !== clean(hb[k])])),
      h("div", { class: "bk-sep" }));
    const hi = clean(na) !== clean(nb);
    for (const [label, val] of [["꼬리 비고 — A", na], ["꼬리 비고 — B", nb]]) {
      detail.append(h("h4", { text: label }), h("p", { class: hi ? "tone-chg" : "", text: val || "(없음)" }));
    }
  }
  showDetail(null);

  // ---- 내보내기
  async function doExport() {
    if (!result) { await info(TITLE, "먼저 비교를 실행하세요."); return false; }
    const path = await saveFile({ title: "비교 결과 저장", filters: XLSX_FILTERS, initial: exportDir || null, default_name: "BOM비교.xlsx", default_ext: "xlsx" });
    if (!path) return false;
    exportDir = dirname(path);
    saveQuiet();
    pulse.pulse("저장 중…");
    try {
      await invoke("bom_compare_export", { a: slot.a.parsed, b: slot.b.parsed, result, path });
      pulse.stop("");
      ctx.say(`저장했습니다: ${path}`, "ok");
      return true;
    } catch (e) {
      pulse.stop("");
      ctx.say("내보내기 실패", "error");
      await info(TITLE, `저장하지 못했습니다.\n${e}`, "error");
      return false;
    }
  }

  return {};
}
