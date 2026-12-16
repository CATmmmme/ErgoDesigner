// 글 영역 편집기(ProseMirror 뷰). app.js 는 window.padText = { canon, field } 만 본다. 이 모듈이 올라오지 않으면 글 영역은 '그대로 보존' 표시다.
// 모듈 스크립트는 문서 순서대로 실행되므로 index.html 에서 app.js 보다 앞에 둔다.
import { EditorView } from "./vendor/prosemirror/prosemirror-view/index.js";
import { OPEN_MATH, TextDoc, afterMath, canon, linkAt, pasteErgoLink, setLink, setMathLatex, setTextStyle, textStyleAt } from "./textmodel.js";
import { TextSelection } from "./vendor/prosemirror/prosemirror-state/index.js";
import { choiceMenu, create, followLink, linkMenu, requestLink } from "./memo.js";

// 인라인 수식 노드뷰: 쉬는 때는 정적 렌더(padMath.markup, 없으면 latex 원문 글), 눌러서·선택 뒤 Enter·Ctrl+M 으로 열면 노드 안 MathLive 칸(padMath.field).
// 닫는 길은 Enter·Esc·blur 셋이고 모두 칸의 latex 를 노드에 반영하는 트랜잭션 하나다(빈 latex 면 노드 삭제). 글 영역 확정(set_body)은 기존대로 app.js 가 글 영역 blur 때 보낸다.
// 칸 안 입력은 stopEvent 로 ProseMirror 가 보지 못하게 하고, 이 노드 DOM 의 변화는 우리가 그리므로 ignoreMutation 이 늘 true 다
// (본보기: prosemirror.net/examples/footnote 의 nodeViews, stopEvent·ignoreMutation).
// 칸이 열린 수식 노드뷰의 settle 을 뷰별로 쥔다(한 뷰에 열린 칸은 하나).
const SETTLE = new WeakMap();

function mathView(node, view, getPos) {
  const dom = document.createElement("span");
  dom.className = "math-inline";
  let editing = null;

  const paint = () => {
    const { latex } = node.attrs;
    dom.classList.toggle("empty", !latex);
    if (!latex) dom.textContent = "(빈 수식)";
    else if (window.padMath) dom.innerHTML = window.padMath.markup(latex);
    else dom.textContent = latex;
  };

  // 열린 칸의 지금 latex 를 칸은 연 채로 노드에 반영한다(트랜잭션 하나, 바뀐 것이 없으면 없음). 글 편집기 .value 를 읽는 쪽(확정·flush·pending)이 미반영 입력을 놓치지 않게 한다.
  // 빈 latex 는 노드 삭제라서 여기서는 건너뛴다(칸을 비우고 새로 치는 중일 수 있다) — 닫을 때(close) 지운다.
  const settle = () => {
    const pos = getPos();
    if (!editing || pos === undefined || editing.value.trim() === "") return;
    const tr = setMathLatex(view.state, pos, editing.value);
    if (tr) view.dispatch(tr);
  };

  // 칸을 닫고 latex 를 노드에 반영한다. keepFocus 면 커서를 노드 다음에 두고 글 영역에 포커스를 돌려준다(Enter·Esc). blur 로 닫을 때는 포커스가 이미 다른 데로 갔다.
  const close = (keepFocus) => {
    if (!editing) return;
    const latex = editing.value;
    if (SETTLE.get(view) === settle) SETTLE.delete(view);
    editing = null; // 칸이 포커스를 잃으며 내는 focusout 이 다시 닫지 않게 먼저 비운다
    // 포커스를 먼저 옮긴다: 포커스 있는 칸을 떼면 relatedTarget 없는 focusout 이 글 영역 확정(app.js)을 부른다.
    if (keepFocus) view.focus();
    const pos = getPos();
    if (pos !== undefined) {
      const tr = setMathLatex(view.state, pos, latex) ?? (keepFocus ? view.state.tr : null);
      if (tr && keepFocus) tr.setSelection(afterMath(tr, pos));
      if (tr) view.dispatch(tr);
    }
    paint(); // 문서가 안 바뀐 경우에도 칸을 떼고 정적 렌더로
  };

  const open = () => {
    if (editing || view.composing || !window.padMath) return;
    const f = window.padMath.field((el) => dom.replaceChildren(el));
    editing = f;
    SETTLE.set(view, settle);
    f.value = node.attrs.latex;
    f.addEventListener(
      "keydown",
      (ev) => {
        if (isImeKeyEvent(ev) || ev.shiftKey || (ev.key !== "Enter" && ev.key !== "Escape")) return;
        ev.preventDefault();
        ev.stopPropagation();
        close(true);
      },
      { capture: true },
    );
    f.addEventListener("focusout", (ev) => {
      if (ev.relatedTarget !== f && !f.contains(ev.relatedTarget)) close(false);
    });
    f.focus();
  };
  dom.addEventListener("click", open);
  dom.openField = open; // 넣기·Enter 명령이 단 OPEN_MATH 를 dispatchTransaction 이 받아 부른다
  paint();

  return {
    dom,
    update(next) {
      if (next.type !== node.type) return false;
      node = next;
      if (!editing) paint();
      return true;
    },
    stopEvent: () => !!editing,
    ignoreMutation: () => true,
    destroy() {
      if (SETTLE.get(view) === settle) SETTLE.delete(view);
      editing = null; // 칸이 열린 채 노드가 사라지면(Rust 판으로 통째 교체 등) 쓰던 칸은 버린다
    },
  };
}

