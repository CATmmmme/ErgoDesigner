// 도면 복사 — 화면 본체(W3). 원본: ui/tabs/drawing_path.py(DrawingPathTab·SubstDialog·ExclusionDialog). 규칙은 모두 Rust(`drawbom-core` drawing_path)에 있고
// 여기는 입력·표시·되돌리기만 한다. 이 파일과 `css/tools/drawing_path.css`·`js/tools/drawing_path/`·`crates/hub-plugin/src/tools/drawing_path.rs`·
// `crates/core/src/tools/drawing_path/` 만 고친다(틀·공통 파일은 건드리지 않는다).
// 1단계(위): 엑셀 도면번호로 검색 폴더에서 파일을 찾아 경로를 적고 복사한다. 2단계(아래 접는 구역 "분류명칭별 배포"): 작업 폴더의 파일을 분류명칭별 폴더로 복사한다.
import { h, isImeKeyEvent } from "../dom.js";
import { invoke, listen, pickFile, pickFolder, shellOpen, copyText } from "../api.js";
import { info, confirmBox } from "../dialog.js";
import * as K from "./drawing_path/kit.js";
import { oneLine } from "../one_line.js";

const TITLE = "도면 복사";
const CLASSIFY_SECTION = "classify";
const UNSET_TEXT = "— 미지정 —";
const LOG_MAX = 4000;                       // 옛 도구: 4000줄을 넘으면 앞부분을 버림
const FOLD_OPTIONS = "options_open", FOLD_COPY = "copy_open";
const COL_RE = /^[A-Za-z]{1,3}$/;
const EXCEL_FILTERS = [["엑셀 파일", "*.xlsx;*.xlsm"], ["모든 파일", "*.*"]];
const RULE_DEFS = [
  ["excl_exact", "정확히 일치", "정확히 일치: 폴더 이름이 이 말과 똑같으면 제외합니다(대소문자 무시).\n예: 'OLD' → OLD는 제외, OLD_도면은 유지\n제외 방식에 따라 검색에서 빼거나 경로는 적고 복사만 뺍니다. 검색할 폴더 자체는 제외하지 않습니다.\n앞뒤 공백만 다듬어 한 항목으로 추가합니다. 구판에서는 단어 포함으로 적용되어 OLD_도면도 제외됩니다."],
  ["excl_contains", "단어 포함", "단어 포함: 폴더 이름에 이 말이 들어 있으면 제외합니다(대소문자 무시).\n예: '폐기' → 폐기, 2025_폐기도면 모두 제외\n하위 폴더에도 적용합니다. | 또는 쉼표로 여러 단어를 추가할 수 있습니다.", (t) => t.replace(/,/g, "|").split("|").map((x) => x.trim()).filter(Boolean)],
];
const CLS_KEYS = ["excel", "work_dir", "path_col", "source_col", "class_col", "result_col", "class_excl_kws", "dup_action", "date_dir"];

const clean = (s) => String(s ?? "").trim().replace(/^"+|"+$/g, "");
const sepOf = (p) => (p.includes("\\") || /^[A-Za-z]:/.test(p) ? "\\" : "/");
const dirnameOf = (p) => { const i = Math.max(p.lastIndexOf("\\"), p.lastIndexOf("/")); return i < 0 ? "" : p.slice(0, i); };
const joinPath = (d, n) => (!d ? n : /[\\/]$/.test(d) ? d + n : d + sepOf(d) + n);
const baseName = (p) => p.split(/[\\/]/).filter(Boolean).pop() || p;

