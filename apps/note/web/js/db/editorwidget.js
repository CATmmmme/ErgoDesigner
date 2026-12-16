// 편집기 안 DB 보기: ```odb 펜스 밖에 커서가 있으면 펜스 자리를 위젯(표·보드…)으로 바꿔 보인다.
// 원문은 '원문 고치기' 단추로만 연다(커서가 펜스를 떠나면 다시 위젯). 공용 고리 editorext.js 로 등록만 한다(편집기 쪽 연결은 editor.js).
import { StateField, Decoration, WidgetType, EditorView } from "../../vendor/codemirror/codemirror-6.bundle.js";
import { registerEditorExtension } from "../editorext.js";
import { mountOdbBox } from "./mount.js";
import { openRaw, setEditing, nextOpen, isOpen } from "../blocks/editstate.js";

const OPEN_RE = /^ {0,3}(`{3,}|~{3,})[ \t]*(\S*)(.*)$/;

/** 문서의 odb 펜스 범위 [{from, to, source}] */
export function findOdbFences(doc) {
  const out = [];
  let i = 1;
  while (i <= doc.lines) {
    const line = doc.line(i);
    const m = OPEN_RE.exec(line.text);
    // 백틱 펜스의 정보 문자열에 백틱이 있으면 펜스가 아니다(CommonMark 4.5, dbspec.js 와 같은 규칙)
    if (!m || m[1][0] === "`" && (m[2] + m[3]).includes("`")) { i++; continue; }
    const fence = m[1];
    const close = new RegExp(`^ {0,3}${fence[0]}{${fence.length},}[ \\t]*$`);
    let j = i + 1;
    while (j <= doc.lines && !close.test(doc.line(j).text)) j++;
    if (j > doc.lines) break; // 닫히지 않은 펜스: 원문 그대로
    if (m[2] === "odb") {
      const end = doc.line(j);
      const source = j > i + 1 ? doc.sliceString(doc.line(i + 1).from, doc.line(j - 1).to) : "";
      out.push({ from: line.from, to: end.to, source });
    }
    i = j + 1;
  }
  return out;
}

// 편집기 창마다 번호 — 인라인 DB 고른 행 보관 열쇠(창 번호|펜스 차례)에 쓴다
const viewIds = new WeakMap();
let lastViewId = 0;

class OdbWidget extends WidgetType {
  constructor(source, index) { super(); this.source = source; this.index = index; }
  eq(other) { return other.source === this.source && other.index === this.index; }
  toDOM(view) {
    const wrap = document.createElement("div");
    wrap.className = "odb-editor-widget";
    const bar = document.createElement("div");
    bar.className = "odb-editor-bar";
    const edit = document.createElement("button");
    edit.type = "button";
    edit.className = "odb-edit-source";
    edit.textContent = "원문 고치기";
    edit.title = "이 DB 보기의 설정(odb 펜스)을 원문으로 고쳐요";
    edit.addEventListener("click", () => {
      const pos = view.posAtDOM(wrap);
      const line = view.state.doc.lineAt(pos);
      view.dispatch({ selection: { anchor: line.to }, effects: [setEditing.of(true), openRaw.of(line.to)] });
      view.focus();
    });
    bar.append(edit);
    const box = document.createElement("div");
    box.className = "odb-host";
    wrap.append(bar, box);
    // 3차 C: 도구 줄로 바꾼 설정을 이 펜스의 몸통(YAML)에 다시 쓴다
    const onSource = (next) => {
      let pos;
      try { pos = view.posAtDOM(wrap); } catch { return; }
      const f = findOdbFences(view.state.doc).find((x) => x.from <= pos && pos <= x.to) ?? findOdbFences(view.state.doc).find((x) => x.source === this.source);
      if (!f) return;
      const open = view.state.doc.lineAt(f.from), close = view.state.doc.lineAt(f.to);
      const from = open.to + 1, to = close.from > from ? close.from - 1 : from;
      view.dispatch({ changes: close.from > from ? { from, to, insert: next } : { from: open.to, insert: "\n" + next } });
    };
    if (!viewIds.has(view)) viewIds.set(view, ++lastViewId);
    this.handle = mountOdbBox(box, this.source, { onSource, stateKey: `editor${viewIds.get(view)}|${this.index}` });
    wrap._odb = this.handle;
    return wrap;
  }
  destroy(dom) { if (dom && dom._odb) dom._odb.destroy(); }
  ignoreEvent() { return true; }
  get estimatedHeight() { return 240; }
}

const touches = (f, sel) => sel.ranges.some((r) => r.from <= f.to && r.to >= f.from);

function decorate(fences, open) {
  const ranges = [];
  fences.forEach((f, i) => {
    if (!isOpen(open, f)) ranges.push(Decoration.replace({ widget: new OdbWidget(f.source, i), block: true }).range(f.from, f.to));
  });
  return Decoration.set(ranges);
}

// 사용자 2026-10-24: 위젯을 눌러도·화살표로 와도 그림 그대로, 원문은 '원문 고치기' 단추로만(editstate.js)
export const odbField = StateField.define({
  create(state) {
    const fences = findOdbFences(state.doc);
    return { fences, open: [], deco: decorate(fences, []) };
  },
  update(v, tr) {
    if (!tr.docChanged && !tr.selection && !tr.effects.length) return v;
    const fences = tr.docChanged ? findOdbFences(tr.state.doc) : v.fences;
    const open = nextOpen(v.open, tr, fences, touches);
    if (!tr.docChanged && open.join() === v.open.join()) return v;
    return { fences, open, deco: decorate(fences, open) };
  },
  provide: (f) => EditorView.decorations.from(f, (v) => v.deco),
});

registerEditorExtension(() => odbField);
