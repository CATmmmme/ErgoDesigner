// 화면이 들고 있는 상태 — 서버(Rust)가 준 작업 공간 모양과 화면 전용 값(도구 모음·머리 줄). 바뀌면 구독자가 다시 그린다.
export const S = {
  info: null,   // app_info 결과(도구 목록·버전·화면 설정…)
  view: null,   // { ws, labels, presets } — 작업 공간(탭·칸·분할)
  ready: false,   // 부팅이 끝나 화면을 다 그렸다 — 공용 팔레트 명령(설정 문 포함)은 그 뒤에만 알린다
  toolboxPinned: false,
  toolbox: { open: false, side: "left" },
};
const subs = new Set();
export const onChange = (fn) => { subs.add(fn); return () => subs.delete(fn); };
export const emit = () => { for (const fn of [...subs]) fn(); };
export function setView(v) { S.view = v; emit(); }
