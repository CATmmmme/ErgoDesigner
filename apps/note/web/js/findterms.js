// 찾은 글 강조의 순수 부분(R0745, ErgoDesigner 한 곳에서 찾기·각 앱 안 찾기). DOM·CodeMirror 에 기대지 않는다 — 시험은 node 로 바로 돌린다.
// 규칙은 찾기와 같다: 대소문자 무시(글자마다 첫 소문자 글자로 — 위치가 안 어긋난다. 패드 찾기 `search.rs lower` 와 같은 방식), 한글은 NFC·NFD 둘 다 맞춘다(찾기보다 너그럽게 — 날 자모로 저장된 글도 강조한다).

const lowerOne = (c) => {
  const f = String.fromCodePoint(c.toLowerCase().codePointAt(0));
  return f.length === c.length ? f : c; // 소문자가 길이를 바꾸면 원래 글자(위치 어긋남 방지)
};

/** 길이(UTF-16)를 보존하는 소문자화 */
export function foldCase(s) {
  let out = "";
  for (const c of String(s)) out += lowerOne(c);
  return out;
}

/** 낱말 하나가 글에서 나올 수 있는 꼴: 소문자 + NFC·NFD */
export function termVariants(term) {
  const f = foldCase(term);
  return [...new Set([f, foldCase(f.normalize("NFC")), foldCase(f.normalize("NFD"))])].filter(Boolean);
}

/** `text` 에서 낱말들이 나오는 자리 [[from, to], …] — 시작 순으로, 겹치거나 맞닿으면 합친다. 상한을 넘으면 앞쪽만. */
export function matchRanges(text, terms, limit = 5000) {
  const low = foldCase(text);
  const hits = [];
  for (const t of terms) {
    for (const v of termVariants(t)) {
      for (let i = low.indexOf(v); i >= 0 && hits.length < limit * 4; i = low.indexOf(v, i + v.length)) hits.push([i, i + v.length]);
    }
  }
  hits.sort((a, b) => a[0] - b[0] || b[1] - a[1]);
  const out = [];
  for (const h of hits) {
    const last = out[out.length - 1];
    if (last && h[0] <= last[1]) last[1] = Math.max(last[1], h[1]);
    else out.push([h[0], h[1]]);
    if (out.length >= limit) break;
  }
  return out;
}
