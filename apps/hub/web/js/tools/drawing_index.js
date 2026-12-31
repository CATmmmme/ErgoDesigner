// 도면 검색 — 화면 본체(W4). 원본: ui/tabs/drawing_index.py(DrawingSearchTab·RulesDialog·ResultTable)와 ui/dash.py(Drawer·FilterChip).
// 색인(행이 수십만 개일 수 있다)은 앱(Rust) 메모리에 한 벌만 있고 여기는 검색 결과 행·상태 글만 받는다. 규칙은 모두 `drawbom-core` drawing_index.
// 1.45.0(`9b0f8c2`): ① 입력칸 밖에서 친 글자는 검색어 칸으로(연속 검색) ② 여러 줄 붙여넣기 = 품번마다 검색 ③ 표 머리를 눌러 정렬. 규칙(붙여넣기 품번 가르기·품번별 검색·자연 정렬)은 모두 Rust(`drawing_index_{paste_terms,search_many,sort_order}`), 여기는 키·붙여넣기·표 그림만.
// 이 파일과 `css/tools/drawing_{path,index}.css`·`js/tools/drawing_path/kit.js`(공용 부품)·`crates/hub-plugin/src/tools/drawing_index.rs` 만 고친다(틀·공통 파일은 건드리지 않는다).
import { h, modalOpen, typing, isImeKeyEvent } from "../dom.js";
import { invoke, listen, pickFolder, shellOpen, copyText, labelsGet } from "../api.js";
import { openMenu, closeMenu } from "../menu.js";
import { info, confirmBox } from "../dialog.js";
import * as K from "./drawing_path/kit.js";
import { oneLine } from "../one_line.js";

const HINT = "대상 폴더는 읽기만 합니다. 새로 만들거나 지우지 않습니다.";                                    // 원본 HINT
const QUERY_HINT = "제품명, 업체, 경로로 찾습니다. 공백·쉼표로 여러 단어, 초성(ㅂㄹㅋ), %=아무 글자, 업체:이름, 경로:단어 (Ctrl+F)";
const DWG_QUERY_HINT = "DWG 파일 이름, 업체, 경로로 찾습니다. 공백·쉼표로 여러 단어, 초성(ㅂㄹㅋ), %=아무 글자, 업체:이름, 경로:단어 (Ctrl+F)";
const PATH_HINT = "경로 포함어 (선택)";
const DWG_LABEL = ".DWG 검색", DWG_FIRST_COL = "파일 이름";
const DWG_TIP = "켜면 폴더 대신 DWG 파일을 이름·경로로 찾습니다(더블클릭 = 열기). 경로색인 때 함께 모은 목록";
const COL_RESET_BUTTON = "칸 폭 기본값", COL_RESET_MENU = "칸 폭 기본값으로", COL_RESET_TIP = "제품명·업체·경로·루트·수정일 칸 폭을 처음 값으로 되돌립니다";
const DEBOUNCE_MS = 150;            // 입력 뒤 검색까지 — 원본 DEBOUNCE
const WATCH_MS = 2000;              // 색인 파일이 다른 창에서 바뀌었는지 보는 간격 — 원본 WATCH_SEC
const DRAWER_ROWS = 20;             // 상세 창에 자세히 보일 줄 수(나머지는 "외 n개") — 원본 DRAWER_ROWS
const OPEN_ASK_OVER = 10;           // 한 번에 이보다 많이 열면 먼저 묻는다 [사용자 2026-11-04]
const NARROW_PX = 560;              // 본문이 이보다 좁으면 상세 창이 목록을 대신한다 — 원본 theme.BODY_MIN_W_SPLIT
const DRAWER_DEFAULT = 340;
const FLASH_MS = 800;               // 새 행 강조 — 원본 RowFlash 0.8초
const DISTINCT = ["blue", "orange", "green", "purple", "red", "teal", "yellow", "pink"];   // 원본 dash.DISTINCT — 대상 폴더 색 순서
const FALLBACK_COLORS = { blue: "#3b82f6", orange: "#f97316", green: "#22c55e", purple: "#a855f7", red: "#ef4444", teal: "#14b8a6", yellow: "#eab308", pink: "#ec4899" };
const RULE_DEFS = [
  ["exclude_classes", "정확히 일치", "정확히 일치: 폴더 이름이 이 말과 '똑같으면' 그 폴더 안은 훑지 않습니다.\n예) '공용' → ...\\공용 은 건너뜀, ...\\공용자료 는 훑음"],
  ["exclude_keywords", "단어 포함", "단어 포함: 경로 어디든 이 말이 '들어 있으면' 그 폴더 안은 훑지 않습니다.\n예) '폐기' → '2023 폐기분', '폐기도면' 모두 건너뜀"],
];
const SERVER_LABEL = "'▶ 열기' 링크를 서버 주소로 — 연결된 드라이브(R: 등)를 \\\\서버\\공유 로 바꿔 넣는다(드라이브 문자가 다른 PC 에서도 열리게)";
const DATA_AT = [0, 1, 2, 3, 7];     // 표 열 → 결과 줄 자리(4 상태·5 품번 번호·6 종류는 열이 아니다)
const ROOT_COLS = [{ t: "대상 폴더", fr: 1, min: 120 }, { t: "상태", w: 70, min: 50 }, { t: "사유", w: 160, min: 60 }, { t: "행", w: 70, min: 40 }, { t: "훑은 폴더", w: 90, min: 60 }, { t: "접근 거부", w: 80, min: 60 }];

