// 떠 있는 창(W8) 화면 시험용 가짜 명령 — 규칙은 Rust(drawbom-core::float)가 진짜이고 여기는 창 화면이 부르는 명령의 모양만 흉내 낸다.
// 창 화면(web/float/*.html)은 주소 인자로 어떤 창인지 정한다: ?kind=toolbox&side=left · ?kind=tab&key=shortcuts · ?kind=clock · ?kind=meeting&key=<회의 id> · ?kind=alarm.
(() => {
  const M = window.__mock;
  if (!M) return;
  const H = M.handlers, q = new URLSearchParams(location.search);
  const calls = window.__calls;
  const emitted = (window.__emitted = []);
  window.__floatOpen = "opened";          // float_tab_open 이 돌려줄 값(시험이 "failed" 로 바꿔 본다)
  window.__flushFail = "";                 // float_flush_all 이 던질 글
  const tools = () => H.app_info().tools;
  const viewWith = (key) => {
    let v = H.ws_update_meta({ id: "shortcuts", patch: {} });
    if (key && !v.ws.instances[key]) { const tool = key.split("#")[0]; v = H.ws_open({ tool, side: "left" }); }
    return v;
  };
  window.__toolboxFail = "";               // float_toolbox_open 이 던질 글(주인이 아님·창 만들기 실패 흉내)
  window.__floatOpenFail = "";             // float_tab_open 이 던질 글
  window.__flushArgs = [];                 // float_flush_all 이 받은 인자들(종료 준비·확정 두 단계 — save_only)
  H.float_toolbox_open = ({ side }) => { if (window.__toolboxFail) throw window.__toolboxFail; window.__toolboxOpens = (window.__toolboxOpens || 0) + 1; window.__toolboxSide = side; return null; };   // 설정·업데이트 시험(conf_check)이 세어 본다
  H.float_tab_open = () => { if (window.__floatOpenFail) throw window.__floatOpenFail; return window.__floatOpen; };
  H.float_tab_front = () => true;
  window.__canOpenFail = "";               // float_can_open 이 던질 글(주인이 아님 흉내 — 저장·마무리 훅이 돌기 전에 거절)
  window.__forgetFail = "";                // float_tab_forget 이 던질 글(그 창이 저장하지 못해 닫지 않음 흉내)
  window.__floatList = [];                 // float_tab_list 가 돌려줄 id들(허브 탭을 다시 읽었을 때 이미 새 창에 있는 탭)
  window.__rustEmitted = [];               // Rust 가 낸 이벤트(float:action …) — 허브 화면은 내보내지 못하고 명령으로 부탁한다
  H.float_can_open = () => { if (window.__canOpenFail) throw window.__canOpenFail; return null; };
  // `?floatlist=a,b` — 허브 탭을 다시 읽었을 때 이미 새 창에 있는 탭. `&listgate=1` 이면 시험이 `window.__releaseList()` 를 부를 때까지 답을 미룬다(목록을 기다리는 사이 새 창이 닫히는 경주)
  H.float_tab_list = () => {
    const ids = q.get("floatlist") ? q.get("floatlist").split(",") : window.__floatList.slice();
    return q.get("listgate") ? new Promise((res) => { window.__releaseList = () => res(ids); }) : ids;
  };
  H.float_task_edit = ({ key, id, find }) => { window.__rustEmitted.push({ name: "float:action", payload: { action: "edit_task", key, id, find: find || "" } }); return null; };
  H.float_tab_forget = () => { if (window.__forgetFail) throw window.__forgetFail; return null; };
  H.float_flush_all = (args) => { window.__flushArgs.push(args || {}); if (window.__flushFail) throw window.__flushFail; return null; };
  H.float_flush_done = () => null;
  H.float_ready = () => null;
  H.float_close_me = () => null;
  H.float_close_ack = () => null;
  H.float_set_ontop = () => null;
  H.float_toolbox_choose = ({ tool, side }) => H.ws_open({ tool, side });
  H.float_info = () => {
    const kind = q.get("kind") || "toolbox", key = q.get("key") || "";
    const ui = M.ui;
    return { label: `float-${kind}-1`, kind, key, payload: JSON.parse(q.get("payload") || "{}"), app: "ErgoHub", tools: tools(), font_scale: Number(q.get("k")) || ui.font_scale, mem: { splits: ui.splits, columns: ui.columns }, toolbox_pinned: ui.toolbox_pinned, view: viewWith(kind === "tab" ? key : "") };
  };
  // ---- 바탕화면 시계 창(float_clock_*) — 값 모양은 진짜 Rust 가 만든 자료(tests/fixtures/float/clock_*.json, float_check.mjs 가 window.__FIXTURES 로 넣는다)
  const last = (window.__last = {});
  const def = (name, fn) => { H[name] = (args = {}) => { last[name] = args; return fn(args); }; };
  window.__clockFixture = q.get("fixture") || "clock_digital";
  window.__clockState = { on: true };      // 시험이 바꿔 쓰는 상태 덮어쓰기
  window.__clockStyle = {};
  window.__fit = null;
  def("float_clock_tick", () => {
    const f = JSON.parse(JSON.stringify(window.__FIXTURES[window.__clockFixture]));
    Object.assign(f.state, window.__clockState); Object.assign(f.style, window.__clockStyle);
    f.scale_label = Math.round(f.state.scale * 100) + "%";
    return f;
  });
  def("float_clock_set", ({ values }) => { Object.assign(window.__clockState, values); return { ...window.__clockState }; });
  def("float_clock_scale", ({ delta }) => { const s = window.__clockState; const cur = s.scale ?? 1; s.scale = delta === 0 ? 1 : Math.round((cur + delta * 0.1) * 10) / 10; return { ...s }; });
  def("float_clock_popup", () => null);
  def("float_clock_next", () => "알람 14:00 회의 준비");
  def("float_clock_fit", ({ seq, width, height }) => { window.__fit = { seq, width, height }; return null; });
  def("float_clock_set_on", ({ on }) => { window.__clockState.on = on; return { ...window.__clockState }; });
  def("float_flush_done", () => null);   // 실패 글을 `__last` 로 본다
  // 허브 화면이 해 줄 일(R0748) — 시험이 `window.__actions` 에 넣고 `float:actions` 를 보내면 화면이 가져간다(Rust `push_action`·`float_actions_take` 와 같은 모양)
  window.__actions = [];
  def("float_actions_take", () => { const list = window.__actions; window.__actions = []; return list; });
  window.__pushAction = (a) => { window.__actions.push(a); window.__emit("float:actions", {}); };
  def("float_all_off", () => null);
  def("float_all_on", () => null);
  def("float_show_main", () => null);
  window.__meet = { close: false, title: "회의 · 주간 회의", text: "2026-10-06 · 주간 회의\n참석: 가, 나\n\n[결정]\n- 도면 배포 일정 확정 (가 · 2026-10-09)\n\n[할 일]\n- BOM 정리 (나)", ontop: false };
  def("float_meeting_poll", () => ({ ...window.__meet }));
  def("float_meeting_ontop", ({ on }) => { window.__meet.ontop = on; return null; });
  def("float_meeting_down", () => { if (window.__meetFail) throw "저장하지 못해 아직 닫지 않았습니다 — 잠시 뒤 다시 저장합니다"; return true; });
  def("float_meeting_open", () => null);
  window.__alarmFail = "";                  // float_alarm_act 가 던질 글(저장 실패 흉내)
  def("float_alarm_fit", ({ seq }) => { window.__alarmFitSeq = (window.__alarmFitSeq || []).concat(seq); return null; });
  def("float_alarm_act", () => { if (window.__alarmFail) throw window.__alarmFail; return null; });
  // 이벤트·창 흉내: 보낸 이벤트를 기록한다(본 창이 float:ws 를 내보내는지 본다)
  window.__TAURI__.event.emit = async (name, payload) => { emitted.push({ name, payload }); calls.push("emit:" + name); };
  Object.assign(window.__TAURI__.window.getCurrentWindow(), { startResizeDragging: async (d) => calls.push("win.startResizeDragging:" + d) });
})();
