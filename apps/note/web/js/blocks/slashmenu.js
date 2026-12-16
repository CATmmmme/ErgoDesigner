// `/` 메뉴와 @멘션(2차 A): CodeMirror 자동 완성 창을 빌려 쓴다(방향키·Enter·Esc 는 completionKeymap).
// 고르면 해당 md 를 넣는다 — 저장 형식은 보통 md(SPEC 5절).
import { SLASH_ITEMS as BASE_ITEMS, filterSlash, slashQuery, slashEdit, mentionQuery, mentionDates, mentionEdit } from "./model.js";
import { SLASH_ITEMS_3 } from "./notion.js";
import { pickDiagramKind, editDiagramFence } from "./diagram-edit.js";
import { SAMPLES } from "./diagram-serial.js";
import { PROPS_SLASH, runPropsCommand } from "../props/command.js";
import { HOME_SLASH } from "../pages/homespec.js"; // 홈 블록(사용자 2026-10-25 "홈블록은 다른노트에서도 쓰자"): 모든 노트, 홈 노트(opts.homeBlocks)에선 맨 위

import { startCompletion } from "../../vendor/codemirror/codemirror-6.bundle.js";

/**
 * 노트 안 카드(사용자 2026-10-24): 글 카드 > [!card] 제목 / > 본문 · 페이지 카드 > [!card-page] [[노트]].
 * Obsidian 에서는 콜아웃으로 읽힌다. 페이지 카드는 넣자마자 노트 고르기(자동 완성)가 뜬다.
 */
export const CARD_ITEMS = [
  { id: "card", ko: "카드", en: "Card", keys: "card box 카드 상자 박스", kind: "block", before: "> [!card] ", after: "\n> ", icon: "🗂" },
  { id: "card-page", ko: "페이지 카드", en: "Page card", keys: "page card note 페이지 카드 노트", kind: "block", before: "> [!card-page] ", after: "", icon: "📄", pickPage: true },
];

/** / 메뉴 블록(2차 15 + 3차 B 13: 토글 제목·목차·페이지·북마크·그림·파일·수식·계산식·도식·버튼·진행도 + 카드 2) */
export const SLASH_ITEMS = [...BASE_ITEMS, ...SLASH_ITEMS_3, ...CARD_ITEMS, PROPS_SLASH]; // + 속성(노트 속성 칸 열기)
/** 노트 / 메뉴 = 블록 32 + 홈 블록 5(맨 뒤 — 기존 검색 순서를 흔들지 않게). 홈 노트는 홈 블록이 맨 위 */
export const NOTE_SLASH = [...SLASH_ITEMS, ...HOME_SLASH];
export const HOME_NOTE_SLASH = [...HOME_SLASH, ...SLASH_ITEMS];

/** 페이지 카드 머리 줄에서 노트 고르기: `> [!card-page] 검색어|` → 검색어 자리 */
const PAGE_CARD_Q = /^( {0,3}> ?\[!card-page(?:\|[^\]\n]*)?\][ \t]*)([^\[\]\n]*)$/i;
export function pageCardQuery(beforeCursor) {
  const m = PAGE_CARD_Q.exec(beforeCursor);
  return m ? { col: m[1].length, query: m[2] } : null;
}

/** 카드 넣기(명령 팔레트도 씀): 커서 줄에 / 메뉴와 같은 규칙으로 */
export function insertCard(view, id) {
  const it = CARD_ITEMS.find((x) => x.id === id);
  if (!it) return false;
  const pos = view.state.selection.main.head;
  const ln = view.state.doc.lineAt(pos);
  const prev = ln.number > 1 ? view.state.doc.line(ln.number - 1).text : "";
  const col = pos - ln.from;
  const e = slashEdit({ text: ln.text, from: ln.from }, prev, col, col, it);
  view.dispatch({ changes: { from: e.from, to: e.to, insert: e.insert }, selection: { anchor: e.cursor }, userEvent: "input.complete", scrollIntoView: true });
  view.focus();
  if (it.pickPage) startCompletion(view);
  return true;
}

