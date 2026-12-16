// 글 영역(text)의 ProseMirror 모델: 스키마·본문 읽기·편집 상태. DOM 이 없어 node 에서도 같은 코드로 시험한다(tests/textmodel.test.js).
// 정본은 Rust 가 쥔 body(ProseMirror JSON)이고, 여기 상태는 포커스 안 미확정 편집이다. 확정(blur)은 app.js 가 set_body op 하나로 보낸다(design-plan 8.6).
import { Node, Schema } from "./vendor/prosemirror/prosemirror-model/index.js";
import { EditorState, NodeSelection, TextSelection } from "./vendor/prosemirror/prosemirror-state/index.js";
import { schema as basic } from "./vendor/prosemirror/prosemirror-schema-basic/index.js";
import { addListNodes, liftListItem, sinkListItem, splitListItem, wrapInList } from "./vendor/prosemirror/prosemirror-schema-list/index.js";
import { baseKeymap, chainCommands, setBlockType, toggleMark } from "./vendor/prosemirror/prosemirror-commands/index.js";
import { closeHistory, history, redo, undo } from "./vendor/prosemirror/prosemirror-history/index.js";
import { keymap } from "./vendor/prosemirror/prosemirror-keymap/index.js";

// 문단·제목 1~6·목록·굵게·기울임·인라인 수식·문서 안 링크만 연다(design-plan 108줄, P2-X5).
// 링크는 동봉 basic 스키마의 link{href,title} 그대로이며 새 저장 키를 만들지 않는다.
// [AI 제안] 내부 href: #<인코딩한 영역 ID>?heading=<본문 자식 경로>. 제목 경로가 없어지면 다른 제목으로 대체하지 않는다.
export function linkHref(region, path = null) {
  return `#${encodeURIComponent(region)}${path === null ? "" : `?heading=${path.join(".")}`}`;
}
export function parseLink(href) {
  if (typeof href !== "string" || !href.startsWith("#")) return null;
  const match = /^#([^?]+)(?:\?heading=((?:0|[1-9]\d*)(?:\.(?:0|[1-9]\d*))*))?$/.exec(href);
  if (!match) return null;
  try {
    const region = decodeURIComponent(match[1]);
    const path = match[2] === undefined ? null : match[2].split(".").map(Number);
    return region && !/[\u0000-\u001f\u007f]/.test(region) && (!path || path.every(Number.isSafeInteger)) ? { region, path } : null;
  } catch { return null; }
}
// 앱 사이 링크(R0726 연동 1단계): 글 영역의 링크는 문서 안 `#…` 말고 `ergo://note|pad|hub/…` 도 쥘 수 있다(같은 link{href,title} 마크, 새 저장 키 없음).
// 글자 모양만 거른다 — 길 해석·허용 범위는 ErgoDesigner 껍데기(`ergo_open`)만 정한다. ErgoDesigner 밖(단독판)에서는 글자로만 보인다.
const ERGO_HREF = /^ergo:\/\/(note|pad|hub)\/[^\s\u0000-\u001f\u007f]+$/i;
export const isErgoLink = (href) => typeof href === "string" && href.length <= 2048 && ERGO_HREF.test(href);
const okHref = (href) => !!parseLink(href) || isErgoLink(href);
const ergoEmbedded = () => globalThis.window?.padHost?.embedded === true;
/** 복사한 `[이름](ergo://… "제목")` 한 줄을 읽는다 — 아니면 null */
export function parseErgoPaste(text) {
  const m = typeof text === "string" && /^\s*\[((?:\\.|[^\]\\])+)\]\((ergo:\/\/[^\s)]+)(?: "((?:\\.|[^"\\])*)")?\)\s*$/.exec(text);
  if (!m || !isErgoLink(m[2])) return null;
  const un = (t) => t.replace(/\\(.)/g, "$1");
  return { label: un(m[1]), href: m[2], title: m[3] === undefined ? null : un(m[3]) };
}
/** 붙여넣은 글이 ergo 링크 한 줄이면 선택 자리에 이름을 링크 마크로 넣는 변경, 아니면 null */
export function pasteErgoLink(state, text) {
  const p = parseErgoPaste(text);
  return p ? state.tr.replaceSelectionWith(schema.text(p.label, [schema.marks.link.create({ href: p.href, title: p.title })]), false) : null;
}
export function linkTargets(regions) {
  const out = [];
  const text = (n) => n.type === "text" ? n.text : n.type === "math_inline" ? n.attrs?.latex || "" : (n.content || []).map(text).join("");
  for (const r of regions) {
    out.push({ href: linkHref(r.id), label: r.name || r.id });
    const walk = (n, path = []) => {
      if (n?.type === "heading") out.push({ href: linkHref(r.id, path), label: `${r.name || r.id} / ${text(n) || "빈 제목"}` });
      (n?.content || []).forEach((child, i) => walk(child, [...path, i]));
    };
    if (r.kind === "text") walk(r.body);
  }
  return out;
}
// 인라인 수식 math_inline: attrs { latex: string } 만 쥔 인라인 atom — 조판은 texteditor.js 노드뷰(MathLive 정적 렌더), 문서 계산에는 끼지 않는다.
// toDOM·parseDOM 은 복사·붙여넣기용이다.
const nodes = ["blockquote", "horizontal_rule", "code_block", "image", "hard_break"]
  .reduce((map, name) => map.remove(name), basic.spec.nodes)
  // 제목은 처음부터 tabindex=-1 로 그린다: 링크 따라가기(memo.js followLink)가 제목에 초점을 주며 이 속성을 새로 달면 ProseMirror 가 DOM 변경으로 읽어 제목을 다시 그려 초점을 잃는다.
  .update("heading", { ...basic.spec.nodes.get("heading"), toDOM: (node) => [`h${node.attrs.level}`, { tabindex: "-1" }, 0] })
  .addToEnd("math_inline", {
    group: "inline",
    inline: true,
    atom: true,
    attrs: { latex: { default: "", validate: "string" } },
    toDOM: (node) => ["span", { class: "math-inline", "data-latex": node.attrs.latex }, node.attrs.latex],
    parseDOM: [{ tag: "span.math-inline", getAttrs: (dom) => ({ latex: dom.getAttribute("data-latex") ?? "" }) }],
  });
