// 설정·업데이트(W9) 가짜 명령 — 화면(web/js/conf/·settings.js)만 헤드리스 크롬에서 돌릴 때 `update_*`·`conf_*`·`feedback_*` 명령을 대신한다. mock_tauri.js 다음에 실린다.
// 진짜 규칙은 Rust(crates/core/src/{update,update_check,settings_io,migrate,feedback}.rs)가 가지고 시험한다 — 여기는 같은 모양으로 필요한 만큼만 흉내 낸다.
// 시험이 쓰는 손잡이: window.__conf(상태·기록) — drops(경로→update_drop 결과) · stageFail · handovers · rollbacks · checkResult · folder …
(() => {
  const M = window.__mock;
  const clone = M.clone;
  const C = window.__conf = {
    running: "2.0.0", splitFailed: new URLSearchParams(location.search).has("splitfail"), startEmpty: 0, startEmptyFail: "",
    install: { ok: true, reason: "", install_dir: "C:/앱/ErgoHub", exe: "C:/앱/ErgoHub/ergo-hub.exe", dev: false },
    rollback: { ok: true, reason: "", install_dir: "C:/앱/ErgoHub", exe: "C:/앱/ErgoHub/ergo-hub.exe", backup: "C:/앱/ErgoHub.bak_20261027-090000", version: "1.43.2", stamp: "20261027-090000", backups: [{}, {}] },
    folder: { update_dir: "", update_on_start: true, update_skip: "", update_last: {}, update_ask_off: false },
    sync: { configured: false, url: "", auto: false, name: "", last: null }, syncCalls: [], syncFail: "", autoFail: "",
    drops: {}, stageFail: "", handovers: 0, rollbacks: 0, cancels: 0, stageCalls: [], fetchCalls: [], checkResult: null, checkCalls: [], skips: [], busy: false, startup: null, changelog: "", progress: [],
  };
  const lastText = () => (C.folder.update_last.t ? `마지막 확인 ${C.folder.update_last.t.slice(0, 16).replace("T", " ")} — ${C.folder.update_last.message || ""}` : "아직 확인하지 않았습니다");
  const rbLine = () => (C.rollback.ok ? `${C.rollback.version}(2026-10-27 09:00 백업)으로 되돌립니다 — 그 전 판 백업 1개 더 있음.` : C.rollback.reason);
  const H = M.handlers;
  const q = new URLSearchParams(location.search);
  if (q.has("startfail")) H.app_info = () => { throw q.get("startfail"); };   // 시작 실패 화면(글 = 까닭)
  Object.assign(H, {
    update_state: () => clone({ running: C.running, title: "ErgoHub 업데이트", busy: C.busy, install: C.install, rollback: C.rollback, rollback_line: rbLine(), folder: C.folder, last_text: lastText() }),
    update_drop: ({ files }) => clone(C.drops[files[0]] || { kind: "none" }),
    update_stage: async ({ path }) => {
      C.stageCalls.push(path);
      for (const f of [0.2, 0.6, 1]) { window.__emit("update:progress", { frac: f, text: `${Math.round(f * 100)}% 검증` }); C.progress.push(f); await new Promise((r) => setTimeout(r, 40)); }
      if (C.stageFail) throw C.stageFail;
      return { version: "2.1.0", files: 3, size: 1048576, from: C.running };
    },
    update_cancel: () => { C.cancels++; return null; },
    update_handover: () => { C.handovers++; return null; },
    update_rollback_ask: () => (C.rollback.ok ? { ok: true, title: "ErgoHub 업데이트", text: `이전 판으로 되돌립니다.\n\n지금 ${C.running}  →  이전 ${C.rollback.version} (2026-10-27 09:00 백업)\n\n개인 설정·할 일은 그대로 유지됩니다.`, version: C.rollback.version } : { ok: false, text: rbLine(), level: "" }),
    update_rollback_handover: () => { C.rollbacks++; return null; },
    update_check: ({ manual }) => {
      C.checkCalls.push(manual);
      if (!C.folder.update_dir.trim()) return { ran: false, status_text: manual ? "업데이트 확인 폴더를 먼저 정하세요(설정 [업데이트])" : "", level: "warn" };
      const res = clone(C.checkResult || { status: "latest", version: "", path: "", info: null, message: `최신입니다(현재 ${C.running}, 폴더에서 가장 높은 판 ${C.running})`, ignored: [], current: C.running, folder: C.folder.update_dir });
      C.folder.update_last = { t: "2026-11-22T09:05:07", status: res.status, message: res.message, version: res.version };
      return { ran: true, result: res, status_text: res.status === "new" || res.status === "same" ? "" : manual || res.status === "error" ? res.message : "", level: res.status === "latest" ? "ok" : "", new_text: res.status === "new" ? `새 버전 ${res.version} 가 있습니다 — 업데이트할까요?\n\n현재 ${C.running}  →  새 ${res.version}\n파일: ${res.path}` : null, same_text: res.status === "same" && manual ? `같은 판(${res.version})이 폴더에 있습니다 — 다시 설치할까요?` : null, title: "ErgoHub 업데이트", last_text: lastText() };
    },
    update_skip: ({ version }) => { C.skips.push(version); C.folder.update_skip = version; return `새 판 ${version} 는 건너뜁니다(설정 [업데이트] 에서 되돌릴 수 있음)`; },
    update_fetch: ({ path, version }) => { C.fetchCalls.push([path, version]); return "C:/임시/" + path.split("/").pop(); },
    update_changelog: () => C.changelog || "이 zip 에 업데이트 내역이 없습니다.",
    update_folder_set: ({ values }) => {
      for (const [k, v] of Object.entries(values)) { if (!(k in C.folder) || k === "update_last") throw `저장할 수 없는 값입니다: ${k}`; C.folder[k] = k === "update_dir" ? String(v).trim() : v; }
      return clone({ folder: C.folder, last_text: lastText() });
    },
    update_startup: () => clone(C.startup || { ask: false, check: false, smoke_zip: "" }),
    update_folder_of: ({ path }) => (/\.[a-z0-9]+$/i.test(path) ? path.replace(/\/[^/]*$/, "") : path),
    update_save_fail_text: ({ names, action }) => ({ text: `저장하지 못한 도구가 있습니다: ${names.join(", ") || "일부 도구"}\n\n그래도 ${action === "rollback" ? "이전 판으로 되돌리면" : "업데이트하면"} 이 도구의 마지막 편집이 저장되지 않았을 수 있습니다. 다른 도구는 저장했습니다.`, yes: action === "rollback" ? "그래도 되돌리기" : "그래도 업데이트" }),
  });

  // ---- ③④ 설정 내보내기·가져오기·저장 위치·창·시계(진짜 규칙은 Rust settings_io·migrate·pages 가 시험한다)
  Object.assign(C, {
    fb: { enabled: true, folder_set: true, sends: [], result: null, hintOn: new URLSearchParams(location.search).get("hint") === "1", hintDone: 0, startups: 0 }, diag: { beats: [], reports: [] },
    migration: null, settingsZips: [], exports: [], exportFail: "", imports: {}, applies: [], applyFail: "", previews: [], restarts: 0, openedBackups: 0,
    location: { portable: false, root: "C:/사용자/설정/ErgoHub", note: "기본 자리(%APPDATA%\\ErgoHub)", restart: false, default: "C:/사용자/설정/ErgoHub" }, plans: {}, locationUses: [], locationMoves: [], moveResult: null,
    window: { tray_icon: true, tray_close: true }, label: { size: "normal", px: 0 }, labelSaves: [],
    clockTheme: { follow: true, bg: "", fg: "", date: "", accent: "", border: "", hand: "" }, clockStyle: { seconds: true, date: true, weekday: true, hour24: false, ampm: true, font: "title", bold: false, ticks: "12", hands: "normal", rounding: 8, bg_alpha: 1.0, show_next: false }, clockSaves: [], clockDesk: { scale: 1 },
  });
  // 시작할 때 이전 알림 시험: 주소 ?migration=modal|status (페이지를 다시 열면 상태가 지워지므로 주소로 심는다)
  const MIG = new URLSearchParams(location.search).get("migration");
  if (MIG === "modal") C.migration = { kind: "modal", level: "ok", text: "옛 MDesign 설정을 ErgoHub 로 옮겼습니다.\n옛 폴더: C:/옛/MDesign\n\n옮김 2건\n  - data/todo/board.json\n옛 파일은 고치거나 지우지 않았습니다." };
  if (MIG === "status") C.migration = { kind: "status", level: "ok", text: "옛 런처 바로가기 3개를 가져왔습니다" };
  const TOOLS = [
    ["shortcuts", "바로가기", "단추 목록·아이콘·색상 라벨", []], ["drawing_path", "도면 복사", "입력값·분류 배포 값", []],
    ["drawing_index", "도면 검색", "검색 규칙·대상 폴더", [{ key: "search_index", label: "검색 색인 포함" }]], ["bom_compare", "BOM 비교", "내보내기 폴더·상태 필터·ERP 열 이름·BOM 검사 규칙(부품 종류 짝 등)", []],
    ["todo", "할 일 관리", "할 일·메모·일정·시계 설정·색상 라벨", []], ["ui", "화면", "테마·글자 크기·색상 라벨", []],
  ];
  const MODES = [{ key: "replace", text: "교체 — 고른 도구의 설정을 가져온 값으로 바꿉니다" }, { key: "merge", text: "병합 — 가져온 값만 얹고 나머지는 이 PC 값을 둡니다" }];
  const labelOf = (k) => (TOOLS.find((t) => t[0] === k) || [k, k])[1];
  const plan = (path) => C.plans[path] || { new: path, current: C.location.root, same: path === C.location.root, nested: false, network: false, exists: true, has_data: false, default: false, owner: "none", blocked: false, warnings: [] };
  const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
  Object.assign(H, {
    conf_changelog: () => ({ title: "ErgoHub 2.0.0 업데이트 내역", tooltip: "업데이트 내역 (최신 판부터)\n\nv2.0.0  (2026-11-22)\n  · 가짜 항목 하나\n\n버전 글자를 누르면 창으로 봅니다", more: false, text: "v2.0.0  (2026-11-22)\n  · 가짜 항목 하나\n\nv1.43.2  (2026-11-01)\n  · 가짜 항목 둘" }),
    conf_diag_heartbeat: ({ pause }) => { C.diag.beats.push(!!pause); return null; },
    conf_diag_report: ({ kind, text }) => { C.diag.reports.push([kind, text]); return null; },
    feedback_state: () => ({ enabled: C.fb.enabled, folder_set: C.fb.folder_set, label: "ErgoHub", version: "2.0.0", no_folder_text: "개선 요청 폴더가 정해지지 않은 판입니다", title_chars: 20 }),
    feedback_send: ({ title, body, tab }) => {
      if (!title.trim()) throw "제목을 쓰세요";
      if (!body.trim()) throw "내용을 쓰세요";
      C.fb.sends.push({ title: title.trim(), body, tab });
      return clone(C.fb.result || { status: "sent", path: "C:/공유/요청.md", message: "개선 요청을 보냈습니다", error: "" });
    },
    feedback_startup: () => { C.fb.startups++; return { hint: C.fb.hintOn, text: "개선 요청은 메뉴 줄 맨 오른쪽 [개선 요청 쓰기]에서 보낼 수 있습니다" }; },
    feedback_hint_done: () => { C.fb.hintDone++; return null; },
    conf_split_failed: () => !!C.splitFailed,
    conf_start_empty: () => { C.startEmpty++; if (C.startEmptyFail) throw C.startEmptyFail; return null; },
    conf_migration: () => { const n = C.migration; C.migration = null; return n; },
    conf_tools: () => clone({ tools: TOOLS.map(([key, label, what, options]) => ({ key, label, what, options })), modes: MODES }),
    conf_export_name: ({ tools }) => `ErgoHub설정_${tools.length === TOOLS.length ? "전체" : tools.length === 1 ? labelOf(tools[0]).replace(/\s/g, "") : `도구${tools.length}개`}_20261122.zip`,
    conf_export: ({ path, tools, options }) => {
      C.exports.push({ path, tools, options });
      if (C.exportFail) throw C.exportFail;
      return { result: { path, tools, sections: tools.length + 1, files: 2, bytes: 4096 }, text: `내보냈습니다: ${path}\n도구 ${tools.length}개 · 설정 ${tools.length + 1}개 · 파일 2개 · 4096바이트(실측)`, status: `설정을 내보냈습니다: ${path.split("/").pop()}` };
    },
    conf_backups_dir: () => { C.openedBackups++; return "C:/사용자/설정/ErgoHub/backups"; },
    conf_is_settings_zip: ({ path }) => C.settingsZips.includes(path),
    conf_import_open: ({ path }) => clone(C.imports[path] || { kind: "message", title: "설정 가져오기", text: `가져올 수 없는 파일입니다.\n\nzip 이 아니거나 손상되었습니다\n\n${path}`, level: "warn", status: { text: "설정 가져오기 실패", level: "warn" } }),
    conf_import_preview: ({ tools, mode }) => { C.previews.push({ tools, mode }); return `[미리보기 ${mode === "merge" ? "병합" : "교체"}]\n${tools.map((t) => `${labelOf(t)}: 설정 2개 바뀜 · 파일 1개 새로`).join("\n")}`; },
    conf_import_apply: ({ tools, mode }) => {
      if (C.applyFail) throw C.applyFail;
      C.applies.push({ tools, mode });
      return { result: { backup: "C:/사용자/설정/ErgoHub/backups/설정백업_20261122.zip", tools, sections: ["ui"], files: ["data/todo/board.json"], mode }, text: `적용했습니다 — ${tools.map(labelOf).join(", ")}\n설정 섹션 1개 · 파일 1개 (${mode === "replace" ? "교체" : "병합"})\n적용 전 백업: C:\\사용자\\설정\\ErgoHub\\backups\\설정백업_20261122.zip\n\n새 설정은 다시 시작해야 화면에 반영됩니다.\n다시 시작하기 전에 바꾼 화면 값은 종료 때 저장되지 않습니다.` };
    },
    conf_restart: () => { C.restarts++; return null; },
    conf_location_state: () => clone(C.location),
    conf_location_plan: ({ path }) => { const p = plan(path); return clone({ plan: p, same_now: p.same && !C.location.restart }); },
    conf_location_use: ({ path }) => { C.locationUses.push(path); C.location.restart = true; C.location.note += ` · 다시 시작하면 쓸 위치: ${path}`; return "저장 위치를 바꿨습니다 — 다시 시작하면 새 위치의 데이터를 씁니다."; },
    conf_location_move: async ({ path }) => {
      C.locationMoves.push(path);
      for (const i of [1, 2, 3]) { window.__emit("conf:progress", { frac: i / 3, text: `복사 ${i}/3` }); await new Promise((r) => setTimeout(r, 30)); }
      if (C.moveResult) return clone(C.moveResult);
      C.location.restart = true;
      return { ok: true, text: "옮겼습니다 — 파일 3개 · 2048바이트(실측, 크기 검증함). 지금 자리의 파일은 그대로 남아 있습니다.\n다시 시작하면 새 위치를 씁니다." };
    },
    // 할 일 동기화(R0688) — 진짜 규칙·서버 시험은 Rust(crates/core/tests/todosync_e2e.rs). 여기는 화면이 명령을 제대로 부르고 그리는지만 본다
    todosync_status: () => clone(C.sync),
    todosync_connect: ({ url, code, password, name }) => {
      C.syncCalls.push(["connect", url, code, password, name]);
      if (C.syncFail) throw C.syncFail;
      C.sync = { configured: true, url, auto: true, name: name || "이 기기", last: { at: 1795500000000, ok: true, error: "", report: { pushed: 2, pulled: 1, conflicts: [] } } };
      return clone(C.sync);
    },
    todosync_disconnect: () => { C.syncCalls.push(["disconnect"]); C.sync = { configured: false, url: "", auto: false, name: "", last: null }; return clone(C.sync); },
    todosync_now: () => {
      C.syncCalls.push(["now"]);
      if (C.syncFail) { C.sync.last = { at: 1795500060000, ok: false, error: C.syncFail, report: {} }; throw C.syncFail; }
      C.sync.last = { at: 1795500060000, ok: true, error: "", report: { merged: 1, conflicts: [{ path: "tasks/a.json", copy: "tasks/a-c1.json", keys: ["title"] }] } };
      return clone(C.sync.last.report);
    },
    // 멈춤 풀기 — 사용자가 "지운 것이 맞아요" 를 눌렀을 때(R0688 고침 2)
    todosync_confirm_deletes: () => {
      C.syncCalls.push(["confirm_deletes"]);
      C.sync.last = { at: 1795500120000, ok: true, error: "", halt: "", report: { deleted_remote: 12 } };
      return clone(C.sync.last.report);
    },
    todosync_set_auto: ({ on }) => { C.syncCalls.push(["auto", on]); if (C.autoFail) throw C.autoFail; C.sync.auto = on; return clone(C.sync); },
    conf_window_state: () => clone({ window: C.window, label: { ...C.label, max: 16, sizes: [{ key: "small", label: "작게" }, { key: "normal", label: "보통" }, { key: "large", label: "크게" }] } }),
    conf_window_set: ({ key, value }) => { if (!(key in C.window) || typeof value !== "boolean") throw `저장할 수 없는 값입니다: ${key}`; C.window[key] = value; return clone(C.window); },
    conf_label_set: ({ size, px }) => { C.labelSaves.push([size, px]); C.label = { size: ["small", "normal", "large"].includes(size) ? size : "normal", px: px >= 1 && px <= 16 ? px : 0 }; return clone({ ...C.label, max: 16 }); },
    conf_clock_state: () => clone({
      theme: C.clockTheme, style: C.clockStyle,
      colors: [["bg", "바탕"], ["fg", "글자(시각)"], ["date", "날짜 글자"], ["accent", "초침·눈금 강조"], ["border", "테두리"], ["hand", "바늘(시·분)"]].map(([key, label]) => ({ key, label })),
      spec: { show: [["seconds", "초 보이기"], ["date", "날짜 보이기"], ["weekday", "요일 보이기"], ["hour24", "24시간제"], ["ampm", "오전/오후 보이기"], ["show_next", "다음 할 일·알람 보이기"]].map(([key, label]) => ({ key, label })),
        fonts: [["title", "제목 글꼴"], ["normal", "본문 글꼴"], ["mono", "고정폭 글꼴"]].map(([key, label]) => ({ key, label })), ticks: [["12", "눈금 12개"], ["4", "눈금 4개(3·6·9·12)"], ["60", "눈금 60개(분)"], ["none", "눈금 없음"]].map(([key, label]) => ({ key, label })),
        hands: [["thin", "바늘 가늘게"], ["normal", "바늘 보통"], ["thick", "바늘 굵게"]].map(([key, label]) => ({ key, label })), round_max: 30, alpha_min: 0.2 },
      desk: { scale: C.clockDesk.scale, min: 0.5, max: 3, step: 0.1 },
    }),
    conf_clock_desk_scale_set: ({ scale }) => { C.clockSaves.push(["desk", scale]); C.clockDesk.scale = Math.round(clamp(scale, 0.5, 3) * 10) / 10; return C.clockDesk.scale; },
    conf_clock_theme_set: ({ values }) => {
      const t = C.clockTheme; C.clockSaves.push(["theme", clone(values)]);
      const color = Object.keys(values).some((k) => k !== "follow");
      for (const [k, v] of Object.entries(values)) if (k !== "follow") t[k] = /^#[0-9a-f]{6}$/i.test(v) ? v.toLowerCase() : "";
      if ("follow" in values) t.follow = !!values.follow; else if (color) t.follow = false;
      return clone(t);
    },
    conf_clock_style_set: ({ values }) => { C.clockSaves.push(["style", clone(values)]); for (const [k, v] of Object.entries(values)) if (k in C.clockStyle) C.clockStyle[k] = k === "rounding" ? clamp(Math.round(v), 0, 30) : k === "bg_alpha" ? clamp(Math.round(v * 100) / 100, 0.2, 1) : v; return clone(C.clockStyle); },
  });
})();
