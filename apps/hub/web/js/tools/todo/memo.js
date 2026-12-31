// 메모판 — 원본 ui/tabs/todo_notes.py(Notes)·notes_canvas.py·notes_interact.py·notes_draw.py 의 화면 부분.
// 규칙(자리 맞춤·크기·고르기·지도·연결 끝점·배율·저장·되돌리기 기록)은 모두 Rust(`memo_*`)에 있고, 여기는 카드를 DOM 으로 그리고 포인터·키 입력을 규칙 호출로 옮긴다.
// 원본은 DearPyGui drawlist 에 그렸지만 여기는 DOM 카드(세계 좌표 + transform 배율)다 — 화살표 짚기는 SVG 위의 두꺼운 투명 선이 대신한다(docs/tools/todo.md).
import { h, isImeKeyEvent } from "../../dom.js";
import { openMenu } from "../../menu.js";
import { oneLine } from "../../one_line.js";
import { rpc } from "./rpc.js";
import { entryOf } from "./history.js";
import { debounced, rafOnce, dragger, askFields, ask, labelMenu, labelColor } from "./util.js";
import { embedded } from "../../host.js";
import { ergoApp, openErgoUri } from "../../ergolink.js";
import { createNoteCards, pickNote, uriOf } from "./note_card.js";

export const HINT = "두 번 클릭 새 메모·편집 · Shift+카드 클릭 선택 더하기/빼기 · Shift+빈 곳 끌기 선택 · Ctrl+C/V 복사·붙여넣기 · 우클릭 연결하기 · 테두리·모서리 크기 · 빈 곳 끌기 이동 · 휠 확대·축소 · Ctrl+휠 위아래 이동 · Shift+휠 좌우 이동";
const SAVE_DELAY = 800;   // 원본 todo_notes.SAVE_DELAY
const GRID = 16;          // 원본 notes.GRID — 화살표 키 한 걸음
const CURSORS = { we: "ew-resize", ns: "ns-resize", nwse: "nwse-resize", nesw: "nesw-resize", hand: "grab", move: "move" };
const SVGNS = "http://www.w3.org/2000/svg";
const svg = (tag, attrs = {}) => { const e = document.createElementNS(SVGNS, tag); for (const [k, v] of Object.entries(attrs)) e.setAttribute(k, v); return e; };
let clipboard = { items: [], text: "" };   // 원본 `_clipboard` — 복사한 카드들(붙일 때 글이 같으면 복제)

/** 메모 페이지 */
export function createMemo(app) {
  const view = createCanvasView(app, { key: "notes_canvas" });
  const el = h("div", { class: "td-page td-memo" }, h("div", { class: "faint td-hint td-one", text: HINT, title: HINT }), view.el);
  return { el, render: () => view.render(), focusMemo: (id) => view.focusMemo(id), flush: (x) => view.flush(x), save: (x) => view.save(x), leave: () => view.finish(), external: (r) => view.external(r), dispose: () => view.dispose() };
}

/**
 * 메모판 한 장 — `key` 는 보기(배율·위치) 를 기억하는 설정 칸(`notes_canvas` / `calendar_notes_canvas`). 프로젝트는 두 곳이 같은 `notes_project` 를 쓴다.
 * 돌려주는 것: `{el, bar(도구 줄 — compact 이면 부르는 쪽이 놓는다), render, flush(exit), save(exit), finish, resize, external, dispose}`
 */
