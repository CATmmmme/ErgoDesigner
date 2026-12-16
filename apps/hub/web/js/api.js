// 화면 ↔ 앱(Rust) 다리 — Tauri 의 invoke. 규칙·상태는 모두 Rust(drawbom-core)에 있고 화면은 받은 모양을 그리기만 한다.
// 아래 '공통 함수'는 도구가 함께 쓴다(명령 이름·인자·돌려주는 꼴은 docs/설계도.md 5절 표). 도구는 이 파일을 고치지 않는다.
import { say } from "./status.js";
import { setView } from "./state.js";
import { info } from "./dialog.js";
import { notInTab, tabCannot, wire } from "./host.js";

const tauri = () => window.__TAURI__;

/** Rust 명령 부르기 — 이름은 예전 그대로 쓰고 `wire` 가 플러그인 길(`plugin:hub|…`)로 바꾼다. 탭 안에서 쓸 수 없는 명령(단독판 명령·업데이트)은 부르지 않고 오류 글로 거절한다(host.js) */
export const invoke = (cmd, args = {}) => (tabCannot(cmd) ? Promise.reject(notInTab(cmd)) : tauri().core.invoke(wire(cmd), args));
export const appWindow = () => tauri().window.getCurrentWindow();
/** 앱 쪽 이벤트 듣기 → 듣기 해제 함수. fn 은 payload 를 받는다 */
export const listen = async (name, fn) => tauri().event.listen(name, (e) => fn(e.payload));

/** 작업 공간을 바꾸는 명령 — 새 모양이 오면 화면을 다시 그린다. 실패하면 상태 줄에 알리고 null */
export async function act(cmd, args = {}) {
  try {
    const v = await invoke(cmd, args);
    if (v && v.ws) setView(v);
    return v;
  } catch (e) {
    say(String(e), "error");
    return null;
  }
}

// ---- 공통 함수(도구용) ----------------------------------------------------------------------------------------------

/** 알림(앱 전체 — 공용 토스트, 끝이 '…' 인 글은 상태 줄, status.js). level: "" | ok | warn | error. 탭 단위(보이는 탭만)는 `ctx.say` */
export const notify = say;

/** 설정 섹션 읽기 — 기본값이 채워진 사본. `todo#2` 꼴이면 그 도구 기본값 위(원본 TabContext.section) */
export const settingsGet = (section) => invoke("settings_get", { section });
/** 섹션에 값을 얹어 저장(안쪽 객체는 합침 — 원본 update_section) → 저장된 섹션. `ui` 는 거절(틀이 관리) */
export const settingsSave = (section, values) => invoke("settings_save", { section, values });
/** 섹션의 넘긴 키를 통째로 바꿔 저장(안쪽 객체를 합치지 않음 — 원본 replace_in_section) → 저장된 섹션 */
export const settingsReplace = (section, values) => invoke("settings_replace", { section, values });
/** 색상 라벨 고르기 목록 `{scope, choices:[{key,hex,text,group,tip}]}` — scope: tabs·shortcuts·todo(없으면 글로벌만) */
export const labelsGet = (scope = null) => invoke("labels_get", { scope });
/** 태그 관리 화면이 받는 전체 `{global, local:{tabs,shortcuts,todo}, scopes, builtin, limits}`(항목 `{key,name,desc,hex}`) */
export const labelsTagsGet = () => invoke("labels_tags_get");
/** 태그 전체 저장 `{global, local}` → 정리된 결과(`labelsTagsGet` 와 같은 모양) */
export const labelsTagsSave = (tags) => invoke("labels_tags_save", { tags });
/** 그 색 키를 쓰는 곳 수 `{todo, shortcuts, tabs, total}` */
export const labelsUsage = (key) => invoke("labels_usage", { key });
/** 그 색 키를 쓰는 곳을 모두 라벨 없음으로 → `{usage, view}`(view = 탭 색이 바뀐 작업 공간) */
export const labelsClearUsage = (key) => invoke("labels_clear_usage", { key });

/** 파일·폴더를 연결 프로그램(탐색기)으로 연다. 실패하면 알림 상자를 띄우고 false(원본 open_path) */
export async function shellOpen(path, title = "열기 실패") {
  try { await invoke("shell_open", { path }); return true; } catch (e) { await info(title, String(e), "error"); return false; }
}

async function dialogCall(cmd, opts) {
  try {
    const r = await invoke(cmd, { opts: opts || null });
    if (r) document.dispatchEvent(new Event("hub:picked")); // 고른 값이 도구 입력에 들어간 뒤 앞 탭 설정을 저장하게(web/js/autosave.js, R0714)
    return r;
  } catch (e) { await info("대화상자 오류", `대화상자를 열지 못했습니다.\n${e}`, "error"); return null; }
}
/** 파일 하나 고르기 → 경로|null. opts: {title, filters:[["엑셀","*.xls;*.xlsx"]…], initial} */
export const pickFile = (opts) => dialogCall("dialog_open_file", opts);
/** 저장할 파일 고르기 → 경로|null. opts: {title, filters, initial, default_name, default_ext} */
export const saveFile = (opts) => dialogCall("dialog_save_file", opts);
/** 폴더 고르기 → 경로|null. opts: {title, initial} */
export const pickFolder = (opts) => dialogCall("dialog_folder", opts);

/** 클립보드에 글 쓰기 → 성공 여부(실패하면 상태 줄 오류) */
export async function copyText(text) {
  try { await invoke("clipboard_write", { text: String(text) }); return true; } catch (e) { say("클립보드에 복사하지 못했습니다 — " + e, "error"); return false; }
}