/** `/` 메뉴 자동 완성 원천. opts.suggest 가 있으면 페이지 카드 노트 고르기도 */
export function slashSource(opts = {}) {
  return (ctx) => {
    const line = ctx.state.doc.lineAt(ctx.pos);
    const pq = opts.suggest ? pageCardQuery(line.text.slice(0, ctx.pos - line.from)) : null;
    if (pq) {
      const notes = opts.suggest(pq.query).slice(0, 20);
      if (!notes.length) return null;
      return {
        from: line.from + pq.col,
        filter: false,
        options: notes.map((s) => ({
          label: s.label, detail: s.detail || "", type: "page-card", slashIcon: "📄",
          // 고르면 검색어(from..to)만 [[링크]] 로 바꾸고 커서는 빈 줄 하나 띄운 아래로(카드가 바로 카드 모양이 되게).
          // 커서 뒤 글은 카드 밖 그 줄로 옮겨 보존한다(카드 안에는 링크 하나만 있어야 카드 모양).
          apply: (view, _c, from, to) => {
            const ln = view.state.doc.lineAt(from);
            const insert = "[[" + s.apply + "]]\n\n";
            const rest = ln.text.slice(to - ln.from).replace(/^[ \t]+/, "");
            view.dispatch({ changes: { from, to: ln.to, insert: insert + rest }, selection: { anchor: from + insert.length }, userEvent: "input.complete", scrollIntoView: true });
          },
        })),
      };
    }
    const q = slashQuery(line.text.slice(0, ctx.pos - line.from));
    if (!q) return null;
    const items = filterSlash(q.query, opts.homeBlocks ? HOME_NOTE_SLASH : NOTE_SLASH);
    if (!items.length) return null;
    return {
      from: line.from + q.col,
      filter: false,
      options: items.map((it, k) => ({
        label: it.ko,
        detail: it.en,
        type: "slash",
        boost: -k,
        slashIcon: it.icon,
        apply: (view, _c, from, to) => {
          if (it.pick) return pickDiagram(view, from, to);
          if (it.props) { view.dispatch({ changes: { from, to, insert: "" }, selection: { anchor: from }, userEvent: "input.complete" }); runPropsCommand(); return; }
          const ln = view.state.doc.lineAt(from);
          const prev = ln.number > 1 ? view.state.doc.line(ln.number - 1).text : "";
          const e = slashEdit({ text: ln.text, from: ln.from }, prev, from - ln.from, to - ln.from, it);
          view.dispatch({ changes: { from: e.from, to: e.to, insert: e.insert }, selection: { anchor: e.cursor }, userEvent: "input.complete", scrollIntoView: true });
          if (it.pickPage) setTimeout(() => { if (view.dom.isConnected) startCompletion(view); }, 0);
        },
      })),
    };
  };
}

/** / 도식: 종류 고르기 판(11종) → 예시가 든 ```diagram 펜스를 넣고 바로 고치기 창(사용자 2026-10-24 GUI) */
function pickDiagram(view, from, to) {
  view.dispatch({ changes: { from, to, insert: "" }, selection: { anchor: from }, userEvent: "input.complete" });
  pickDiagramKind().then((type) => {
    if (!view.dom.isConnected) return;
    if (!type) { view.focus(); return; }
    const at = Math.min(from, view.state.doc.length);
    const ln = view.state.doc.lineAt(at);
    const prev = ln.number > 1 ? view.state.doc.line(ln.number - 1).text : "";
    const col = at - ln.from;
    const e = slashEdit({ text: ln.text, from: ln.from }, prev, col, col, { kind: "block", before: "```diagram\n" + SAMPLES[type] + "\n```", after: "\n" });
    // 커서는 펜스 아래 새 줄에(펜스 안에 있으면 그림 대신 원문이 보인다)
    view.dispatch({ changes: { from: e.from, to: e.to, insert: e.insert }, selection: { anchor: e.from + e.insert.length }, userEvent: "input.complete", scrollIntoView: true });
    editDiagramFence(view, e.from + e.insert.indexOf("```diagram"));
  });
}

/** @멘션: 날짜(오늘·내일·어제) + 노트(opts.suggest) → [[…]] */
export function mentionSource(opts = {}) {
  return (ctx) => {
    const line = ctx.state.doc.lineAt(ctx.pos);
    const q = mentionQuery(line.text.slice(0, ctx.pos - line.from));
    if (!q) return null;
    const put = (target) => (view, _c, from, to) => {
      const ln = view.state.doc.lineAt(from);
      const e = mentionEdit(ln.from, from - ln.from, to - ln.from, target);
      view.dispatch({ changes: { from: e.from, to: e.to, insert: e.insert }, selection: { anchor: e.cursor }, userEvent: "input.complete" });
    };
    const dates = mentionDates(q.query).map((d) => ({ label: d.label, detail: d.date, type: "mention-date", slashIcon: "📅", apply: put(d.date) }));
    const notes = (opts.suggest ? opts.suggest(q.query) : []).slice(0, 20).map((s) => ({ label: s.label, detail: s.detail || "", type: "mention-note", slashIcon: "📄", apply: put(s.apply) }));
    const options = [...dates, ...notes];
    if (!options.length) return null;
    return { from: line.from + q.col, filter: false, options };
  };
}

/** 자동 완성 줄 앞 작은 아이콘(글자) — textContent 로만 */
export const completionIcon = {
  render(c) {
    if (!c.slashIcon) return null;
    const s = document.createElement("span");
    s.className = "cm-slash-icon";
    s.textContent = c.slashIcon;
    return s;
  },
  position: 20,
};

/** 메뉴 창 클래스: `/` 메뉴·멘션이면 Notion 식 넓은 창 */
export function completionTooltipClass(state) {
  const pos = state.selection.main.head;
  const line = state.doc.lineAt(pos);
  const before = line.text.slice(0, pos - line.from);
  if (slashQuery(before)) return "cm-slash-menu";
  if (mentionQuery(before) || pageCardQuery(before)) return "cm-slash-menu cm-mention-menu";
  return "";
}
