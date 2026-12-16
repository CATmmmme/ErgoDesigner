// 읽기·편집 상태와 '원문 고치기' 문(사용자 2026-10-24).
//  - 읽기 상태: 편집기 readOnly·커서 없음. 한 번 눌러도 md 기호가 드러나지 않는다(활성 줄 없음). 더블클릭하면 그 자리에서 편집.
//  - 위젯(DB 표·도식·목차·진행도·수식·버튼·카드·속성 칸·표)은 눌러도, 화살표로 커서가 와도 그림 그대로.
//    원문은 '원문 고치기' 단추(openRaw 효과)로만 열고, 커서가 그 자리를 떠나면 다시 그림.
import { StateField, StateEffect, EditorState, EditorView } from "../../vendor/codemirror/codemirror-6.bundle.js";

/** 편집 상태 켬/끔(true = 편집) */
export const setEditing = StateEffect.define();
/** 원문 열기: value = 그 블록 안의 문서 위치 */
export const openRaw = StateEffect.define({ map: (v, m) => m.mapPos(v) });

export const editingField = StateField.define({
  create: () => true,
  update(v, tr) {
    for (const e of tr.effects) if (e.is(setEditing)) v = !!e.value;
    return v;
  },
});

/** 상태가 편집인지(필드가 없으면 편집) */
export function isEditing(state) {
  const v = state.field(editingField, false);
  return v === undefined ? true : v;
}

/**
 * 원문 수정(사용자 2026-10-25, 기본 끔 — 기기 설정): 끄면 앱 전용 표시({.색} 줄 끝 속성)·글 카드([!card])·열(columns) 원문은
 * 커서가 와도 펼치지 않고 단추·우클릭 '원문 고치기'로만 연다. 켜면 예전처럼 커서가 가면 보이고 더블클릭으로도 고친다.
 */
export const setRawEdit = StateEffect.define();
export const rawEditField = StateField.define({
  create: () => false,
  update(v, tr) {
    for (const e of tr.effects) if (e.is(setRawEdit)) v = !!e.value;
    return v;
  },
});
/** 원문 수정이 켜졌나(필드가 없으면 끔) */
export function isRawEdit(state) {
  return state.field(rawEditField, false) === true;
}

/** 편집기 확장: 읽기 상태면 readOnly + contenteditable=false */
export function editState(initial = true, rawEdit = false) {
  return [
    editingField.init(() => !!initial),
    rawEditField.init(() => !!rawEdit),
    EditorState.readOnly.compute([editingField], (s) => !s.field(editingField)),
    EditorView.editable.compute([editingField], (s) => s.field(editingField)),
    EditorView.editorAttributes.compute([editingField], (s) => ({ class: s.field(editingField) ? "cm-editing" : "cm-reading" })),
  ];
}

/**
 * 원문 문 계산(블록 꾸밈 StateField 들이 같이 쓴다).
 * open: 지금 원문으로 열린 블록 시작 위치들. ranges: [{from, to}] (지금 문서 기준).
 * 돌려줌: 새 open 배열.
 *  - openRaw 효과가 블록 안을 가리키면 연다.
 *  - 프로그램이 커서를 블록 '안쪽'(경계 아님)에 놓으면(찾기·개요·목차 이동 등) 연다. 마우스(select.pointer)·
 *    화살표(select)로 온 커서는 열지 않는다.
 *  - 열린 블록은 커서·고른 범위가 더는 닿지 않으면 닫는다.
 */
export function nextOpen(open, tr, ranges, touches) {
  if (!isEditing(tr.state)) return [];
  let out = tr.docChanged ? open.map((p) => tr.changes.mapPos(p)) : open.slice();
  const st = tr.state;
  const find = (pos) => ranges.find((r) => r.from <= pos && pos <= r.to);
  for (const e of tr.effects) if (e.is(openRaw)) { const r = find(e.value); if (r) out.push(r.from); }
  const userMove = tr.isUserEvent("select") && !tr.isUserEvent("select.search");
  if (tr.selection && !userMove && isEditing(st)) {
    for (const s of st.selection.ranges) {
      const r = ranges.find((x) => x.from < s.head && s.head < x.to);
      if (r) out.push(r.from);
    }
  }
  if (tr.docChanged && (tr.isUserEvent("input") || tr.isUserEvent("delete"))) {
    for (const s of st.selection.ranges) { const r = find(s.head); if (r && touches(r, st.selection)) out.push(r.from); }
  }
  // 열린 블록 중 아직 있고 커서가 닿는 것만 남김
  const keep = [];
  for (const p of out) {
    const r = find(p);
    if (r && touches(r, st.selection) && !keep.includes(r.from)) keep.push(r.from);
  }
  return keep;
}

export const isOpen = (open, r) => open.some((p) => r.from <= p && p <= r.to);
