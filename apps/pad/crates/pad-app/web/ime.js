// 입력기(한글 등) 조합 중에 눌린 키인가 — 입력칸의 Enter·Esc 처리는 맨 앞에서 이 값이면 넘긴다(조합을 확정하는 Enter 가 저장·전송으로, 조합을 취소하는 Esc 가 닫기로 새지 않게).
// 감싸는 훅은 두지 않는다. 규칙: tests/ime_guard.test.js(Enter·Esc 를 비교하는 처리기는 이 함수를 맨 앞에서 부른다).
(function (root) {
  const isImeKeyEvent = (e) => !!(e && (e.isComposing || e.keyCode === 229));
  root.isImeKeyEvent = isImeKeyEvent; // 화면 스크립트는 전역 함수로 부른다(host.js 다음, index.html)
  if (typeof module === "object" && module.exports) module.exports = { isImeKeyEvent };
})(typeof window !== "undefined" ? window : globalThis);
