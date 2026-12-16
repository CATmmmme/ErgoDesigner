// 호스트 어댑터(R0714) — 허브 화면이 Rust 에 부르는 길을 한 곳에 모은다. 화면 코드는 같고 담는 그릇만 둘이다:
//  · 허브 단독판(`ergo-hub` 실행 파일, 안드로이드 포함 — 걷음 R0748, 마지막 코드 cc4a4294. 비내장 길은 이제 웹 시험 장비만 탄다)  · ErgoDesigner 의 '허브' 탭(껍데기가 같은 플러그인을 싣고, 모든 웹뷰에 `window.__ergo` 를 넣는다 — 껍데기 `shell/src/page_init.js`)
// 허브 명령은 어디서나 플러그인 `plugin:hub|<명령>`(권한은 hub:default 를 받은 웹뷰만). 화면은 예전 이름(`invoke("app_info")`)으로 부르고 api.js 가 `wire` 로 접두를 붙인다.
// 단독판 실행 파일에만 있는 명령(HOST_COMMANDS — 본 창 보이기·종료 흐름·창 끌기)은 접두 없이 그대로 간다.
// 떠 있는 창 명령(`float_*` — 알람 울림·바탕 시계·회의 창·도구 모음·탭 새 창, R0748)도 플러그인(`plugin:hub|float_…`)에 있다 — 권한은 `hub:float`(떠 있는 창·단독판 본 창·ErgoDesigner 의 허브 탭 일부).
// 플러그인 안이지만 실행 파일을 바꾸는 명령(OWNER_PREFIXES·OWNER_COMMANDS — 업데이트·다시 시작)은 단독판 창만 권한(hub:owner)을 받는다.
// 탭 안(`embedded`)에는 단독판 명령·실행 파일을 바꾸는 명령이 없다 — 그 명령은 부르기 전에 한국어 오류로 거절하고, 화면은 창 틀·업데이트 입구를 만들지 않는다(창 틀도 껍데기가 맡는다).
// 탭 안에서 부를 수 있는 떠 있는 창 명령은 TAB_FLOAT 뿐이다 — 시계 켜기·끄기, 회의 창 띄우기, 쌓인 일 가져오기(R0748) + 도구 모음 새 창·탭 새 창을 여는 쪽(열기·앞으로·닫기·끝내기 전 저장, R0748 도구 모음 이음).
// 떠 있는 창 쪽 명령(맨 위 고정·도구 모음 선택·창 닫기·플로팅 모두 끄기 …)은 떠 있는 창(`float-*`)만 받는다 — 허브 탭 capability(shell/capabilities/tab-hub.json)와 이 목록은 시험 host_check 가 대조한다.

export const PREFIX = "plugin:hub|";
/** 단독판 실행 파일의 명령(플러그인 밖) */
export const HOST_COMMANDS = ["app_show", "app_started", "app_exit", "app_close_state", "win_drag", "win_toggle_max"];
/** 플러그인 안에서 실행 파일을 바꾸는 명령 — 이름 머리와 낱개 */
export const OWNER_PREFIXES = ["update_"];
export const OWNER_COMMANDS = ["conf_restart"];
/** 탭 안(ErgoDesigner 의 허브 탭)에서 부를 수 있는 떠 있는 창 명령 — 나머지 `float_*` 는 단독판 본 창·떠 있는 창만(탭 capability 에도 이것만 있다).
 *  앞 셋은 시계·회의·쌓인 일, 뒤는 본 화면이 새 창을 다루는 쪽: 도구 모음 새 창 열기 · 탭 새 창 열기 가능 확인(`float_can_open`)·열기·앞으로(자리표시 [그 창 앞으로])·닫기(본 칸에서 탭을 닫으면 그 창도, 저장 못 하면 안 닫는다)·
 *  열린 새 창 목록(`float_tab_list`, 허브 탭을 다시 읽은 뒤 복원) · 새 창 할 일 탭에 일 맡기기(`float_task_edit`, 알람 [열기]·찾기) · 끝내기 전 저장(`float_flush_all`).
 *  본 화면은 이벤트를 직접 내보내지 않는다(`core:event:allow-emit` 없음) — `float:ws`·`float:action` 은 Rust 가 낸다 */
export const TAB_FLOAT = ["float_clock_set_on", "float_meeting_open", "float_actions_take", "float_toolbox_open", "float_can_open", "float_tab_open", "float_tab_front", "float_tab_forget", "float_tab_list", "float_task_edit", "float_flush_all"];

/** ErgoDesigner 같은 껍데기 안의 탭인가 — 껍데기가 모든 웹뷰에 `window.__ergo` 를 넣는다. 안드로이드·단독판·브라우저 시험은 false */
export const embedded = typeof window !== "undefined" && !!window.__ergo;

export const isHost = (cmd) => HOST_COMMANDS.includes(cmd);
export const isFloat = (cmd) => cmd.startsWith("float_");
export const isOwner = (cmd) => OWNER_COMMANDS.includes(cmd) || OWNER_PREFIXES.some((p) => cmd.startsWith(p));

/** 이름 → 실제로 부를 이름. 이미 플러그인 길(`plugin:…|…`)이거나 단독판 명령이면 그대로 */
export const wire = (cmd) => (typeof cmd !== "string" || cmd.includes("|") || isHost(cmd) ? cmd : PREFIX + cmd);

/** 탭 안에서는 쓸 수 없는 명령인가(단독판 명령·실행 파일을 바꾸는 명령·탭에 허락 안 된 떠 있는 창 명령) */
export const tabCannot = (cmd, tab = embedded) => tab && typeof cmd === "string" && (isHost(cmd) || isOwner(cmd) || (isFloat(cmd) && !TAB_FLOAT.includes(cmd)));

/** 탭 안에서 그 명령을 부르면 받는 오류 글 */
export const notInTab = (cmd) => (cmd === "conf_restart" ? "다시 시작은 ErgoDesigner 를 직접 닫았다가 다시 여세요" : "ErgoDesigner 의 허브 탭에서는 쓰지 않는 기능입니다");

/** 껍데기 자체 명령(`ergo_open`·`ergo_link_of`, R0714 연동 1단계)을 부른다 — 플러그인 길(`plugin:hub|`)이 아니라 껍데기가 맡는 명령이라 `wire` 를 거치지 않는다. 탭 안이 아니면 거절 */
export const shellInvoke = (cmd, args = {}) => (embedded ? window.__ergo.invoke(cmd, args) : Promise.reject("ErgoDesigner 안에서만 쓸 수 있습니다"));