export const schema = new Schema({
  nodes: addListNodes(nodes, "paragraph block*", "block"),
  // 글 스타일 마크(X4): attrs { name } 만 쥔다. 뜻(글꼴·크기·색)은 meta.styles 가 정하고 styles.js 가 [data-pst] CSS 로 낸다. 지워진 이름은 기본 모양으로 보인다.
  marks: basic.spec.marks.remove("code").addToEnd("pst", {
    attrs: { name: { default: "", validate: "string" } },
    toDOM: (mark) => ["span", { "data-pst": mark.attrs.name }, 0],
    parseDOM: [{ tag: "span[data-pst]", getAttrs: (dom) => ({ name: dom.getAttribute("data-pst") ?? "" }) }],
  }).update("link", {
    ...basic.spec.marks.get("link"),
    parseDOM: [{ tag: "a[href]", getAttrs: (dom) => okHref(dom.getAttribute("href")) ? { href: dom.getAttribute("href"), title: dom.getAttribute("title") } : false }],
    // 인쇄는 canon을 거치지 않고 읽으므로 여기에서도 내부 주소만 href로 낸다.
    toDOM: (node) => isErgoLink(node.attrs.href) ? (ergoEmbedded() ? ["a", { ...node.attrs, "aria-label": node.attrs.title || "앱 사이 링크", style: "color:var(--primary-ink);text-decoration:underline;cursor:pointer" }, 0] : ["span", {}, 0])
      : parseLink(node.attrs.href) ? ["a", { ...node.attrs, "aria-label": node.attrs.title || `문서 안 링크 ${node.attrs.href}`,
      style: "color:var(--primary-ink);text-decoration:underline;cursor:pointer" }, 0] : ["span", {}, 0],
  }),
});
const { paragraph, heading, bullet_list, ordered_list, list_item, math_inline } = schema.nodes;
const { strong, em } = schema.marks;

