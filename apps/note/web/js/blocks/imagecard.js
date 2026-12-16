// 그림 카드 손질(사용자 2026-10-24): 모서리를 끌어 크기(![[a.png|300]]), 캡션(![[a.png|캡션|300]]), 정렬({.left|.center|.right}).
// 모두 그 줄 글만 바꾼다. 원문은 '원문 고치기' 단추로만.
// 사용자 2026-10-24 'delete로 지우기': 그림을 눌러 고르면(카드 초점) Delete·Backspace 로 그 그림 줄만 지운다(그림 파일은 그대로, Ctrl+Z 되돌림).
import { isImeKeyEvent } from "../ime.js";
import { writeMarks, parseMarks } from "./notion.js";
import { isEditing } from "./editstate.js";
import { blockHost } from "./host.js";
import { el } from "../dom.js";
import { imageAlias, NUM_ALIAS } from "./mdext.js";
export { imageAlias };

/** 문서에서 줄 하나를 통째로 지울 범위(뒤 줄바꿈까지, 마지막 줄이면 앞 줄바꿈) */
export function lineDeleteRange(docLength, from, to) {
  if (to < docLength) return { from, to: to + 1 };
  return { from: from > 0 ? from - 1 : from, to };
}

/** 고른 그림 카드: 누르면 고름(초점), Delete·Backspace = 그 줄 지우기. 읽기 상태면 안내만 */
export function enableImagePick(wrap, view, lineOf) {
  if (!view) return;
  wrap.tabIndex = -1;
  wrap.setAttribute("aria-label", "그림 — 눌러 고르고 Delete 로 그림 줄 지우기");
  wrap.addEventListener("focus", () => wrap.classList.add("is-picked"));
  wrap.addEventListener("blur", () => wrap.classList.remove("is-picked"));
  wrap.addEventListener("keydown", (e) => {
    if ((e.key !== "Delete" && e.key !== "Backspace") || e.target !== wrap || e.ctrlKey || e.metaKey || e.altKey || isImeKeyEvent(e)) return;
    e.preventDefault(); e.stopPropagation();
    if (!isEditing(view.state)) { blockHost().toast?.("읽기 상태예요. 더블클릭해 편집으로 바꾼 뒤 지울 수 있어요.", "warn"); return; }
    const l = lineOf();
    if (!l) return;
    const r = lineDeleteRange(view.state.doc.length, l.from, l.to);
    view.dispatch({ changes: r, selection: { anchor: r.from }, userEvent: "delete.image", scrollIntoView: true });
    view.focus(); // 이어서 Ctrl+Z 가 편집기 기록으로 가게
  });
}

/** 그림 줄 다시 쓰기: line 의 ![[대상#…|…]] 안 alias 와 끝 표시만 바꾼다 */
export function rewriteImageLine(line, { caption, width, align } = {}) {
  const m = /!\[\[([^\[\]\n|]+)(?:\|([^\[\]\n]*))?\]\]/.exec(line);
  if (!m) return line;
  const cur = imageAlias(m[2]);
  const cap = (caption !== undefined ? caption : cur.caption).replace(/[\[\]|\n]/g, " ").trim();
  const w = width !== undefined ? Math.round(width) : cur.width;
  // 너비 없는 숫자 캡션은 끝에 '|' 를 붙여 너비(![[a.png|300]])와 구별: ![[a.png|2026|]]
  const alias = w > 0 ? [cap, String(w)].filter(Boolean).join("|") : NUM_ALIAS.test(cap) ? cap + "|" : cap;
  let out = line.slice(0, m.index) + "![[" + m[1] + (alias ? "|" + alias : "") + "]]" + line.slice(m.index + m[0].length);
  if (align !== undefined) {
    const mk = parseMarks(out);
    const tokens = (mk ? mk.tokens : []).filter((t) => !["left", "center", "right"].includes(t));
    if (align) tokens.push(align);
    out = writeMarks(out, tokens);
  }
  return out;
}


