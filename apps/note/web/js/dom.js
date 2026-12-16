// 요소 하나 만들기(태그·class·글) — blocks·props 의 같은 한 줄 사본들을 모은 곳(R0446).
export function mk(doc, tag, cls, text) {
  const e = doc.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined && text !== null) e.textContent = text;
  return e;
}
/** 전역 document 로 mk */
export const el = (tag, cls, text) => mk(document, tag, cls, text);
