// 입력기(한글 등) 조합 중에 눌린 키인가 — 입력칸의 Enter·Esc 처리는 맨 앞에서 이 값이면 넘긴다(조합을 확정하는 Enter 가 저장·전송으로, 조합을 취소하는 Esc 가 닫기로 새지 않게).
// 감싸는 훅은 두지 않는다. 규칙: tests/js/ime_guard.test.mjs(Enter·Esc 를 비교하는 처리기는 이 함수를 맨 앞에서 부른다). 학술팀 81회(6bb5854)에서 고친 '한글 조합 Enter' 의 공용판.
export const isImeKeyEvent = (e) => !!(e && (e.isComposing || e.keyCode === 229));