// 커서가 링크 안이면 같은 link 마크의 연속 범위 전체를 고친다(굵게·기울임 경계는 보존).
function linkRange(state) {
  const { from, to, empty, $from } = state.selection;
  if (!empty) return { from, to };
  const parent = $from.parent, offset = $from.parentOffset;
  const child = parent.childAfter(offset);
  let index = child.index;
  if (index === parent.childCount || !schema.marks.link.isInSet(parent.child(index).marks)) {
    if (child.node && child.offset !== offset) return null;
    index--;
  }
  if (index < 0) return null;
  const mark = schema.marks.link.isInSet(parent.child(index).marks);
  if (!mark) return null;
  let first = index, last = index;
  while (first > 0 && mark.isInSet(parent.child(first - 1).marks)) first--;
  while (last + 1 < parent.childCount && mark.isInSet(parent.child(last + 1).marks)) last++;
  let start = $from.start();
  for (let i = 0; i < first; i++) start += parent.child(i).nodeSize;
  let end = start;
  for (let i = first; i <= last; i++) end += parent.child(i).nodeSize;
  return { from: start, to: end };
}
export function linkAt(state) {
  const range = linkRange(state);
  if (!range) return null;
  let href, mixed = false;
  state.doc.nodesBetween(range.from, range.to, (node) => {
    if (!node.isInline) return;
    const next = schema.marks.link.isInSet(node.marks)?.attrs.href ?? null;
    if (href === undefined) href = next;
    else if (href !== next) mixed = true;
  });
  return mixed ? null : href ?? null;
}
export function setLink(state, href) {
  if (href !== null && !okHref(href)) return null;
  const range = linkRange(state);
  if (!range || (href === null ? !state.doc.rangeHasMark(range.from, range.to, schema.marks.link) : linkAt(state) === href)) return null;
  const tr = closeHistory(state.tr).removeMark(range.from, range.to, schema.marks.link);
  if (href !== null) tr.addMark(range.from, range.to, schema.marks.link.create({ href }));
  return tr;
}

// 글 스타일 이름 읽기·입히기·벗기기(선택 범위, 커서만 있으면 이어 쓸 글에). name 이 null 이면 벗긴다. 이미 그 상태면 null(할 일 없음).
export function textStyleAt(state) {
  const { from, to, empty, $from } = state.selection;
  const mark = schema.marks.pst;
  if (empty) return (state.storedMarks || $from.marks()).find((m) => m.type === mark)?.attrs.name ?? null;
  let name, mixed = false;
  state.doc.nodesBetween(from, to, (node) => {
    if (!node.isInline) return;
    const next = mark.isInSet(node.marks)?.attrs.name ?? null;
    if (name === undefined) name = next; else if (name !== next) mixed = true;
  });
  return mixed ? null : name ?? null;
}
export function setTextStyle(state, name) {
  if (name !== null && (typeof name !== "string" || !name)) return null;
  const mark = schema.marks.pst, { from, to, empty } = state.selection;
  if (textStyleAt(state) === name && (empty || name !== null || !state.doc.rangeHasMark(from, to, mark))) return null;
  if (empty) return name === null ? state.tr.removeStoredMark(mark) : state.tr.addStoredMark(mark.create({ name }));
  const tr = closeHistory(state.tr).removeMark(from, to, mark);
  return name === null ? tr : tr.addMark(from, to, mark.create({ name }));
}

// 인라인 수식 열기·넣기 명령. 노드뷰(DOM)는 texteditor.js 몫이라 여기서는 트랜잭션에 OPEN_MATH 메타만 달고, 뷰가 그 노드의 칸을 연다.
// 한글 조합 중(view.composing)에는 열지 않는다. 못 열면 false 라 다음 단축키(Enter 는 목록 나누기)로 넘어간다.
export const OPEN_MATH = "padOpenMath";

