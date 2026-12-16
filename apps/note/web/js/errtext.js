// 알림에 쓸 오류 글 — Tauri 명령·fs 플러그인은 Error 가 아니라 문자열로 거절해 e.message 가 undefined 다(out25 가상 머신, 저장 실패 알림 "…: undefined").
export const errText = (e) => (e && typeof e === "object" && e.message) || String(e);
