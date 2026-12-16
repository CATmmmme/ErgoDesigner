// 실시간 미리보기 | 표 | 위젯(사용자 2026-10-24 노션식 표 편집): 칸 더블클릭(편집 상태면 클릭)으로 고치기,
// Tab·Shift+Tab·Enter 로 칸 이동, 아래·오른쪽 + 로 행·열 더하기, 행·열 손잡이 끌어 순서 바꾸기,
// 행·열 우클릭 메뉴(위/아래·왼/오른쪽 삽입·복제·삭제). 원문은 '원문 고치기' 단추로만(editstate.js).
// 글은 textContent·input.value 로만 넣는다. 바꾼 표는 mdtable.writeTable 로 다시 써서 그 자리 줄을 바꾼다.
import { isImeKeyEvent } from "../ime.js";
import { WidgetType } from "../../vendor/codemirror/codemirror-6.bundle.js";
import { parseTable, writeTable, setCell, addRow, addCol, deleteRow, deleteCol, duplicateRow, moveRow, moveCol, cellShow } from "./mdtable.js";
import { isEditing } from "./editstate.js";
import { contextMenu } from "../ui.js";
import { el } from "../dom.js";

/** 표를 다시 그린 뒤 이어 열 칸: {source, r, c} */
let pending = null;
/** 끌기 중인 손잡이: {kind: "row"|"col", i, wrap} */
let dragging = null;

/** 위젯 자리의 표 범위(지금 문서) — 스캔이 정한 표 원문 길이만큼, 그 자리 글이 원문과 다르면 던진다(표 밖 줄을 다시 쓰지 않게) */
function tableRange(view, wrap, source) {
  const doc = view.state.doc;
  const from = doc.lineAt(view.posAtDOM(wrap)).from, to = from + source.length;
  if (doc.sliceString(from, to) !== source) throw new Error("표 자리가 바뀌었어요");
  return { from, to };
}

export class TableWidget extends WidgetType {
  constructor(source, plain) { super(); this.source = source; this.plain = plain || ((s) => s); }
  eq(o) { return o.source === this.source; }
  get estimatedHeight() { return 40 + 32 * Math.max(1, this.source.split("\n").length - 2); }
  ignoreEvent() { return true; }