function openMath(state, dispatch, view) {
  const { selection } = state;
  if (view?.composing || !(selection instanceof NodeSelection) || selection.node.type !== math_inline) return false;
  dispatch?.(state.tr.setMeta(OPEN_MATH, true));
  return true;
}

// Ctrl+M: 선택된 수식이면 열고, 아니면 지금 선택 글(선택 안 기존 수식은 자기 latex 로)을 latex 로 한 수식 노드로 바꿔 넣고 그 노드를 선택하며 연다. 트랜잭션 하나.
function insertMath(state, dispatch, view) {
  if (view?.composing) return false;
  if (openMath(state, dispatch, view)) return true;
  if (dispatch) {
    const { from, to, empty } = state.selection;
    const tr = state.tr.replaceSelectionWith(math_inline.create({ latex: empty ? "" : state.doc.textBetween(from, to, " ", (n) => n.attrs.latex ?? "") }));
    dispatch(tr.setSelection(NodeSelection.create(tr.doc, tr.selection.from - 1)).setMeta(OPEN_MATH, true).scrollIntoView());
  }
  return true;
}

// 수식 노드(pos)의 latex 를 바꾸는 트랜잭션 하나. 공백뿐인 latex 는 노드를 지운다. 바뀐 것이 없으면 null.
export function setMathLatex(state, pos, latex) {
  const node = state.doc.nodeAt(pos);
  if (node?.type !== math_inline) return null;
  if (latex.trim() === "") return state.tr.delete(pos, pos + node.nodeSize);
  return latex === node.attrs.latex ? null : state.tr.setNodeMarkup(pos, null, { latex });
}

// 닫은 뒤 커서를 수식 노드(pos) 다음으로 두는 선택(노드가 지워졌으면 그 자리). tr 의 매핑을 거친다.
export const afterMath = (tr, pos) => TextSelection.near(tr.doc.resolve(tr.mapping.map(pos + 1)));

// 단축키는 최소만: 서식 몇 개와 목록. prosemirror-example-setup 은 쓰지 않는다.
const keys = {
  "Mod-z": undo,
  "Mod-y": redo,
  "Shift-Mod-z": redo,
  "Mod-b": toggleMark(strong),
  "Mod-i": toggleMark(em),
  "Shift-Ctrl-0": setBlockType(paragraph),
  "Shift-Ctrl-8": wrapInList(bullet_list),
  "Shift-Ctrl-9": wrapInList(ordered_list),
  Enter: chainCommands(openMath, splitListItem(list_item)),
  "Mod-m": insertMath,
  "Mod-[": liftListItem(list_item),
  "Mod-]": sinkListItem(list_item),
};
for (let level = 1; level <= 6; level++) keys[`Shift-Ctrl-${level}`] = setBlockType(heading, { level });
const plugins = [history(), keymap(keys), keymap(baseKeymap)];

// 편집기로 열어도 되는가 하나: 원문 body 와 스키마로 읽어 다시 낸 JSON 이 같은 뜻인가. 다르면(모르는 키·값, 범위 밖 값) canon 이 null 이라 그대로 보존한다.
// 같은 뜻 = 노드 키 집합이 정확히 같다(값이 비어도 모르는 키는 보존 대상). 단 PM 이 늘 생략하는 것은 같게 본다: 빈 attrs 객체, 기본값이라 빠진 attrs, 빈 content·marks.
// 마크 배열은 순서 없는 집합이다. 범위(제목 1~6, 번호 시작은 정수)를 벗어난 attrs 값은 다른 뜻이다.
const NODE_KEYS = new Set(["type", "attrs", "content", "marks", "text"]);
const MARK_KEYS = new Set(["type", "attrs"]);
const isPlain = (x) => !!x && typeof x === "object" && !Array.isArray(x);
const keysIn = (obj, allowed) => Object.keys(obj).every((k) => allowed.has(k));

