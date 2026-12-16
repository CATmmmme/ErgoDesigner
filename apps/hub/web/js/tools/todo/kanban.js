// 칸반 페이지 — 원본 TodoTab._build_kanban·_draw_kanban·_card. 칸·카드·숨긴 완료 수는 Rust(`kanban`)가 계산하고 여기는 그리기·끌기만 한다.
import { h, isImeKeyEvent } from "../../dom.js";
import { dragger, dropAt, markOver, labelColor } from "./util.js";
import { taskMenu, taskLabel } from "./task_menu.js";

const PENDING_MARK = "확인 대기";   // 원본 PENDING_MARK

export function createKanban(app) {
  const el = h("div", { class: "td-page td-kanban" });
  const row = h("div", { class: "td-cols" });
  el.append(row);
  const sel = new Set();
  let anchor = null, order = [];

  const select = (tid, e) => {
    if (e.shiftKey && anchor && order.includes(anchor) && order.includes(tid)) {
      const [a, b] = [order.indexOf(anchor), order.indexOf(tid)].sort((x, y) => x - y);
      const add = order.slice(a, b + 1);
      if (!e.ctrlKey) sel.clear();
      add.forEach((x) => sel.add(x));
    } else if (e.ctrlKey || e.metaKey) { if (sel.has(tid)) sel.delete(tid); else sel.add(tid); anchor = tid; }
    else { sel.clear(); sel.add(tid); anchor = tid; }
    app.selected = tid;
    for (const c of row.querySelectorAll(".td-card")) c.classList.toggle("sel", sel.has(c.dataset.tid));
  };

  function card(c) {
    const col = labelColor(c.label);
    const chk = h("input", { type: "checkbox", class: "td-chk", checked: c.done, "aria-label": `완료: ${c.title}`, title: c.done ? "완료 취소" : "완료로",
      onpointerdown: (e) => e.stopPropagation(), onclick: (e) => e.stopPropagation(), onchange: () => app.run("toggle_done", { tid: c.id }) });
    chk.checked = !!c.done;
    const tip = c.note_tip ? `${c.title}\n\n${c.note_tip}${c.note_more ? "…" : ""}` : c.title;
    const node = h("div", { class: "td-card" + (c.done ? " done" : "") + (c.high ? " high" : "") + (c.pending ? " pending" : "") + (sel.has(c.id) || app.selected === c.id ? " sel" : ""),
      "data-tid": c.id, "data-drop": "card", title: tip, tabindex: "0", role: "button", "aria-label": c.title,
      style: col ? { "--lab": col } : null },
    h("div", { class: "td-card-top" }, chk, h("span", { class: "td-card-title", text: c.title }), c.rep ? h("span", { class: "td-rep muted", text: c.rep }) : null),
    (c.span || c.high || c.priority === "low" || c.pending || c.label_name)
      ? h("div", { class: "td-card-info" },
        c.label_name && col ? h("span", { class: "td-tag" }, h("i", { class: "td-dot", style: { background: col } }), h("span", { text: c.label_name })) : null,
        c.span ? h("span", { class: "td-date st-" + c.status, text: c.span }) : null,
        c.priority === "high" || c.priority === "low" ? h("span", { class: "td-pri" + (c.done || c.priority === "low" ? " muted" : " bad"), text: c.pri_label }) : null,
        c.pending ? h("span", { class: "td-pend", text: PENDING_MARK, title: c.pending_tip }) : null)
      : null);
    if (app.mobile) {
      // 폰: 끌기 대신 — 카드를 누르면 편집, 카드 오른쪽 [⋯] 로 메뉴(칸 이동·위/아래·마감·라벨·삭제). 끌어 놓기는 손가락 스크롤과 겹쳐 못 가져왔다(설계도 10.7)
      node.querySelector(".td-card-top").append(h("button", { type: "button", class: "btn ghost sq td-card-menu", text: "⋯", title: "메뉴", "aria-label": `메뉴: ${c.title}`,
        onclick: (e) => { e.stopPropagation(); select(c.id, {}); taskMenu(app, c.id, e.currentTarget); } }));
      node.addEventListener("click", () => { select(c.id, {}); app.editTask(c.id); });
      node.addEventListener("contextmenu", (e) => { e.preventDefault(); select(c.id, {}); taskMenu(app, c.id, { x: e.clientX, y: e.clientY }); });   // 길게 누르기
      return node;
    }
    node.addEventListener("pointerdown", (e) => {
      if (e.button === 1) { e.preventDefault(); return; }
      if (e.button !== 0) return;
      dragger(e, {
        onStart: () => ({ ghost: h("div", { class: "td-ghost-card", text: c.title }) }),
        onMove: (ev) => { const d = dropAt(ev); markOver(d && d.dataset.tid !== c.id ? d : null, row); },
        onEnd: async (ev, ok) => {
          const d = dropAt(ev); markOver(null, row);
          if (!ok || !d) return;
          app.selected = c.id;
          const opts = { moved: c.id, show_hidden_done: !!app.showHidden };
          if (d.dataset.drop === "card") await app.run("drop_card", { ...opts, target: d.dataset.tid });
          else if (d.dataset.drop === "col") await app.run("drop_column", { ...opts, cid: d.dataset.cid });
        },
        onClick: (ev) => select(c.id, ev),
      });
    });
    node.addEventListener("dblclick", () => { select(c.id, {}); app.editTask(c.id); });
    node.addEventListener("contextmenu", (e) => { e.preventDefault(); select(c.id, {}); taskMenu(app, c.id, { x: e.clientX, y: e.clientY }); });
    node.addEventListener("auxclick", (e) => { if (e.button === 1) { e.preventDefault(); taskLabel(app, c.id, { x: e.clientX, y: e.clientY }); } });
    node.addEventListener("keydown", (e) => { if (e.key === "Enter" && !isImeKeyEvent(e)) app.editTask(c.id); });
    return node;
  }

  async function render() {
    const k = await app.call("kanban", { show_hidden_done: !!app.showHidden });
    if (!k) return;
    const left = row.scrollLeft, tops = new Map([...row.querySelectorAll(".td-col")].map((c) => [c.dataset.cid, c.querySelector(".td-col-body")?.scrollTop || 0]));
    order = k.order;
    for (const id of [...sel]) if (!order.includes(id)) sel.delete(id);
    row.replaceChildren(...k.columns.map((c) => {
      const body = h("div", { class: "td-col-body" }, ...c.cards.map(card));
      if (!c.cards.length) body.append(h("div", { class: "td-empty faint", text: app.mobile ? "비어 있습니다." : "비어 있습니다. 카드를 여기로 끌어 놓으세요." }));
      if (c.done && c.hidden) body.append(h("button", { type: "button", class: "btn sm td-more", text: app.showHidden ? `완료 ${k.done_days}일 지난 ${c.hidden}건 숨기기` : `숨긴 ${c.hidden}건 보기 (완료 ${k.done_days}일 지남)`,
        onclick: () => { app.showHidden = !app.showHidden; render(); } }));
      return h("section", { class: "td-col", "data-cid": c.id, "data-drop": "col", "aria-label": c.name },
        h("header", { class: "td-col-head" }, h("b", { class: "td-col-name", text: c.name, title: c.name }), h("span", { class: "td-col-n faint", text: String(c.count) }),
          h("button", { type: "button", class: "btn sm sq ghost", text: "+", title: `${c.name} 칸에 새 할 일`, "aria-label": `${c.name} 칸에 새 할 일`, onclick: () => app.newTask({ column: c.id }) })),
        body);
    }));
    row.scrollLeft = left;
    for (const c of row.querySelectorAll(".td-col")) { const b = c.querySelector(".td-col-body"); if (b) b.scrollTop = tops.get(c.dataset.cid) || 0; }
  }
  return { el, render };
}