export async function build(parent, ctx) {
  const meta = await invoke("drawing_path_info");
  const off = [];                           // 정리 함수(탭을 닫을 때)
  const root = h("div", { class: "t-drawing-path dp-root" });
  parent.append(root);

  // ---------- 상태 ----------
  let exclusions = { excl_exact: [], excl_contains: [], excl_kws: "", excl_kws_last_written: "" };
  let lastResult = null;
  let classRows = [];                       // [{name, count}]
  let map = {};                             // 분류명칭 → 폴더
  let clsAuto = {};                         // 분류 칸 자동값(사용자가 안 고쳤으면 1단계를 따라간다)
  let running = false, clsRunning = false;
  let runSeq = 0;
  let runName = "", clsRunName = "";
  const I = {};                             // 1단계 입력
  const C = {};                             // 분류 배포 입력

  // ---------- 조각 ----------
  const field = (store, key, label, chars, hint = "", attrs = {}) => { store[key] = K.textInput(chars, { "aria-label": label, "data-key": key, ...attrs }); return K.box(label, store[key], hint); };
  const combo = (store, key, label, pairs) => { store[key] = K.select(pairs, { "aria-label": label, "data-key": key }); return K.box(label, store[key]); };
  const chk = (key, label) => { const c = K.check(label, { "data-key": key }); I[key] = c.input; return c.el; };
  const pathRow = (kind, title, onChange) => {
    const input = h("input", { class: "input dp-in dp-path", type: "text", spellcheck: "false", "aria-label": title });
    if (onChange) input.addEventListener("input", onChange);
    const pick = K.btn("찾아보기", async () => {
      const cur = clean(input.value);
      const p = kind === "open" ? await pickFile({ title, filters: EXCEL_FILTERS, initial: cur || undefined }) : await pickFolder({ title, initial: cur || undefined });
      if (p) { input.value = p; input.dispatchEvent(new Event("input")); }
    });
    return { input, el: h("div", { class: "dp-pathrow" }, input, pick), get: () => input.value, set: (v) => { input.value = v || ""; } };
  };
  const norm = async (paths) => (paths.length ? invoke("drawing_path_norm", { paths }) : []);
  const say = (text, level = "") => ctx.say(text, level);

  // ---------- 화면 구성 ----------
  const scroll = h("div", { class: "dp-scroll" });
  root.append(scroll);

  // 1. 엑셀
  scroll.append(K.section("엑셀 파일", "도면번호로 파일을 찾아 경로를 기록하고 복사합니다"));
  const excelRow = pathRow("open", "엑셀 파일 선택", () => syncClassify());
  excelRow.input.dataset.key = "excel";
  scroll.append(excelRow.el);

  // 2. 검색 폴더
  scroll.append(K.section("검색할 폴더", "위에 있는 폴더가 우선 — 같은 파일명이면 위쪽 것이 복사됩니다"));
  const dirEd = K.listEditor({ rank: true, label: "검색할 폴더", onAdd: () => addDirDialog(), height: ctx.mem.get("splits", "dirs_h", 150) });
  dirEd.el.dataset.key = "dirs";
  scroll.append(dirEd.el, K.grip({ get: () => dirEd.table.el.offsetHeight || 150, dflt: 150, min: 80, max: 900, set: (px, save) => { dirEd.table.el.style.height = px + "px"; if (save) ctx.mem.set("splits", "dirs_h", px); } }));

  // 3. 옵션
  const foldOpt = K.fold("엑셀 열 · 검색 옵션", false, (v) => ctx.save({ [FOLD_OPTIONS]: v }));
  const r1 = K.flow(field(I, "source_col", "도면번호 열", 6), field(I, "write_col", "경로 열", 6), field(I, "status_col", "복사여부 열", 6, "비우면 자동"),
    field(I, "header_text", "머리글", 12), field(I, "exts", "확장자", 16, "비우면 전체"), combo(I, "path_type", "기록 형태", meta.path_labels.map(([t, v]) => [t, v])));
  for (const k of ["source_col", "write_col"]) I[k].addEventListener("input", () => syncClassify());
  const substLabel = K.muted("", "dp-substlabel");
  foldOpt.body.append(r1,
    K.flow(chk("recursive", "하위 폴더까지 검색"), chk("hyperlink", "하이퍼링크 넣기"), chk("strip_paren", "괄호 제거 재검색   ABC03(1) → ABC03")),
    K.flow(chk("skip_if_filled", "이미 채워진 행은 건너뛰기"), chk("overwrite_excel", "원본 엑셀에 덮어쓰기 (끄면 '_경로추가' 파일 생성)")),
    K.flow(h("div", { class: "dp-inline" }, K.btn("대체 문구…", () => openSubst(), "", { "data-act": "subst" }), substLabel)));
  scroll.append(foldOpt.el);

  // 4. 복사
  const foldCopy = K.fold("파일 복사 · 폴더 제외", false, (v) => ctx.save({ [FOLD_COPY]: v }));
  const exclBtn = K.btn("", () => openExclusions(), "", { "data-act": "excl" });
  foldCopy.body.append(
    K.flow(field(I, "copy_dir", "복사 폴더 이름", 16, "엑셀과 같은 위치"), combo(I, "dup_action", "같은 이름 파일이 있으면", meta.dup_labels), K.box("제외 폴더", exclBtn), combo(I, "excl_mode", "제외 방식", meta.excl_labels)),
    K.flow(chk("do_copy", "찾은 파일 복사하기"), chk("copy_all", "중복 매칭된 파일 전부 복사")));
  I.copy_dir.addEventListener("input", () => syncClassify());
  scroll.append(foldCopy.el);

  // 5. 로그(경로가 많다)
  const log = K.logView(LOG_MAX, "실행 로그");
  log.el.style.height = ctx.mem.get("splits", "log_h", 220) + "px";
  scroll.append(log.el, K.grip({ get: () => log.el.offsetHeight || 220, dflt: 220, min: 80, max: 1400, tip: "끌어서 로그 창 높이 조절 · 두 번 누르면 기본", set: (px, save) => { log.el.style.height = px + "px"; if (save) ctx.mem.set("splits", "log_h", px); } }));
  log.append("준비되었습니다. 엑셀 파일과 검색 폴더를 확인한 뒤 [실 행]을 누르세요.", "muted");

  // 7. 분류명칭별 배포
  const foldCls = K.fold("분류명칭별 배포 — 작업을 마친 파일을 분류명칭에 지정한 폴더로 복사합니다", false, () => syncClassify());
  foldCls.el.classList.add("dp-cls");
  scroll.append(h("div", { class: "dp-gap" }), foldCls.el);
  const clsExcel = pathRow("open", "엑셀 파일 선택");
  const clsWork = pathRow("folder", "작업 폴더 선택");
  clsExcel.input.dataset.key = "cls_excel"; clsWork.input.dataset.key = "cls_work";
  const clsTable = K.makeTable({ cols: [{ t: "분류명칭", w: 170, min: 80 }, { t: "건수", w: 60, min: 40 }, { t: "복사할 폴더", fr: 1 }], label: "분류명칭별 폴더", onDouble: () => setFolderDialog(), onResize: (w) => ctx.mem.set("columns", "classes", w) });
  clsTable.el.classList.add("dp-cls-table");
  const mw = ctx.mem.get("columns", "classes"); if (mw) clsTable.setWidths(mw);
  const clsLog = K.logView(LOG_MAX, "분류 배포 로그"); clsLog.el.classList.add("dp-cls-log");
  const clsBar = K.progressBar();
  const reopenBtn = K.btn("배포 폴더 다시 열기", () => reopenDistributed(), "", { "data-act": "reopen" });
  const reopenLab = K.muted("", "dp-reopenlab");
  const clsRun = K.btn("분류 복사 실행", () => runClassify(), "pri", { "data-act": "cls-run" });
  const clsStop = K.btn("중지", () => stopClassify(), "", { "data-act": "cls-stop", disabled: true });
  foldCls.body.append(
    K.section("대상"), K.muted("엑셀 파일"), clsExcel.el, K.muted("작업 폴더(작업을 마친 파일이 모여 있는 곳)"), clsWork.el,
    K.flow(field(C, "source_col", "도면번호 열", 6), field(C, "class_col", "분류명칭 열", 6), field(C, "path_col", "경로 열", 6, "파일명 확인용"), field(C, "result_col", "결과 열", 6, "비우면 경로열 +2")),
    K.flow(field(C, "date_dir", "날짜 폴더", 10, "지정 폴더 안에 만듦, 비우면 안 만듦"), K.btn("오늘 날짜", () => { C.date_dir.value = meta.date_dir; }, "", { "data-act": "today" }),
      combo(C, "dup_action", "같은 이름 파일이 있으면", meta.dup_labels), field(C, "class_excl_kws", "배포 제외 분류명칭", 16, meta.class_excl_hint)),
    K.section("분류명칭별 폴더", "행을 더블클릭하면 폴더를 지정합니다"),
    h("div", { class: "dp-clsrow" }, clsTable.el, h("div", { class: "dp-side" },
      K.btn("분류명칭 읽기", () => readClasses(), "", { "data-act": "read" }), K.btn("폴더 지정", () => setFolderDialog(), "", { "data-act": "setdir" }),
      K.btn("폴더 해제", () => clearFolder(), "", { "data-act": "cleardir" }), K.btn("전체 저장", () => saveMap(false), "", { "data-act": "savemap" }))),
    h("div", { class: "dp-actions" }, clsRun, clsStop, K.btn("접기", () => foldCls.set(false), "")),
    clsBar.el, h("div", { class: "dp-inline" }, reopenBtn, reopenLab), clsLog.el);
  C.class_excl_kws.addEventListener("input", () => refreshClasses(clsTable.first));
  clsLog.append("[분류명칭 읽기]를 눌러 목록을 불러온 뒤, 각 행에 폴더를 지정하세요.", "muted");

  // 6. 실행 줄(고정)
  const btnRun = K.btn("실 행", () => run(), "pri", { "data-act": "run" });
  const btnStop = K.btn("중지", () => stop(), "", { "data-act": "stop", disabled: true });
  const btnOpen = K.btn("결과 폴더", () => openOut(), "", { "data-act": "open-out", disabled: true });
  const bar = K.progressBar();
  const btnSave = K.btn("설정 저장", () => saveSettings(false), "", { "data-act": "save" }), btnClassify = K.btn("분류 배포", () => openClassify(), "", { "data-act": "classify" });
  const actsEl = h("div", { class: "dp-acts" }, btnRun, btnStop, btnOpen, btnSave, btnClassify);
  root.append(h("div", { class: "dp-foot" }, actsEl, bar.el));
  oneLine(ctx, actsEl, { fold: [btnSave, btnClassify, btnOpen, btnStop], root, title: "도면 복사 더 보기" });

  // ---------- 설정 <-> 화면 ----------
  function values() {
    const g = (k) => I[k].value, c = (k) => I[k].checked;
    return {
      excel: clean(excelRow.get()), dirs: [...dirEd.items], recursive: c("recursive"), exts: g("exts") || "", header_text: g("header_text") || meta.default_header,
      source_col: g("source_col") || "", write_col: g("write_col") || meta.default_write_col, status_col: g("status_col") || "", path_type: g("path_type"),
      hyperlink: c("hyperlink"), strip_paren: c("strip_paren"), skip_if_filled: c("skip_if_filled"), overwrite_excel: c("overwrite_excel"), do_copy: c("do_copy"),
      copy_dir: g("copy_dir") || meta.default_copy_dir, dup_action: g("dup_action"), copy_all: c("copy_all"), ...exclusions, excl_mode: g("excl_mode"),
    };
  }

  async function refreshExclLabel() { const r = await invoke("drawing_path_exclusion", { values: exclusions }); exclBtn.textContent = r.label; }
  async function refreshSubstLabel() { const sec = await ctx.section(); const r = await invoke("drawing_path_subst", { rules: sec.subst ?? null }); substLabel.textContent = r.label; }

  async function applySettings(s, { fromStore = false } = {}) {
    const ex = await invoke("drawing_path_exclusion", { values: s });
    exclusions = { excl_exact: ex.excl_exact, excl_contains: ex.excl_contains, excl_kws: ex.excl_kws, excl_kws_last_written: ex.excl_kws_last_written };
    if (fromStore && ["excl_exact", "excl_contains", "excl_kws", "excl_kws_last_written"].some((k) => JSON.stringify(s[k] ?? null) !== JSON.stringify(exclusions[k]))) {
      ctx.save(exclusions).catch((e) => say(`제외 폴더 설정 이관 저장 실패: ${e}. 메모리의 설정을 사용하며, 다음 저장 때 다시 시도합니다.`, "warn"));
    }
    exclBtn.textContent = ex.label;
    excelRow.set(clean(s.excel));
    dirEd.set((s.dirs || []).filter(Boolean));
    for (const k of ["exts", "header_text", "source_col", "write_col", "status_col", "copy_dir"]) I[k].value = String(s[k] ?? "");
    for (const k of ["recursive", "hyperlink", "strip_paren", "skip_if_filled", "overwrite_excel", "do_copy", "copy_all"]) I[k].checked = !!s[k];
    for (const k of ["path_type", "dup_action", "excl_mode"]) setSel(I[k], s[k]);
  }
  function setSel(sel, v) { const o = [...sel.options].find((x) => x.value === v); sel.value = o ? v : sel.options[0].value; }

  async function saveSettings(quiet) {
    try { await ctx.save(values()); } catch (e) { if (!quiet) await info("저장 실패", String(e), "error"); return false; }
    if (!quiet) await info("저장", "현재 설정을 저장했습니다.\n다음 실행 때 그대로 불러옵니다.", "ok");
    return true;
  }

  // ---------- 검색 폴더 ----------
  async function addDirDialog() { const p = await pickFolder({ title: "검색할 폴더 선택" }); if (p) await addDirs([p]); }
  async function addDirs(paths) { let n = 0; for (const p of await norm(paths)) if (dirEd.add(p)) n++; return n; }

  // ---------- 끌어놓기 ----------
  async function onDrop(paths, x, y) {
    const c = await invoke("drawing_path_classify_paths", { paths });
    if (!c.excel.length && !c.dir.length) { say("쓸 수 있는 엑셀·폴더가 없습니다", "warn"); return; }
    const msgs = [];
    const r = foldCls.open ? foldCls.body.getBoundingClientRect() : null;
    if (r && x >= r.left && x <= r.right && y >= r.top && y <= r.bottom) {
      if (c.excel.length) { clsExcel.set(c.excel[0]); msgs.push(`분류 배포 엑셀: ${baseName(c.excel[0])}`); }
      if (c.dir.length) { clsWork.set(c.dir[0]); msgs.push(`작업 폴더: ${c.dir[0]}`); }
    } else {
      if (c.excel.length) { excelRow.set(c.excel[0]); syncClassify(); msgs.push(`엑셀: ${baseName(c.excel[0])}`); }
      if (c.dir.length) { const n = await addDirs(c.dir); msgs.push(`검색 폴더 ${n}개 추가` + (n < c.dir.length ? ` (이미 있음 ${c.dir.length - n}개)` : "")); }
    }
    if (c.skipped) msgs.push(`쓸 수 없는 ${c.skipped}개 건너뜀`);
    say(msgs.join(", "), "ok");
  }
  // OS 에서 끌어 온 파일·폴더 — 틀(app.js)이 `tauri://drag-drop`(dragDropEnabled)을 받아 `drawbom:drop` {paths, x, y(CSS px)} 로 넘겨 준다.
  // (끌어놓기를 앱이 가로채므로 웹의 HTML5 dragover/drop 은 오지 않는다 — 처리기를 두지 않는다)
  const onDropEvt = (e) => { if (ctx.visible()) onDrop(e.detail.paths, e.detail.x ?? 0, e.detail.y ?? 0); };
  window.addEventListener("drawbom:drop", onDropEvt); off.push(() => window.removeEventListener("drawbom:drop", onDropEvt));

  // ---------- 1단계 실행 ----------
  function busy(on, status) { running = on; btnRun.disabled = on; btnStop.disabled = !on; bar.label.textContent = status; }

  async function run() {
    if (running) return;
    const cfg = values();
    if (!cfg.excel) { await info(TITLE, "엑셀 파일을 선택하세요.", "warn"); return; }
    if (!cfg.dirs.length) { await info(TITLE, "검색할 폴더를 추가하세요.", "warn"); return; }
    const bad = [["source_col", "도면번호 열"], ["write_col", "경로 열"], ["status_col", "복사여부 열"]].filter(([k]) => cfg[k].trim() && !COL_RE.test(cfg[k].trim())).map(([, l]) => l);
    if (bad.length) { foldOpt.set(true); await info(TITLE, `${bad.join(", ")}은 엑셀 열 글자로 적으세요(예: E, K).`, "warn"); return; }
    await saveSettings(true);
    log.clear(); btnOpen.disabled = true; busy(true, "검색 중…"); bar.pulse("색인 중…"); say("도면 복사 검색 중…");
    runName = `${ctx.id}:process:${++runSeq}`;
    const mine = runName;
    try {
      const section = { ...(await ctx.section()), ...cfg };
      const r = await invoke("drawing_path_process", { run: mine, section });
      await finish(r, r.cancelled ? "중지됨" : r.warn ? "확인 필요" : "완료", r.warn && !r.cancelled);
    } catch (e) {
      const text = String(e);
      const cancelled = stopping === mine;
      const status = cancelled ? "중지됨" : "중단됨";
      busy(false, status); bar.stop(status);
      log.append("[오류] " + text, "error");
      if (!cancelled && text.startsWith("검색된 파일이 없습니다")) foldOpt.set(true);
      say(`도면 복사 ${status}`, cancelled ? "warn" : "error");
      if (!cancelled) await info("오류", text, "error");
    }
  }
  let stopping = "";
  async function stop() { if (running) { stopping = runName; await invoke("drawing_path_cancel", { run: runName }); bar.label.textContent = "중지 요청…"; } }

  async function finish(r, status, warn = false) {
    lastResult = r.result;
    busy(false, status); bar.stop(status, 1);
    btnOpen.disabled = false;
    log.append("", "info");
    for (const ln of r.lines) log.append(ln, "check");
    const reg = await registerResultExcel(r.result);
    say(`도면 복사 ${status}: ${r.result.out}` + (reg ? ", " + reg : ""), warn ? "warn" : "ok");
    await info(status, r.msg, warn ? "warn" : "ok");
  }

  /** 1단계 결과 엑셀(원본 덮어쓰기 또는 `_경로추가` 사본)을 2단계 엑셀 칸에 자동 등록하고 저장한다(원본 `register_result_excel`) */
  async function registerResultExcel(r) {
    const out = clean(r?.out);
    if (!out) return "";
    const prev = clean(clsExcel.get());
    const autoNow = "excel" in clsAuto && prev === clsAuto.excel;
    const manual = !!prev && !autoNow && prev.toLowerCase() !== out.toLowerCase();
    clsExcel.set(out);
    delete clsAuto.excel;
    await saveMap(true);
    clsLog.append(`[자동 등록] 도면 복사 결과 엑셀: ${out}`, "check");
    return manual ? `분류 배포 엑셀을 결과 파일로 바꿨습니다(전: ${baseName(prev)})` : "분류 배포 엑셀에 결과 파일 등록";
  }

  async function openOut() { if (lastResult) await shellOpen(dirnameOf(lastResult.out)); }

  // ---------- 분류 배포: 값 ----------
  function openClassify() { foldCls.set(true); scroll.scrollTop = scroll.scrollHeight; syncClassify(); }

  function autoValues() {
    const v = values();
    return { excel: v.excel, work_dir: v.excel ? joinPath(dirnameOf(v.excel), v.copy_dir) : "", path_col: v.write_col || meta.default_write_col, source_col: v.source_col || "E" };
  }
  const clsGet = (k) => (k === "excel" ? clsExcel.get() : k === "work_dir" ? clsWork.get() : C[k].value || "");
  const clsSet = (k, v) => { if (k === "excel") clsExcel.set(v); else if (k === "work_dir") clsWork.set(v); else if (C[k].tagName === "SELECT") setSel(C[k], v); else C[k].value = v; };

  /** 사용자가 안 고친 분류 칸(엑셀·작업 폴더·경로 열·도면번호 열)은 1단계 값을 따라간다 */
  function syncClassify() {
    const auto = autoValues();
    for (const [k, v] of Object.entries(auto)) if (k in clsAuto && clsGet(k) === clsAuto[k]) { clsSet(k, v); clsAuto[k] = v; }
  }

  async function loadMap() {
    const cl = await ctx.section(CLASSIFY_SECTION);
    map = {};
    for (const [k, v] of Object.entries(cl.class_map || {})) if (v && String(v).trim()) map[k] = String(v);
    const auto = autoValues();
    clsAuto = {};
    const saved = { excel: clean(cl.excel), work_dir: clean(cl.work_dir), path_col: cl.path_col || "", source_col: "" };
    for (const [k, a] of Object.entries(auto)) { if (saved[k]) clsSet(k, saved[k]); else { clsSet(k, a); clsAuto[k] = a; } }
    C.class_col.value = cl.class_col || meta.default_class_col;
    C.result_col.value = cl.result_col || "";
    C.class_excl_kws.value = String(cl.class_excl_kws || "");
    setSel(C.dup_action, meta.classify_default_dup);
    C.date_dir.value = meta.date_dir;
  }

  /** 화면 → `classify` 섹션 값. 자동으로 따라간 값은 비워 저장(다음에 다시 따라가게) */
  async function classifyValues() {
    const out = { class_map: { ...map } };
    for (const k of ["excel", "work_dir", "path_col"]) { const v = clean(clsGet(k)); out[k] = k in clsAuto && v === clsAuto[k] ? "" : v; }
    [out.work_dir, out.excel] = await norm([out.work_dir, out.excel]);
    out.class_col = clsGet("class_col"); out.result_col = clsGet("result_col"); out.class_excl_kws = clsGet("class_excl_kws");
    return out;
  }

  async function saveMap(quiet) {
    try { await ctx.replace(await classifyValues(), CLASSIFY_SECTION); } catch (e) { if (!quiet) await info("저장 실패", String(e), "error"); return false; }
    if (!quiet) await info("저장", "분류별 폴더 지정을 저장했습니다.", "ok");
    return true;
  }

  async function classifyArgs() {
    const cl = await classifyValues();
    cl.work_dir = clean(clsGet("work_dir")); cl.path_col = clsGet("path_col");
    return { section: { ...values(), source_col: clsGet("source_col") }, classify: cl, date_dir: C.date_dir.value || "", dup_action: C.dup_action.value, excel: clean(clsGet("excel")) };
  }

  // ---------- 분류 목록 ----------
  async function refreshClasses(select = null) {
    const hits = await invoke("drawing_path_class_excl", { names: classRows.map((r) => r.name), kws: clsGet("class_excl_kws") });
    const rows = [], st = [];
    classRows.forEach((r, i) => {
      const path = map[r.name] || "";
      if (hits[i]) { rows.push([r.name, r.count, hits[i]]); st.push("흐림"); return; }
      rows.push([r.name, r.count, path || UNSET_TEXT]); st.push(path ? null : "경고");
    });
    clsTable.setRows(rows, st, classRows.map((r) => r.name));
    if (select != null) clsTable.select(select, { silent: true });
    return hits;
  }

  async function readClasses() {
    const args = await classifyArgs();
    if (!args.excel) { await info(TITLE, "엑셀 파일을 선택하세요.", "warn"); return; }
    clsBar.pulse("읽는 중…");
    try {
      const rows = await invoke("drawing_path_read_classes", { args });
      clsBar.stop("");
      if (!rows.length) { await info("결과 없음", `${(args.classify.class_col || meta.default_class_col).toUpperCase()}열에서 분류명칭을 찾지 못했습니다.\n열 지정을 확인하세요.`); return; }
      classRows = rows;
      const hits = await refreshClasses();
      const nEx = hits.filter(Boolean).length;
      clsLog.append(`[분류] ${rows.length}개 분류 / 총 ${rows.reduce((a, r) => a + r.count, 0)}건 읽음` + (nEx ? ` / 제외될 분류 ${nEx}개(흐리게 표시)` : ""), "check");
    } catch (e) { clsBar.stop(""); await info("오류", String(e), "error"); }
  }

  async function setFolderDialog() {
    const i = clsTable.first;
    if (i == null || !classRows[i]) { await info(TITLE, "먼저 분류명칭을 선택하세요.", "info"); return; }
    const name = classRows[i].name;
    const p = await pickFolder({ title: `'${name}' 복사 폴더 선택`, initial: map[name] || undefined });
    if (p) { [map[name]] = await norm([p]); await refreshClasses(i); }
  }
  async function clearFolder() { const i = clsTable.first; if (i == null || !classRows[i]) return; delete map[classRows[i].name]; await refreshClasses(i); }

  // ---------- 분류 배포 실행 ----------
  function clsBusy(on, status) { clsRunning = on; clsRun.disabled = on; clsStop.disabled = !on; clsBar.label.textContent = status; }

  async function runClassify(confirmed = false) {
    if (clsRunning) return;
    const args = await classifyArgs();
    if (!args.excel) { await info(TITLE, "엑셀 파일을 선택하세요.", "warn"); return; }
    if (!clsGet("work_dir").trim()) { await info(TITLE, "작업 폴더를 확인하세요.", "warn"); return; }
    const names = classRows.map((r) => r.name);
    if (!names.length) { await info(TITLE, "먼저 [분류명칭 읽기]를 누르세요.", "warn"); return; }
    const hits = await refreshClasses(clsTable.first);
    const unset = names.filter((n, i) => !map[n] && !hits[i]);
    if (unset.length && !confirmed) {
      const ok = await confirmBox("폴더 미지정", `폴더가 지정되지 않은 분류가 ${unset.length}개 있습니다.\n(${unset.slice(0, 4).join(", ")}${unset.length > 4 ? " 외" : ""})\n\n해당 행은 '폴더 미지정'으로 표시되고 복사되지 않습니다.\n계속할까요?`, "계속");
      if (!ok) return;
    }
    await saveMap(true);
    clsLog.clear(); clsBusy(true, "복사 중…"); clsBar.pulse("색인 중…"); say("분류 배포 복사 중…");
    clsRunName = `${ctx.id}:classify:${++runSeq}`;
    const mine = clsRunName;
    try {
      const r = await invoke("drawing_path_distribute", { run: mine, args });
      const warn = !!r.warn && !r.cancelled; // 한 파일도 복사하지 못했으면 '완료' 로만 알리지 않는다
      const status = r.cancelled ? "중지됨" : warn ? "확인 필요" : "완료";
      clsBusy(false, status);
      await rememberDistribute(r.result);
      clsBar.stop(status, 1);
      clsLog.append("", "info");
      for (const ln of r.lines) clsLog.append(ln, "check");
      say(`분류 배포 ${status}: ${r.result.out}`, warn ? "warn" : "ok");
      await info(status, r.msg, warn ? "warn" : "ok");
      if (r.open_mode === "list" && r.open_dirs.length) showFolderList(r.open_dirs);
    } catch (e) {
      const text = String(e);
      const cancelled = clsStopping === mine;
      const status = cancelled ? "중지됨" : "중단됨";
      clsBusy(false, status); clsBar.stop(status);
      clsLog.append("[오류] " + text, "error");
      say(`분류 배포 ${status}`, cancelled ? "warn" : "error");
      if (!cancelled) await info("오류", text, "error");
    }
  }
  let clsStopping = "";
  async function stopClassify() { if (clsRunning) { clsStopping = clsRunName; await invoke("drawing_path_cancel", { run: clsRunName }); clsBar.label.textContent = "중지 요청…"; } }

  // ---------- 배포 폴더 다시 열기·목록 창 ----------
  async function lastDistribute() { const rec = (await ctx.section()).last_distribute; return rec && Array.isArray(rec.dirs) ? rec : {}; }
  async function rememberDistribute(r) {
    const dirs = (r.made_dirs || []).filter(Boolean).map(String);
    if (!dirs.length) return;
    try { await ctx.save({ last_distribute: { t: K.localIso(), dirs, out: String(r.out || "") } }); } catch (e) { say(`설정을 저장하지 못했습니다: ${e}`, "error"); }
    await updateReopen();
  }
  async function updateReopen() {
    const rec = await lastDistribute();
    const on = !!(rec.dirs && rec.dirs.length);
    reopenBtn.disabled = !on;
    reopenBtn.title = on ? "마지막 배포 폴더를 다시 엽니다(많으면 목록 창)" : "아직 배포하지 않았습니다";
    reopenLab.textContent = on ? await invoke("drawing_path_last_dist", { rec }) : "";
  }
  async function reopenDistributed() {
    const rec = await lastDistribute();
    if (!rec.dirs?.length) { say("아직 배포하지 않았습니다"); return; }
    const r = await invoke("drawing_path_reopen", { dirs: rec.dirs });
    if (r.gone.length) { clsLog.append(`[다시 열기] 사라진 폴더 ${r.gone.length}곳은 건너뜀: ${r.gone.slice(0, 5).join(", ")}`, "warn"); say(`사라진 폴더 ${r.gone.length}곳은 건너뜁니다`, "warn"); }
    if (!r.dirs.length && !r.mode) { await info("배포 폴더 다시 열기", "마지막 배포 폴더가 모두 사라졌습니다.", "warn"); return; }
    if (r.mode === "list") showFolderList(r.dirs);
    else say(`배포 폴더 ${r.dirs.length}곳을 다시 열었습니다` + (r.gone.length ? ` (사라진 ${r.gone.length}곳 건너뜀)` : ""), "ok");
  }

  function showFolderList(dirs) {
    const table = K.makeTable({ cols: [{ t: "폴더 경로", fr: 1 }, { t: "파일 수", w: 90, min: 60 }], multi: true, label: "배포된 폴더", onDouble: (i, d) => openOne(d) });
    table.setRows(dirs.map((d) => [d, "…"]), [], dirs);
    const openOne = (p) => invoke("drawing_path_open_one", { path: p }).catch((e) => say(String(e), "error"));
    const openAll = async (list) => {
      if (list.length > 30 && !(await confirmBox("폴더 모두 열기", `폴더 ${list.length}개를 엽니다(탐색기 창 ${Math.ceil(list.length / 10)}개에 나눠 탭으로).\n계속할까요?`, "모두 열기"))) return;
      const r = await invoke("drawing_path_open_all", { dirs: list });
      say(`폴더 ${r.opened}곳을 열었습니다` + (r.failed.length ? ` — 못 연 ${r.failed.length}곳` : ""), r.failed.length ? "warn" : "ok");
    };
    const openSel = () => { const s = table.selected.map((i) => dirs[i]); if (s.length === 1) openOne(s[0]); else if (s.length) openAll(s); };
    const m = K.modal({
      title: `배포된 폴더 ${dirs.length}곳`, wide: true, cls: "dp-folderlist",
      body: h("div", { class: "col" }, K.muted(`Ctrl·Shift·끌기로 여러 폴더 선택 · Enter/[선택 열기] · 더블클릭은 그 폴더만 · [모두 열기]는 10개씩 탐색기 탭으로`), table.el),
      buttons: [{ text: "모두 열기", pri: true, onClick: () => openAll(dirs), attrs: { "data-act": "open-all" } }, { text: "선택 열기", onClick: openSel, attrs: { "data-act": "open-sel" } },
        { text: "경로 모두 복사", onClick: async () => { if (await copyText(dirs.join("\n"))) say(`경로 ${dirs.length}개를 복사했습니다`, "ok"); }, attrs: { "data-act": "copy-all" } }, { text: "닫기" }],
    });
    invoke("drawing_path_count_files", { dirs }).then((ns) => table.setRows(dirs.map((d, i) => [d, ns[i] == null ? "없음" : `파일 ${ns[i]}개`]), [], dirs)).catch(() => {});
    return m;
  }

  // ---------- 대체 문구 편집 창 ----------
  async function openSubst() {
    const sec = await ctx.section();
    let rules = (await invoke("drawing_path_subst", { rules: sec.subst ?? null })).rules;
    let sel = null;
    const modeName = (m) => meta.subst_modes.find(([k]) => k === m)?.[1] ?? m;
    const table = K.makeTable({ cols: [{ t: "켬", w: 40, min: 30 }, { t: "찾을 문구 A", w: 130 }, { t: "대체 B", w: 130 }, { t: "방식", w: 120 }, { t: "대소문자 무시", w: 100 }, { t: "메모", fr: 1 }], label: "대체 문구", onSelect: (s) => pick(s[0] ?? null) });
    table.el.classList.add("dp-subst-table");
    const fa = h("input", { class: "input", type: "text", placeholder: "찾을 문구 A", "aria-label": "찾을 문구 A", "data-enter": "own" });
    const fb = h("input", { class: "input", type: "text", placeholder: "대체 B", "aria-label": "대체 B", "data-enter": "own" });
    const fm = K.select(meta.subst_modes.map(([k, t]) => [t, k]), { "aria-label": "방식" });
    const fic = K.check("대소문자 무시", {}); fic.input.checked = true;
    const fon = K.check("켜기", {}); fon.input.checked = true;
    const memo = h("input", { class: "input", type: "text", placeholder: "메모(무엇 때문에 — 선택)", "aria-label": "메모", "data-enter": "own" });
    const msg = K.muted("", "dp-submsg");
    const redraw = () => {
      table.setRows(rules.map((r) => [r.on ? "✓" : "", r.a, r.b, modeName(r.mode), r.ic ? "예" : "아니오", r.memo]), rules.map((r) => (r.on ? null : "흐림")), rules.map((_, i) => i));
      if (sel != null && sel < rules.length) table.select(sel, { silent: true }); else sel = null;
    };
    const pick = (i) => { sel = i; if (i == null) return; const r = rules[i]; fa.value = r.a; fb.value = r.b; fm.value = r.mode; fic.input.checked = r.ic; fon.input.checked = r.on; memo.value = r.memo; };
    const form = () => ({ a: fa.value.trim(), b: fb.value.trim(), mode: fm.value, ic: fic.input.checked, on: fon.input.checked, memo: memo.value.trim() });
    const valid = (r) => { if (!r.a) { msg.textContent = "찾을 문구 A 를 넣으세요"; return false; } if (r.a === r.b) { msg.textContent = "A 와 B 가 같습니다"; return false; } return true; };
    const add = () => { const r = form(); if (!valid(r)) return false; if (rules.length >= meta.subst_max) { msg.textContent = `최대 ${meta.subst_max}줄`; return false; } rules.push(r); sel = rules.length - 1; redraw(); msg.textContent = "추가했습니다 — [저장] 해야 적용"; return true; };
    const apply = () => { if (sel == null) return add(); const r = form(); if (!valid(r)) return false; rules[sel] = r; redraw(); msg.textContent = "바꿨습니다 — [저장] 해야 적용"; return true; };
    const del = () => { if (sel == null) { msg.textContent = "지울 줄을 고르세요"; return; } rules.splice(sel, 1); sel = null; redraw(); msg.textContent = "지웠습니다 — [저장] 해야 적용"; };
    const move = (d) => { const i = sel; if (i == null || i + d < 0 || i + d >= rules.length) return; [rules[i], rules[i + d]] = [rules[i + d], rules[i]]; sel = i + d; redraw(); };
    const reset = async () => { rules = (await invoke("drawing_path_subst", { rules: null })).rules; sel = null; redraw(); msg.textContent = "기본값(O000=O00)으로 — [저장] 해야 적용"; };
    for (const el of [fa, fb, memo]) el.addEventListener("keydown", (e) => { if (isImeKeyEvent(e)) return; if (e.key === "Enter") { e.preventDefault(); e.stopPropagation(); apply(); } });
    redraw();
    K.modal({
      title: "대체 문구", wide: true, cls: "dp-subst",
      body: h("div", { class: "col" },
        K.muted("원래 도번으로 못 찾으면 아래 규칙으로 바꾼 도번으로 다시 찾습니다(켠 줄, 위에서부터). 찾은 행은 로그·복사여부 열·경로 칸 메모에 '대체 A=B'(양방향) 또는 '대체 A→B'(한 방향)로 표시됩니다. 숫자로 끝나는 A 는 뒤에 숫자가 더 붙은 자리에는 쓰지 않습니다(O000 ≠ O0000). 끝 알파벳 빼고 재검색은 따로(늘 켜짐).", "dp-wrap"),
        table.el, K.flow(fa, h("span", { text: "↔" }), fb, fm, fic.el, fon.el), memo,
        h("div", { class: "dp-actions" }, K.btn("추가", add, "", { "data-act": "add" }), K.btn("바꾸기 (Enter)", apply, "", { "data-act": "apply" }), K.btn("삭제", del, "", { "data-act": "del" }), K.btn("▲", () => move(-1), "", { "data-act": "up", "aria-label": "위로" }), K.btn("▼", () => move(1), "", { "data-act": "down", "aria-label": "아래로" }), K.btn("기본값", reset, "", { "data-act": "reset" })), msg),
      buttons: [{ text: "저장", pri: true, attrs: { "data-act": "save" }, onClick: async (close) => {
        const r = await invoke("drawing_path_subst", { rules });
        try { await ctx.save({ subst: r.rules }); } catch (e) { msg.textContent = `저장 실패: ${e}`; return; }
        say(`대체 문구 ${r.rules.length}줄을 저장했습니다(켠 줄 ${r.rules.filter((x) => x.on).length})`, "ok");
        refreshSubstLabel(); close();
      } }, { text: "닫기" }],
    });
  }

  // ---------- 제외 폴더 규칙 창 ----------
  function openExclusions() {
    const lists = K.ruleLists(RULE_DEFS, { excl_exact: exclusions.excl_exact, excl_contains: exclusions.excl_contains });
    K.modal({
      title: "제외 폴더 규칙", wide: true, cls: "dp-excl", body: lists.el,
      buttons: [{ text: "저장", pri: true, attrs: { "data-act": "save" }, onClick: async (close) => {
        const ex = await invoke("drawing_path_exclusion", { values: lists.values() });
        const next = { excl_exact: ex.excl_exact, excl_contains: ex.excl_contains, excl_kws: ex.excl_kws, excl_kws_last_written: ex.excl_kws_last_written };
        try { await ctx.save(next); } catch (e) { await info("저장 실패", String(e), "error"); return; }
        exclusions = next; exclBtn.textContent = ex.label; close();
      } }, { text: "취소" }],
    });
  }

  // ---------- 되돌리기(원본 1.6.1) — 입력값·검색 폴더 목록·분류 칸·분류별 폴더 지정. 실행(복사·배포)은 디스크 일이라 빼고 안내만 ----------
  const undoState = () => ({ v: values(), cls: Object.fromEntries(CLS_KEYS.map((k) => [k, clsGet(k)])), auto: { ...clsAuto }, map: { ...map } });
  function restoreState(st) {
    const s = st.v;
    exclusions = { excl_exact: s.excl_exact, excl_contains: s.excl_contains, excl_kws: s.excl_kws, excl_kws_last_written: s.excl_kws_last_written };
    refreshExclLabel();
    excelRow.set(s.excel); dirEd.set(s.dirs);
    for (const k of ["exts", "header_text", "source_col", "write_col", "status_col", "copy_dir"]) I[k].value = s[k];
    for (const k of ["recursive", "hyperlink", "strip_paren", "skip_if_filled", "overwrite_excel", "do_copy", "copy_all"]) I[k].checked = !!s[k];
    for (const k of ["path_type", "dup_action", "excl_mode"]) setSel(I[k], s[k]);
    for (const [k, v] of Object.entries(st.cls)) clsSet(k, v);
    clsAuto = { ...st.auto }; map = { ...st.map };
    if (classRows.length) refreshClasses(clsTable.first);
  }

  // ---------- 시작 ----------
  const sec = await ctx.section();
  foldOpt.set(!!sec[FOLD_OPTIONS], false); foldCopy.set(!!sec[FOLD_COPY], false);
  await applySettings(sec, { fromStore: true });
  await loadMap();
  await refreshSubstLabel();
  await updateReopen();
  ctx.addExit("저장", async () => { await saveSettings(true); await saveMap(true); }, { auto: true });
  const history = new K.History(undoState, restoreState);
  off.push(K.bindUndo(ctx, history, { hint: "복사·배포한 파일은 되돌리지 않습니다", alive: () => root.isConnected }));

  // 일꾼의 로그·진행 이벤트(이 탭의 실행만)
  const mine = (p) => p.run === runName || p.run === clsRunName;
  off.push(await listen("drawing_path:log", (p) => { if (p.run === runName) log.append(p.text, p.level); else if (p.run === clsRunName) clsLog.append(p.text, p.level); }));
  off.push(await listen("drawing_path:progress", (p) => {
    if (!mine(p)) return;
    const text = `${p.i} / ${p.n} 행`;
    if (p.run === runName) bar.set(p.i / Math.max(p.n, 1), text); else clsBar.set(p.i / Math.max(p.n, 1), text);
  }));
  ctx.onDispose(() => { for (const f of off.splice(0)) { try { f(); } catch (e) { console.error(e); } } saveSettings(true); saveMap(true); });

  return { dispose() {}, __test: { values, run, runClassify, readClasses, openSubst, openExclusions, onDrop } };
}
