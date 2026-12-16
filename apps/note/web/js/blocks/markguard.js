// 숨긴 줄 끝 속성({.pink .bg-pink} 등) 지키기(사용자 2026-10-25 '원문 수정' 끔일 때) — 순수 함수만(DOM·CodeMirror 없음, node 시험).
// 편집기 쪽(livepreview.js)은 이 속성 자리를 atomic range 로 묶고, 커서·입력·지우기를 아래 규칙으로 고친다.
//  - 커서는 속성 앞(m.from)에만 선다. 속성 뒤(줄 끝 m.to)나 속성 안으로 오면 앞으로 당긴다.
//    단 m.from 에서 오른쪽으로 가려던 것이면 다음 줄 처음으로(→ 를 눌러 갇히지 않게).
//  - 속성 뒤(m.to)에 글을 넣으면 속성 앞으로, 속성 앞(m.from)에서 줄 바꿈을 넣으면 속성 뒤로(색은 원래 줄에 남는다).
//  - 속성만 지우려 하거나(Delete) 속성 뒤 줄 바꿈을 지우면(다음 줄 처음에서 Backspace) 두 줄을 잇고 속성은 이은 줄 끝으로 옮긴다.
//  - 글에서 속성 안까지 걸친 지우기는 속성 앞까지만.
// marks: [{from, to}] 문서 위치(to = 속성 끝 — 뒤에 블록 id ' ^id' 가 올 수 있다), from 순.

/** 문서 줄과 줄마다의 속성 자리 [a,b](줄 안) → 문서 위치 목록 */
export function markSpans(lines, markOf) {
  const out = [];
  let pos = 0;
  lines.forEach((t, i) => {
    const m = markOf(i, t);
    if (m && m[1] > m[0]) out.push({ from: pos + m[0], to: pos + m[1] });
    pos += t.length + 1;
  });
  return out;
}

const markAt = (marks, pred) => marks.find(pred) || null;

/**
 * 빈 커서 자리 고치기. prev: 바로 전 커서, head: 새 커서, len: 문서 길이. 돌려줌 새 커서(그대로면 head).
 */
export function clampHead(prev, head, marks, len) {
  const m = markAt(marks, (x) => head > x.from && head <= x.to);
  if (!m) return head;
  if (prev === m.from && head > m.from && m.to < len) return m.to + 1; // → 로 지나가기
  return m.from;
}

/**
 * 글 넣기 자리 고치기(지우는 것 없는 넣기만). 돌려줌 새 위치(그대로면 at).
 */
export function guardInsert(at, insert, marks) {
  const nl = insert.startsWith("\n");
  const end = markAt(marks, (x) => x.to === at);
  if (end && !nl) return end.from;
  const start = markAt(marks, (x) => x.from === at);
  if (start && nl) return start.to;
  return at;
}

/**
 * 지우기 [from, to) 고치기. text: 지금 문서 글. markText(m) 은 text.slice(m.from, m.to).
 * 돌려줌 null(그대로) · {block: true}(아무것도 안 함) · {changes: [{from, to, insert}], anchor}
 */
export function guardDelete(text, from, to, marks) {
  if (to <= from) return null;
  const eol = (x) => lineEndAt(text, x.to); // 속성 뒤에 ^id 가 오면 속성 끝 ≠ 줄 끝
  // 1) 속성만 지우려 함(atomic Delete) → 다음 줄과 잇기로, 마지막 줄이면 막기
  const inside = markAt(marks, (x) => from >= x.from && to <= x.to);
  if (inside) {
    if (eol(inside) >= text.length) return { block: true };
    return join(text, inside, eol(inside), eol(inside) + 1, marks);
  }
  // 2) 속성 뒤 줄 바꿈까지 지움(다음 줄 처음 Backspace 등) — 지우기가 그 줄의 속성 앞 글은 건드리지 않을 때
  const nl = markAt(marks, (x) => from >= x.from && from <= eol(x) && to > eol(x));
  if (nl) return join(text, nl, from > nl.to ? from : eol(nl), to, marks);
  // 3) 글에서 속성 안 일부까지 걸침 → 속성 앞까지만(속성 끝까지 다 덮는 지우기 — 전체 지우기·줄 통째 — 는 그대로)
  const part = markAt(marks, (x) => from < x.from && to > x.from && to < x.to);
  if (part) return { changes: [{ from, to: part.from, insert: "" }], anchor: from };
  return null;
}

const lineEndAt = (text, at) => { const i = text.indexOf("\n", at); return i < 0 ? text.length : i; };

/** 속성 m 의 줄과 to 가 있는 줄을 잇고, 속성(과 뒤 ^id, keep 까지)은 이은 줄 끝으로(그 줄에 속성이 있었으면 원래 줄 것을 남긴다) */
function join(text, m, keep, to, marks) {
  const mt = text.slice(m.from, keep);
  const lineEnd = lineEndAt(text, to);
  const own = markAt(marks, (x) => x.from >= to && lineEndAt(text, x.to) === lineEnd);
  const changes = [{ from: m.from, to, insert: "" }];
  if (own) changes.push({ from: own.from, to: lineEnd, insert: mt });
  else changes.push({ from: lineEnd, to: lineEnd, insert: mt });
  return { changes, anchor: m.from };
}
