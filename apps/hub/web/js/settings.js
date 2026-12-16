// 설정 창 — W9 에서 틀·쪽을 web/js/conf/ 로 옮겼다(설계도 5.4절 파일 자리). 이 파일은 머리 줄 [설정…] 이 부르는 입구다. page: 열 쪽 키(없으면 기본 쪽)
// 디자이너 탭 안(`embedded`)에서 쪽 지정 없이 부르면(머리 줄·팔레트의 '설정') 이 창이 아니라 껍데기 설정 탭의 허브 갈래를 연다(R0746 나2 2단계) — 태그·내보내기·저장 위치만 이 창에 남아 설정 탭의 '허브에서 열기…' 줄이 쪽을 지정해 연다.
import { openSettingsWindow } from "./conf/win.js";
import { embedded } from "./host.js";

export const openSettings = (page) => {
  if (typeof page !== "string" && embedded && typeof window.__ergo?.report === "function") { window.__ergo.report("settings_open"); return Promise.resolve(); }
  return openSettingsWindow(typeof page === "string" ? page : undefined);
};