export function createCanvasView(app, { key, compact = false }) {
  const S = {
    items: [], links: [], matches: [], projects: [], active: null, label: "전체", empty: "", warns: [], prepared: false,
    deleted: false, query: "", senseAll: null, senseQ: "", senseSeq: 0, composing: false, match: null, pin: null, sel: new Set(), view: { zoom: 1, x: 0, y: 0 }, size: [640, 480],
    editing: null, ta: null, session: null, linking: null, linkSel: null, mapOpened: false, map: null, drag: null, purge: null, pointer: null,
    savedView: null, disposed: false, seq: 0,
  };
  const withProject = () => ({ project: typeof app.set.notes_project === "string" ? app.set.notes_project : null });
  const item = (id) => S.items.find((n) => n.id === id);
  const zoom = () => S.view.zoom || 1;
  const chosen = () => S.items.filter((n) => S.sel.has(n.id));
  /** 규칙에 넘길 카드 모양(필요한 칸만) */
  const slim = (n) => ({ id: n.id, x: n.x, y: n.y, w: n.w, h: n.h, collapsed: n.collapsed, links: n.links, deleted: n.deleted });
  const noteSig = (r) => { if (r?.sig && app.st) app.st.sig = { ...app.st.sig, notes: r.sig }; };

  // ───── 머리 줄 ─────
  const newBtn = h("button", { type: "button", class: "btn pri sm", text: "+ 새 메모", onclick: () => newNote() });
  const noteBtn = h("button", { type: "button", class: "btn sm", text: "노트 불러오기", hidden: !embedded, "aria-haspopup": "dialog", title: "노트를 골라 카드로 놓습니다. 노트를 고치면 카드도 바뀌고, 카드를 지워도 노트는 남습니다", onclick: (e) => loadNote(e.currentTarget) });
  const homeBtn = h("button", { type: "button", class: "btn sm", text: "제자리", title: "모든 메모가 보이게 맞춥니다", onclick: () => home() });
  const search = h("input", { class: "input td-search", type: "text", placeholder: "내용으로 찾기", "aria-label": "메모 내용으로 찾기" });
  const nextBtn = h("button", { type: "button", class: "btn sm", text: "다음", onclick: () => nextMatch() });
  const delChk = h("input", { type: "checkbox" });
  const delLab = h("label", { class: "chk td-delchk" }, delChk, h("span", { text: "지운 메모 보기" }));
  const projBtn = h("button", { type: "button", class: "btn sm", text: "프로젝트: 전체 ▾", "aria-haspopup": "menu", onclick: (e) => projectPopup(e.currentTarget) });   // 메모 화면·할 일 관리 창 모두(같은 notes_project)
  const emptyBtn = h("button", { type: "button", class: "btn sm", text: "비우기", hidden: true, title: "지운 메모를 영구 삭제합니다", onclick: () => requestPurge() });
  const bar = h("div", { class: "td-notebar" }, newBtn, noteBtn, homeBtn, search, nextBtn, delLab, projBtn, emptyBtn);   // 달력의 칸에서는 제목 줄 안에 놓인다(layout.js)
  const confirm = h("div", { class: "td-confirm", hidden: true, role: "alert" });
  const warn = h("div", { class: "td-warn", hidden: true });

  // ───── 판 ─────
  const linkLayer = svg("svg", { class: "td-links", width: "1", height: "1" });
  const world = h("div", { class: "td-world" });
  world.append(linkLayer);
  const mapEl = h("div", { class: "td-map", hidden: true });
  const mapBtn = h("button", { type: "button", class: "td-map-btn", hidden: true, "aria-label": "미니맵 접기/펼치기" });
  const marquee = h("div", { class: "td-marquee", hidden: true });
  const emptyMsg = h("div", { class: "td-nv-empty faint", hidden: true });
  const area = h("div", { class: "td-nv" + (compact ? " compact" : ""), tabindex: "0", role: "application", "aria-label": "메모판" }, world, emptyMsg, mapEl, mapBtn, marquee);
  const el = h("div", { class: "td-notes" }, compact ? null : bar, confirm, warn, area);
  const line = oneLine(app.ctx, bar, { fold: [delLab, homeBtn, emptyBtn, projBtn, nextBtn, noteBtn, newBtn, search], root: el, title: "메모 더 보기", sm: true });

  // ───── 노트 카드 ─────
  const notes = createNoteCards({ items: () => (S.disposed || S.deleted ? [] : S.items), area, changed: () => { noteMatches(); if (!S.drag) paint(); else S.stale = true; } });
  /** 노트 카드는 보이는 이름·앞부분으로 찾는다(메모 파일에는 링크 줄뿐) */
  function noteMatches() {
    const words = S.query.toLowerCase().split(/\s+/).filter(Boolean);
    if (!words.length) return;
    const hit = (n) => { const t = notes.text(n).toLowerCase(); return words.every((w) => t.includes(w)); };
    S.matches = [...S.matches.filter((id) => !item(id)?.note), ...S.items.filter((n) => n.note && hit(n)).map((n) => n.id)];
  }
  function openNote(n) {
    if (notes.lost(n)) app.say("그 노트를 찾지 못했습니다. 우클릭 메뉴의 [다른 노트로 잇기]로 고칠 수 있습니다", "warn");
    else openErgoUri(uriOf(n));
  }
  async function loadNote(btn) {
    if (!(await endEdit())) return;
    const b = btn.getBoundingClientRect(), a = area.getBoundingClientRect();
    const n = await pickNote(b.width ? { x: b.left, y: b.bottom + 4 } : { x: a.left + 8, y: a.top + 8 });
    if (n) await addNote(n);
  }
  /** 고른 노트를 보이는 가운데에 카드로 — 같은 자리에 카드가 있으면 조금씩 비켜 놓는다 */
  async function addNote(n) {
    measure();
    let [x, y] = worldAt([S.size[0] / 2, S.size[1] / 2]).map((v, i) => Math.round((v - [120, 80][i]) / GRID) * GRID);
    while (S.items.some((o) => Math.abs(o.x - x) < GRID && Math.abs(o.y - y) < GRID)) { x += GRID * 2; y += GRID * 2; }
    const r = await app.call("memo_new", { ...withProject(), x, y, body: n.body, note: { path: n.path, vault: n.vault, print: "" } });
    if (!done(r)) return;
    if (S.deleted || S.query) { S.deleted = false; S.query = ""; search.value = ""; }
    await render();
    S.sel = new Set([r.id]); paintMarks();
  }
  async function relinkNote(n, at) {
    const to = await pickNote(at, { query: n.note.path.split("/").pop().replace(/\.md$/i, ""), title: "다른 노트로 잇기" });
    if (!to) return;
    notes.forget(n.id);
    await change({ [n.id]: { note: { path: to.path, vault: to.vault, print: "" }, body: to.body } }, "다른 노트로 이음");
  }

  // ───── 보기(배율·위치) ─────
  const saveView = debounced(async () => {
    const v = JSON.stringify(S.view);
    if (v === S.savedView) return;
    await app.save({ [key]: { ...S.view } });
    S.savedView = v;
  }, SAVE_DELAY);
  function applyView() {
    const z = zoom();
    world.style.transform = `translate(${-S.view.x * z}px, ${-S.view.y * z}px) scale(${z})`;
    area.style.setProperty("--nz", String(z));
    drawMap();
  }
  const measure = () => { const r = area.getBoundingClientRect(); S.size = [Math.max(1, r.width), Math.max(1, r.height)]; };
  const local = (e) => { const r = area.getBoundingClientRect(); return [e.clientX - r.left, e.clientY - r.top]; };
  const worldAt = (p) => [S.view.x + p[0] / zoom(), S.view.y + p[1] / zoom()];
  const viewCall = async (op, extra = {}) => {
    measure();
    const r = await app.call("memo_view", { op, view: S.view, size: S.size, items: S.items.map(slim), ...extra });
    if (r?.view && !r.same) { S.view = r.view; applyView(); saveView(); }
    return r;
  };
  async function home() { if (!(await endEdit())) return; await viewCall("home"); }
  // 글자가 맞은 카드를 먼저, 그 뒤 뜻만 맞은 카드를 이어 다닌다(R0747)
  const senseOnly = () => (S.senseAll || []).filter((id) => !S.matches.includes(id));
  const allMatches = () => [...new Set([...S.matches, ...senseOnly()])]; // 같은 카드가 둘로 세어지지 않게 하나로(R0747 결함 2)
  async function nextMatch() {
    const ids = allMatches();
    if (!ids.length) { S.match = null; return; }
    const r = await viewCall("next", { ids, match: S.match });
    if (r) { S.match = r.match; paintMarks(); }
  }
  // 뜻 찾기(R0747): ErgoDesigner 탭 안에서 껍데기가 모델을 줄 때만. 메모 글을 영역 대신 토막(자리=메모 id)으로 보낸다. 못 쓰면 null 이라 글자 결과만 보이고 표시도 없다.
  async function askSense() {
    const q = S.query.trim(), seq = ++S.senseSeq;
    if (!q || !embedded || typeof window.__ergo?.invoke !== "function") { S.senseAll = null; S.senseQ = ""; return; }
    let hits = null;
    try {
      const units = S.items.filter((n) => !n.deleted && n.body && n.body.trim()).map((n) => ({ anchor: n.id, text: n.note ? notes.text(n) : n.body }));
      const r = await window.__ergo.invoke("ergo_sense_doc", { q, units, limit: 20 });
      hits = r && r.status === "ok" && Array.isArray(r.hits) ? r.hits : null;
    } catch { hits = null; }
    if (seq !== S.senseSeq || S.disposed || q !== S.query.trim()) return;
    const have = new Set(S.items.map((n) => n.id));
    S.senseAll = hits ? [...new Set(hits.map((x) => String(x.anchor)).filter((id) => have.has(id)))] : null;
    S.senseQ = q;
    if (S.match && !allMatches().includes(S.match)) S.match = null;
    paintMarks();
  }

  // ───── 읽기·그리기 ─────
  async function render() {
    if (S.disposed) return;
    if (S.drag) { S.stale = true; return; }
    measure();
    const r = await app.call("memo_list", { ...withProject(), deleted: S.deleted, query: S.query, prepare: !S.prepared });
    if (!r || S.disposed) return;
    if (S.drag) { S.stale = true; return; }
    S.prepared = S.prepared || r.prepared;
    Object.assign(S, { items: r.items, links: r.links, matches: r.matches, projects: r.projects, active: r.active, label: r.label, empty: r.empty });
    noteMatches();
    S.warns = r.warns || [];
    if (!S.query.trim()) { S.senseAll = null; S.senseQ = ""; }
    if (S.match && !allMatches().includes(S.match)) S.match = null;
    S.sel = new Set([...S.sel].filter((id) => item(id)));
    if (S.linkSel && !S.links.some((l) => l.source === S.linkSel.source && l.target === S.linkSel.target)) S.linkSel = null;
    if (S.editing) {
      const n = item(S.editing);
      if (!n || n.deleted !== S.deleted) { dropEditor(); app.say(n ? "메모가 지워져 글 칸을 닫았습니다" : "다른 곳에서 영구 삭제한 메모입니다. 글 칸을 닫습니다", "warn"); }
      else if (S.ta && !saveBody.pending() && n.body !== S.ta.value && !S.saving) S.ta.value = n.body;   // 다른 곳에서 바뀐 글(쓰는 중이 아닐 때만)
    }
    if (S.view && S.savedView === null) {
      const v = await app.call("memo_view", { op: "normalize", view: app.set[key], size: S.size });
      if (v?.view) { S.view = v.view; S.savedView = JSON.stringify(S.view); }
    }
    paint();
    if (!S.deleted) notes.refresh();
    if (S.query.trim() && S.senseQ !== S.query.trim() && !S.composing) askSense(); // 질문이 바뀐 때만 묻는다(편집·다시 그리기마다 모델을 돌리지 않는다)
  }

  /** 링크 조각(`이름\u001f링크`, Rust markdown.rs) — ErgoDesigner 안에서만 눌러 건너가는 조각, 그 밖은 이름만 글자로(R0726) */
  const linkEl = (t) => {
    const [label, uri] = t.split("\u001f");
    return embedded ? h("a", { class: "ergo-link", role: "link", "data-ergo": uri, "data-ergo-app": ergoApp(uri), title: "눌러서 건너가기", text: label }) : document.createTextNode(label);
  };

  const bodyBlocks = (n) => {
    const out = [];
    for (const b of n.blocks || []) {
      if (b.kind === "rule") { out.push(h("hr", { class: "td-nb rule" })); continue; }
      const kids = b.spans.map(([s, t]) => (s === "bold" ? h("b", { text: t }) : s === "italic" ? h("i", { text: t }) : s === "code" ? h("code", { text: t }) : s === "link" ? linkEl(t) : document.createTextNode(t)));
      const line = h("div", { class: "td-nb " + b.kind, "data-line": b.kind === "check" ? String(b.number) : null }, ...kids);
      if (b.kind === "check") line.setAttribute("role", "checkbox"), line.setAttribute("aria-checked", String(/^☑/.test(b.spans[0]?.[1] || "")));
      out.push(line);
    }
    return out;
  };

  /** 찾기 결과 카드의 표시(R0747): 뜻 찾기를 쓸 수 있을 때만 '글자'·'글자·뜻'·'뜻' — 못 쓰면 표시 없이 지금처럼 */
  function kindOf(id) {
    if (!S.query || !S.senseAll) return "";
    const t = S.matches.includes(id), m = S.senseAll.includes(id);
    return t && m ? "글자·뜻" : t ? "글자" : m ? "뜻" : "";
  }
  function cardEl(n) {
    const editing = S.editing === n.id;
    const hh = editing ? n.h_full : n.h;
    const c = h("div", {
      class: "td-note" + (S.sel.has(n.id) ? " sel" : "") + (n.collapsed && !editing ? " folded" : "") + (n.deleted ? " gone" : "") + (S.match === n.id || S.pin === n.id ? " match" : "") + (S.query && S.matches.includes(n.id) ? " found" : "") + (S.query && senseOnly().includes(n.id) ? " found-sense" : "") + (editing ? " editing" : "") + (S.linking === n.id ? " linking" : ""),
      "data-id": n.id, style: { left: n.x + "px", top: n.y + "px", width: n.w + "px", height: hh + "px" },
    });
    const kind = kindOf(n.id);
    if (kind) c.dataset.kind = kind;
    const lab = labelColor(n.label);
    if (lab) { c.classList.add("labeled"); c.style.setProperty("--lab", lab); }
    c.append(h("button", { type: "button", class: "td-nb-fold", text: n.collapsed && !editing ? "▸" : "▾", title: "접기/펼치기", "aria-label": "접기/펼치기", tabindex: "-1" }));
    if (n.note) { c.classList.add("note"); c.append(...notes.parts(n, bodyBlocks, n.collapsed).filter(Boolean)); }
    else c.append(editing && S.ta ? S.ta : h("div", { class: "td-nb-body" }, ...bodyBlocks(n)));
    return c;
  }

  function paint() {
    const focused = S.ta && document.activeElement === S.ta;
    const sel = focused ? [S.ta.selectionStart, S.ta.selectionEnd] : null;
    for (const c of [...world.children]) if (c !== linkLayer) c.remove();
    for (const n of S.items) world.append(cardEl(n));
    drawLinks(S.links);
    if (focused && S.ta.isConnected) { S.ta.focus({ preventScroll: true }); S.ta.setSelectionRange(sel[0], sel[1]); }
    emptyMsg.hidden = S.items.length > 0; emptyMsg.textContent = S.empty;
    delChk.checked = S.deleted;
    emptyBtn.hidden = !(S.deleted && S.items.length);
    nextBtn.disabled = !allMatches().length;
    projBtn.textContent = `프로젝트: ${S.label} ▾`; projBtn.toggleAttribute("data-on", !!S.active);
    line.arrange();   // 접혀 있는 동안 바뀐 글자 폭·[비우기]
    warn.hidden = !S.warns.length; warn.textContent = S.warns.join("\n");
    paintConfirm();
    applyView();
  }
  /** 찾기 탭에서 건너와 짚은 카드의 표시를 푼다 */
  function unpin() { if (S.pin) { S.pin = null; paintMarks(); } }
  /** 고르기·찾기 표시만 다시(카드는 그대로) */
  function paintMarks() {
    for (const c of world.querySelectorAll(".td-note")) {
      const id = c.dataset.id;
      c.classList.toggle("sel", S.sel.has(id)); c.classList.toggle("match", S.match === id || S.pin === id); c.classList.toggle("found", !!S.query && S.matches.includes(id)); c.classList.toggle("found-sense", !!S.query && senseOnly().includes(id)); c.classList.toggle("linking", S.linking === id);
      const kind = kindOf(id); if (kind) c.dataset.kind = kind; else delete c.dataset.kind;
    }
    nextBtn.disabled = !allMatches().length; // 뜻 일치만 있어도 '다음'이 켜진다(R0747 결함 6)
    drawLinks(S.links);
    drawMap();
  }

  // 화살표 — 끝점은 Rust(`links`)가 준다. 짚기용 두꺼운 투명 선 + 화살촉(원본 notes_draw 의 화살표)
  function drawLinks(links) {
    linkLayer.replaceChildren();
    for (const l of links) {
      const [a, b] = [l.a, l.b];
      const on = S.linkSel && S.linkSel.source === l.source && S.linkSel.target === l.target;
      const g = svg("g", { class: "td-link" + (on ? " sel" : "") });
      g.append(svg("line", { x1: a[0], y1: a[1], x2: b[0], y2: b[1], class: "td-link-line" }));
      g.append(arrow(b, a), l.both ? arrow(a, b) : svg("g"));
      const hit = svg("line", { x1: a[0], y1: a[1], x2: b[0], y2: b[1], class: "td-link-hit" });
      hit.dataset.source = l.source; hit.dataset.target = l.target;
      g.append(hit);
      linkLayer.append(g);
    }
  }
  function arrow(tip, from) {
    const ang = Math.atan2(tip[1] - from[1], tip[0] - from[0]), s = 10;
    const p = (da) => `${tip[0] - s * Math.cos(ang + da)},${tip[1] - s * Math.sin(ang + da)}`;
    return svg("polygon", { points: `${tip[0]},${tip[1]} ${p(0.4)} ${p(-0.4)}`, class: "td-link-head" });
  }

  // 미니맵 — 자리·변환은 Rust(`memo_map`), 여기는 그리기만
  const drawMap = rafOnce(async () => {
    if (S.disposed || !area.isConnected) return;
    measure();
    const fixed = S.mapDrag ? { fixed: S.mapDrag.rect, keep_t: true, t: S.mapDrag.t } : {};
    const m = await app.call("memo_map", { view: S.view, size: S.size, items: S.items.map(slim), selected: [...S.sel], opened: S.mapOpened, ...fixed });
    if (!m || S.disposed) return;
    S.map = m;
    const [bx, by, bw, bh] = m.button;
    mapBtn.hidden = false;
    mapBtn.textContent = m.folded ? "▣" : "–"; mapBtn.title = m.folded ? "미니맵 펼치기" : "미니맵 접기";
    Object.assign(mapBtn.style, { left: bx + "px", top: by + "px", width: bw + "px", height: bh + "px" });
    mapEl.hidden = m.folded;
    if (m.folded) return;
    const [rx, ry, rw, rh] = m.rect;
    Object.assign(mapEl.style, { left: rx + "px", top: ry + "px", width: rw + "px", height: rh + "px" });
    mapEl.replaceChildren(...m.cards.map((c) => h("i", { class: "td-map-card" + (c.sel ? " sel" : ""), style: { left: c.a[0] - rx + "px", top: c.a[1] - ry + "px", width: Math.max(2, c.b[0] - c.a[0]) + "px", height: Math.max(2, c.b[1] - c.a[1]) + "px" } })));
    if (m.port) mapEl.append(h("i", { class: "td-map-port", style: { left: m.port[0][0] - rx + "px", top: m.port[0][1] - ry + "px", width: Math.max(2, m.port[1][0] - m.port[0][0]) + "px", height: Math.max(2, m.port[1][1] - m.port[0][1]) + "px" } }));
  });
  mapBtn.addEventListener("pointerdown", (e) => e.stopPropagation());
  mapBtn.addEventListener("click", async () => {
    const fold = !S.map?.folded;
    S.mapOpened = !fold;
    S.view = { ...S.view }; if (fold) S.view.minimap_collapsed = true; else delete S.view.minimap_collapsed;
    // 접힘 값 정리는 Rust 가(view_state): 저장 때 normalize 를 거친다
    saveView(); applyView();
  });
  mapEl.addEventListener("pointerdown", (e) => {
    if (e.button !== 0 || !S.map || S.map.folded) return;
    e.preventDefault(); e.stopPropagation();
    S.mapDrag = { rect: S.map.rect, t: S.map.t };
    const t = S.map.t;   // 짧게 누르면 그림 틀이 오기 전에 mapDrag 가 비워지므로 지금 값을 쥔다
    const go = rafOnce(async (ev) => { const r = await viewCall("minimap", { pos: local(ev), t }); if (r) drawMap(); });
    go(e);
    dragger({ clientX: e.clientX, clientY: e.clientY, pointerId: e.pointerId, button: 0 }, { onStart: () => ({}), onMove: (ev) => go(ev), onEnd: () => { S.mapDrag = null; drawMap(); }, onClick: () => { S.mapDrag = null; } });
  });

  // ───── 글 편집 ─────
  const saveBody = debounced(() => saveNow(), SAVE_DELAY);
  async function saveNow() {
    if (!S.editing || !S.ta) return true;
    const id = S.editing, value = S.ta.value;
    S.saving = true;
    try {
      const r = await app.call("memo_body", { id, body: value });
      if (!r) return false;
      if (r.ok === false) {
        app.say(r.error || "메모 저장 실패 — 입력을 유지합니다", "error");
        if (/영구 삭제|지운 메모/.test(r.error || "")) { dropEditor(); paint(); return true; }
        return false;
      }
      noteSig(r);
      if (r.limited) { app.say(r.limited, "warn"); if (S.ta && S.ta.value === value) S.ta.value = r.body; }
      for (const c of r.changes || []) S.session = S.session ? { ...c, before: S.session.before } : c;
      if (r.item) { const i = S.items.findIndex((n) => n.id === id); if (i >= 0) S.items[i] = { ...S.items[i], ...r.item, h: S.items[i].h }; }
      return true;
    } finally { S.saving = false; }
  }
  function dropEditor() { saveBody.cancel(); S.editing = null; S.session = null; S.ta = null; }
  /** 글 칸 닫기 — 저장하고 한 번의 되돌리기로 쌓는다. 저장에 실패하면 false(글 칸 유지) */
  async function endEdit() {
    if (!S.editing) return true;
    saveBody.cancel();
    if (!(await saveNow())) return false;
    if (!S.editing) return true;
    const s = S.session, id = S.editing;
    if (s) { const e = entryOf({ msg: "메모 글", changes: [{ kind: "note", id, before: s.before, after: s.after, fields: ["body"] }] }, app.call); if (e) app.hist.push(e); }
    S.editing = null; S.session = null; S.ta = null;
    await render();
    return true;
  }
  async function beginEdit(id) {
    if (S.deleted) return false;
    if (item(id)?.note) { openNote(item(id)); return false; }   // 노트 카드는 여기서 고치지 않고 노트를 연다
    if (S.editing === id) return true;
    if (!(await endEdit())) return false;
    const n = item(id);
    if (!n) return false;
    S.editing = id; S.session = null;
    const ta = h("textarea", { class: "td-note-ta", "aria-label": "메모 내용", spellcheck: "false" });
    ta.value = n.body;
    ta.addEventListener("input", () => { if (S.ta === ta) saveBody(); });
    ta.addEventListener("keydown", (e) => { if (e.key === "Escape" && !isImeKeyEvent(e)) { e.preventDefault(); e.stopPropagation(); endEdit(); area.focus({ preventScroll: true }); } });
    ta.addEventListener("pointerdown", (e) => e.stopPropagation());
    ta.addEventListener("dblclick", (e) => e.stopPropagation());
    ta.addEventListener("wheel", (e) => e.stopPropagation());
    S.ta = ta;
    paint();
    ta.focus({ preventScroll: true }); ta.setSelectionRange(ta.value.length, ta.value.length);
    return true;
  }

  // ───── 쓰기 결과 처리 ─────
  function done(r) {
    if (!r) return false;
    if (r.ok === false) { app.say(r.error || r.msg || "메모를 바꾸지 못했습니다", "warn"); return false; }
    noteSig(r);
    const e = entryOf(r, app.call);
    if (e) app.hist.push(e);
    if (r.warn) app.say(r.warn, "warn"); else if (r.msg) app.say(r.msg);
    return true;
  }
  /** 값 바꾸기 묶음 `{id: {필드: 값}}` */
  async function change(changes, msg = "") {
    if (!(await endEdit())) return false;
    const ok = done(await app.call("memo_change", { changes, msg }));
    await render();
    return ok;
  }
  async function newNote(pos = null, body = "", edit = true) {
    if (!(await endEdit())) return null;
    measure();
    const args = { ...withProject(), body };
    if (pos) { args.x = pos[0]; args.y = pos[1]; } else { args.view = S.view; args.size = S.size; }
    const r = await app.call("memo_new", args);
    if (!done(r)) return null;
    S.deleted = false; S.query = ""; search.value = ""; S.pin = null;
    await render();
    S.sel = new Set([r.id]); paintMarks();
    if (edit) await beginEdit(r.id);
    return r.id;
  }

  // ───── 고르기 ─────
  async function choose(id, shift = false) {
    const r = await app.call("memo_select", { selected: [...S.sel], id, shift });
    S.sel = new Set(r || []); S.linkSel = null;
    paintMarks();
  }

  // ───── 동작(메뉴·키) ─────
  async function act(action, id) {
    const ids = chosen().map((n) => n.id);
    const set = ids.length ? ids : id ? [id] : [];
    if (action === "new") return newNote(S.menuAt);
    if (action === "paste") return paste(S.menuAt);
    if (action === "home") return home();
    if (action === "edit") return beginEdit(id || set[0]);
    if (action === "link") { const n = item(id); if (n && !n.deleted) { S.linking = id; paintMarks(); app.say("연결할 메모를 누르세요 (Esc 취소)"); } return; }
    if (action === "collapse") { if (!(await endEdit())) return; done(await app.call("memo_collapse", { ids: set })); return render(); }
    if (action === "duplicate") {
      const items = chosen();
      if (!items.length) return;
      if (!(await endEdit())) return;
      const r = await app.call("memo_duplicate", { items, x: Math.min(...items.map((n) => n.x)) + 24, y: Math.min(...items.map((n) => n.y)) + 24, ...withProject() });
      if (done(r)) S.sel = new Set(r.ids);
      return render();
    }
    if (action === "front") return change(Object.fromEntries(set.map((i) => [i, { z: "__front__" }])), "맨 앞으로");
    if (action === "delete") return change(Object.fromEntries(set.map((i) => [i, { deleted: true }])), "메모 지움");
    if (action === "restore") return change(Object.fromEntries(set.map((i) => [i, { deleted: false }])), "메모 되살림");
    if (action === "purge") return requestPurge(set);
  }
  const setLabels = (ids, label) => change(Object.fromEntries(ids.map((i) => [i, { label: label || "" }])), "메모 색상 라벨");
  const moveProject = (ids, pid) => change(Object.fromEntries(ids.map((i) => [i, { project: pid }])), "프로젝트로 옮김");

  function contextMenu(id, e, link = null) {
    const at = { x: e.clientX, y: e.clientY };
    const w = worldAt(local(e));
    S.menuAt = [w[0], w[1]];
    if (link) { S.linkSel = link; S.sel.clear(); paintMarks(); openMenu(at, [{ text: "연결 지우기", onClick: () => unlink() }]); return; }
    if (!id) { openMenu(at, [{ text: "새 메모", onClick: () => act("new") }, { text: "붙여넣기", onClick: () => act("paste") }, { text: "제자리", onClick: () => act("home") }]); return; }
    if (!S.sel.has(id)) { S.sel = new Set([id]); S.linkSel = null; paintMarks(); }
    const ids = chosen().map((n) => n.id);
    const cur = item(id);
    const items = [];
    if (S.deleted) {
      items.push({ text: "되살리기", onClick: () => act("restore", id) }, { text: "영구 삭제", onClick: () => act("purge", id) });
    } else {
      items.push({ text: cur?.note ? "노트 열기" : "편집", onClick: () => act("edit", id) }, ...(cur?.note && embedded ? [{ text: "다른 노트로 잇기…", onClick: () => relinkNote(cur, at) }] : []), { text: "연결하기", onClick: () => act("link", id) }, { text: "복제", onClick: () => act("duplicate", id) },
        { text: "맨 앞으로", onClick: () => act("front", id) }, "-",
        { text: "색상 라벨…", onClick: () => labelMenu(at, cur?.label, (k) => setLabels(ids, k), "메모 색상 라벨") }, "-",
        { text: "접기/펼치기", onClick: () => act("collapse", id) }, { text: "지우기", onClick: () => act("delete", id) });
    }
    const here = new Set(chosen().map((n) => n.project || null));
    items.push("-", { head: "프로젝트로 옮기기" }, { text: "미분류", mark: here.size === 1 && here.has(null), onClick: () => moveProject(ids, null) },
      ...S.projects.map((p) => ({ text: p.name, mark: here.size === 1 && here.has(p.id), onClick: () => moveProject(ids, p.id) })));
    openMenu(at, items);
  }
  async function unlink() {
    const l = S.linkSel;
    if (!l) return;
    if (!(await endEdit())) return;
    done(await app.call("memo_link", { source: l.source, target: l.target, remove: true, both: true }));
    S.linkSel = null;
    await render();
  }

  // 지운 메모 영구 삭제 — 확인 줄을 거친다(되돌릴 수 없다)
  function requestPurge(ids = null) {
    if (!S.deleted) return;
    const pick = S.items.filter((n) => !ids || ids.includes(n.id));
    if (!pick.length) return;
    S.purge = { ids: pick.map((n) => n.id), expected: Object.fromEntries(pick.map((n) => [n.id, { deleted: n.deleted, project: n.project ?? null }])) };
    paintConfirm();
  }
  function paintConfirm() {
    confirm.hidden = !S.purge;
    if (!S.purge) { confirm.replaceChildren(); return; }
    confirm.replaceChildren(h("span", { text: `지운 메모 ${S.purge.ids.length}개를 영구 삭제합니다. 되돌릴 수 없습니다.` }),
      h("button", { type: "button", class: "btn sm pri", text: "영구 삭제 확인", onclick: async () => { const p = S.purge; S.purge = null; done(await app.call("memo_purge", p)); await render(); } }),
      h("button", { type: "button", class: "btn sm", text: "취소", onclick: () => { S.purge = null; paintConfirm(); } }));
  }

  // 복사·붙여넣기 — 원본 `copy_cards`/`paste`. 브라우저 clipboard 이벤트로 받는다(읽기 권한 창 없이)
  area.addEventListener("copy", (e) => {
    if (S.editing || e.target?.closest?.("input, textarea")) return;
    const items = chosen();
    if (!items.length) return;
    const text = items.map((n) => n.body).join("\n\n");
    clipboard = { items: items.map((n) => ({ ...n })), text };
    e.clipboardData.setData("text/plain", text); e.preventDefault();
    app.say(`메모 ${items.length}개를 복사했습니다`);
  });
  area.addEventListener("paste", (e) => {
    if (S.editing || e.target?.closest?.("input, textarea")) return;
    e.preventDefault();
    paste(null, e.clipboardData?.getData("text/plain") || "");
  });
  async function paste(pos = null, text = null) {
    if (S.deleted || !(await endEdit())) return;
    measure();
    pos = pos || (S.pointer ? worldAt(S.pointer) : worldAt([S.size[0] / 2, S.size[1] / 2]));
    if (text === null) {
      try { text = await navigator.clipboard.readText(); } catch { app.say("붙여넣기는 판을 누른 뒤 Ctrl+V 로 하세요", "warn"); return; }
    }
    let ids = [];
    if (clipboard.items.length && text === clipboard.text) {
      const r = await app.call("memo_duplicate", { items: clipboard.items, x: pos[0], y: pos[1], ...withProject() });
      if (done(r)) ids = r.ids;
    } else if (text) {
      const id = await newNote(pos, text, false);
      if (id) ids = [id];
    } else { app.say("클립보드에 글이 없습니다"); return; }
    S.sel = new Set(ids);
    await render();
  }

  // ───── 프로젝트 ─────
  function projectPopup(anchor) {
    const act = S.active;
    const pick = async (pid) => {
      if (!(await endEdit())) return;
      app.set.notes_project = pid; await app.save({ notes_project: pid });
      S.match = S.pin = null; S.sel.clear(); S.linking = S.linkSel = null; S.purge = null;
      await render();
    };
    const rows = [[null, "전체"], ["", "미분류"], ...S.projects.map((p) => [p.id, p.name])];
    openMenu(anchor, [...rows.map(([id, name]) => ({ text: name, mark: act === id, onClick: () => pick(id) })), "-",
      { text: "새 프로젝트…", onClick: () => projectAction("new", act) },
      { text: "이름 바꾸기…", disabled: !act, onClick: () => projectAction("rename", act) },
      { text: "지우기…", disabled: !act, onClick: () => projectAction("delete", act) }]);
  }
  async function projectAction(action, iid) {
    if (!(await endEdit())) return;
    const p = S.projects.find((x) => x.id === iid);
    if (action !== "new" && !p) return;
    if (action === "delete") {
      const c = await app.call("memo_project_check", { name: p.name, iid });
      if (!(await ask("프로젝트 지우기", `‘${p.name}’ 프로젝트를 지울까요?\n이 프로젝트 메모 ${c?.count ?? 0}개가 미분류로 갑니다.`, "지우기"))) return;
      const r = await app.call("memo_project_change", { iid, delete: true });
      if (r?.ok === false) { app.say(r.error, "error"); return; }
      app.set.notes_project = ""; await app.save({ notes_project: "" });
      return render();
    }
    const id = action === "new" ? null : iid;
    const v = await askFields(id ? "프로젝트 이름 바꾸기" : "새 프로젝트", [{ key: "name", label: "프로젝트 이름", value: id ? p.name : "" }], {
      validate: async (vals) => (await app.call("memo_project_check", { name: vals.name, iid: id }))?.error || "" });
    if (!v) return;
    const r = await app.call("memo_project_change", { name: v.name, iid: id });
    if (r?.ok === false) { app.say(r.error, "error"); return; }
    if (!id) { app.set.notes_project = r.id; await app.save({ notes_project: r.id }); }
    await render();
  }

  // ───── 검색·지운 메모 ─────
  let searchTimer = null; // 한글 조합 중에는 뜻을 묻지 않는다(조합이 끝나면 다시 그리며 한 번)
  // 질문이 바뀌거나 한글 조합이 시작되면 옛 질문의 뜻 일치를 바로 거둔다(표시·'다음' 대상이 낡은 채 남지 않게 — R0747 결함 9)
  const dropSense = () => { S.senseSeq++; if (S.senseAll || S.senseQ) { S.senseAll = null; S.senseQ = ""; if (S.match && !S.matches.includes(S.match)) S.match = null; paintMarks(); } };
  search.addEventListener("input", () => { unpin(); dropSense(); clearTimeout(searchTimer); searchTimer = setTimeout(() => { S.query = search.value; render(); }, 200); });
  search.addEventListener("compositionstart", () => { S.composing = true; dropSense(); });
  search.addEventListener("compositionend", () => { S.composing = false; clearTimeout(searchTimer); searchTimer = setTimeout(() => { S.query = search.value; render(); }, 200); });
  search.addEventListener("keydown", (e) => { if (e.key === "Enter" && !isImeKeyEvent(e)) { e.preventDefault(); nextMatch(); } });
  delChk.addEventListener("change", async () => {
    if (!(await endEdit())) { delChk.checked = S.deleted; return; }
    S.deleted = delChk.checked; S.sel.clear(); S.linking = S.linkSel = null; S.purge = null; S.match = S.pin = null;
    await render();
  });

  // ───── 포인터 ─────
  const cardAt = (e) => e.target.closest?.(".td-note");
  area.addEventListener("pointermove", rafOnce(async (e) => {
    S.pointer = local(e);
    if (S.drag || S.mapDrag) return;
    const c = cardAt(e);
    let cursor = null;
    if (c) {
      const r = c.getBoundingClientRect(), a = area.getBoundingClientRect();
      const q = await app.call("memo_hit", { pos: S.pointer, rect: [r.left - a.left, r.top - a.top, r.width, r.height], scale: zoom(), collapsed: c.classList.contains("folded") || c.classList.contains("editing"), hovered: !S.deleted, link: !!S.linking, shift: e.shiftKey });
      cursor = q?.cursor;
    } else cursor = S.linking || e.target.closest?.(".td-link-hit") ? "hand" : null;
    area.style.cursor = CURSORS[cursor] || "";
  }));
  area.addEventListener("pointerleave", () => { S.pointer = null; });

  area.addEventListener("pointerdown", (e) => {
    unpin();
    if (e.button !== 0 || e.target.closest(".td-map, .td-map-btn")) return;
    if (e.target.closest("textarea")) return;
    area.focus({ preventScroll: true });
    if (S.linking) { finishLink(e); return; }
    const c = cardAt(e), id = c?.dataset.id;
    if (c && !S.deleted) {
      const lk = e.target.closest("a.ergo-link");
      if (lk) { e.preventDefault(); openErgoUri(lk.dataset.ergo); return; }   // 앱 사이 링크(R0726) — 글자 칸과 같이 누른 곳에서 바로(눌렀다 뗄 때 카드가 다시 그려져 click 이 사라지지 않게)
      if (e.target.closest(".td-nb-fold")) { e.preventDefault(); act("collapse", id); return; }
      const chk = !item(id)?.note && e.target.closest(".td-nb.check");   // 노트 카드의 체크 줄은 보여 주기만
      if (chk && !e.shiftKey) {
        e.preventDefault();
        const n = item(id);
        if (n && S.editing !== id) { endEdit().then(async () => { done(await app.call("memo_toggle_check", { id, line: Number(chk.dataset.line), body: n.body })); await render(); }); }
        return;
      }
    }
    press(e, id);
  });

  async function finishLink(e) {
    const src = S.linking, id = cardAt(e)?.dataset.id;
    S.linking = null; S.linkClick = true;
    if (src && id && src !== id) { done(await app.call("memo_link", { source: src, target: id })); await render(); } else paintMarks();
  }

  /** 누름 → (카드 위: 고르기·옮기기·크기) / (빈 곳: 이동·영역 고르기·화살표 고르기) */
  async function press(e, id) {
    const down = { clientX: e.clientX, clientY: e.clientY, pointerId: e.pointerId, button: 0 };
    const shift = e.shiftKey, hitLink = e.target.closest?.(".td-link-hit");
    const rect = id ? cardAt(e).getBoundingClientRect() : null, a = area.getBoundingClientRect();
    let released = false;
    const mark = () => { released = true; };
    addEventListener("pointerup", mark, { once: true, capture: true });
    if (S.editing && S.editing !== id && !(await endEdit())) return;
    let mode = "pan", edge = null;
    if (id) {
      if (shift) { await choose(id, true); return; }      // [사용자 2026-11-02] Shift 로 누른 카드는 선택만 바꾸고 끌어도 움직이지 않는다
      if (!S.sel.has(id)) await choose(id);
      if (S.deleted) return;
      const q = await app.call("memo_hit", { pos: local(down), rect: [rect.left - a.left, rect.top - a.top, rect.width, rect.height], scale: zoom(), collapsed: item(id)?.collapsed, hovered: true });
      edge = q?.resize || null;
      mode = edge ? "resize" : "move";
    } else if (hitLink) {
      S.sel.clear(); S.linkSel = { source: hitLink.dataset.source, target: hitLink.dataset.target }; paintMarks();
      return;
    } else {
      S.linkSel = null;
      if (shift) mode = "select"; else await choose(null);
    }
    const clicked = () => { const n = item(id); if (n?.note && !edge) openNote(n); };   // 끌지 않고 눌렀다 뗌 — 노트 카드면 노트를 연다
    if (released) { clicked(); return; }                   // 누르고 바로 뗌 = 그냥 클릭(고르기는 위에서 끝남)
    removeEventListener("pointerup", mark, true);
    const x0 = down.clientX, y0 = down.clientY, v0 = { ...S.view }, start = worldAt(local(down));
    const items = S.items.map(slim);
    const ids = chosen().map((n) => n.id);
    let d = [0, 0];
    const geo = rafOnce(async () => {
      const q = ++S.seq;
      const r = await app.call("memo_geo", { items, op: mode, ids, id, edge, dx: d[0], dy: d[1] });
      if (!r || q !== S.seq || !S.drag) return;
      for (const [iid, g] of Object.entries(r.shown)) {
        const c = world.querySelector(`.td-note[data-id="${CSS.escape(iid)}"]`);
        if (c) Object.assign(c.style, { left: g.x + "px", top: g.y + "px", width: g.w + "px", height: g.h + "px" });
      }
      drawLinks(r.links);
    });
    dragger(down, {
      onStart: () => { S.drag = { mode }; area.style.cursor = mode === "pan" ? "grabbing" : mode === "move" ? "move" : area.style.cursor; return {}; },
      onMove: (ev) => {
        if (mode === "pan") { S.view.x = v0.x - (ev.clientX - x0) / v0.zoom; S.view.y = v0.y - (ev.clientY - y0) / v0.zoom; applyView(); }
        else if (mode === "select") {
          const p = local(ev), q = local(down);
          Object.assign(marquee.style, { left: Math.min(p[0], q[0]) + "px", top: Math.min(p[1], q[1]) + "px", width: Math.abs(p[0] - q[0]) + "px", height: Math.abs(p[1] - q[1]) + "px" });
          marquee.hidden = false;
          const end = worldAt(p);
          app.call("memo_marquee", { items: S.items.map(slim), start, end }).then((r) => { if (S.drag && r) { S.sel = new Set(r); paintMarks(); } });
        } else { d = [(ev.clientX - x0) / v0.zoom, (ev.clientY - y0) / v0.zoom]; geo(); }
      },
      onEnd: async (ev, ok) => {
        S.drag = null; marquee.hidden = true; area.style.cursor = "";
        if (mode === "pan") { if (ok) saveView(); else { S.view = v0; applyView(); } }
        else if (mode === "move" || mode === "resize") {
          if (ok) { done(await app.call("memo_commit", { items, op: mode, ids, id, edge, dx: d[0], dy: d[1] })); }
        }
        await render();
      },
      onClick: () => { S.drag = null; clicked(); },
    });
  }

  area.addEventListener("dblclick", (e) => {
    if (S.linkClick) { S.linkClick = false; return; }
    if (e.target.closest(".td-map, .td-map-btn, textarea, .td-nb-fold")) return;
    const c = cardAt(e);
    if (c) { if (!S.deleted && !item(c.dataset.id)?.note) beginEdit(c.dataset.id); return; }
    if (e.target.closest(".td-link-hit") || S.deleted) return;
    const w = worldAt(local(e));
    newNote(w);
  });
  area.addEventListener("click", () => { S.linkClick = false; });
  area.addEventListener("contextmenu", (e) => {
    e.preventDefault();
    if (e.target.closest("textarea")) return;
    const c = cardAt(e), l = e.target.closest(".td-link-hit");
    if (c) contextMenu(c.dataset.id, e);
    else if (l && !S.deleted) contextMenu(null, e, { source: l.dataset.source, target: l.dataset.target });
    else if (!S.deleted) contextMenu(null, e);
  });
  area.addEventListener("auxclick", (e) => {   // 가운데 단추 = 색상 라벨(원본 휠 클릭)
    if (e.button !== 1) return;
    const c = cardAt(e);
    if (!c || S.deleted) return;
    e.preventDefault();
    const id = c.dataset.id, ids = S.sel.has(id) ? chosen().map((n) => n.id) : [id];
    labelMenu({ x: e.clientX, y: e.clientY }, item(id)?.label, (k) => setLabels(ids, k), "메모 색상 라벨");
  });

  // 휠 — 배율(커서 자리 고정)·Ctrl 위아래·Shift 좌우
  area.addEventListener("wheel", (e) => {
    if (S.editing) return;
    e.preventDefault();
    const delta = -Math.sign(e.deltaY || e.deltaX);
    if (!delta) return;
    if (e.ctrlKey || e.shiftKey) viewCall("pan", { shift: e.shiftKey && !e.ctrlKey, delta });
    else viewCall("wheel", { pos: local(e), delta });
  }, { passive: false });

  // 키 — 판에 포커스가 있을 때(글 칸·검색칸에서는 그 칸 몫)
  area.addEventListener("keydown", async (e) => {
    if (e.target !== area || isImeKeyEvent(e)) return;
    const k = e.key;
    if (k === "Escape") { S.sel.clear(); S.linkSel = null; S.linking = null; S.pin = null; paintMarks(); }
    else if ((e.ctrlKey || e.metaKey) && k.toLowerCase() === "f") { e.preventDefault(); search.focus(); }
    else if (k === "Delete") { if (S.linkSel) unlink(); else if (S.deleted) requestPurge([...S.sel]); else if (S.sel.size) act("delete"); }
    else if (k === "Enter" && chosen().length) { e.preventDefault(); beginEdit(chosen()[0].id); }
    else if (k.startsWith("Arrow") && !S.deleted && S.sel.size && !(e.ctrlKey || e.metaKey)) {
      e.preventDefault();
      const step = GRID * (e.shiftKey ? 4 : 1), [dx, dy] = { ArrowLeft: [-step, 0], ArrowRight: [step, 0], ArrowUp: [0, -step], ArrowDown: [0, step] }[k];
      done(await app.call("memo_commit", { items: S.items.map(slim), op: "move", ids: [...S.sel], dx, dy }));
      await render();
    }
  });

  const ro = new ResizeObserver(() => { measure(); applyView(); });
  ro.observe(area);
  measure();

  return {
    bar,
    el, render,
    /** ErgoDesigner 찾기 탭에서 온 메모(R0745): 이 판의 찾기칸·검색어는 건드리지 않고 그 메모 카드만 짚어(`match`) 가운데로 굴린다. 휴지통 보기가 가렸으면 보기를 풀고 한 줄로 알린다. 이 프로젝트에 그 메모가 없으면 false */
    async focusMemo(id) {
      await render();
      let n = item(id);
      if (!n && S.deleted) { // 휴지통 보기가 그 메모를 가렸으면 보기를 풀어 찾아 본다 — 찾으면 한 줄로 알리고, 못 찾으면 보기를 되돌려 두고 그렇게 알린다
        S.deleted = false; delChk.checked = false; S.sel.clear(); S.linking = S.linkSel = null; S.purge = null; S.match = S.pin = null;
        await render();
        n = item(id);
        if (n) app.say("휴지통 보기를 풀고 그 메모를 보여 드립니다");
        else { S.deleted = true; delChk.checked = true; await render(); app.say("그 메모를 찾지 못했어요", "warn"); }
      }
      if (!n) return false;
      S.pin = id; // 찾기칸·검색어(S.query)는 그대로 — 사용자가 쓰던 거름을 덮지 않는다. 카드만 짚는다(새로 그려도 남고, 찾기칸·Esc·판을 누르면 풀린다)
      await viewCall("center", { x: n.x + n.w / 2, y: n.y + n.h / 2 });
      paintMarks();
      return true;
    },
    /** 미룬 글·보기 저장. 종료(exit)면 실패를 던진다 */
    async flush(exit = false) {
      const ok = await endEdit();
      await saveView.flush();
      if (exit && !ok) throw new Error("메모 글을 저장하지 못했습니다");
      return ok;
    },
    /** 저장만 — 글 칸은 닫지 않는다(껍데기 종료·업데이트의 '준비' 단계: 다른 탭 때문에 종료가 접혀도 쓰던 칸이 그대로). 종료(exit)면 실패를 던진다 */
    async save(exit = false) {
      let ok = true;
      if (S.editing && S.ta) { saveBody.cancel(); ok = await saveNow(); }
      await saveView.flush();
      if (exit && !ok) throw new Error("메모 글을 저장하지 못했습니다");
      return ok;
    },
    finish: async () => (await endEdit()) && (await saveView.flush(), true),
    resize() { measure(); applyView(); },
    external() { return Promise.resolve(); },
    dispose() { S.disposed = true; notes.dispose(); ro.disconnect(); clearTimeout(searchTimer); saveBody.cancel(); saveView.cancel(); },
  };
}