function sameMarks(a = [], b = []) {
  if (!Array.isArray(a) || a.length !== b.length) return false;
  const remaining = [...b];
  return a.every((m) => {
    if (!isPlain(m) || !keysIn(m, MARK_KEYS)) return false;
    const i = remaining.findIndex((n) => n.type === m.type && sameAttrs(m.attrs, n.attrs));
    if (i < 0) return false;
    const n = remaining.splice(i, 1)[0];
    return m.type !== "link" || (okHref(n.attrs.href) && (n.attrs.title === null || typeof n.attrs.title === "string"));
  });
}

// a(원문 attrs)의 키는 b(읽어 낸 attrs)에 있고 값이 같아야 한다. 원문에 없는 키는 PM 이 기본값을 채운 것이다.
function sameAttrs(a, b) {
  if (a === undefined) return true;
  return isPlain(a) && Object.entries(a).every(([k, v]) => !!b && k in b && JSON.stringify(v) === JSON.stringify(b[k]));
}

function sameNode(a, b) {
  if (!isPlain(a) || !isPlain(b) || !keysIn(a, NODE_KEYS) || a.type !== b.type || a.text !== b.text) return false;
  if (!sameAttrs(a.attrs, b.attrs) || !sameMarks(a.marks, b.marks)) return false;
  if (a.type === "heading" && !(Number.isInteger(b.attrs.level) && b.attrs.level >= 1 && b.attrs.level <= 6)) return false;
  if (a.type === "ordered_list" && !Number.isInteger(b.attrs.order)) return false;
  const x = a.content ?? [];
  const y = b.content ?? [];
  return Array.isArray(x) && x.length === y.length && x.every((n, i) => sameNode(n, y[i]));
}

const BLANK = JSON.stringify({ type: "doc", content: [{ type: "paragraph" }] });

// Rust 가 준 body(JSON 값, 빈 글은 null) → 편집기 기준 글(정규 JSON 문자열). 우리 스키마로 못 읽거나 읽다 값을 잃을 body 는 null.
export function canon(body) {
  if (body === null || body === undefined) return BLANK;
  try {
    const doc = Node.fromJSON(schema, body);
    doc.check();
    const json = doc.toJSON();
    return json.type === "doc" && sameNode(body, json) ? JSON.stringify(json) : null;
  } catch {
    return null;
  }
}

const stateOf = (doc, selection) => EditorState.create({ schema, doc, selection, plugins });

// 편집 상태 하나(글 영역 하나). value 는 지금 문서의 정규 JSON 문자열 — app.js 가 수식칸·글 입력칸과 같은 식으로 Rust 판과 비교한다.
export class TextDoc {
  constructor(canonJson) {
    this.state = stateOf(Node.fromJSON(schema, JSON.parse(canonJson)));
    this.seen = null;
    this.json = canonJson;
  }

  get value() {
    if (this.seen !== this.state.doc) {
      this.seen = this.state.doc;
      this.json = JSON.stringify(this.seen.toJSON());
    }
    return this.json;
  }

  // Rust 판으로 통째로 바꾼다(되돌리기 응답 등). 내부 history 도 비운다.
  set value(canonJson) {
    this.state = stateOf(Node.fromJSON(schema, JSON.parse(canonJson)));
  }

  apply(tr) {
    this.state = this.state.apply(tr);
    return this.state;
  }

  // 확정 뒤 내부 history 를 비운다: 문서·선택·입력 서식(storedMarks)은 그대로, history 플러그인 상태만 새로.
  resetHistory() {
    const { doc, selection, storedMarks } = this.state;
    this.state = EditorState.create({ schema, doc, selection, storedMarks, plugins });
  }

  // 확정을 보낼 때 history 그룹을 닫는다: 응답 전에 이어 쓴 글이 확정한 글과 한 undo 로 묶이지 않는다.
  closeHistory() {
    this.apply(closeHistory(this.state.tr));
  }
}
