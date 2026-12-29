// 도면 검색 화면 시험용 모의 명령 — 진짜는 crates/hub-plugin/src/tools/drawing_index.rs(색인·검색 규칙은 drawbom-core). 여기는 화면이 주고받는 모양과 가장 단순한 검색(공백 AND 부분 일치)만 흉내 낸다.
// 시험이 `window.__di` 로 상태를 바꾼다: hold(true 면 scan 이 풀어 줄 때까지 기다림 → 취소 시험), reload(다음 check_reload 응답), auto(다음 auto_check 응답), fail(다음 scan 오류), noIndex(색인 없는 상태로 시작)
(() => {
  const H = window.__mock.handlers;
  const ROOTS = ["D:\\모의\\도면A", "D:\\모의\\도면B", "E:\\없는\\도면C"];
  const mk = (i, root, vendor) => [`제품${String(i).padStart(3, "0")}`, vendor, `${root}\\${vendor}\\제품${String(i).padStart(3, "0")}`, root];
  const rows = [];
  for (let i = 1; i <= 24; i++) rows.push(mk(i, ROOTS[0], i % 2 ? "가나" : "다라"));
  for (let i = 25; i <= 40; i++) rows.push(mk(i, ROOTS[1], "마바"));
  rows.push(["BRACKET-01", "가나", "D:\\모의\\도면A\\가나\\BRACKET-01", ROOTS[0]]);
  rows.push(["없는제품", "가나", "E:\\없는\\도면C\\없는제품", ROOTS[2]]);   // 열 때 '없음' 안내를 시험하는 줄
  const dwgRows = rows.slice(0, 12).map((r) => [r[0] + ".dwg", r[1], r[2] + "\\" + r[0] + ".dwg", r[3]]);
  const di = (window.__di = { hold: false, release: null, reload: { changed: false }, auto: false, fail: null, noIndex: false, cancelled: [], scans: [], searches: [], opened: [], shown: [], showFail: null, srv: false, flags: {}, savedRules: null, copied: [], index: rows.length, roots: ["D:\\모의\\도면A", "D:\\모의\\도면B"], exported: 0 });
  const rules = () => ({ exclude_classes: [], exclude_keywords: ["폐기"], link_to_server: true, max_results: 1000, max_results_view: 500, stale_days: 7, auto_index: true });
  const rr = () => ([{ cells: [ROOTS[0], "훑음", "", 25, 31, 0], status: null }, { cells: [ROOTS[1], "훑음", "", 16, 20, 2], status: "경고" }, { cells: [ROOTS[2], "건너뜀", "연결 안 됨", 0, 0, 0], status: "오류" }]);
  const base = (p) => p.split(/[\\/]/).filter(Boolean).pop() || p;
  const chips = () => {
    const keys = [...di.roots, ...ROOTS].filter((v, i, a) => a.indexOf(v) === i);
    return keys.map((r) => ({ root: r, label: base(r) + (r === ROOTS[2] ? " (건너뜀)" : ""), skipped: r === ROOTS[2] ? "연결 안 됨" : null }));
  };
  const status = () => di.noIndex ? { text: "색인이 없습니다. [경로색인]을 누르면 대상 폴더를 훑어 검색 목록을 만듭니다.", level: "warn", rows: 0, has_dwg: false, created_at: "", source: "", root_rows: [], chips: di.roots.map((r) => ({ root: r, label: base(r), skipped: null })), xlsx: "C:\\모의\\바탕화면\\도면위치검색.xlsx", xlsx_exists: false }
    : { text: `색인 ${di.index}건, 만든 때 2026-11-22 09:00 (오늘)\n대상 폴더 3개 중 2개 훑음, DWG 12개, 3.4초 걸림`, level: "흐림", rows: di.index, has_dwg: true, created_at: "2026-11-22T09:00:00", source: "scan", root_rows: rr(), chips: chips(), xlsx: "C:\\모의\\바탕화면\\도면위치검색.xlsx", xlsx_exists: di.exported > 0 };
  H.drawing_index_state = () => ({
    roots: [...di.roots], rules: di.savedRules || rules(), recent: ["제품001", "가나 BRACKET"], dwg_on: !!di.flags.dwg_search, panel_on: di.flags.detail_panel !== false, note: "",
    status: status(), xlsx_name: "도면위치검색.xlsx", auto_label: "자동 경로색인 (매일 09:00·17:00 — 켜져 있는 동안, 꺼져 있었으면 켤 때 한 번)", auto_sec: { check: 30, first: 10 },
    idle: { empty: "대상 폴더를 고르세요. [대상 폴더…]에서 추가하거나 폴더를 창에 끌어놓으면 됩니다.", no_index: "색인이 없습니다. [경로색인]을 누르면 대상 폴더를 훑어 검색 목록을 만듭니다.", ready: "검색어를 입력하세요.", dwg_no_list: "DWG 목록이 없습니다. [경로색인]을 하면 DWG 파일도 모읍니다." },
    limits: { view: 5000, export: 100000 }, many: { missing_key: "#9ca3af", capped_key: "#6b7280", export_wait: "여러 품번을 찾는 중입니다. 다 찾은 뒤 엑셀로 내보내세요.", max: 500 },
  });
  H.drawing_index_status = ({ roots, dwg_on }) => { di.lastStatusArgs = { roots, dwg_on }; return status(); };
  H.drawing_index_search = ({ args }) => {
    di.searches.push(args);
    const src = args.dwg ? dwgRows : rows;
    const words = `${args.query} ${args.path_query}`.toLowerCase().split(/[\s,]+/).filter(Boolean);
    if (!words.length) return { rows: [], total: 0, truncated: false, empty: true, elapsed_ms: 0.1, count_text: `검색어를 입력하세요. 색인 ${src.length}건`, dwg: !!args.dwg };
    const q = args.query.toLowerCase().split(/[\s,]+/).filter(Boolean);
    const hit = src.filter((r) => !args.disabled.includes(r[3]) && q.every((w) => `${r[0]} ${r[1]} ${r[2]}`.toLowerCase().includes(w)) && (!args.path_query || r[2].toLowerCase().includes(args.path_query.toLowerCase())));
    const out = [...hit.map((r) => [...r, r[0].toLowerCase() === q.join(" ") ? "완료" : null, null, null, "2026-11-20 08:30"]), ...di.extra.filter((r) => q.every((w) => r[0].toLowerCase().includes(w)))];
    return { rows: out, total: out.length, truncated: false, empty: false, elapsed_ms: 0.4, count_text: out.length ? `${out.length}건 중 ${out.length}건 표시` : `일치하는 결과가 없습니다 (색인 ${src.length}건)`, dwg: !!args.dwg };
  };
  H.drawing_index_recent_add = ({ query }) => { di.recent = [query, ...(di.recent || []).filter((x) => x !== query)].slice(0, 10); return di.recent; };
  H.drawing_index_flag = ({ key, on }) => { di.flags[key] = on; return null; };
  H.drawing_index_roots_add = ({ roots, add }) => { const out = [...roots]; let added = 0, dup = 0; for (const p of add) { const n = p.trim().replace(/^"+|"+$/g, ""); if (!n) continue; if (out.some((x) => x.toLowerCase() === n.toLowerCase())) dup++; else { out.push(n); added++; } } return { roots: out, added, dup }; };
  H.drawing_index_roots_save = ({ roots }) => { di.roots = [...roots]; return [...roots]; };
  H.drawing_index_rules_save = ({ values }) => { di.savedRules = { ...values, exclude_classes: values.exclude_classes, exclude_keywords: values.exclude_keywords, max_results: +values.max_results, max_results_view: +values.max_results_view, stale_days: +values.stale_days }; return di.savedRules; };
  H.drawing_index_scan = async ({ run, auto }) => {
    di.scans.push({ run, auto });
    window.__emit("drawing_index:progress", { run, text: "훑은 폴더 12, 찾은 제품 30, 지금 보는 곳: D:\\모의\\도면A\\가나" });
    if (di.hold) await new Promise((res) => { const t = setInterval(() => { if (di.cancelled.includes(run) || !di.hold) { clearInterval(t); res(); } }, 30); });
    if (di.fail) { const e = di.fail; di.fail = null; throw e; }
    if (di.cancelled.includes(run)) return { cancelled: true, text: "취소됨. 지금까지 훑은 폴더 12, 찾은 제품 30. 저장하지 않고 이전 색인을 씁니다.", auto };
    di.noIndex = false; di.index = rows.length + 3;
    return { cancelled: false, text: `경로색인 완료. 제품 폴더 ${di.index}건, 훑음 2, 건너뜀 1, 3.4초, DWG 12개\n건너뛴 대상 폴더 1개:\n  - E:\\없는\\도면C : 연결 안 됨`, rows: di.index, skipped: 1, elapsed: 3.4, auto, new_paths: [rows[0][2]] };
  };
  H.drawing_index_cancel = ({ run }) => { di.cancelled.push(run); return true; };
  H.drawing_index_check_reload = () => { const r = di.reload; di.reload = { changed: false }; return r; };
  H.drawing_index_auto_check = () => { const a = di.auto; di.auto = false; return a; };
  H.drawing_index_open_target = ({ path, is_file }) => { di.opened.push({ path, is_file }); return path.includes("없는") ? null : di.srv ? "\\\\모의서버\\공유\\" + base(path) : path; };   // srv: 서버 주소 경로로 돌려줌(드라이브 연결이 다른 PC)
  H.drawing_index_classify_paths = ({ paths }) => ({ dir: paths.filter((p) => !/\.[A-Za-z0-9]{1,5}$/.test(base(p))), skipped: paths.filter((p) => /\.[A-Za-z0-9]{1,5}$/.test(base(p))).length });
  // 진짜는 core `open_plan`(시험은 Rust 쪽) — 여기는 모양만: 상위면 {윗 폴더, 고를 이름}, 같은 곳은 한 번
  H.drawing_index_open_plan = ({ paths, parent }) => { const seen = new Map(); for (const p of paths) { const r = parent ? { folder: p.replace(/[\\/][^\\/]*$/, ""), select: base(p) } : { folder: p, select: null }; if (!seen.has(r.folder.toLowerCase())) seen.set(r.folder.toLowerCase(), r); } return [...seen.values()]; };
  H.drawing_index_show_folder = ({ path, select }) => { if (di.showFail) throw di.showFail; di.shown.push({ path, select }); return { how: "tab", log: [] }; };
  H.drawing_index_drawer_title = ({ rows: r }) => (r.length === 1 ? base(r[0][2]) : `${r.length}개`);
  H.drawing_index_export = ({ found } = {}) => { di.exported++; di.found = found ?? null; return { path: "C:\\모의\\바탕화면\\도면위치검색.xlsx", backup: null, rows: di.index }; };
  // 작은 흰 사각형 PNG(1x1 확대) — 상세 창 그림 자리를 시험한다
  const PNG = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
  H.drawing_index_preview = ({ path, folder }) => (path.includes("제품001") || path.includes("BRACKET") ? [{ name: "제품001-1.dwg", w: 320, h: 200, png: PNG }, ...(folder ? [{ name: "제품001-2.dwg", w: 320, h: 200, png: PNG }] : [])] : []);
  H.drawing_index_copy_files = ({ paths }) => { di.copied.push(...paths); return paths.length; };

  // ---- 1.45.0 — 진짜는 core `paste_terms`·`search_many`·`sort_order`(Rust 시험이 본다). 여기는 응답 모양과 가장 단순한 규칙만 ----
  di.extra = [];   // 시험이 넣는 완성된 결과 줄(상태·수정일까지) — 최신순·과거본 표시를 본다(차례와 상태는 진짜 앱이 정하므로 준 그대로)
  di.pastes = []; di.manys = []; di.sorts = []; di.manyHold = false; di.found = null;
  const comma = (n) => String(n).replace(/\B(?=(\d{3})+(?!\d))/g, ",");
  H.drawing_index_paste_terms = ({ text }) => {
    di.pastes.push(text);
    const seen = new Set(), all = [];
    for (const line of String(text).split(/\r\n|\r|\n/)) { const t = line.split("\t")[0].trim(); if (t && !seen.has(t.toLowerCase())) { seen.add(t.toLowerCase()); all.push(t); } }
    const terms = all.slice(0, 500), over = all.length - terms.length, n = terms.length;
    return { terms, over, query: `[여러 품번 ${n}개]`, progress: `품번 검색 중 0/${comma(n)}`, notice: n === 0 ? "붙여 넣은 글에 품번이 없습니다(줄마다 첫 열을 품번으로 봅니다)." : over > 0 ? `붙여 넣은 품번 ${comma(n + over)}개 중 앞 ${comma(n)}개만 찾습니다.` : null };
  };
  di.manyCancelOnce = false; di.sortDelays = [];
  H.drawing_index_search_many = async ({ args }) => {
    di.manys.push(args);
    if (args.release) return { cancelled: true };          // 탭을 닫음 — 하던 검색을 멈추고 번호를 잊는다
    if (di.manyCancelOnce && args.terms.length) { di.manyCancelOnce = false; return { cancelled: true }; }   // 앱이 낡은 검색이라며 멈춘 경우
    const out = [];
    let found = 0, multi = 0;
    const src = args.dwg ? dwgRows : rows;
    args.terms.forEach((t, g) => {
      window.__emit("drawing_index:many", { seq: args.seq, text: `품번 검색 중 ${g + 1}/${comma(args.terms.length)}` });
      const hit = src.filter((r) => !args.disabled.includes(r[3]) && r[0].toLowerCase().includes(t.toLowerCase()) && (!args.path_query || r[2].toLowerCase().includes(args.path_query.toLowerCase())));
      if (!hit.length) out.push([t, "", "못 찾음", "", "오류", g, "missing", ""]);
      else { found++; if (hit.length > 1) multi++; for (const r of hit) out.push([...r, r[0].toLowerCase() === t.toLowerCase() ? "완료" : null, g, null, "2026-11-20 08:30"]); }
    });
    if (di.manyHold) await new Promise((res) => { const t = setInterval(() => { if (!di.manyHold) { clearInterval(t); res(); } }, 30); });
    return { rows: out, count_text: `품번 ${comma(args.terms.length)}개 — 찾음 ${found} · 못 찾음 ${args.terms.length - found} · 여러 개 ${multi}`, dwg: !!args.dwg, cancelled: false };
  };
  // 자연 정렬 흉내: 숫자 덩어리는 크기로, 글자는 소문자로 — 같으면 원래 순서(내림차순도 같은 것은 원래 순서), 묶음이 있으면 묶음 순서는 그대로
  H.drawing_index_sort_order = async ({ values, desc, groups }) => {
    di.sorts.push({ values, desc, groups });
    if (di.sortDelays.length) { const ms = di.sortDelays.shift(); await new Promise((r) => setTimeout(r, ms)); }   // 느린 앱 — 답이 늦게 오는 경우(부른 차례대로 늦춤)
    const key = (v) => String(v).toLowerCase().match(/\d+|\D+/g) || [];
    const cmp = (a, b) => { const A = key(values[a]), B = key(values[b]); for (let i = 0; i < Math.min(A.length, B.length); i++) { const x = A[i], y = B[i]; const nx = /^\d/.test(x), ny = /^\d/.test(y); const c = nx && ny ? Number(x) - Number(y) : nx !== ny ? (nx ? -1 : 1) : x < y ? -1 : x > y ? 1 : 0; if (c) return c; } return A.length - B.length; };
    const ids = values.map((_, i) => i);
    const sortIds = (list) => list.slice().sort((a, b) => (desc ? -cmp(a, b) : cmp(a, b)) || a - b);
    if (!groups) return sortIds(ids);
    const by = new Map(); for (const i of ids) { if (!by.has(groups[i])) by.set(groups[i], []); by.get(groups[i]).push(i); }
    return [...by.keys()].sort((a, b) => a - b).flatMap((g) => sortIds(by.get(g)));
  };
})();
