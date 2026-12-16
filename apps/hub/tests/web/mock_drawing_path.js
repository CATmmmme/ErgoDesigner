// 도면 복사 화면 시험용 모의 명령 — 진짜는 crates/hub-plugin/src/tools/drawing_path.rs(규칙은 drawbom-core). 여기는 화면이 주고받는 모양만 흉내 낸다.
// 시험이 `window.__dp` 로 상태를 보고 바꾼다: hold(true 면 process·distribute 가 풀어 줄 때까지 기다림 → 중지 단추 시험), fail(다음 실행을 오류로 끝냄), done(마지막 실행 결과)
(() => {
  const H = window.__mock.handlers;
  const dp = (window.__dp = { hold: false, release: null, fail: null, runs: [], cancelled: [], opened: [], lastArgs: null, dirs: 3 });
  // 설정 기본값(진짜는 crates/core/src/settings.rs 의 defaults) — 시험이 값을 바꿔 시작하려면 열기 전에 window.__settings.drawing_path 를 고친다
  window.__settings.drawing_path ||= { excel: "", sheet: "", dirs: [], recursive: true, exts: ".pdf, .dwg", header_text: "도면번호", source_col: "E", write_col: "K", status_col: "", path_type: "file", hyperlink: true, strip_paren: true, skip_if_filled: false, overwrite_excel: false, do_copy: true, copy_dir: "도면파일", dup_action: "keep_first", copy_all: false, excl_kws: "폐기", excl_mode: "search", subst: [{ a: "O000", b: "O00", mode: "both", ic: true, on: true, memo: "" }] };
  window.__settings.classify ||= { class_map: {}, work_dir: "", class_col: "I", path_col: "", result_col: "", class_excl_kws: "" };
  const labels = (a) => a.map(([t, v]) => [t, v]);
  const tail = (p) => p.split(/[\\/]/).filter(Boolean).pop() || p;
  const waitRelease = (run) => new Promise((res) => {
    if (!dp.hold) return res();
    dp.release = () => { dp.release = null; res(); };
    const t = setInterval(() => { if (dp.cancelled.includes(run)) { clearInterval(t); dp.release = null; res(); } }, 30);
  });
  H.drawing_path_info = () => ({
    path_labels: labels([["파일 전체 경로", "file"], ["폴더 경로", "folder"]]),
    dup_labels: labels([["최초본 1개만 유지", "keep_first"], ["이름(1) 로 둘 다 보관", "rename"], ["나중 파일로 덮어쓰기", "overwrite"]]),
    excl_labels: labels([["검색에서 제외 (권장)", "search"], ["복사만 제외 (경로는 표시)", "copy"]]),
    subst_modes: [["both", "양방향 같음"], ["a2b", "A→B 한 방향"]], subst_max: 30,
    date_dir: "1122", class_excl_hint: "쉼표로 여러 개 — 예: 가공품, 사급", default_header: "도면번호", default_write_col: "K", default_copy_dir: "도면파일", default_class_col: "I", classify_default_dup: "rename",
  });
  const defaultRules = () => [{ a: "O000", b: "O00", mode: "both", ic: true, on: true, memo: "" }];
  H.drawing_path_subst = ({ rules }) => {
    const r = (rules == null ? defaultRules() : rules).map((x) => ({ a: x.a, b: x.b, mode: x.mode || "both", ic: x.ic !== false, on: x.on !== false, memo: x.memo || "" }));
    const on = r.filter((x) => x.on);
    return { rules: r, label: on.length ? `켠 규칙 ${on.length}줄: ` + on.slice(0, 2).map((x) => `${x.a}${x.mode === "both" ? "=" : "→"}${x.b}`).join(", ") : "켠 규칙 없음" };
  };
  H.drawing_path_exclusion = ({ values }) => {
    const exact = [...(values.excl_exact || [])], contains = [...(values.excl_contains || [])];
    const label = !exact.length && !contains.length ? "제외 없음" : `정확히 ${exact.length} · 포함 ${contains.length}`;
    return { excl_exact: exact, excl_contains: contains, excl_kws: contains.join("|"), excl_kws_last_written: contains.join("|"), label };
  };
  H.drawing_path_class_excl = ({ names, kws }) => { const k = String(kws || "").split(/[,|]/).map((x) => x.trim()).filter(Boolean); return names.map((n) => (k.some((w) => n.includes(w)) ? `제외(분류명칭: ${k.find((w) => n.includes(w))})` : null)); };
  H.drawing_path_count_files = ({ dirs }) => dirs.map((d, i) => (d.includes("없는") ? null : 3 + i));
  H.drawing_path_process = async ({ run, section }) => {
    dp.runs.push({ kind: "process", run, section });
    const n = 8;
    for (let i = 1; i <= n; i++) { window.__emit("drawing_path:progress", { run, i, n }); }
    window.__emit("drawing_path:log", { run, text: "[검색] 폴더 2곳 색인", level: "info" });
    window.__emit("drawing_path:log", { run, text: "행 5: ABC-001 → 찾음(1개)", level: "ok" });
    window.__emit("drawing_path:log", { run, text: "행 7: XYZ-009 → 없음", level: "warn" });
    await waitRelease(run);
    if (dp.fail) { const e = dp.fail; dp.fail = null; throw e; }
    const cancelled = dp.cancelled.includes(run);
    const out = section.overwrite_excel ? section.excel : section.excel.replace(/\.xlsx$/i, "_경로추가.xlsx");
    if (dp.warn) { // 찾은 도면 0개 — 백엔드가 까닭 줄과 warn 을 낸다
      dp.warn = false;
      return { result: { ok: 0, multi: 0, miss: 3, cp_ok: 0, cp_skip: 0, cp_excl: 0, cp_fail: 0, o_equiv: 0, subst: 0, alpha_drop: 0, out, copy_dir: "도면파일", step_cols: 0, rows_added: 0 },
        lines: ["찾음 0건"], msg: "※ 찾은 도면이 0개입니다 — 도면번호 3건 모두 검색 폴더에서 못 찾았습니다.", warn: true, cancelled };
    }
    return { result: { ok: 6, multi: 1, miss: 1, cp_ok: 6, cp_skip: 0, cp_excl: 0, cp_fail: 0, o_equiv: 0, subst: 0, alpha_drop: 0, out, copy_dir: "도면파일", step_cols: 1, rows_added: 0 },
      lines: ["──── 결과 ────", "찾음 6건 · 여러 개 1건 · 없음 1건", `복사 6개`], msg: `완료\n결과 파일: ${out}`, cancelled };
  };
  H.drawing_path_read_classes = ({ args }) => { dp.lastArgs = args; return [{ name: "가공품", count: 12 }, { name: "구매품", count: 7 }, { name: "사급", count: 2 }, { name: "표준품", count: 30 }]; };
  H.drawing_path_distribute = async ({ run, args }) => {
    dp.runs.push({ kind: "distribute", run, args });
    window.__emit("drawing_path:progress", { run, i: 3, n: 10 });
    window.__emit("drawing_path:log", { run, text: "[배포] 가공품 → 12개", level: "ok" });
    await waitRelease(run);
    if (dp.fail) { const e = dp.fail; dp.fail = null; throw e; }
    const dirs = ["C:\\모의\\가공품\\1122", "C:\\모의\\구매품\\1122"];
    if (dp.warn) {
      dp.warn = false;
      return { result: { ok: 0, skip: 0, fail: 0, nomap: 0, nofile: 4, noclass: 0, excl: 0, out: args.excel, folders: 0, made_dirs: [] }, lines: ["복사 0건"], msg: "※ 복사된 파일이 0개입니다 — 작업파일 없음 4", warn: true, cancelled: false, open_mode: "", open_dirs: [] };
    }
    return { result: { ok: 19, skip: 0, fail: 0, nomap: 0, nofile: 0, noclass: 0, excl: 2, out: args.excel, folders: 2, made_dirs: dirs }, lines: ["──── 배포 결과 ────", "복사 19건 · 폴더 2곳"], msg: "완료\n폴더 2곳에 19건 복사", cancelled: dp.cancelled.includes(run), open_mode: dp.dirs > 10 ? "list" : "tabs", open_dirs: dp.dirs > 10 ? Array.from({ length: 12 }, (_, i) => `C:\\모의\\분류${i + 1}\\1122`) : dirs };
  };
  H.drawing_path_cancel = ({ run }) => { dp.cancelled.push(run); return true; };
  H.drawing_path_reopen = ({ dirs }) => { const gone = dirs.filter((d) => d.includes("없는")); const have = dirs.filter((d) => !d.includes("없는")); dp.opened.push(...have); return { mode: have.length > 10 ? "list" : have.length ? "tabs" : "", dirs: have, gone }; };
  H.drawing_path_open_all = ({ dirs }) => { dp.opened.push(...dirs); return { opened: dirs.length, failed: [], groups: Math.ceil(dirs.length / 10) }; };
  H.drawing_path_open_one = ({ path }) => { dp.opened.push(path); return null; };
  H.drawing_path_norm = ({ paths }) => paths.map((p) => p.trim().replace(/^"+|"+$/g, ""));
  H.drawing_path_classify_paths = ({ paths }) => {
    const r = { excel: [], dir: [], skipped: 0 };
    for (const p of paths) { if (/\.xlsx?m?$/i.test(p) && /\.xls[xm]$/i.test(p)) r.excel.push(p); else if (!/\.[A-Za-z0-9]{1,5}$/.test(tail(p))) r.dir.push(p); else r.skipped++; }
    return r;
  };
  H.drawing_path_last_dist = ({ rec }) => `11/22 14:05 · 폴더 ${rec.dirs.length}개`;
})();