  toDOM(view) {
    const t = parseTable(this.source);
    const wrap = el("div", "cm-lp-table nb-table-wrap");
    const scroll = el("div", "nb-table-scroll");
    const table = el("table", "nb-table");
    wrap.append(scroll);
    scroll.append(table);
    const write = (next, focus) => {
      const text = writeTable(next);
      if (text === this.source) { if (focus) openCell(focus.r, focus.c); return; }
      let r;
      try { r = tableRange(view, wrap, this.source); } catch { return; }
      pending = focus ? { source: text, ...focus } : null;
      view.dispatch({ changes: { from: r.from, to: r.to, insert: text }, userEvent: "input.table" });
    };
    const nRows = t.rows.length, nCols = t.head.length;
    const cellEl = (r, c) => table.querySelector(`[data-r="${r}"][data-c="${c}"]`);
    // 칸 고치기
    let editing = null;
    const openCell = (r, c) => {
      const td = cellEl(r, c);
      if (!td) return;
      if (editing) editing.commit(null);
      const old = r < 0 ? t.head[c] : t.rows[r][c];
      // textarea: type=text 입력은 값의 줄바꿈을 지워 <br> 칸이 열기만 해도 바뀐다(HTML 명세 값 정리)
      const input = el("textarea", "nb-table-input");
      input.value = cellShow(old);
      input.rows = input.value.split("\n").length;
      input.setAttribute("aria-label", `${r < 0 ? "머리" : r + 1 + "행"} ${c + 1}열 고치기`);
      const shown = [...td.childNodes];
      td.replaceChildren(input);
      td.classList.add("is-editing");
      let done = false;
      const restore = () => { td.replaceChildren(...shown); td.classList.remove("is-editing"); };
      const commit = (to) => {
        if (done) return;
        done = true;
        editing = null;
        const v = input.value;
        const same = v === cellShow(old);
        if (same && !(to && to.add)) { restore(); if (to) openCell(to.r, to.c); return; }
        let next = same ? t : setCell(t, r, c, v);
        if (to && to.add) next = addRow(next);
        write(next, to);
      };
      const cancel = () => { if (done) return; done = true; editing = null; restore(); };
      editing = { commit };
      input.addEventListener("keydown", (e) => {
        if (isImeKeyEvent(e)) return;
        e.stopPropagation();
        if (e.key === "Escape") { e.preventDefault(); cancel(); view.focus(); }
        else if (e.key === "Enter") { e.preventDefault(); commit(r + 1 < nRows ? { r: r + 1, c } : null); }
        else if (e.key === "Tab") {
          e.preventDefault();
          let nr = r, nc = c + (e.shiftKey ? -1 : 1);
          if (nc >= nCols) { nc = 0; nr = r + 1; }
          if (nc < 0) { nc = nCols - 1; nr = r - 1; }
          if (nr < -1) commit(null);
          else if (nr >= nRows) commit({ r: nr, c: nc, add: true }); // 마지막 칸에서 Tab: 새 행
          else commit({ r: nr, c: nc });
        }
      });
      input.addEventListener("blur", () => setTimeout(() => commit(null), 0));
      input.focus();
      input.select();
    };
    // 머리
    const thead = el("thead"), hr = el("tr");
    hr.append(el("th", "nb-table-corner"));
    t.head.forEach((h, c) => {
      const th = el("th");
      th.dataset.r = "-1"; th.dataset.c = String(c);
      if (t.align[c]) th.classList.add("nb-align-" + t.align[c]);
      const grip = el("button", "nb-table-grip nb-col-grip", "⋯");
      grip.type = "button"; grip.title = "끌어 열 순서 바꾸기 · 우클릭 메뉴"; grip.setAttribute("aria-label", `${c + 1}열 손잡이`);
      grip.draggable = true;
      grip.addEventListener("dragstart", (e) => { dragging = { kind: "col", i: c, wrap }; if (e.dataTransfer) { e.dataTransfer.effectAllowed = "move"; e.dataTransfer.setData("text/plain", ""); } });
      th.append(grip, el("span", "nb-table-text", this.plain(cellShow(h))));
      th.addEventListener("dragover", (e) => { if (dragging && dragging.kind === "col" && dragging.wrap === wrap) { e.preventDefault(); th.classList.add("is-drop"); } });
      th.addEventListener("dragleave", () => th.classList.remove("is-drop"));
      th.addEventListener("drop", (e) => { if (!dragging || dragging.kind !== "col" || dragging.wrap !== wrap) return; e.preventDefault(); const from = dragging.i; dragging = null; if (from !== c) write(moveCol(t, from, c)); });
      th.addEventListener("contextmenu", (e) => {
        e.preventDefault(); e.stopPropagation();
        contextMenu(e.clientX, e.clientY, [
          { label: "왼쪽에 열 넣기", icon: "plus", run: () => write(addCol(t, c)) },
          { label: "오른쪽에 열 넣기", icon: "plus", run: () => write(addCol(t, c + 1)) },
          "-", { label: "열 지우기", icon: "trash", danger: true, disabled: nCols <= 1, run: () => write(deleteCol(t, c)) },
        ]);
      });
      hr.append(th);
    });
    thead.append(hr);
    // 몸통
    const tbody = el("tbody");
    t.rows.forEach((row, r) => {
      const tr = el("tr");
      const gtd = el("td", "nb-table-gripcell");
      const grip = el("button", "nb-table-grip nb-row-grip", "⋮⋮");
      grip.type = "button"; grip.title = "끌어 행 순서 바꾸기 · 우클릭 메뉴"; grip.setAttribute("aria-label", `${r + 1}행 손잡이`);
      grip.draggable = true;
      grip.addEventListener("dragstart", (e) => { dragging = { kind: "row", i: r, wrap }; if (e.dataTransfer) { e.dataTransfer.effectAllowed = "move"; e.dataTransfer.setData("text/plain", ""); } });
      gtd.append(grip);
      tr.append(gtd);
      row.slice(0, nCols).forEach((v, c) => { // 머리보다 넘친 칸은 읽기 화면처럼 안 보임(파일에는 남김)
        const td = el("td");
        td.dataset.r = String(r); td.dataset.c = String(c);
        if (t.align[c]) td.classList.add("nb-align-" + t.align[c]);
        td.append(el("span", "nb-table-text", this.plain(cellShow(v))));
        tr.append(td);
      });
      tr.addEventListener("dragover", (e) => { if (dragging && dragging.kind === "row" && dragging.wrap === wrap) { e.preventDefault(); tr.classList.add("is-drop"); } });
      tr.addEventListener("dragleave", () => tr.classList.remove("is-drop"));
      tr.addEventListener("drop", (e) => { if (!dragging || dragging.kind !== "row" || dragging.wrap !== wrap) return; e.preventDefault(); const from = dragging.i; dragging = null; if (from !== r) write(moveRow(t, from, r)); });
      tr.addEventListener("contextmenu", (e) => {
        e.preventDefault(); e.stopPropagation();
        contextMenu(e.clientX, e.clientY, [
          { label: "위에 행 넣기", icon: "plus", run: () => write(addRow(t, r)) },
          { label: "아래에 행 넣기", icon: "plus", run: () => write(addRow(t, r + 1)) },
          { label: "행 복제", icon: "copy", run: () => write(duplicateRow(t, r)) },
          "-", { label: "행 지우기", icon: "trash", danger: true, run: () => write(deleteRow(t, r)) },
        ]);
      });
      tbody.append(tr);
    });
    table.append(thead, tbody);
    // 칸 누르기: 더블클릭은 늘, 한 번 클릭은 편집 상태일 때
    const cellOf = (e) => { const td = e.target.closest && e.target.closest("td[data-r], th[data-r]"); return td && !e.target.closest(".nb-table-grip, input, textarea") ? td : null; };
    table.addEventListener("mousedown", (e) => { if (cellOf(e) && e.detail > 1) e.preventDefault(); });
    table.addEventListener("click", (e) => { const td = cellOf(e); if (td && isEditing(view.state) && e.detail === 1) openCell(Number(td.dataset.r), Number(td.dataset.c)); });
    table.addEventListener("dblclick", (e) => { const td = cellOf(e); if (td) { e.preventDefault(); openCell(Number(td.dataset.r), Number(td.dataset.c)); } });
    // + 행 · + 열
    const addR = el("button", "nb-table-add nb-table-add-row", "+");
    addR.type = "button"; addR.title = "아래에 행 더하기"; addR.setAttribute("aria-label", "행 더하기");
    addR.addEventListener("click", (e) => { e.preventDefault(); write(addRow(t), { r: nRows, c: 0 }); });
    const addC = el("button", "nb-table-add nb-table-add-col", "+");
    addC.type = "button"; addC.title = "오른쪽에 열 더하기"; addC.setAttribute("aria-label", "열 더하기");
    addC.addEventListener("click", (e) => { e.preventDefault(); write(addCol(t, nCols, ""), { r: -1, c: nCols }); });
    scroll.append(addC);
    wrap.append(addR);
    // 다시 그린 뒤 이어 열 칸
    if (pending && pending.source === this.source) {
      const p = pending; pending = null;
      requestAnimationFrame(() => { if (wrap.isConnected) openCell(p.r, p.c); });
    }
    return wrap;
  }
}

document.addEventListener("dragend", () => { dragging = null; });