// 편집기 요소(view.dom, contenteditable)를 돌려준다. app.js 가 다른 편집기와 같이 .value(지금 문서의 정규 JSON 문자열)를 읽고 쓰고,
// 확정을 보낼 때 closeHistory() 로 undo 그룹을 닫고, 확정 응답 뒤 resetHistory() 로 내부 undo 를 비운다. 화면에 붙이는 것은 호출자 몫이다.
function field(canonJson) {
  const text = new TextDoc(canonJson);
  const editLink = () => {
    if (view.composing) return false;
    SETTLE.get(view)?.();
    const { doc, selection } = view.state;
    const bookmark = selection.getBookmark();
    const href = linkAt(view.state);
    if (selection.empty && !href) {
      linkMenu(document, [['링크로 만들 글을 먼저 선택해 주세요', () => view.focus()]]);
      return true;
    }
    // 대화상자를 열며 blur 확정이 와도 선택은 유지한다. 본문이 바뀌면 오래된 위치에 링크를 쓰지 않는다.
    return requestLink(href, (next) => {
      if (view.isDestroyed || !view.state.doc.eq(doc)) return;
      const tr = view.state.tr.setSelection(bookmark.resolve(view.state.doc));
      view.dispatch(tr);
      const change = setLink(view.state, next);
      if (change) view.dispatch(change);
      view.focus();
    });
  };
  // 글 스타일 고르기(W7-10 X4b): 선택한 글(커서만 있으면 이어 쓸 글)에 문서 스타일 이름을 입히거나 벗긴다. 이름 목록은 app.js 가 window.padStyleNames 로 준다.
  const editStyle = () => {
    if (view.composing) return false;
    SETTLE.get(view)?.();
    const { doc, selection } = view.state;
    const bookmark = selection.getBookmark();
    const now = textStyleAt(view.state);
    const names = window.padStyleNames?.() ?? [];
    const pick = (name) => () => {
      if (view.isDestroyed || !view.state.doc.eq(doc)) return;
      view.dispatch(view.state.tr.setSelection(bookmark.resolve(view.state.doc)));
      const tr = setTextStyle(view.state, name);
      if (tr) view.dispatch(tr);
      view.focus();
    };
    choiceMenu(document, '글 스타일', names.length
      ? [['스타일 없음', pick(null)], ...names.map((n) => [n === now ? `✓ ${n}` : n, pick(n)])]
      : [['정의된 글 스타일이 없습니다 (Ctrl+Alt+Y 로 스타일 관리자)', () => view.focus()]]);
    return true;
  };
  const menu = () => {
    const href = linkAt(view.state);
    if (!href) return false;
    linkMenu(document, [
      ['링크 따라가기', () => followLink(href)],
      ['링크 고치기', editLink],
      ['링크 지우기', () => { const tr = setLink(view.state, null); if (tr) view.dispatch(tr); view.focus(); }],
    ]);
    return true;
  };
  const view = new EditorView(null, {
    state: text.state,
    nodeViews: { math_inline: mathView },
    handleClick: (_view, _pos, ev) => {
      const a = ev.target.closest?.('a[href]');
      if (!a) return false;
      ev.preventDefault(); followLink(a.getAttribute('href')); return true;
    },
    // 앱 사이 링크(R0726): ErgoDesigner 탭 안에서 `[이름](ergo://…)` 한 줄을 붙여넣으면 이름이 링크가 된다(다른 붙여넣기는 그대로)
    handlePaste: (_view, ev) => {
      if (window.padHost?.embedded !== true) return false;
      const tr = pasteErgoLink(view.state, ev.clipboardData?.getData('text/plain'));
      if (!tr) return false;
      view.dispatch(tr.scrollIntoView()); return true;
    },
    handleKeyDown: (_view, ev) => {
      if (view.composing || isImeKeyEvent(ev)) return false;
      // [AI 제안] Ctrl+Shift+L: 링크 넣기·고치기·지우기, Alt+Enter: 커서의 링크 따라가기.
      if ((ev.ctrlKey || ev.metaKey) && ev.shiftKey && !ev.altKey && ev.key.toLowerCase() === 'l') return editLink();
      if (ev.altKey && !ev.ctrlKey && !ev.metaKey && ev.key === 'Enter' && linkAt(view.state)) {
        followLink(linkAt(view.state)); return true;
      }
      // Ctrl+Alt+K: 글 스타일 고르기.
      if ((ev.ctrlKey || ev.metaKey) && ev.altKey && !ev.shiftKey && ev.key.toLowerCase() === 'k') return editStyle();
      if (ev.key === 'ContextMenu' || (ev.shiftKey && ev.key === 'F10')) return menu();
      return false;
    },
    handleDOMEvents: { contextmenu: (_view, ev) => {
      const a = ev.target.closest?.('a[href]');
      if (!a || view.composing) return false;
      view.dispatch(view.state.tr.setSelection(TextSelection.near(view.state.doc.resolve(view.posAtDOM(a, 0)))));
      ev.preventDefault(); ev.stopPropagation(); return menu();
    } },
    dispatchTransaction: (tr) => {
      view.updateState(text.apply(tr));
      if (tr.getMeta(OPEN_MATH)) view.nodeDOM(view.state.selection.from)?.openField?.();
    },
  });
  view.dom.setAttribute('aria-keyshortcuts', 'Control+Shift+L Alt+Enter Control+Alt+K');
  Object.defineProperties(view.dom, {
    editLink: { value: editLink },
    editStyle: { value: editStyle },
    value: {
      get: () => {
        SETTLE.get(view)?.();
        return text.value;
      },
      set: (v) => {
        text.value = v;
        view.updateState(text.state);
      },
    },
    closeHistory: {
      value: () => {
        text.closeHistory();
        view.updateState(text.state);
      },
    },
    resetHistory: {
      value: () => {
        text.resetHistory();
        view.updateState(text.state);
      },
    },
  });
  return view.dom;
}

window.padText = { canon, field };
// app.js의 공유 파일 소유자가 View 목록·갱신 시점과 편집 대기열을 잇는다. 별도 script 태그는 필요 없다.
window.padMemo = { create };