/**
 * 카드 DOM 에 손잡이·캡션·정렬 도구를 붙인다.
 * lineOf() → {from, to, text} (지금 문서의 그 줄), write(newLine), body: 그림이 그려질 칸, card: cardOf 결과
 */
export function enhanceImageCard(wrap, body, card, { lineOf, write }) {
  const cur = imageAlias(card.title);
  // 정렬 도구
  const bar = el("div", "nb-img-tools");
  for (const [a, label, sym] of [["left", "왼쪽 정렬", "⇤"], ["center", "가운데 정렬", "↔"], ["right", "오른쪽 정렬", "⇥"]]) {
    const b = el("button", "nb-img-align" + ((card.marks && card.marks.align) === a ? " is-on" : ""), sym);
    b.type = "button"; b.title = label; b.setAttribute("aria-label", label); b.dataset.align = a;
    b.addEventListener("mousedown", (e) => e.preventDefault());
    b.addEventListener("click", (e) => {
      e.preventDefault(); e.stopPropagation();
      const l = lineOf(); if (!l) return;
      write(rewriteImageLine(l.text, { align: (card.marks && card.marks.align) === a ? "" : a }));
    });
    bar.append(b);
  }
  wrap.append(bar);
  // 크기 손잡이(오른쪽 아래 모서리)
  const grip = el("span", "nb-img-resize");
  grip.title = "끌어 크기 바꾸기";
  grip.setAttribute("aria-label", "그림 크기 손잡이");
  grip.setAttribute("role", "separator");
  let drag = null;
  grip.addEventListener("pointerdown", (e) => {
    const img = body.querySelector("img");
    if (!img) return;
    e.preventDefault(); e.stopPropagation();
    drag = { x: e.clientX, w: img.getBoundingClientRect().width, img };
    try { grip.setPointerCapture(e.pointerId); } catch { /* 시험 이벤트 */ }
  });
  grip.addEventListener("pointermove", (e) => {
    if (!drag) return;
    const w = Math.max(40, drag.w + (e.clientX - drag.x));
    drag.img.width = Math.round(w);
    drag.now = w;
  });
  const end = () => {
    if (!drag) return;
    const d = drag; drag = null;
    if (!d.now || Math.round(d.now) === Math.round(d.w)) return;
    const l = lineOf(); if (!l) return;
    write(rewriteImageLine(l.text, { width: d.now }));
  };
  grip.addEventListener("pointerup", end);
  grip.addEventListener("pointercancel", () => { drag = null; });
  body.append(grip);
  // 캡션: 그려진 .nb-caption 을 쓰고, 없으면 흐린 자리. 더블클릭으로 고치기
  const setupCaption = () => {
    let cap = body.querySelector(".nb-caption");
    if (!cap) { cap = el("span", "nb-caption is-empty", "캡션 넣기"); body.append(cap); }
    cap.title = "더블클릭해 캡션 고치기";
    cap.addEventListener("dblclick", (e) => {
      e.preventDefault(); e.stopPropagation();
      const input = el("input", "nb-caption-input");
      input.type = "text"; input.value = cur.caption; input.placeholder = "캡션";
      input.setAttribute("aria-label", "그림 캡션");
      cap.replaceWith(input);
      input.focus();
      let done = false;
      const commit = (save) => {
        if (done) return; done = true;
        if (!save || input.value.trim() === cur.caption) { input.replaceWith(cap); return; }
        const l = lineOf(); if (!l) return;
        write(rewriteImageLine(l.text, { caption: input.value }));
      };
      input.addEventListener("keydown", (ev) => {
        if (isImeKeyEvent(ev)) return;
        ev.stopPropagation();
        if (ev.key === "Enter") { ev.preventDefault(); commit(true); }
        else if (ev.key === "Escape") { ev.preventDefault(); commit(false); }
      });
      input.addEventListener("blur", () => commit(true));
    });
  };
  return setupCaption;
}