const comma = (n) => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, ",");
const sepWin = (p) => (/^[A-Za-z]:|^\\\\/.test(p) ? p.replace(/\//g, "\\") : p);
const display = (p) => sepWin(String(p ?? "").trim());                // 원본 widgets.display_path — 구분자 통일
const lvClass = (lv) => (lv === "warn" ? "warn" : lv === "error" ? "error" : lv === "ok" ? "ok" : "muted");

export async function build(parent, ctx) {
  const off = [];
  const root = h("div", { class: "t-drawing-path dp-root di-root" });
  const main = h("div", { class: "dp-scroll di-main" });   // 머리·검색칸·표·상세 창 — 창이 낮으면 여기만 스크롤하고 아래 줄은 늘 보인다
  root.append(main);
  parent.append(root);

  // ---------- 상태 ----------
  let roots = [];                           // 대상 폴더 목록(저장된 것)
  let rules = null, recent = [], texts = {}, auto = { check: 30, first: 10 }, autoLabel = "", limits = { view: 5000, export: 100000 };
  let dwgOn = false, panelOn = true;
  let status = null;                        // 색인 상태 한 벌(drawing_index_status)
  let result = { rows: [], total: 0, empty: true };
  let viewDwg = false;                      // 결과 표가 DWG 줄인가
  let loaded = false, scanning = false, autoRun = false, exporting = false;
  let disabled = new Set();                 // 끈 대상 폴더(칩)
  let chipSig = "";
  let colors = {};
  let searching = false, searchSeq = 0, previewSeq = 0, scanSeq = 0, runName = "";
  let newPaths = new Set(), flashTimer = null, lastSay = "";
  let sort = null;                          // { col, desc } | null — 표 머리 정렬(1.45.0). 탭이 있는 동안 새 검색에도 그대로, 저장 안 함
  let srcRows = [];                         // 받은 순서의 결과 줄(정렬 전) — result.rows 는 보이는 순서
  let batch = null;                         // 여러 품번(1.45.0) { shown: 검색어 칸 글자, terms, progress } — 칸 글자가 그대로일 때만 씀
  let fresh = false;                        // 결과를 연 뒤·붙여넣은 뒤 — 입력칸 밖에서 친 첫 글자로 검색어를 새로 시작(표를 누르면 이어 쓰기)
  let manyBusy = false, orderSeq = 0, manyInfo = { missing_key: "#9ca3af", capped_key: "#6b7280", export_wait: "", max: 500 };
  const owner = globalThis.crypto?.randomUUID?.() ?? `di-${Date.now()}-${Math.random().toString(36).slice(2)}`;   // 이 탭의 이름표 — 앱은 탭마다 '가장 새 검색'을 따로 센다(한 탭의 새 검색이 다른 탭의 검색을 멈추지 않게)
  let manyUsed = false;                     // 이 탭이 여러 품번 검색을 한 적이 있다 — 닫을 때 앱에 알린다
  const seqBase = Date.now() * 1000;        // 앱(Rust)의 '더 새 검색이 있으면 앞 검색을 멈춘다' 번호 — 화면을 다시 만들어도 줄지 않게 시각에서 시작
  let rootsModal = null;                    // { table } — 대상 폴더 창이 열려 있을 때
  let drawerWidth = ctx.mem.get("splits", "drawer", DRAWER_DEFAULT);
  let drawerSig = "", drawerOpen = false;
  const say = (text, level = "") => { lastSay = text; ctx.say(text, level); };

  // ---------- 화면 ----------
  const inpQuery = h("input", { class: "input di-query", type: "text", spellcheck: "false", autocomplete: "off", placeholder: QUERY_HINT, "aria-label": "검색어", title: QUERY_HINT });
  const btnRecent = K.btn("▾", () => openRecent(), "sq", { "aria-label": "최근 검색어", title: "최근 검색어", "data-act": "recent" });
  const inpPath = h("input", { class: "input di-path", type: "text", spellcheck: "false", autocomplete: "off", placeholder: PATH_HINT, "aria-label": "경로 포함어" });
  const btnClear = K.btn("지우기", () => clearQuery(), "", { "data-act": "clear" });
  const chkDwg = K.check(DWG_LABEL, { "data-key": "dwg", title: DWG_TIP });
  const btnCols = K.btn(COL_RESET_BUTTON, () => resetColumns(), "sm", { title: COL_RESET_TIP, "data-act": "cols" });
  const countEl = h("span", { class: "di-count muted", role: "status", text: "색인 읽는 중…" });
  const chkPanel = K.check("상세 패널", { "data-key": "panel", "data-quiet": "1", title: "끄면 줄을 골라도 오른쪽 상세 패널(미리보기·열기 단추)이 열리지 않습니다." });
  const topEl = h("div", { class: "di-top" }, inpQuery, btnRecent, inpPath, btnClear, chkDwg.el, btnCols, chkPanel.el);
  const chipsEl = h("div", { class: "di-chips", "aria-label": "대상 폴더 거르기" }, countEl);   // 건수 글 + 폴더 칩 한 줄
  main.append(topEl, chipsEl);
  oneLine(ctx, topEl, { fold: [btnCols, chkPanel.el, chkDwg.el, inpPath], root, title: "검색 더 보기" });
  const chipLine = oneLine(ctx, chipsEl, { fold: [], root, title: "다른 대상 폴더" });

  // 결과 표 + 상세 창
  const table = K.makeTable({
    cols: [{ t: "제품명", w: 240, min: 80, sort: true }, { t: "업체", w: 130, min: 60, sort: true }, { t: "경로", fr: 3, min: 80, sort: true }, { t: "루트", fr: 1, min: 80, sort: true }, { t: "수정일", w: 164, min: 60, sort: true }],
    multi: true, label: "검색 결과", cls: "di-table", onSort: (c) => sortClick(c),
    onSelect: () => selectionChanged(), onDouble: (i) => openRow(i), onContext: (i, e) => rowMenu(i, e),
    onResize: (w) => ctx.mem.set("columns", "result", w),
  });
  table.bodyEl.addEventListener("pointerdown", (e) => { if (e.target.closest(".dp-tr")) fresh = false; });   // 마우스로 줄을 누르면(클릭·끌기·우클릭) 다음 글자는 앞 검색어에 이어 쓴다 — 빈 곳·스크롤바는 아니다
  const saved = ctx.mem.get("columns", "result"); if (Array.isArray(saved) && saved.length) table.setWidths(saved);
  const drawerHead = h("div", { class: "di-dhead" }, h("b", { class: "di-dtitle", text: "" }), K.btn("✕", () => closeDrawer(true), "sm sq ghost", { "aria-label": "상세 패널 닫기", "data-act": "drawer-close" }));
  const drawerBtns = h("div", { class: "dp-actions" });
  const drawerPreview = h("div", { class: "di-preview" });
  const drawerRows = h("div", { class: "di-drows" });
  const drawer = h("aside", { class: "di-drawer", "aria-label": "상세 패널", hidden: true }, drawerHead, drawerBtns, drawerPreview, drawerRows);
  const vgrip = h("div", { class: "di-vgrip", title: "끌어서 상세 칸 폭 조절 · 두 번 누르면 기본값", role: "separator", "aria-orientation": "vertical", hidden: true });
  const body = h("div", { class: "di-body" }, table.el, vgrip, drawer);
  main.append(body);
  vgrip.addEventListener("pointerdown", (ev) => {
    ev.preventDefault();
    const x0 = ev.clientX, w0 = drawerWidth;
    const clamp = (v) => Math.max(220, Math.min(body.clientWidth - 240, v));
    K.trackDrag(ev, (e) => { drawerWidth = clamp(w0 - (e.clientX - x0)); layout(); }, () => ctx.mem.set("splits", "drawer", Math.round(drawerWidth)));
  });
  vgrip.addEventListener("dblclick", () => { drawerWidth = DRAWER_DEFAULT; layout(); ctx.mem.set("splits", "drawer", DRAWER_DEFAULT); });

  // 아래 줄
  const btnRun = K.btn("경로색인", () => startScan(false), "pri", { "data-act": "scan" });
  const btnStop = K.btn("취소", () => cancelScan(), "", { "data-act": "cancel", disabled: true });
  const btnExport = K.btn("엑셀로 내보내기", () => doExport(), "", { "data-act": "export", disabled: true });
  const btnXlsx = K.btn("엑셀 열기", () => openXlsx(), "", { "data-act": "xlsx", disabled: true });
  const indexText = h("div", { class: "di-index muted", text: "색인 읽는 중…" });
  const progText = h("div", { class: "di-progress", hidden: true });
  const bar = K.progressBar();
  const btnRoots = K.btn("대상 폴더…", () => openRoots(), "", { "data-act": "roots", title: HINT }), btnRules = K.btn("규칙 편집…", () => openRules(), "", { "data-act": "rules" });
  const actsEl = h("div", { class: "di-bar" }, btnRun, btnStop, btnRoots, btnRules, btnExport, btnXlsx);
  root.append(h("div", { class: "dp-foot di-foot" },
    actsEl,
    indexText, progText, bar.el));
  oneLine(ctx, actsEl, { fold: [btnRules, btnXlsx, btnRoots, btnExport, btnStop], root, title: "색인 더 보기" });
  bar.label.textContent = "";

  // ---------- 색 ----------
  async function loadColors() {
    try { const r = await labelsGet("drawing_index"); colors = Object.fromEntries((r.choices || []).filter((c) => DISTINCT.includes(c.key)).map((c) => [c.key, c.hex])); } catch { colors = {}; }
    for (const k of DISTINCT) colors[k] ||= FALLBACK_COLORS[k];
  }
  const colorOf = (root0, keys) => { const i = keys.indexOf(root0); return colors[DISTINCT[(i < 0 ? 0 : i) % DISTINCT.length]]; };   // 원본 dash.label_key

  // ---------- 상태·칩 ----------
  function renderStatus() {
    if (!status) return;
    indexText.textContent = status.text;
    indexText.className = "di-index " + lvClass(status.level);
    btnExport.disabled = !(status.rows > 0) || exporting;
    btnXlsx.disabled = !status.xlsx_exists;
    syncChips();
    if (rootsModal) rootsModal.fill();
  }

  function syncChips() {
    const chips = status?.chips || [];
    const keys = chips.map((c) => c.root);
    for (const r of [...disabled]) if (!keys.includes(r)) disabled.delete(r);
    const sig = JSON.stringify([chips, [...disabled]]);
    if (sig === chipSig) return;
    chipSig = sig;
    for (const b of chipsEl.querySelectorAll(".di-chip")) b.remove();
    const made = chips.map((c) => {
      const on = !disabled.has(c.root);
      const dot = h("i", { class: "di-dot" }); dot.style.setProperty("--c", colorOf(c.root, keys));
      const b = h("button", { type: "button", class: "di-chip" + (on ? " on" : ""), "aria-pressed": String(on), title: display(c.root) + (c.skipped ? `\n건너뜀: ${c.skipped}` : ""), "data-root": c.root }, dot, h("span", { text: c.label }));
      b.addEventListener("click", () => setRootFilter(c.root, disabled.has(c.root)));
      return b;
    });
    countEl.after(...made);
    chipLine.setFold(made.reverse());
  }

  async function refreshStatus() {
    try { status = await invoke("drawing_index_status", { roots, dwg_on: dwgOn }); } catch (e) { say(`색인 상태를 읽지 못했습니다: ${e}`, "error"); return; }
    renderStatus();
  }

  function setRootFilter(root0, on) { if (on) disabled.delete(root0); else disabled.add(root0); chipSig = ""; syncChips(); runSearch(); }

  // ---------- 검색 ----------
  const query = () => [inpQuery.value, inpPath.value];
  let dirtyTimer = null;
  const changed = () => { clearTimeout(dirtyTimer); dirtyTimer = setTimeout(runSearch, DEBOUNCE_MS); };
  inpQuery.addEventListener("input", () => { if (!manyActive()) fresh = false; changed(); }); inpPath.addEventListener("input", changed);

  function dwgLook() {
    table.setHeader(0, dwgOn ? DWG_FIRST_COL : "제품명");
    inpQuery.placeholder = dwgOn ? DWG_QUERY_HINT : QUERY_HINT; inpQuery.title = inpQuery.placeholder;
  }

  const manyActive = () => !!batch && inpQuery.value === batch.shown;

  async function runSearch() {
    clearTimeout(dirtyTimer);
    if (!loaded) return null;
    const my = ++searchSeq;
    const [q, pq] = query();
    if (manyActive()) return runMany(my, batch, pq);
    if (manyBusy) { manyBusy = false; stopMany(my); }       // 하던 여러 품번 검색은 버린다
    let r;
    try { r = await invoke("drawing_index_search", { args: { query: q, path_query: pq, dwg: dwgOn, disabled: [...disabled] } }); } catch (e) { say(`검색하지 못했습니다: ${e}`, "error"); return null; }
    if (my !== searchSeq) return null;        // 더 새 검색이 있다
    if (!(await present(r, my, false))) return null;
    return finish(r);
  }

  // 여러 품번 — 앱(작업 스레드)이 품번마다 같은 규칙으로 찾는다. 그동안 표는 비우고 건수 줄에 '품번 검색 중 N/총수'(이벤트)
  async function runMany(my, many, pq) {
    manyBusy = true; manyUsed = true;
    const prevCount = countEl.textContent;
    srcRows = []; result = { rows: [], total: 0, empty: false, dwg: dwgOn }; viewDwg = dwgOn;
    closeDrawer(false); previewSeq++;
    table.setRows([]);
    countEl.textContent = many.progress;
    let r;
    try { r = await invoke("drawing_index_search_many", { args: { terms: many.terms, path_query: pq, dwg: dwgOn, disabled: [...disabled], seq: seqBase + my, owner } }); }
    catch (e) { if (my === searchSeq) { manyBusy = false; countEl.textContent = prevCount; say(`검색하지 못했습니다: ${e}`, "error"); } return null; }
    if (my !== searchSeq) return null;        // 더 새 검색이 이어받는다
    if (r.cancelled) { manyBusy = false; countEl.textContent = prevCount; return null; }   // 앱이 낡은 검색이라며 멈췄는데 화면은 아직 이 검색이 가장 새롭다 — 찾는 중 표시를 풀고 건수 줄을 되돌린다
    manyBusy = false;
    if (!(await present(r, my, true))) return null;
    return finish(r);
  }
  const stopMany = (my) => invoke("drawing_index_search_many", { args: { terms: [], path_query: "", dwg: dwgOn, disabled: [], seq: seqBase + my, owner } }).catch(() => {});   // 더 큰 번호를 보내 앞 검색을 멈춘다

  // 결과를 표에 — 정렬 중이면 정렬해서(순서는 앱이 정한다), 이전 검색의 줄은 지운다
  async function present(r, my, many) {
    const rows = r.rows;
    let order = null;
    if (sort && rows.length > 1) {
      order = await orderOf(rows, many);
      if (my !== searchSeq) return false;
    }
    srcRows = rows; result = { ...r, rows: order ? order.map((i) => rows[i]) : rows }; viewDwg = !!r.dwg;
    closeDrawer(false); previewSeq++;
    paint();
    searching = true;
    const first = result.rows.findIndex((x) => !x[6]);
    if (first >= 0) table.select(first, { silent: true });
    searching = false;
    applyFlash();
    return true;
  }
  function finish(r) {
    countEl.textContent = r.count_text;
    if (!r.empty && lastSay === texts.ready) say("");
    else if (r.empty && !lastSay && status && status.text !== texts.no_index) say(texts.ready);
    return r;
  }
  function paint() {
    const keys = (status?.chips || []).map((c) => c.root);
    const rows = result.rows;
    const tint = (x) => (x[6] === "missing" ? manyInfo.missing_key : x[6] === "capped" ? manyInfo.capped_key : colorOf(x[3], keys));   // 못 찾음·상한 생략 줄은 회색 띠(폴더 라벨 색과 안 겹침)
    table.setRows(rows.map((x) => DATA_AT.map((k) => x[k])), rows.map((x) => x[4]), rows, rows.map(tint));
    table.setSort(sort ? sort.col : null, !!sort?.desc);
  }

  // ---------- 표 머리 정렬(1.45.0): 오름 → 내림 → 원래, 숫자는 크기 순·대소문자 무시(앱 `sort_order`), 여러 품번은 품번 묶음 안에서만 ----------
  const orderOf = (rows, many) => invoke("drawing_index_sort_order", { values: rows.map((x) => String(x[DATA_AT[sort.col]] ?? "")), desc: sort.desc, groups: many ? rows.map((x) => x[5]) : null })
    .catch((e) => { say(`정렬하지 못했습니다: ${e}`, "error"); return null; });
  async function sortClick(col) {
    sort = !sort || sort.col !== col ? { col, desc: false } : !sort.desc ? { col, desc: true } : null;
    table.setSort(sort ? sort.col : null, !!sort?.desc);
    await reorder();
  }
  // 지금 정렬을 지금 결과 줄에 맞춘다 — 앱 답이 오는 사이 새 결과가 놓였으면(`srcRows` 가 바뀜) 그 결과로 다시 한다
  async function reorder() {
    const my = ++orderSeq;
    for (;;) {
      const rows = srcRows, mine = searchSeq;
      const order = sort && rows.length > 1 ? await orderOf(rows, rows.some((x) => x[5] != null)) : null;
      if (my !== orderSeq || mine !== searchSeq || manyBusy) return;          // 그 사이 더 새 정렬·검색이 있다
      if (rows !== srcRows) continue;
      const picked = table.selected.map((i) => result.rows[i]), anchor = table.anchor != null ? result.rows[table.anchor] : null;
      result = { ...result, rows: order ? order.map((i) => rows[i]) : rows };
      paint();
      const at = new Map(result.rows.map((x, i) => [x, i]));                   // 고른 줄·기준 줄·새 폴더 깜박임은 같은 줄을 따라간다
      table.setSelection(picked.map((x) => at.get(x)).filter((i) => i != null), anchor ? at.get(anchor) ?? null : null);
      if (newPaths.size) r_flash();
      const k = table.selected[0]; if (k != null) table.bodyEl.children[k]?.scrollIntoView({ block: "nearest" });
      return;
    }
  }

  function applyFlash() {
    clearTimeout(flashTimer);
    if (!newPaths.size) return;
    r_flash();
    flashTimer = setTimeout(() => { newPaths = new Set(); table.el.querySelectorAll(".flash").forEach((n) => n.classList.remove("flash")); }, FLASH_MS);
  }
  function r_flash() { result.rows.forEach((r, i) => { if (newPaths.has(r[2])) table.tag(i, "flash"); }); }

  function setQuery(text = "", path = null, now = true) { fresh = false; inpQuery.value = text; if (path != null) inpPath.value = path; if (now) runSearch(); else changed(); }
  function clearQuery() { setQuery("", ""); inpQuery.focus(); }
  function openRecent() {
    openMenu(btnRecent, recent.length ? recent.map((t) => ({ text: t, onClick: () => { setQuery(t); inpQuery.focus(); } })) : [{ text: "최근 검색어가 없습니다", disabled: true }]);
  }
  async function rememberQuery() {
    const q = inpQuery.value.split(/\s+/).filter(Boolean).join(" ");
    if (!q || manyActive()) return;           // 여러 품번 칸 글자는 최근 검색어에 넣지 않는다
    try { recent = await invoke("drawing_index_recent_add", { query: q }); } catch { /* 최근 검색어는 덤 — 실패해도 열기는 한다 */ }
  }

  function resetColumns() { table.resetWidths(); ctx.mem.set("columns", "result", []); }

  // ---------- 상세 창 ----------
  const selectedRows = () => table.selected.map((i) => result.rows[i]).filter((r) => r && !r[6]);

  function layout() {
    const avail = body.clientWidth || 0;
    const narrow = avail > 0 && avail < NARROW_PX;
    body.classList.toggle("narrow", narrow);
    body.classList.toggle("open", drawerOpen);
    drawer.hidden = !drawerOpen;
    vgrip.hidden = !(drawerOpen && !narrow);
    if (drawerOpen && !narrow) {
      const w = Math.max(220, Math.min(drawerWidth, Math.max(220, avail - 240)));
      drawer.style.setProperty("--dw", w + "px");
    } else drawer.style.removeProperty("--dw");
  }
  const ro = new ResizeObserver(() => layout()); ro.observe(body); off.push(() => ro.disconnect());

  function closeDrawer(restore) {
    if (!drawerOpen) return false;
    drawerOpen = false; drawerSig = ""; previewSeq++;
    drawerPreview.replaceChildren();
    layout();
    if (restore) inpQuery.focus();
    return true;
  }

  async function selectionChanged() {
    if (searching) return;
    const rows = selectedRows();
    const sig = rows.map((r) => r[2]).join("\u0001");
    if (drawerOpen && sig === drawerSig) return;
    const sameFirst = !!rows.length && drawerOpen && drawerSig.split("\u0001")[0] === sig.split("\u0001")[0];
    drawerSig = sig;
    if (!rows.length || !panelOn) { closeDrawer(false); return; }
    const my = ++previewSeq;
    if (!sameFirst) drawerPreview.replaceChildren(h("div", { class: "dp-muted", text: "미리보기 읽는 중…" }));
    const title = await invoke("drawing_index_drawer_title", { rows: rows.map((r) => r.slice(0, 4)) });
    drawerHead.querySelector(".di-dtitle").textContent = title;
    const mk = (label, fn, attr) => K.btn(label, fn, "", { "data-act": attr });
    drawerBtns.replaceChildren(mk("열기", () => openSelected(false), "d-open"), mk("폴더 열기", () => openSelected(true), "d-parent"), mk("파일 복사", () => copyFiles(), "d-copyfile"), mk("경로 복사", () => copyPaths(), "d-copypath"));
    const kids = [];
    for (const r of rows.slice(0, DRAWER_ROWS)) {
      kids.push(h("hr"));
      for (const [label, value, mono] of [["이름", r[0]], ["업체", r[1] || "-"], ...(r[7] ? [["수정일", r[7]]] : []), ["대상 폴더", r[3], true], ["경로", r[2], true]]) kids.push(h("div", { class: "di-dline" + (mono ? " mono" : ""), text: `${label}: ${mono ? display(value) : value}` }));
    }
    if (rows.length > DRAWER_ROWS) kids.push(h("div", { class: "dp-muted", text: `외 ${rows.length - DRAWER_ROWS}개` }));
    drawerRows.replaceChildren(...kids);
    drawerOpen = true; layout();
    if (!sameFirst) loadPreview(rows[0][2], !viewDwg, my);
  }

  async function loadPreview(path, folder, my) {
    let imgs = [];
    try { imgs = await invoke("drawing_index_preview", { path, folder }); } catch { imgs = []; }
    if (my !== previewSeq || !drawerOpen) return;
    if (!imgs.length) { drawerPreview.replaceChildren(h("div", { class: "dp-muted", text: "미리보기 없음" })); return; }
    drawerPreview.replaceChildren(...imgs.flatMap((im) => [...(folder ? [h("div", { class: "di-pname", text: im.name })] : []), h("img", { class: "di-pimg" + (folder ? " small" : ""), src: "data:image/png;base64," + im.png, alt: im.name, width: im.w, height: im.h })]));
  }

  function setPanel(on) {
    panelOn = on;
    invoke("drawing_index_flag", { key: "detail_panel", on }).catch((e) => say(`상세 패널 설정을 저장하지 못했습니다: ${e}`, "error"));
    drawerSig = ""; selectionChanged();
  }
  chkPanel.input.addEventListener("change", () => setPanel(chkPanel.input.checked));

  async function setDwg(on, save = true) {
    on = !!on; chkDwg.input.checked = on;
    if (on === dwgOn) return;
    dwgOn = on;
    if (save) invoke("drawing_index_flag", { key: "dwg_search", on }).catch(() => {});
    dwgLook(); await refreshStatus(); await runSearch();
  }
  chkDwg.input.addEventListener("change", () => setDwg(chkDwg.input.checked));

  // ---------- 열기·복사 ----------
  // 폴더는 맨 앞 탐색기 창에 탭으로(같은 폴더 탭이 있으면 그 탭, [폴더 열기]면 그 항목을 고름) — 안 되면 새 창(1.44.0). 줄마다 차례로.
  async function showFolder(path, select) {
    try { for (const m of (await invoke("drawing_index_show_folder", { path, select })).log) say(m, "warn"); return true; } catch (e) { await info("열기 실패", `${display(path)} (${e})`, "error"); return false; }
  }
  async function openPaths(rows, parent) {
    if (!rows.length) return false;
    fresh = true;                            // 연 뒤 치는 첫 글자는 새 검색어(1.45.0)
    await rememberQuery();
    const isFile = viewDwg && !parent;
    const what = isFile ? "파일" : "폴더";
    const targets = await invoke("drawing_index_open_plan", { paths: rows.map((r) => r[2]), parent });   // [{folder, select}] — 같은 곳은 한 번(1.44.0)
    if (targets.length > OPEN_ASK_OVER && !(await confirmBox("여러 개 열기", `${targets.length}개를 한꺼번에 엽니다. 계속할까요?`, "계속"))) return true;
    const miss = [];
    for (const { folder: p, select } of targets) {
      let t = null;
      try { t = await invoke("drawing_index_open_target", { path: p, is_file: isFile }); } catch (e) { miss.push(`${display(p)} (${e})`); continue; }
      if (t) { if (await (isFile ? shellOpen(t) : showFolder(t, select))) say(`여는 중: ${display(t)}`, "ok"); } else miss.push(display(p));
    }
    if (miss.length === 1 && targets.length === 1) await info(`${what} 없음`, `${what}을 찾지 못했습니다 — 옮겨졌거나 지워졌을 수 있습니다. [경로색인] 을 권합니다.\n${miss[0]}`, "warn");
    else if (miss.length) await info(`${what} 없음`, `${miss.length}개를 열지 못했습니다 — 옮겨졌거나 지워졌을 수 있습니다. [경로색인] 을 권합니다.\n${miss.slice(0, 10).join("\n")}${miss.length > 10 ? `\n외 ${miss.length - 10}개` : ""}`, "warn");
    return true;
  }
  const openRow = (i) => { const r = result.rows[i]; return r && !r[6] ? openPaths([r], false) : false; };   // 못 찾은 품번 줄은 열 것이 없다
  const openSelected = (parent) => openPaths(selectedRows(), parent);
  function copyPaths() { const rows = selectedRows(); if (rows.length) copyText(rows.map((r) => display(r[2])).join("\r\n")).then((ok) => ok && say(`경로 ${rows.length}개를 복사했습니다.`, "ok")); return rows.length; }
  function copyNames() { const rows = selectedRows(); if (rows.length) copyText(rows.map((r) => r[0]).join("\r\n")).then((ok) => ok && say(`${viewDwg ? DWG_FIRST_COL : "제품명"} ${rows.length}개를 복사했습니다.`, "ok")); return rows.length; }
  async function copyFiles() {
    const rows = selectedRows(); if (!rows.length) return 0;
    const what = viewDwg ? "파일" : "폴더";
    try { await invoke("drawing_index_copy_files", { paths: rows.map((r) => display(r[2])) }); say(`${what} ${rows.length}개를 복사했습니다 — 탐색기에 붙여넣으세요.`, "ok"); } catch (e) { say(`${what} 복사 실패 — ${e}`, "error"); }
    return rows.length;
  }

  function rowMenu(i, e) {
    if (!selectedRows().length) return;      // 못 찾은 품번 줄만 골랐으면 메뉴에 올릴 것이 없다
    const n = table.selected.length, many = n > 1 ? ` (${n}개)` : "", dwg = viewDwg;
    const run = (fn) => () => { closeDrawer(false); fn(); };
    openMenu({ x: e.clientX, y: e.clientY }, [
      { text: `${dwg ? "열기" : "폴더 열기"}${many}`, hint: "Enter", onClick: run(() => openSelected(false)) },
      { text: `${dwg ? "폴더 열기" : "상위 폴더 열기"}${many}`, onClick: run(() => openSelected(true)) },
      "-",
      { text: `${dwg ? "파일" : "폴더"} 복사${many}`, hint: "Ctrl+C", onClick: run(() => copyFiles()) },
      { text: `경로 복사${many}`, hint: "Ctrl+Shift+C", onClick: run(() => copyPaths()) },
      { text: `${dwg ? DWG_FIRST_COL : "제품명"} 복사${many}`, onClick: run(() => copyNames()) },
      "-",
      { text: COL_RESET_MENU, onClick: () => resetColumns() },
    ]);
  }

  // ---------- 키보드(이 탭이 앞이고 대화 상자가 없을 때만) ----------
  const onKey = (e) => {
    if (!root.isConnected || !ctx.visible() || modalOpen() || document.querySelector(".menu")) return;
    if (isImeKeyEvent(e)) return;
    const k = e.key, ctrl = e.ctrlKey || e.metaKey;
    if (ctrl && !e.altKey && k.toLowerCase() === "f") { e.preventDefault(); inpQuery.focus(); inpQuery.select(); return; }
    if (k === "Escape") { if (!closeDrawer(true)) clearQuery(); e.preventDefault(); return; }
    if (k === "ArrowUp" || k === "ArrowDown") { const a = document.activeElement; if (a && a !== document.body && (!root.contains(a) || a.tagName === "SELECT")) return; e.preventDefault(); table.move(k === "ArrowUp" ? -1 : 1); return; }
    if ((k === "Enter" || k === "NumpadEnter") && !e.target.closest?.("button, select, input[type=checkbox], .dp-hc") && root.contains(document.activeElement)) { if (selectedRows().length) { e.preventDefault(); openSelected(false); } return; }
    if (ctrl && !e.altKey && k.toLowerCase() === "c") {
      const a = document.activeElement;
      if (a && (a === inpQuery || a === inpPath) || typing(document.activeElement, { textOnly: true }) || !table.selected.length) return;   // 입력칸의 Ctrl+C 는 글자 복사
      e.preventDefault(); if (e.shiftKey) copyPaths(); else copyFiles();    // Ctrl+C = 파일 자체, Ctrl+Shift+C = 경로 글자 [사용자 2026-11-04]
    }
  };
  document.addEventListener("keydown", onKey); off.push(() => document.removeEventListener("keydown", onKey));

  // ---------- 연속 검색(1.45.0) — 입력칸 밖에서 친 글자(한글 조합 시작 포함)·붙여넣기는 검색어 칸으로 ----------
  const quiet = () => !root.isConnected || !ctx.visible() || modalOpen() || !!document.querySelector(".menu");
  const inField = (a) => typing(a, { textOnly: true }) || a?.tagName === "SELECT" || !!a?.isContentEditable;   // 글자를 받는 칸 — 체크칸·단추는 아니다
  const toEnd = () => { const n = inpQuery.value.length; inpQuery.setSelectionRange(n, n); };
  const onType = (e) => {
    if (e.defaultPrevented || quiet() || e.ctrlKey || e.altKey || e.metaKey) return;
    const a = document.activeElement;
    if (inField(a)) return;                                  // 어느 글자 입력칸이든 그 칸이 받는다
    if (!isImeKeyEvent(e) && e.key.length !== 1) return;     // 글자·한글 조합 시작만(Tab·화살표·F키 같은 것은 그대로)
    if (e.key === " " && a?.closest?.("button, input, [role=button], .dp-hc, label")) return;   // 단추·머리를 누르는 Space 는 글자가 아니다
    if (fresh || manyActive()) { batch = manyActive() ? null : batch; inpQuery.value = ""; }   // 연 뒤·여러 품번 중 첫 글자 = 새 검색어
    inpQuery.focus(); toEnd();                                // 글자는 이 키 입력이 끝나며 칸이 받는다
  };
  document.addEventListener("keydown", onType); off.push(() => document.removeEventListener("keydown", onType));

  // 붙여넣기 — 칸 밖: 한 줄은 검색어를 바꾸고(첫 열), 두 줄 이상은 품번마다 검색. 검색어 칸 안: 두 줄 이상·탭이 든 글만 가로채고 나머지는 칸의 보통 붙여넣기
  const onPaste = (e) => {
    if (quiet()) return;
    const a = document.activeElement;
    if (inField(a) && a !== inpQuery) return;                // 다른 칸의 붙여넣기는 그 칸 몫(체크칸·단추는 칸이 아니다)
    const text = e.clipboardData?.getData("text/plain") ?? "";
    const many = text.trim().split(/\r\n|\r|\n/).length >= 2;
    if (a === inpQuery && !many && !text.includes("\t")) return;
    e.preventDefault();
    pasteText(text, many);
  };
  document.addEventListener("paste", onPaste); off.push(() => document.removeEventListener("paste", onPaste));
  async function pasteText(text, many) {
    let r;
    try { r = await invoke("drawing_index_paste_terms", { text }); } catch (e) { say(`붙여 넣지 못했습니다: ${e}`, "error"); return; }
    if (!r.terms.length) {                                   // 줄마다 첫 열을 품번으로 봐서 하나도 없다
      if (many) say(r.notice, "warn");
      else if (document.activeElement === inpQuery) { inpQuery.setRangeText(text, inpQuery.selectionStart, inpQuery.selectionEnd, "end"); inpQuery.dispatchEvent(new Event("input")); }
      return;
    }
    if (many) {
      batch = { shown: r.query, terms: r.terms, progress: r.progress };
      inpQuery.value = r.query;
      if (r.notice) say(r.notice, "warn");
      fresh = true; table.focus();                           // 칸을 빠져나온다 — 다음에 치는 글자는 새 검색어
    } else { fresh = false; inpQuery.value = r.terms[0]; inpQuery.focus(); toEnd(); }
    runSearch();
  }
  // 품번 검색 진행 — 앱이 품번마다(50ms 에 한 번쯤) 알린다
  off.push(await listen("drawing_index:many", (p) => { if (manyBusy && p.seq === seqBase + searchSeq) countEl.textContent = p.text; }));

  // ---------- 대상 폴더 ----------
  const rootEd = K.listEditor({ items: [], column: "대상 폴더", labels: ["폴더 추가…", "선택 삭제", "위로", "아래로"], label: "대상 폴더 목록", height: 150, onAdd: () => browseRoot(), onChange: (items) => rootsChanged(items) });
  async function rootsChanged(items) {
    roots = [...items];
    try { roots = await invoke("drawing_index_roots_save", { roots }); } catch (e) { say(`대상 폴더를 기억하지 못했습니다: ${e}`, "warn"); }
    await refreshStatus();
  }
  async function addRoots(paths) {
    const r = await invoke("drawing_index_roots_add", { roots, add: paths });
    if (r.added) { rootEd.set(r.roots); await rootsChanged(r.roots); }
    return r;
  }
  async function browseRoot() {
    const cur = rootEd.table.first;
    const p = await pickFolder({ title: "대상 폴더 고르기", initial: (cur != null ? roots[cur] : roots[roots.length - 1]) || undefined });
    if (!p) return;
    const r = await addRoots([p]);
    if (!r.added) say(`이미 목록에 있습니다: ${p}`, "warn");
  }

  function openRoots() {
    const inp = h("input", { class: "input", type: "text", spellcheck: "false", placeholder: "경로를 붙여 넣고 [입력 추가] 또는 Enter", "aria-label": "대상 폴더 경로 입력", "data-enter": "own" });
    const addTyped = async () => {
      const v = inp.value.trim().replace(/^"+|"+$/g, ""); if (!v) return;
      const r = await addRoots([v]);
      if (r.added) inp.value = ""; else say(`이미 목록에 있습니다: ${v}`, "warn");
    };
    inp.addEventListener("keydown", (e) => { if (isImeKeyEvent(e)) return; if (e.key === "Enter") { e.preventDefault(); e.stopPropagation(); addTyped(); } });
    const tbl = K.makeTable({ cols: ROOT_COLS, label: "대상 폴더별 결과", cls: "di-roots-table" });
    const fill = () => { const rr = status?.root_rows || []; tbl.setRows(rr.map((r) => r.cells.map((c) => (c == null ? "" : String(c)))), rr.map((r) => r.status)); };
    fill();
    rootEd.table.el.style.height = "150px";
    const m = K.modal({
      title: "대상 폴더 — 훑을 폴더 목록 · 지난 훑기 결과", wide: true, cls: "di-rootsdlg",
      body: h("div", { class: "col" }, K.muted(HINT + " 폴더를 창에 끌어놓아도 추가됩니다.", "dp-wrap"), rootEd.el, h("div", { class: "dp-pathrow" }, inp, K.btn("입력 추가", addTyped, "", { "data-act": "add-typed" })), K.section("대상 폴더별 결과 (지금 색인)"), tbl.el),
      buttons: [{ text: "경로색인", pri: true, attrs: { "data-act": "scan-close" }, onClick: (close) => { close(); startScan(false); } }, { text: "닫기" }],
      onClose: () => { rootsModal = null; },
    });
    rootsModal = { fill, close: m.close };
    return m;
  }

  // ---------- 끌어놓기 ----------
  async function onDrop(paths) {
    const c = await invoke("drawing_index_classify_paths", { paths });
    if (!c.dir.length) { say("도면 검색에는 폴더를 끌어놓으세요(대상 폴더 목록에 추가됩니다)", "warn"); return; }
    const r = await addRoots(c.dir);
    let msg = `대상 폴더 ${r.added}개 추가`;
    if (r.added < c.dir.length) msg += ` · 이미 있음 ${c.dir.length - r.added}개`;
    if (paths.length > c.dir.length) msg += ` · 폴더가 아닌 것 ${paths.length - c.dir.length}개는 건너뜀`;
    if (r.added) msg += " — [경로색인] 을 누르면 검색 목록에 들어갑니다";
    say(msg, r.added ? "ok" : "warn");
  }
  // 틀(app.js)이 앱의 `tauri://drag-drop`(dragDropEnabled)을 `drawbom:drop` 으로 넘겨 준다 — 웹의 HTML5 drop 은 앱이 가로채 오지 않는다
  const onDropEvt = (e) => { if (ctx.visible()) onDrop(e.detail.paths); };
  window.addEventListener("drawbom:drop", onDropEvt); off.push(() => window.removeEventListener("drawbom:drop", onDropEvt));

  // ---------- 규칙 ----------
  function openRules() {
    const lists = K.ruleLists(RULE_DEFS, { exclude_classes: rules.exclude_classes, exclude_keywords: rules.exclude_keywords });
    const inView = h("input", { class: "input", type: "text", value: String(rules.max_results_view), "aria-label": "결과 표 최대 행 수", "data-key": "max_view", style: { width: "90px" } });
    const inStale = h("input", { class: "input", type: "text", value: String(rules.stale_days), "aria-label": "경로색인 권장 일수", "data-key": "stale", style: { width: "70px" } });
    const chkAuto = K.check(autoLabel, { "data-key": "auto" }); chkAuto.input.checked = !!rules.auto_index;
    const chkServer = K.check(SERVER_LABEL, { "data-key": "server" }); chkServer.input.checked = !!rules.link_to_server;
    const inMax = h("input", { class: "input", type: "text", value: String(rules.max_results), "aria-label": "결과 행 상한", "data-key": "max_results", style: { width: "90px" } });
    K.modal({
      title: "규칙 편집 — 훑기 규칙 · 검색 · 엑셀 내보내기", wide: true, cls: "di-rulesdlg",
      body: h("div", { class: "col" }, lists.el,
        K.section("검색"), K.flow(h("span", { text: `결과 표 최대 행 수 (1~${comma(limits.view)})` }), inView, h("span", { text: "경로색인 권장 (일, 0 = 안 봄)" }), inStale), chkAuto.el,
        K.section("엑셀 내보내기"), chkServer.el, K.flow(h("span", { text: `결과 행 상한 (검색 시트에 미리 채울 줄 수, 1~${comma(limits.export)})` }), inMax)),
      buttons: [{ text: "저장", pri: true, attrs: { "data-act": "save" }, onClick: async (close) => {
        const v = lists.values();
        try {
          const saved2 = await invoke("drawing_index_rules_save", { values: { exclude_classes: v.exclude_classes, exclude_keywords: v.exclude_keywords, link_to_server: chkServer.input.checked, max_results: inMax.value, max_results_view: inView.value, stale_days: inStale.value, auto_index: chkAuto.input.checked } });
          close(); rules = saved2; await refreshStatus(); await runSearch(); say("규칙을 저장했습니다.", "ok");
        } catch (e) { close(); say(`규칙을 저장하지 못했습니다: ${e}`, "error"); }
      } }, { text: "닫기" }],
    });
  }

  // ---------- 경로색인 ----------
  function scanButtons(on) { btnRun.disabled = on; btnStop.disabled = !on; }
  function setProgress(text) { progText.textContent = text || ""; progText.hidden = !text; }

  async function startScan(isAuto) {
    if (scanning) return;
    if (!roots.length) { if (isAuto) return; openRoots(); say(texts.empty, "warn"); return; }
    scanning = true; autoRun = !!isAuto; scanButtons(true);
    setProgress("훑은 폴더 0, 찾은 제품 0");
    const what = isAuto ? "자동 경로색인" : "경로색인";
    bar.pulse(`${what} 중… (이전 색인으로 계속 검색할 수 있습니다)`); say(`${what} 중…`);
    const mine = runName = `${ctx.id}:scan:${++scanSeq}`;
    try {
      const r = await invoke("drawing_index_scan", { run: mine, auto: !!isAuto });
      scanning = false; scanButtons(false);
      if (r.cancelled) { bar.stop(""); setProgress(r.text); say("취소됨", "warn"); return; }
      newPaths = new Set(r.new_paths || []);
      bar.stop("");
      setProgress(r.text);
      await refreshStatus(); await runSearch();
      if (r.skipped) say(`${what} 완료 — 대상 폴더 ${r.skipped}개 건너뜀`, "warn"); else say(`${what} 완료 — ${comma(r.rows)}건`, "ok");
    } catch (e) {
      scanning = false; scanButtons(false); bar.stop("");
      const msg = String(e);
      setProgress("오류: " + msg);
      if (isAuto) { const first = msg.trim().split("\n")[0]; say("자동 경로색인 못 함" + (first ? ": " + first : ""), "warn"); return; }
      say("오류", "error"); await info("오류", msg, "error");
    }
  }
  async function cancelScan() { if (scanning) { await invoke("drawing_index_cancel", { run: runName }); say("취소하는 중…"); } }

  off.push(await listen("drawing_index:progress", (p) => { if (p.run === runName && scanning) setProgress(p.text); }));

  // ---------- 엑셀 ----------
  async function doExport() {
    if (exporting) return;
    if (manyBusy) { say(manyInfo.export_wait, "warn"); return; }
    if (!status || !(status.rows > 0)) { await info("확인", "내보낼 색인이 없습니다 — 먼저 [경로색인] 을 하세요.", "warn"); return; }
    exporting = true; btnExport.disabled = true; say("엑셀 만드는 중…");
    try {
      const r = await invoke("drawing_index_export", { found: foundRows() });
      say(`엑셀로 내보냈습니다(${comma(r.rows)}건): ${display(r.path)}` + (r.backup ? " — 손으로 만든 이전 파일은 사본으로 남김" : ""), "ok");
    } catch (e) { say("엑셀 내보내기 실패", "error"); await info("엑셀 내보내기", String(e), "error"); }
    exporting = false; await refreshStatus();
  }
  // 여러 품번 검색 중이면 엑셀 '품번 검색' 시트 — 표에 보이는 순서, 줄 앞에 검색 품번(원본 `found_rows`)
  function foundRows() {
    if (!manyActive() || !result.rows.length) return null;
    return { head: ["검색 품번", ...table.headers.slice(0, 4)], rows: result.rows.map((r) => [batch.terms[r[5]] ?? "", r[0], r[1], display(r[2]), display(r[3])]) };
  }
  async function openXlsx() { if (status?.xlsx_exists) await shellOpen(status.xlsx); }

  // ---------- 되돌리기(원본 1.6.1) — 검색어·경로 포함어·대상 폴더 목록·규칙. 경로색인·내보내기(파일)는 빼고 안내만 ----------
  const undoState = () => ({ query: query(), batch: manyActive() ? { shown: batch.shown, terms: [...batch.terms], progress: batch.progress } : null, roots: [...roots], rules: rules ? { ...rules } : null });
  async function restoreState(st) {
    if (JSON.stringify(st.roots) !== JSON.stringify(roots)) { rootEd.set(st.roots); await rootsChanged(st.roots); }
    if (st.rules && JSON.stringify(st.rules) !== JSON.stringify(rules)) {
      try { rules = await invoke("drawing_index_rules_save", { values: st.rules }); await refreshStatus(); await runSearch(); say("규칙을 저장했습니다.", "ok"); } catch (e) { say(`규칙을 저장하지 못했습니다: ${e}`, "error"); }
    }
    fresh = false;                           // 검색어를 되돌렸으니 이어 쓴다(원본 set_query)
    const [q, pq] = query(), cur = undoState().batch;
    if (st.query[0] !== q || st.query[1] !== pq || JSON.stringify(st.batch ?? null) !== JSON.stringify(cur)) {
      if (st.batch) batch = { ...st.batch, terms: [...st.batch.terms] };   // 여러 품번 — 그 묶음으로 다시 찾는다(같은 개수의 다른 묶음과 구분)
      setQuery(st.query[0], st.query[1]);
    }
  }
  let history = null;

  // ---------- 시작: 화면을 먼저 세우고 색인은 뒤에서 읽는다(큰 색인은 몇 초) ----------
  const sec = await ctx.section();
  if (sec.last_query || sec.last_path) { inpQuery.value = String(sec.last_query || ""); inpPath.value = String(sec.last_path || ""); }
  await loadColors();
  const saveQuery = () => ctx.save({ last_query: manyActive() ? "" : inpQuery.value, last_path: inpPath.value }).catch((e) => say(`설정을 저장하지 못했습니다: ${e}`, "error"));
  ctx.addExit("저장", async () => { await ctx.save({ last_query: manyActive() ? "" : inpQuery.value, last_path: inpPath.value }); }, { auto: true });
  ctx.addExit("경로색인 중지", async () => { if (scanning) await invoke("drawing_index_cancel", { run: runName }); });

  let nextAuto = 0;
  async function init() {
    let st;
    try { st = await invoke("drawing_index_state"); } catch (e) { indexText.textContent = `색인을 읽지 못했습니다: ${e}`; indexText.className = "di-index error"; countEl.textContent = "색인 없음"; say(`색인을 읽지 못했습니다: ${e}`, "error"); return; }
    roots = st.roots; rules = st.rules; recent = st.recent; dwgOn = st.dwg_on; panelOn = st.panel_on; texts = st.idle; autoLabel = st.auto_label; auto = st.auto_sec; limits = st.limits; status = st.status; manyInfo = st.many || manyInfo;
    rootEd.set(roots); chkDwg.input.checked = dwgOn; chkPanel.input.checked = panelOn; dwgLook();
    loaded = true; nextAuto = Date.now() + auto.first * 1000;
    renderStatus(); await runSearch();
    if (st.note) say(st.note, "warn");
    else if (!roots.length && !(status.rows > 0)) say(texts.empty);
    else if (!(status.rows > 0) && status.text === texts.no_index) say(texts.no_index, "warn");
    else if (result.empty) say(texts.ready);
    history = new K.History(undoState, restoreState);
    off.push(K.bindUndo(ctx, history, { hint: "경로색인·엑셀 내보내기는 되돌리지 않습니다", alive: () => root.isConnected }));
  }
  const ready = init();

  // 다른 창(다른 프로그램)이 경로색인으로 색인 파일을 바꿨는지 2초마다, 자동 경로색인 칸은 30초마다 본다
  const watch = setInterval(async () => {
    if (!root.isConnected || !loaded || scanning) return;
    try {
      const r = await invoke("drawing_index_check_reload");
      if (r.changed) { await refreshStatus(); await runSearch(); say(`다른 창에서 경로색인한 색인을 불러왔습니다 — ${comma(r.count)}건`, "ok"); }
      else if (r.error) say(`바뀐 색인 파일을 읽지 못했습니다: ${r.error}`, "warn");
    } catch { /* 다음 번에 다시 */ }
    if (Date.now() >= nextAuto) {
      nextAuto = Date.now() + auto.check * 1000;
      try { if (!scanning && roots.length && await invoke("drawing_index_auto_check")) startScan(true); } catch { /* 자동은 조용히 */ }
    }
  }, WATCH_MS);
  off.push(() => clearInterval(watch));

  ctx.onDispose(() => { for (const f of off.splice(0)) { try { f(); } catch (e) { console.error(e); } } clearTimeout(dirtyTimer); clearTimeout(flashTimer); closeMenu(); if (manyUsed) invoke("drawing_index_search_many", { args: { terms: [], seq: 0, owner, release: true } }).catch(() => {}); if (scanning) invoke("drawing_index_cancel", { run: runName }).catch(() => {}); saveQuery(); });
  return { dispose() {}, ready, __test: { runSearch, startScan, openRoots, openRules, onDrop } };
}
