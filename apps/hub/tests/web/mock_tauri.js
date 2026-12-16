// 브라우저 시험용 가짜 Tauri — 화면(web/)만 떼어 헤드리스 크롬에서 돌릴 때 `window.__TAURI__` 를 대신한다.
// 규칙은 Rust(drawbom-core)가 진짜고 여기는 시험에 필요한 만큼만 같은 모양으로 흉내 낸다(열기·닫기·옮기기·분할·고정·프리셋). 진짜와의 일치는 윈도 실기 시험이 본다.
(() => {
  const TOOLS = [
    { key: "shortcuts", cat: "기본", name: "바로가기", desc: "자주 여는 파일·폴더·프로그램 버튼", icon: "바" },
    { key: "todo", cat: "기본", name: "할 일 관리", desc: "칸반·달력으로 할 일 정리", icon: "할" },
    { key: "drawing_index", cat: "도면", name: "도면 검색", desc: "제품명·업체·경로로 도면 폴더 찾기", icon: "검" },
    { key: "drawing_path", cat: "도면", name: "도면 복사", desc: "BOM 엑셀 도면번호로 도면 파일 찾아 복사·분류 배포", icon: "복" },
    { key: "dwg_edit", cat: "도면", name: "도면 수정", desc: "폴더의 도면을 한꺼번에 고침(저장 형식·레이어·글자)", icon: "수" },
    { key: "bom_compare", cat: "BOM", name: "BOM 비교", desc: "두 BOM의 추가·삭제·변경", icon: "비" },
    { key: "bom_check", cat: "BOM", name: "BOM 검사", desc: "BOM검사", icon: "대" },
  ];
  const q = new URLSearchParams(location.search);
  const mobile = q.has("mobile");   // 안드로이드 실행 흉내(R0688) — 진짜는 Rust `cfg(mobile)`: 도구가 할 일 하나, 시작 때 열린 탭 없음
  const meta = (tool, num) => ({ tool, num, label: "", hide_paren: false, color: null, pinned: false });
  const id = (tool, n) => (n <= 1 ? tool : `${tool}#${n}`);
  let ws = { version: 1, split: { on: false, ratio: 0.5 }, panes: { left: ["shortcuts"], right: [] }, active: { left: "shortcuts", right: null }, focus: "left", instances: { shortcuts: meta("shortcuts", 1) } };
  if (mobile) ws = { version: 1, split: { on: false, ratio: 0.5 }, panes: { left: [], right: [] }, active: { left: null, right: null }, focus: "left", instances: {} };
  if (q.has("teal")) ws.instances.shortcuts.color = "teal";   // 저장돼 있던 색 라벨(첫 그림부터 점이 그려져야 함)
  let presets = [];
  const ui = { font_scale: 1, toolbox_pinned: false, splits: {}, columns: {} };
  const settings = {};   // 도구 설정 섹션(진짜는 settings.json)
  // `?persist` — 앱을 끄고 다시 켠 것을 흉내 낸다(R0714 상태 기억 시험): 작업 공간·프리셋·화면 기억·도구 설정을 localStorage 에 적어 두었다가 다음 로드에서 되살린다. 진짜 저장은 Rust(settings.json)가 한다
  const PERSIST = q.has("persist"), PKEY = "mock.hub.persist";
  if (PERSIST) { try { const s = JSON.parse(localStorage.getItem(PKEY)); if (s) { ws = s.ws; presets = s.presets; Object.assign(ui, s.ui); Object.assign(settings, s.settings); } } catch { /* 처음 켬 */ } }
  const persist = () => { if (PERSIST) localStorage.setItem(PKEY, JSON.stringify({ ws, presets, ui, settings })); };
  const COLORS = [["red", "빨강", "#ef4444"], ["orange", "주황", "#f97316"], ["yellow", "노랑", "#eab308"], ["green", "초록", "#22c55e"], ["teal", "청록", "#14b8a6"], ["blue", "파랑", "#3b82f6"], ["purple", "보라", "#a855f7"], ["pink", "분홍", "#ec4899"]];
  const listeners = {};  // 이벤트 이름 → [fn]
  const merge = (a, b) => { for (const [k, v] of Object.entries(b)) a[k] = v && typeof v === "object" && !Array.isArray(v) && a[k] && typeof a[k] === "object" ? merge(a[k], v) : v; return a; };
  const calls = [];
  window.__calls = calls;
  window.__ui = ui;
  window.__settings = settings;
  window.__listenerNames = () => Object.keys(listeners).filter((k) => listeners[k].length);   // 지금 듣고 있는 이벤트 이름들(시험이 연결을 본다)
  window.__emit = (name, payload) => (listeners[name] || []).forEach((f) => f({ payload }));   // 앱(Rust)이 보내는 이벤트 흉내
  const clone = (x) => JSON.parse(JSON.stringify(x));
  const all = () => [...ws.panes.left, ...ws.panes.right];
  const nameOf = (i) => TOOLS.find((t) => t.key === ws.instances[i].tool).name;
  const view = () => {
    const labels = {};
    for (const i of all()) {
      const m = ws.instances[i], n = all().filter((x) => ws.instances[x].tool === m.tool).length;
      const base = nameOf(i);
      labels[i] = m.label ? (m.hide_paren ? `${base} ${m.label}` : `${base} (${m.label})`) : n > 1 ? `${base} (${m.num})` : base;
    }
    return { ws: clone(ws), labels, presets: presets.map((p) => p.name) };
  };
  const fix = (side, near) => {
    const l = ws.panes[side];
    if (!l.length) ws.active[side] = null;
    else if (!l.includes(ws.active[side])) ws.active[side] = l[Math.min(near ?? 0, l.length - 1)];
  };
  const at = (list, index, v) => { const j = index == null ? list.length : Math.max(0, Math.min(list.length, index)); list.splice(j, 0, v); };
  const handlers = {
    float_tab_list: () => [],   // 시작 때 부르는 '열린 새 창 목록' — 떠 있는 창 모의(mock_float.js)가 없으면 빈 목록
    app_info: () => ({ app: "DrawBOM", pack: "ErgoHub", title: "ErgoHub", subtitle: "업무 종합 도구", version: "2.0.0", portable: q.has("portable"), tools: mobile ? TOOLS.filter((t) => t.key === "todo") : TOOLS, mobile, view: view(), ws_from: "new", font_scale: ui.font_scale, toolbox_pinned: ui.toolbox_pinned, mem: { splits: ui.splits, columns: ui.columns }, notices: q.has("notice") ? [{ title: "알림", level: "ok", text: "새 판 2.0.0 으로 바뀌었습니다." }] : [] }),
    ws_open: ({ tool, side, index }) => {
      if (side === "right" && !ws.split.on) side = "left";
      side = side || ws.focus;
      if (side === "right") ws.split.on = true;
      const used = all().map((i) => ws.instances[i]).filter((m) => m.tool === tool).map((m) => m.num);
      let n = 1; while (used.includes(n)) n++;
      const iid = id(tool, n);
      ws.instances[iid] = meta(tool, n); at(ws.panes[side], index, iid); ws.active[side] = iid; ws.focus = side;
      return view();
    },
    ws_close: ({ id: i }) => {
      if (ws.instances[i].pinned) throw "고정된 탭입니다 — 닫으려면 먼저 고정을 푸세요(핀 단추 또는 탭 우클릭 [고정 풀기])";
      const side = ws.panes.left.includes(i) ? "left" : "right", k = ws.panes[side].indexOf(i);
      ws.panes[side].splice(k, 1); delete ws.instances[i]; fix(side, k); return view();
    },
    ws_move: ({ id: i, to, index }) => {
      const frm = ws.panes.left.includes(i) ? "left" : "right", k = ws.panes[frm].indexOf(i);
      if (frm === to) { const j = Math.max(0, Math.min(index ?? ws.panes[to].length, ws.panes[to].length)); ws.panes[frm].splice(k, 1); ws.panes[frm].splice(j > k ? j - 1 : j, 0, i); ws.active[to] = i; return view(); }
      ws.panes[frm].splice(k, 1); at(ws.panes[to], index, i); fix(frm, k); ws.active[to] = i;
      if (to === "right") ws.split.on = true;
      ws.focus = ws.split.on ? to : "left"; return view();
    },
    ws_set_split: ({ on }) => {
      if (on === ws.split.on) return view();
      ws.split.on = on;
      if (on && !ws.panes.right.length && ws.panes.left.length > 1) { const p = ws.panes.left.splice(ws.panes.left.length - 1, 1)[0]; ws.panes.right = [p]; ws.active.right = p; fix("left"); }
      if (!on) { ws.panes.left.push(...ws.panes.right); ws.panes.right = []; ws.active.right = null; ws.focus = "left"; }
      return view();
    },
    ws_set_ratio: ({ ratio }) => { ws.split.ratio = Math.round(Math.min(0.95, Math.max(0.05, ratio)) * 1000) / 1000; return view(); },
    ws_set_order: ({ side, order }) => { ws.panes[side] = order; return view(); },
    ws_reset_order: () => { const o = TOOLS.map((t) => t.key); for (const s of ["left", "right"]) ws.panes[s].sort((a, b) => o.indexOf(ws.instances[a].tool) - o.indexOf(ws.instances[b].tool) || ws.instances[a].num - ws.instances[b].num); return view(); },
    ws_update_meta: ({ id: i, patch }) => { Object.assign(ws.instances[i], patch); return view(); },
    ws_set_active: ({ id: i }) => { const side = ws.panes.left.includes(i) ? "left" : "right"; ws.active[side] = i; ws.focus = ws.split.on ? side : "left"; return view(); },
    preset_save: ({ name }) => { presets.push({ name: name.trim(), layout: clone(ws) }); return view(); },
    preset_overwrite: ({ name }) => { presets.find((p) => p.name === name).layout = clone(ws); return view(); },
    preset_rename: ({ old, new: n }) => { presets.find((p) => p.name === old).name = n.trim(); return view(); },
    preset_delete: ({ name }) => { presets = presets.filter((p) => p.name !== name); return view(); },
    preset_move: ({ name, to }) => { const i = presets.findIndex((p) => p.name === name); const [it] = presets.splice(i, 1); presets.splice(Math.max(0, Math.min(to, presets.length)), 0, it); return view(); },
    preset_apply: ({ name }) => { ws = clone(presets.find((p) => p.name === name).layout); return view(); },
    ui_set: ({ key, value }) => { ui[key] = value; return null; },
    ui_mem_set: ({ kind, key, value }) => { if (!["splits", "columns"].includes(kind)) throw `기억 종류가 틀립니다: ${kind}`; ui[kind][key] = value; return null; },
    settings_get: ({ section }) => clone(settings[section] || {}),
    settings_save: ({ section, values }) => { if (/^ui(_filer)?(#|$)/.test(section)) throw `\`${section}\` 섹션은 틀이 관리합니다`; return clone(merge((settings[section] ||= {}), clone(values))); },
    settings_replace: ({ section, values }) => { if (/^ui(_filer)?(#|$)/.test(section)) throw `\`${section}\` 섹션은 틀이 관리합니다`; return clone(Object.assign((settings[section] ||= {}), clone(values))); },
    labels_get: ({ scope }) => ({ scope, choices: COLORS.map(([key, text, hex]) => ({ key, hex, text, group: "color", tip: `색상 라벨: ${text}` })) }),
    shell_open: ({ path }) => { if (path.includes("없는")) throw "경로가 없습니다: " + path; return null; },
    dialog_open_file: ({ opts }) => (window.__dialogResult ?? null),
    dialog_save_file: ({ opts }) => (window.__dialogResult ?? null),
    dialog_folder: ({ opts }) => (window.__dialogResult ?? null),
    clipboard_write: ({ text }) => { window.__clip = text; return null; },
    app_exit: () => null,
    app_close_state: ({ state }) => { if (!["pending", "asking", "idle"].includes(state)) throw `종료 처리 상태가 틀립니다: ${state}`; window.__closeState = state; (window.__closeLog ||= []).push(state); return null; },
    app_show: () => null,
    app_started: () => null,
    win_drag: () => null,         // 창 끌기 시작(web/js/windrag.js — 진짜는 Rust `win_drag`)
    win_toggle_max: () => null,   // 머리 줄 두 번 누르기 최대화·복귀(진짜는 Rust `win_toggle_max`)
  };
  // 도구별 모의(`tests/web/mock_<도구 키>.js`)가 자기 명령을 더하는 자리 — 이 파일(틀)은 도구 일이 고치지 않는다. 도구 모의 파일은 이 파일 다음에 실려 `window.__mock.handlers.<명령> = fn` 으로 더한다.
  window.__mock = { handlers, ui, settings, clone, merge };
  const win = {
    minimize: async () => calls.push("win.minimize"),
    toggleMaximize: async () => { win.max = !win.max; calls.push("win.toggleMaximize"); window.dispatchEvent(new Event("resize")); },
    close: async () => calls.push("win.close"),
    setFullscreen: async (v) => { win.full = v; calls.push(`win.setFullscreen:${v}`); },
    isFullscreen: async () => !!win.full,
    isMaximized: async () => !!win.max,
    setAlwaysOnTop: async (v) => calls.push(`win.setAlwaysOnTop:${v}`),
    onResized: async () => () => {},
  };
  window.__TAURI__ = {
    core: { invoke: async (wired, args = {}) => { const cmd = wired.startsWith("plugin:hub|") ? wired.slice(11) : wired; calls.push(cmd); const f = handlers[cmd]; if (!f) throw `알 수 없는 명령: ${cmd}`; const r = await f(args); persist(); return r; } },
    window: { getCurrentWindow: () => win },
    event: { listen: async (name, fn) => { (listeners[name] ||= []).push(fn); return () => { listeners[name] = listeners[name].filter((f) => f !== fn); }; } },
  };
})();
