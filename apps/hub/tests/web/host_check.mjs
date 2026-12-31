// 호스트 어댑터 시험(R0714) — web/js/host.js 의 길 가르기(플러그인·단독판 명령·실행 파일 주인 전용)가 Rust 쪽과 어긋나지 않는지(정적)와,
// 껍데기 탭처럼 `window.__ergo` 가 있을 때(내장) 화면이 창 틀·떠 있는 창·업데이트 입구를 안 만들고 단독판 명령을 부르기 전에 거절하는지(헤드리스 크롬 + 모의)를 본다.
// 진짜 권한 거절(ACL)은 ErgoDesigner 껍데기 --bench 가 본다. 사용: node tests/web/host_check.mjs <크롬 경로> <캡처 폴더>
import { readFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { launch } from "./harness.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const [chrome, outDir] = process.argv.slice(2);
if (!chrome || !outDir) { console.log("사용: node tests/web/host_check.mjs <크롬 경로> <캡처 폴더>"); process.exit(2); }
const T = await launch(chrome, outDir, { prelude: "window.__ergo = { id: 'tab-hub', invoke() {}, report(k) { (window.__reports ||= []).push(k); } };" });
const { A, check, sleep } = T;
const { ev } = A;
const src = (p) => readFileSync(resolve(here, p), "utf8");
const names = (text) => [...text.matchAll(/allow-([a-z0-9-]+)/g)].map((m) => m[1].replace(/-/g, "_"));

try {
  // ───────── 1. 정적 — host.js 가 Rust 와 같은 목록을 가졌나
  const hostJs = await import(pathToFileURL(resolve(here, "../../web/js/host.js")).href + "?static");
  // 단독판 실행 파일(걷음, R0748 — 마지막 코드 cc4a4294 의 host_cmd.rs)이 받던 명령. 껍데기는 이 이름들을 받지 않으므로 탭은 부르기 전에 거절한다.
  const HOST_WANT = ["app_show", "app_started", "app_exit", "app_close_state", "win_drag", "win_toggle_max"];
  check("HOST_COMMANDS = 걷은 단독판 실행 파일이 받던 명령(껍데기가 받지 않아 탭이 거절할 목록)", [...hostJs.HOST_COMMANDS].sort().join() === [...HOST_WANT].sort().join(), String(hostJs.HOST_COMMANDS));
  const perm = src("../../crates/hub-plugin/permissions/default.toml");
  const sets = perm.split("[[set]]").slice(1);
  const setOf = (id) => sets.find((t) => t.includes(`identifier = "${id}"`));
  const ownerSet = setOf("owner");
  const floatSet = setOf("float");
  const ownerNames = names(ownerSet.slice(ownerSet.indexOf("permissions")));
  const floatNames = names(floatSet.slice(floatSet.indexOf("permissions")));
  const defaultNames = names(perm.slice(0, perm.indexOf("[[set]]")).slice(perm.indexOf("permissions")));
  check("owner 묶음 = update_* 와 conf_restart 만(권한 목록과 host.js 의 가르기가 같음)", ownerNames.length > 10 && ownerNames.every((n) => hostJs.isOwner(n)), ownerNames.filter((n) => !hostJs.isOwner(n)).join());
  check("default 묶음에는 owner 명령이 하나도 없음", defaultNames.length > 100 && defaultNames.every((n) => !hostJs.isOwner(n)), defaultNames.filter((n) => hostJs.isOwner(n)).join());
  check("float 묶음 = float_* 만, default 에는 float_* 가 없음(R0748)", floatNames.length > 20 && floatNames.every((n) => hostJs.isFloat(n)) && defaultNames.every((n) => !hostJs.isFloat(n)), floatNames.filter((n) => !hostJs.isFloat(n)).join());
  check("default 묶음에는 단독판 명령이 없음", defaultNames.every((n) => !hostJs.isHost(n)), defaultNames.filter((n) => hostJs.isHost(n)).join());

  // ───────── 2. wire — 접두 붙이기
  check("wire: 일반 명령은 plugin:hub| 접두", hostJs.wire("app_info") === "plugin:hub|app_info" && hostJs.wire("ws_open") === "plugin:hub|ws_open");
  check("wire: 단독판 명령·이미 플러그인 길은 그대로, float_* 는 플러그인 길(R0748)", hostJs.wire("app_show") === "app_show" && hostJs.wire("float_open") === "plugin:hub|float_open" && hostJs.wire("plugin:fs|exists") === "plugin:fs|exists");
  check("wire: 실행 파일을 바꾸는 명령도 플러그인 길(권한은 owner 묶음)", hostJs.wire("update_check") === "plugin:hub|update_check" && hostJs.wire("conf_restart") === "plugin:hub|conf_restart");
  check("tabCannot: 탭 안에서만 단독판·owner 명령·허락 안 된 float_* 를 막음", hostJs.tabCannot("app_exit", true) && hostJs.tabCannot("update_fetch", true) && hostJs.tabCannot("conf_restart", true) && hostJs.tabCannot("float_toolbox_choose", true)
    && hostJs.tabCannot("float_set_ontop", true) && hostJs.tabCannot("float_all_off", true) && hostJs.tabCannot("float_flush_done", true)
    && hostJs.TAB_FLOAT.every((c) => !hostJs.tabCannot(c, true)) && !hostJs.tabCannot("app_info", true) && !hostJs.tabCannot("app_exit", false) && !hostJs.tabCannot("float_toolbox_choose", false));
  // 도구 모음 창·탭 새 창을 여는 쪽(R0748): 허브 탭이 부를 수 있는 float_* 는 시계·회의·쌓인 일에 더해 도구 모음 열기, 탭 새 창 열기 가능 확인·열기·앞으로·닫기·목록, 새 창 할 일 탭에 일 맡기기, 끝내기 전 저장
  const WANT_TAB_FLOAT = ["float_clock_set_on", "float_meeting_open", "float_actions_take", "float_toolbox_open", "float_can_open", "float_tab_open", "float_tab_front", "float_tab_forget", "float_tab_list", "float_task_edit", "float_flush_all"];
  check("TAB_FLOAT = 시계·회의·쌓인 일 + 도구 모음 열기 + 탭 새 창 열기 확인·열기·앞으로·닫기·목록 + 일 맡기기 + 저장", WANT_TAB_FLOAT.sort().join() === [...hostJs.TAB_FLOAT].sort().join(), String(hostJs.TAB_FLOAT));
  const tabCap = JSON.parse(src("../../../../shell/capabilities/tab-hub.json"));
  const capFloat = tabCap.permissions.filter((x) => typeof x === "string" && x.startsWith("hub:allow-float-")).map((x) => x.slice("hub:allow-".length).replace(/-/g, "_"));
  check("허브 탭 capability 의 float 권한 = host.js TAB_FLOAT (화면과 권한이 같은 목록)", capFloat.sort().join() === [...hostJs.TAB_FLOAT].sort().join(), `${capFloat} / ${hostJs.TAB_FLOAT}`);
  const floatCap = JSON.parse(src("../../../../shell/capabilities/float.json"));
  const tabWinCap = JSON.parse(src("../../../../shell/capabilities/float-tab.json"));
  check("허브 탭 capability 에 hub:float 묶음·도구 모음 선택·맨 위 고정·창 닫기 명령은 없음(떠 있는 창 capability 만)", !tabCap.permissions.includes("hub:float") && !capFloat.some((n) => ["float_toolbox_choose", "float_set_ontop", "float_close_me", "float_all_off", "float_all_on", "float_flush_done", "float_info"].includes(n)) && floatCap.permissions.includes("hub:float"));
  // R0748 결함 찾기 1회차 9: 허브 탭은 이벤트를 내보내지 못한다(듣기·듣기 해제만) — float:ws·float:action 은 Rust 가 낸다
  check("허브 탭 capability 에 core:event:allow-emit(·emit-to·core:event:default·core:default)이 없고 듣기·듣기 해제만 있음", !tabCap.permissions.some((x) => /^core:event:(allow-emit|allow-emit-to|default)$/.test(x) || x === "core:default") && tabCap.permissions.includes("core:event:allow-listen") && tabCap.permissions.includes("core:event:allow-unlisten"), tabCap.permissions.filter((x) => /core:/.test(x)).join());
  // R0748 결함 찾기 1회차 10: 탭 새 창(float-tab-*)은 hub:float 묶음 없이 화면이 실제로 부르는 낱개만, 나머지 떠 있는 창(float.json)은 탭 새 창을 포함하지 않는다
  const WANT_WIN_TAB = ["float_info", "float_ready", "float_close_ack", "float_close_me", "float_set_ontop", "float_flush_done", "float_clock_set_on", "float_meeting_open"];
  const tabWinFloat = tabWinCap.permissions.filter((x) => typeof x === "string" && x.startsWith("hub:allow-float-")).map((x) => x.slice("hub:allow-".length).replace(/-/g, "_"));
  check("탭 새 창 capability: windows=float-tab-* · hub:float 묶음 없음 · float_* 낱개 = 화면이 부르는 여덟(열거)", tabWinCap.windows.join() === "float-tab-*" && !tabWinCap.permissions.includes("hub:float") && tabWinFloat.sort().join() === WANT_WIN_TAB.sort().join() && tabWinCap.permissions.includes("hub:default"), `${tabWinCap.windows} / ${tabWinFloat}`);
  check("탭 새 창 capability 에 새 창 열기·닫기·목록·저장 시키기·플로팅 모두 끄기·시계·회의·알람 전용·도구 모음 선택 명령이 없음", !tabWinFloat.some((n) => ["float_toolbox_open", "float_toolbox_choose", "float_tab_open", "float_tab_front", "float_tab_forget", "float_tab_list", "float_can_open", "float_task_edit", "float_flush_all", "float_all_off", "float_all_on", "float_show_main", "float_actions_take"].includes(n) || /^float_(clock|meeting|alarm)_/.test(n) && !["float_clock_set_on", "float_meeting_open"].includes(n)), tabWinFloat.join());
  check("나머지 떠 있는 창 capability(float.json)는 도구 모음·시계·회의·알람 창만(float-tab-* 에 겹치지 않음)", floatCap.windows.join() === "float-toolbox-*,float-clock-*,float-meeting-*,float-alarm-*" && !floatCap.windows.some((w) => /^float-tab/.test(w) || w === "float-*"), floatCap.windows.join());
  // R0748 결함 찾기 2회차 5: 떠 있는 창(float.json·float-tab.json)도 이벤트는 듣기·듣기 해제만 — core:default(emit·emit_to 포함)를 쓰지 않는다. 새 창 스크립트가 float:tab-closed·float:flush 같은 앱 알림을 흉내 내지 못하게
  for (const [nm, cap] of [["float.json", floatCap], ["float-tab.json", tabWinCap]]) {
    check(`${nm}: core:default·core:event:allow-emit·allow-emit-to·core:event:default 가 없고 이벤트는 듣기·듣기 해제만`, !cap.permissions.some((x) => x === "core:default" || /^core:event:(allow-emit|allow-emit-to|default)$/.test(x)) && cap.permissions.includes("core:event:allow-listen") && cap.permissions.includes("core:event:allow-unlisten"), cap.permissions.filter((x) => /core:/.test(x)).join());
  }
  // 화면이 부르는 float_* 를 소스에서 읽어 탭 새 창에 허락한 것이 모자라지 않음 — 탭 새 창이 쓰는 파일(float/tab.js·common.js·도구 코드 전체 중 float_ 부름)
  const usedByTabWin = new Set();
  for (const f of ["js/float/tab.js", "js/float/common.js", "js/tools/todo/plan.js", "js/tools/todo/clock.js", "js/settingschanged.js"]) for (const m of src("../../web/" + f).matchAll(/invoke\(\s*"(float_[a-z_]+)"/g)) usedByTabWin.add(m[1]);
  check("탭 새 창 화면이 부르는 float_* 가 모두 그 창 capability 에 있음", [...usedByTabWin].every((n) => tabWinFloat.includes(n)), [...usedByTabWin].filter((n) => !tabWinFloat.includes(n)).join());
  check("notInTab: 다시 시작은 따로 안내", hostJs.notInTab("conf_restart").includes("직접 닫았다가") && hostJs.notInTab("update_check").includes("쓰지 않는 기능"));

  // ───────── 3. 내장(window.__ergo) 화면
  await A.send("Page.navigate", { url: T.base });
  await A.waitFor("document.querySelector('#app > .panes .tabbar-more')", 8000);
  await sleep(500);
  check("data-frame = embedded", (await ev("document.documentElement.dataset.frame")) === "embedded");
  // R0746 나4: 탭 안은 머리 줄이 없고, 칸 탭 줄 끝 [⋯] 메뉴가 글자 크기·도구 모음·화면 분할·설정을 맡는다
  check("탭 안에 머리 줄(#app > .head)이 없음", (await ev("!document.querySelector('#app > .head')")) === true);
  await A.click(".pane.left .tabbar-more");
  await sleep(300);
  const headText = await ev("[...document.querySelectorAll('.menu .mi')].map((b) => b.textContent)");
  const bad = headText.filter((t) => /전체화면|플로팅|최소화|최대화|닫기|ErgoBot|v\\d|ErgoHub/i.test(t));
  check("[⋯] 메뉴에 창 단추·전체화면·떠 있는 창·ErgoBot·버전·제목이 없음", bad.length === 0, bad.join(" ; "));
  check("[⋯] 메뉴에 화면 분할·도구 모음·글자 크기·설정은 있음", ["화면 분할", "도구 모음", "글자 크기", "설정"].every((k) => headText.some((t) => t.includes(k))), headText.join(" ; "));
  await ev("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))");
  const calls = await ev("window.__calls");
  check("시작에 app_show·app_started 를 안 부름(본 창 보이기는 단독판 몫)", !calls.includes("app_show") && !calls.includes("app_started"), calls.join());
  check("시작에 떠 있는 창 준비(float_info·float_ready 등)를 안 부름 — 쌓인 일 가져오기(float_actions_take)·열린 새 창 목록(float_tab_list)만 부름", !calls.some((c) => c.startsWith("float_") && !["float_actions_take", "float_tab_list"].includes(c)) && calls.includes("float_actions_take"), calls.join());
  check("app_info 는 plugin:hub| 접두로 감(모의는 접두를 떼어 기록)", calls.includes("app_info"));
  const mouse = await ev(`(async () => { try { await window.__TAURI__.core.invoke("plugin:hub|app_info"); return "ok"; } catch (e) { return String(e); } })()`);
  check("접두 길은 모의가 받음", mouse === "ok" || typeof mouse === "object", String(mouse));
  // 글자 크기 단추(R0746 결함 찾기 1회차 1번): 탭 안에는 버전 단추가 없는데 conf_changelog 가 맨 앞 접힘 칸(=글자 크기)을 버전 단추로 갈아 끼우면
  // 글자 크기를 눌러도 업데이트 내역 창이 열렸다. 모의(mock_conf)가 conf_changelog 값을 돌려줘 이 길이 실제로 도는 상태에서 본다.
  await ev("window.__calls.length = 0");
  await A.click(".pane.left .tabbar-more");
  await sleep(300);
  await A.clickText(".menu .mi", "글자 크기");
  await sleep(400);
  const fontPress = await ev("({ menu: [...document.querySelectorAll('.menu .mh')].map((e) => e.textContent), dialog: !!document.querySelector('[role=dialog]:not(.pop, .row-pop)'), title: [...document.querySelectorAll('#app button')].map((b) => b.title).filter(Boolean) })");
  check("탭 안 '글자 크기 ▾' 는 글자 크기 메뉴를 열고 업데이트 내역 창을 열지 않음(가1 뒤 결함)", fontPress.menu.includes("글자 크기") && !fontPress.dialog && !fontPress.title.some((t) => /업데이트 내역/.test(t)), JSON.stringify(fontPress));
  await ev("document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }))");
  // 설정 한 틀로 알림(R0746 나2 2단계): 화면이 다 그려지면 준비됨 + 줄이 있고, 값 하나를 보내도 코어 명령이 그대로 부름. 모의 코어에 창·시계 상태가 없으면 준비 전으로 남음(값을 지어내지 않음)
  const st = await ev("(async () => { await new Promise((r) => setTimeout(r, 400)); const s = window.__ergoSettings?.(); return s ? { ready: s.ready, n: (s.rows || []).length, ids: (s.rows || []).slice(0, 3).map((r) => r.id), why: s.why || '' } : null; })()");
  check("탭 안 허브는 설정 한 틀에 알릴 손잡이(__ergoSettings)를 둠 — 모의 코어가 값을 주므로 준비됨·줄 열 개 넘게", !!st && st.ready && st.n > 10, JSON.stringify(st));
  // 결함 찾기 1회차 1: 값 쓰기는 한 줄로 이어진다 — 연달아 보내도(기다리지 않고) 뒤 쓰기가 앞 쓰기가 남긴 값을 읽어 짝 값을 덮지 않는다
  await ev("window.__conf.labelSaves.length = 0; window.__ergoSetSetting('label_size', 'large'); window.__ergoSetSetting('label_px', 6); window.__ergoSetSetting('label_size', 'small');");
  await sleep(500);
  const saves = await ev("window.__conf.labelSaves");
  check("연달아 보낸 허브 값이 차례대로 쓰이고 짝 값(px)을 앞 값으로 읽어 이어 감", JSON.stringify(saves) === JSON.stringify([["large", 0], ["large", 6], ["small", 6]]), JSON.stringify(saves));
  // 설정: 탭 안 [설정] 은 이 앱 안 창이 아니라 껍데기 설정 탭의 허브 갈래를 연다(R0746 나2 2단계) — 보고 한 번, 허브 안 설정 창은 안 뜸
  await A.click(".pane.left .tabbar-more");
  await sleep(300);
  await A.clickText(".menu .mi", "설정");
  await sleep(600);
  const door = await ev("({ reports: window.__reports || [], win: !!document.querySelector('.set-win') })");
  check("탭 안 [설정] → 설정 탭 허브 갈래 열기 보고(settings_open), 허브 안 창은 안 뜸", door.reports.includes("settings_open") && !door.win, JSON.stringify(door));
  // 쪽을 지정해 부르면(설정 탭의 '허브에서 열기…') 허브 안 창이 뜨고, 거기엔 설정 탭으로 간 창·알림·시계와 업데이트·동기화가 없음
  await ev("import('/js/conf/win.js').then((m) => { m.openSettingsWindow('io'); })");
  await sleep(600);
  const pages = await ev("[...document.querySelectorAll('.set-nav-i')].map((e) => e.textContent.trim()).filter(Boolean)");
  check("허브 안 설정 창 쪽 목록은 내보내기·저장 위치·태그뿐(창·알림·시계·업데이트·동기화 없음)", pages.length === 3 && !pages.some((t) => /업데이트|동기화|창·알림|시계/.test(t)), pages.join(" ; "));
  await A.shot("host-embedded-settings");
  // 창·시계 쪽을 달라는 옛 부름은 설정 탭으로 돌린다
  await ev("window.__reports.length = 0; import('/js/conf/win.js').then((m) => { m.openSettingsWindow('clock'); })");
  await sleep(300);
  check("탭 안에서 시계 쪽을 달라는 부름은 설정 탭으로 돌린다", (await ev("window.__reports")).includes("settings_open"));
  // 설정 창 글에 은퇴한 ErgoLauncher 가 없음(R0746 가1) — 남은 쪽 셋
  const launcherLeft = [];
  for (const label of pages) {
    await A.clickText(".set-nav-i", label); await sleep(500);
    const t = await ev("document.querySelector('.set-pane').textContent");
    if (/ErgoLauncher/.test(t)) launcherLeft.push(label);
  }
  // 저장 위치 쪽(R0746 가2): 한 볼트가 자리를 정한 실행(forced)이면 바꾸는 입구가 없고 안내 한 줄만, 아니면 지금처럼
  const locPane = async () => { await A.clickText(".set-nav-i", "저장 위치"); await sleep(500); return ev("({ text: document.querySelector('.set-pane').textContent, btns: [...document.querySelectorAll('.set-pane button')].map((b) => b.textContent.trim()), inputs: document.querySelectorAll('.set-pane input').length })"); };
  const free = await locPane();
  check("저장 위치(볼트가 안 정함): 폴더 고르기가 그대로 있음", free.btns.includes("폴더 고르기…") && !/디자이너 볼트가 정해요/.test(free.text), JSON.stringify(free));
  await ev("window.__conf.location.forced = true");
  await A.clickText(".set-nav-i", "내보내기"); await A.clickText(".set-nav-i", "저장 위치"); await sleep(500);
  const forced = await locPane();
  check("저장 위치(볼트가 정함): 안내 한 줄 + 지금 위치만, 고르기·옮기기 입구가 없음", /자리는 디자이너 볼트가 정해요/.test(forced.text) && !forced.btns.some((b) => /고르기|기본 자리|옮기기|쓰기/.test(b)) && forced.btns.includes("지금 위치 열기"), JSON.stringify(forced));
  await A.shot("host-embedded-location-forced");
  check("설정 창 남은 쪽에 'ErgoLauncher' 문구가 없음(R0746 가1)", launcherLeft.length === 0, launcherLeft.join());

  // ───────── 4. 첫 복사가 실패해 안 열린 화면 — [DrawBOM 자료 없이 시작]
  const failScreen = async (query) => {
    await A.send("Page.navigate", { url: `${T.base}?startfail=${encodeURIComponent("복사하지 못했습니다 — 까닭\n\n둘째 줄")}${query}` });
    await A.waitFor("document.body && document.body.textContent.includes('시작하지 못했습니다')", 8000);
    await sleep(300);
  };
  const seen = () => ev("({ text: document.body.innerText, btns: [...document.querySelectorAll('button')].map((b) => b.textContent), off: document.querySelector('button')?.disabled, asked: window.__conf.startEmpty })");
  await failScreen("&splitfail");
  const first = await seen();
  check("golden_ 실패 화면: 까닭이 줄을 나눠 보이고 그 아래 [DrawBOM 자료 없이 시작] 하나", /까닭\n+둘째 줄/.test(first.text) && first.btns.join() === "DrawBOM 자료 없이 시작" && first.asked === 0, JSON.stringify(first));
  await A.shot("host-start-failed");
  await ev("window.__conf.startEmptyFail = '고른 것을 적지 못했습니다'");
  await A.clickText("button", "DrawBOM 자료 없이 시작"); await sleep(200);
  const bad1 = await seen();
  check("edge_ 적지 못하면 까닭을 보이고 다시 누를 수 있음", bad1.text.includes("고른 것을 적지 못했습니다") && bad1.off === false && !bad1.text.includes("빈 허브로"), JSON.stringify(bad1));
  await ev("window.__conf.startEmptyFail = ''");
  await A.clickText("button", "DrawBOM 자료 없이 시작"); await sleep(200);
  const done = await seen();
  check("golden_ 누르면 적고, 다시 켜는 법과 나중에 합치는 길을 알림", done.asked === 2 && done.off === true && /완전히 끝냈다가.*다시 켜면 빈 허브로/.test(done.text) && done.text.includes("[DrawBOM 자료 가져오기]"), JSON.stringify(done));
  await A.shot("host-start-empty-chosen");
  await failScreen("");
  const other = await seen();
  check("regression_ 첫 복사 실패가 아닌 까닭이면 단추가 없음", other.btns.length === 0 && other.text.includes("둘째 줄"), JSON.stringify(other));
} catch (e) {
  check("시험 중 예외 없음", false, e.stack || e);
  try { await A.shot("host-error"); } catch { /* 무시 */ }
}
await T.finish();
