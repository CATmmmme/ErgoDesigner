// 인라인 DB 의 떠 있는 칸(`.odb-pop` — 고르기·날짜·관계·도구 줄·속성 열)을 밖에서 닫는다(R0748 결함 찾기 2회차).
// 그냥 `remove()` 로 떼면 각 칸의 닫기 길(편집 중 표시 해제·ctx.flush·날짜 칸 되돌림·도구 줄의 바꾼 조건 적용)이 건너뛰어진다 —
// 그래서 칸 안에 Esc 를 보내 칸이 스스로 닫게 한다. 각 칸은 이미 Esc 로 닫히고, 닫혔는지는 보이는 칸 수가 줄었는지로 본다.
const shown = (doc) => [...doc.querySelectorAll(".odb-pop")].filter((p) => p.getClientRects().length > 0);

/** 가장 위 칸 하나를 닫는다. 닫았으면 true(못 닫으면 false — 떼어 내지 않는다) */
export function closeOdbPop(doc = document) {
  const pops = shown(doc);
  if (!pops.length) return false;
  const top = pops[pops.length - 1];
  const target = top.querySelector("input, select, textarea") || top.querySelector("button") || top;
  target.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", code: "Escape", keyCode: 27, which: 27, bubbles: true, cancelable: true }));
  return shown(doc).length < pops.length;
}
