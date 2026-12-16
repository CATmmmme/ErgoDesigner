// 3차 A 화면: 왼쪽 페이지 나무(SPEC 3차 2), 홈(21), Ctrl+P 찾기(21), 새 페이지 틀 목록(19), 페이지 안 하위 페이지 목록(1).
// 앱 상태는 host.js 고리로만 묻는다. 글은 renderMarkdown(정화기 거침)으로만 그린다.
import { isImeKeyEvent } from "../ime.js";
import { h, icon, dialog, fmtTime, fmtBytes } from "../ui.js";
import { renderMarkdown } from "../markdown.js";
import { parseFrontmatter, dirname, basename, extname, noteName } from "../links.js";
import { pagesHost, folderDbApi } from "./host.js";
import { buildPageTree, snippetOf, todayName, finderItems, subFolderOf, isUntitledName } from "./core.js";
import { listTemplates, applyTemplate, isBlankPage } from "./templates.js";

import { senseNotes } from "../sense.js"; // 뜻 찾기 줄(R0747)
import { fileIcon, fileKind } from "../fileview.js"; // 형식별 아이콘(사용자 2026-10-25)

/** 페이지 아이콘: 머리말 icon(이모지·글자) 또는 종류별 선 아이콘 */
function pageIconEl(path, kind, cls = "page-ico") {
  const H = pagesHost();
  if (kind === "page") {
    const text = H.noteText(path);
    const em = text ? parseFrontmatter(text).data.icon : null;
    if (em) return h("span", { class: cls + " emoji-ico", text: String(em).slice(0, 4) });
    return h("span", { class: cls }, icon("note"));
  }
  if (kind === "folder") return h("span", { class: cls }, icon(folderDbApi()?.isFolderDb?.(path) ? "base" : "folder"));
  return h("span", { class: cls }, icon(fileIcon(path)));
}

function titleOf(path) {
  if (extname(path) !== "md") return basename(path);
  const n = noteName(path);
  return isUntitledName(n) ? "제목 없음" : n;
}

// ---------- 왼쪽 페이지 나무 ----------
/** 나무 보기(R0457 3): 목록(지금)·자세히(고친 시각·크기 열)·큰 아이콘(줄·아이콘 크게, 그림은 미리보기) — 나무 구조·고르기·끌기는 같음 */
export const TREE_VIEWS = [["list", "목록"], ["details", "자세히"], ["icons", "큰 아이콘"]];
const THUMB_MAX = 2 * 1024 * 1024; // 이보다 큰 그림은 미리보기 대신 아이콘(나무 그릴 때 통째 읽지 않게)

/** 자세히 보기의 고친 시각·크기 칸 — 폴더는 빈 칸(열 맞춤) */
function detailCols(n, opts) {
  const f = n.kind === "folder" ? null : opts.fileInfo?.(n.path);
  return [h("span", { class: "col-mtime", text: f && f.mtime ? fmtTime(f.mtime) : "" }), h("span", { class: "col-size", text: f && f.size != null ? fmtBytes(f.size) : "" })];
}

/** 큰 아이콘 보기의 그림 미리보기 — 받기 전·실패면 형식 아이콘 그대로 */
function thumbEl(n, opts) {
  const ico = pageIconEl(n.path, n.kind);
  const f = opts.fileInfo?.(n.path);
  if (n.kind !== "file" || fileKind(n.path) !== "image" || !opts.thumbUrl || !f || f.size > THUMB_MAX) return ico;
  Promise.resolve(opts.thumbUrl(n.path)).then((url) => {
    if (!url) return;
    ico.classList.add("thumb");
    ico.replaceChildren(h("img", { src: url, alt: "", loading: "lazy", draggable: "false" }));
  });
  return ico;
}

/**
 * opts: {view(TREE_VIEWS 열쇠, 없으면 목록), fileInfo(경로)→{mtime,size}, thumbUrl(그림 경로)→blob 주소 약속, hidden(경로)→목록에서 뺄지(없으면 볼트 숨김 폴더만), activePath, isOpen(folder), onToggle(folder, open), onOpen(path), onAdd(node), onMore(node, x, y), onPick(node, event)→false 면 열지 않음, sortFiles, folderDesc, orderOf(폴더)→직접 순서 이름 목록|null}
 * 돌려줌: 칸 몸통(즐겨찾기 구역 + 전체 페이지 구역)
 */
export function renderPageTree(opts) {
  const H = pagesHost();
  const hidden = opts.hidden || H.hidden || (() => false);
  const nodes = buildPageTree(H.files(), H.folders(), { hidden, sortFiles: opts.sortFiles, folderDesc: opts.folderDesc, orderOf: opts.orderOf || null });
  const wrap = h("div", { class: "page-tree" + (TREE_VIEWS.some(([k]) => k === opts.view) && opts.view !== "list" ? " view-" + opts.view : "") });
  const favs = H.favorites().filter((p) => H.hasFile(p) && !hidden(p)); // 즐겨찾기도 전체 나무와 같은 숨김 판정
  if (favs.length) {
    wrap.append(h("div", { class: "side-section-title tree-section", text: "즐겨찾기" }));
    const ul = h("ul", { class: "tree", role: "tree", "aria-label": "즐겨찾기" });
    for (const p of favs) ul.append(h("li", {}, row({ kind: extname(p) === "md" ? "page" : "file", path: p, name: titleOf(p), sub: null, children: [] }, opts, true)));
    wrap.append(ul);
  }
  wrap.append(h("div", { class: "side-section-title tree-section" }, "페이지", h("span", { class: "tree-count", "aria-live": "polite" })));
  const all = list(nodes, 0, opts);
  all.classList.add("page-list");
  all.setAttribute("aria-multiselectable", "true");
  wrap.append(all);
  return wrap;
}

// 큰 폴더는 앞 TREE_CHUNK 줄만 그리고 나머지는 스크롤이 닿으면 이어 그린다(5,000줄 한 번에 0.7~1.2 s, 화면 시험 실측 10-26)
export const TREE_CHUNK = 300;
const shownRows = new Map(); // 목록 열쇠(폴더 sub, 맨 위 "") → 그린 줄 수 — 다시 그려도 그만큼은 바로 그린다

function list(nodes, depth, opts, key = "") {
  const ul = h("ul", { class: "tree", role: depth ? "group" : "tree" });
  const act = opts.activePath;
  const need = act ? nodes.findIndex((n) => n.path === act || (n.sub && act.startsWith(n.sub + "/"))) + 1 : 0; // 지금 노트(또는 그 위 폴더)까지는 그린다
  let shown = 0;
  const more = (upto) => {
    ul.querySelector(":scope > .tree-more")?.remove();
    for (const end = Math.min(nodes.length, upto); shown < end; shown++) {
      const n = nodes[shown];
      const li = h("li", {}, row(n, opts, false));
      if (n.children.length && opts.isOpen(n.sub)) li.append(list(n.children, depth + 1, opts, n.sub));
      ul.append(li);
    }
    shownRows.set(key, shown);
    if (shown >= nodes.length) return;
    const btn = h("button", { type: "button", class: "tree-more-btn", on: { click: () => more(shown + TREE_CHUNK) } }, `${(nodes.length - shown).toLocaleString()}개 더 보기`);
    const li = h("li", { class: "tree-more" }, btn);
    li._more = more;
    li._next = () => more(shown + TREE_CHUNK);
    ul.append(li);
  };
  more(Math.max(TREE_CHUNK, shownRows.get(key) || 0, need));
  return ul;
}

/** 스크롤 칸 아래 400px 안에 들어온 '더 보기' 줄을 이어 그린다 — 나무 스크롤 때 부른다 */
export function showNearRows(scroller) {
  const bottom = scroller.getBoundingClientRect().bottom + 400;
  for (const m of scroller.querySelectorAll(".tree-more")) if (m.getBoundingClientRect().top < bottom) m._next();
}

/** 아직 안 그린 줄을 모두 그린다 — 모두 고르기·끝으로·글자로 찾기처럼 전체 순서가 필요할 때 */
export function showAllRows(root) {
  for (let m; (m = root && root.querySelector(".tree-more")); ) m._more(Infinity);
}

/** 동기화 표시 점(맞음은 안 그림 — 줄마다 점이면 시끄러움) */
const SYNC_MARK = { push: "아직 안 올림 — 다음 동기화 때 올려요", conflict: "충돌 사본 — 원래 노트와 비교해 하나로 합치세요", skip: "20MB 넘어 동기화 안 함(이 PC 에만)" };
const syncMarkEl = (m) => (SYNC_MARK[m] ? h("span", { class: "sync-mark sm-" + m, title: SYNC_MARK[m], role: "img", "aria-label": SYNC_MARK[m] }) : null);

function row(n, opts, fav) {
  const kids = n.children.length > 0;
  const open = kids && opts.isOpen(n.sub);
  const db = n.kind === "folder" && !!folderDbApi()?.isFolderDb?.(n.path);
  const twist = h("span", { class: "twist" + (kids ? " has-kids" : ""), title: kids ? (open ? "접기" : "펼치기") : null }, kids ? icon(open ? "chev-down" : "chev") : null);
  const acts = h("span", { class: "row-acts" });
  const actBtn = (ic, label, fn) => h("button", { type: "button", class: "row-act", title: label, "aria-label": label, tabindex: "-1", draggable: "false", on: { click: (e) => { e.stopPropagation(); fn(e); } } }, icon(ic));
  acts.append(actBtn("more", "더 보기", (e) => { const r = e.currentTarget.getBoundingClientRect(); opts.onMore(n, r.left, r.bottom + 4); }));
  if (n.kind !== "file") acts.append(actBtn("plus", n.kind === "page" ? "하위 페이지 추가" : "이 폴더에 새 페이지", () => opts.onAdd(n)));
  const el = h("div", {
    class: `tree-item ${n.kind === "folder" ? "folder" : "file"} page-row${n.path === opts.activePath ? " active" : ""}${db ? " is-db" : ""}`,
    role: "treeitem", tabindex: "0", draggable: fav ? null : "true", title: n.path,
    "aria-expanded": kids ? String(open) : null,
    data: { path: n.path, kind: n.kind === "folder" ? "folder" : "file", ...(n.sub ? { sub: n.sub } : {}), ...(fav ? { fav: "1" } : {}) },
  }, twist, opts.view === "icons" ? thumbEl(n, opts) : pageIconEl(n.path, n.kind), h("span", { class: "name", text: n.kind === "folder" ? n.name : titleOf(n.path) }),
  n.kind === "file" && extname(n.path) ? h("span", { class: "ext", text: extname(n.path) }) : null, n.kind !== "folder" ? syncMarkEl(opts.syncMark?.(n.path)) : null,
  opts.view === "details" ? detailCols(n, opts) : null, acts);
  twist.addEventListener("click", (e) => { if (!kids) return; e.stopPropagation(); opts.onToggle(n.sub, !open); });
  el.addEventListener("click", (e) => {
    // 여러 개 고르기(파일 탐색기 방식): Ctrl·Shift 누르기는 고르기만 하고 열지 않는다
    if (!fav && opts.onPick && opts.onPick(n, e) === false) return;
    if (n.kind === "folder") {
      const api = folderDbApi();
      if (db && api) api.openFolderDb(n.path);
      else opts.onToggle(n.sub, !open);
    } else opts.onOpen(n.path);
  });
  return el;
}

// ---------- 하위 페이지 목록(페이지 안 페이지) ----------
/** path 페이지의 하위('가/' 폴더 바로 아래) — 없으면 null */
export function subpageList(path) {
  const H = pagesHost();
  const sub = subFolderOf(path);
  if (!sub) return null;
  const kids = buildPageTree(H.files().filter((p) => p.startsWith(sub + "/")), H.folders().filter((f) => f.startsWith(sub + "/")), { hidden: H.hidden, orderOf: H.orderOf || null });
  let node = { children: kids };
  for (const part of sub.split("/")) node = node.children.find((c) => c.name === part && c.kind === "folder") || { children: [] };
  if (!node.children.length) return null;
  const box = h("div", { class: "subpages", "aria-label": "하위 페이지" });
  for (const c of node.children) {
    const b = h("button", { type: "button", class: "subpage-link", data: { path: c.path } }, pageIconEl(c.path, c.kind, "subpage-ico"), h("span", { class: "subpage-name", text: c.kind === "folder" ? c.name : titleOf(c.path) }));
    b.addEventListener("click", () => {
      if (c.kind === "folder") { const api = folderDbApi(); if (api && api.isFolderDb?.(c.path)) api.openFolderDb(c.path); else H.reveal(c.path); }
      else H.openFile(c.path);
    });
    box.append(b);
  }
  return box;
}

// ---------- 새 페이지 틀 목록 ----------
/** 빈 페이지 아래 '틀' 목록. 고르면 틀을 입히고 onDone(새 글) */
export function templatePicker(path, text, onDone) {
  const box = h("div", { class: "page-templates", "aria-label": "틀로 시작하기" });
  box.hidden = !isBlankPage(text);
  const listEl = h("div", { class: "tpl-list" });
  box.append(h("div", { class: "tpl-head", text: "틀로 시작하기" }), listEl,
    h("div", { class: "tpl-hint", text: "빈 페이지로 쓰려면 위에 바로 쓰세요. 틀 폴더는 설정에서 바꿔요." }));
  listTemplates().then((tpls) => {
    for (const t of tpls) {
      const b = h("button", { type: "button", class: "tpl-btn", data: { tpl: t.id } },
        t.icon ? h("span", { class: "tpl-ico", text: t.icon }) : h("span", { class: "tpl-ico" }, icon("note")),
        h("span", { text: t.name }), t.builtin ? null : h("span", { class: "tpl-src", text: dirname(t.path) }));
      b.addEventListener("click", async () => {
        b.disabled = true;
        try { const next = await applyTemplate(path, t); if (onDone) onDone(next); }
        catch (e) { pagesHost().toast(e.message, "err"); b.disabled = false; }
      });
      listEl.append(b);
    }
  }).catch(() => box.remove());
  return box;
}

/** 글이 바뀔 때 틀 목록 보이기·숨기기 */
export function updateTemplatePicker(root, text) {
  const box = root && root.querySelector(".page-templates");
  if (box) box.hidden = !isBlankPage(text);
}

// ---------- 홈 ----------
export function greeting(now) {
  const hr = now.getHours();
  return hr < 5 ? "늦은 밤이에요" : hr < 12 ? "좋은 아침이에요" : hr < 18 ? "좋은 오후예요" : "좋은 저녁이에요";
}

/** 홈 알약 단추 줄: 오늘 페이지 · 새 페이지 · 찾기 */
export function homeActions(now = new Date()) {
  const H = pagesHost();
  return h("div", { class: "home-actions" },
    h("button", { type: "button", class: "pill home-today", on: { click: () => H.openToday() } }, icon("note"), h("span", { text: "오늘 페이지" }), h("span", { class: "kbd", text: todayName(now) })),
    h("button", { type: "button", class: "pill home-new", on: { click: () => H.newPage() } }, icon("new-note"), h("span", { text: "새 페이지" }), h("span", { class: "kbd", text: "Ctrl + N" })),
    h("button", { type: "button", class: "pill home-find", on: { click: () => H.finder() } }, icon("search"), h("span", { text: "찾기" }), h("span", { class: "kbd", text: "Ctrl + P" })));
}

/** 카드 위 칸 = 그 페이지 표지(사용자 2026-10-25): 머리말 cover 가 색이면 그 색, 그림이면 그림 */
export function paintCover(top, path) {
  const H = pagesHost();
  const c = H.coverInfo ? H.coverInfo(path) : null;
  if (!c) return top;
  if (c.color) top.classList.add("cover-color", "cover-" + c.color);
  else if (c.image && H.coverUrl) {
    top.classList.add("has-cover-img");
    Promise.resolve(H.coverUrl(c.image)).then((url) => { if (url) top.prepend(h("img", { class: "cover-img", alt: "", src: url })); }, () => {});
  }
  return top;
}

/** 페이지 카드 하나(홈 '최근 본 페이지'·홈 블록 공용). 누르면 열기, 우클릭은 파일 메뉴(+ 표지 색) */
export function homeCard(p) {
  const H = pagesHost();
  const text = H.noteText(p) || "";
  const top = paintCover(h("div", { class: "home-card-top" }, pageIconEl(p, extname(p) === "md" ? "page" : "file", "home-card-ico")), p);
  const card = h("button", { type: "button", class: "home-card", title: p, data: { path: p } }, top,
    h("div", { class: "home-card-body" },
      h("div", { class: "home-card-title", text: titleOf(p) }),
      h("div", { class: "home-card-snip", text: extname(p) === "md" ? snippetOf(text, 70) : "" }),
      h("div", { class: "home-card-meta", text: dirname(p) || "맨 위" })));
  card.addEventListener("mousedown", (e) => { if (e.button === 0) e.preventDefault(); }); // 편집기 안 위젯에서 커서가 옮겨 가지 않게
  card.addEventListener("click", (e) => { e.preventDefault(); e.stopPropagation(); H.openFile(p, e.ctrlKey || e.metaKey ? { newTab: true } : undefined); });
  if (H.fileMenu) card.addEventListener("contextmenu", (e) => { e.preventDefault(); e.stopPropagation(); H.fileMenu(p, e.clientX, e.clientY, { cover: true }); }); // 사용자 2026-10-25 우클릭
  return card;
}

/** 목록 한 줄(즐겨찾기·페이지 목록) */
export function homeListRow(p) {
  const H = pagesHost();
  const b = h("button", { type: "button", class: "home-fav", data: { path: p } }, pageIconEl(p, extname(p) === "md" ? "page" : "file", "home-fav-ico"), h("span", { text: titleOf(p) }), h("span", { class: "home-fav-dir", text: dirname(p) }));
  b.addEventListener("mousedown", (e) => { if (e.button === 0) e.preventDefault(); });
  b.addEventListener("click", (e) => { e.preventDefault(); e.stopPropagation(); H.openFile(p, e.ctrlKey || e.metaKey ? { newTab: true } : undefined); });
  if (H.fileMenu) b.addEventListener("contextmenu", (e) => { e.preventDefault(); e.stopPropagation(); H.fileMenu(p, e.clientX, e.clientY, { cover: true }); });
  return b;
}

/** 기본 홈 화면(홈 노트를 아직 안 만들었을 때): 최근 본 페이지 카드 · 즐겨찾기 · 오늘 날짜 페이지 */
export function renderHome(navbar) {
  const H = pagesHost();
  const now = new Date();
  const page = h("div", { class: "home" });
  page.append(h("h1", { class: "home-greet", text: greeting(now) }), homeActions(now));

  const shown = (p) => H.hasFile(p) && !(H.isHidden && H.isHidden(p)); // 목록에서 숨긴 페이지(하위 포함)는 홈에도 안 보임(사용자 2026-10-25)
  const recent = H.recent().filter(shown).slice(0, 8);
  const cards = h("div", { class: "home-cards" });
  for (const p of recent) cards.append(homeCard(p));
  page.append(h("section", { class: "home-sec" }, h("h2", { text: "최근 본 페이지" }),
    recent.length ? cards : h("div", { class: "home-empty", text: "아직 연 페이지가 없어요. 왼쪽 나무에서 페이지를 열면 여기에 카드로 모여요." })));

  const favs = H.favorites().filter(shown);
  const favList = h("div", { class: "home-favs" });
  for (const p of favs) favList.append(homeListRow(p));
  page.append(h("section", { class: "home-sec" }, h("h2", { text: "즐겨찾기" }),
    favs.length ? favList : h("div", { class: "home-empty", text: "즐겨찾기가 없어요. 페이지 ⋮ 메뉴나 나무의 ⋯ 에서 넣어요." })));

  return h("div", { class: "view home-view" }, navbar, h("div", { class: "doc-scroll" }, page));
}

// ---------- Ctrl+P 찾기(노션식: 최근·본문 미리보기) ----------
export function openFinder() {
  const H = pagesHost();
  const input = h("input", { class: "input finder-input", placeholder: "페이지 찾기 · 본문도 찾아요 · > 로 명령", "aria-label": "페이지 찾기" });
  const listEl = h("div", { class: "palette-list finder-list", role: "listbox" });
  const preview = h("div", { class: "finder-preview", "aria-live": "polite" });
  let sel = 0, cur = [], finishFn = null;
  let senseHits = null, senseQ = ""; // 뜻 찾기 답(R0747): 질문 senseQ 에 대한 줄들 — 없거나(null) 다른 질문의 것이면 글자 줄만
  const src = {
    sense: (q) => (senseQ === q ? senseHits : null),
    get recent() { return H.recent(); },
    exists: (p) => H.hasFile(p),
    suggest: (q, n) => H.suggest(q, n),
    search: (q, n) => H.search(q, n),
    commands: () => H.commands(),
    fuzzy: (q, s) => H.fuzzy(q, s),
  };
  const showPreview = () => {
    const it = cur[sel];
    preview.replaceChildren();
    if (!it) { preview.append(h("div", { class: "finder-empty", text: "고른 페이지의 본문이 여기 보여요." })); return; }
    if (it.kind !== "page") { preview.append(h("div", { class: "finder-empty", text: it.kind === "command" ? "명령: " + it.label : "Enter 를 누르면 새 페이지를 만들어요." })); return; }
    const text = H.noteText(it.path);
    preview.append(h("div", { class: "finder-pv-head" }, pageIconEl(it.path, extname(it.path) === "md" ? "page" : "file", "finder-pv-ico"), h("span", { class: "finder-pv-title", text: titleOf(it.path) })),
      h("div", { class: "finder-pv-path", text: it.path }));
    if (extname(it.path) !== "md" || text === null || text === undefined) { preview.append(h("div", { class: "finder-empty", text: "미리 볼 수 없는 파일이에요." })); return; }
    const fm = parseFrontmatter(text);
    const body = text.slice(fm.end);
    const cut = body.length > 1600 ? body.slice(0, 1600).replace(/\n[^\n]*$/, "") + "\n\n…" : body;
    const r = renderMarkdown(cut, { resolve: (t) => (t ? H.resolve(t, it.path) : it.path) });
    const md = h("div", { class: "preview finder-pv-body" });
    md.innerHTML = r.html; // renderMarkdown 은 정화기를 거친 HTML 만 낸다
    for (const a of md.querySelectorAll("a")) a.removeAttribute("href"); // 미리보기 안 링크는 눌리지 않게
    if (!body.trim()) md.append(h("p", { class: "muted", text: "빈 페이지예요." }));
    preview.append(md);
  };
  const mark = () => {
    for (const el of listEl.querySelectorAll(".finder-item")) el.setAttribute("aria-selected", String(Number(el.dataset.i) === sel));
    listEl.querySelector('.finder-item[aria-selected="true"]')?.scrollIntoView({ block: "nearest" });
    showPreview();
  };
  const pick = (i) => {
    const it = cur[i];
    if (!it) return;
    finishFn(null);
    if (it.kind === "command") it.run();
    else if (it.kind === "create") H.newPage(undefined, it.create);
    else if (it.sense) H.openFile(it.path, it.line !== undefined ? { line: it.line, center: true } : {}); // 뜻 일치는 그 문단을 칠 없이 가운데로(R0747)
    else H.openFile(it.path, it.line !== undefined ? { line: it.line, find: input.value } : {}); // 본문 일치는 찾은 글을 칠하고 가운데로(R0745)
  };
  const draw = () => {
    cur = finderItems(input.value, src);
    sel = Math.min(sel, Math.max(0, cur.length - 1));
    listEl.replaceChildren();
    cur.forEach((it, i) => {
      if (it.group) listEl.append(h("div", { class: "finder-group", text: it.group }));
      const el = h("div", { class: "palette-item finder-item", role: "option", "aria-selected": String(i === sel), data: { i: String(i) } },
        it.kind === "page" ? pageIconEl(it.path, extname(it.path) === "md" ? "page" : "file", "finder-ico") : icon(it.icon || "plus"),
        h("span", { class: "finder-label", text: it.label }), it.tag ? h("span", { class: "kind-badge" + (it.sense ? " sense" : ""), text: it.tag }) : null, it.sub ? h("span", { class: "sub", text: it.sub }) : null);
      el.addEventListener("mousedown", (e) => { e.preventDefault(); pick(i); });
      el.addEventListener("mousemove", () => { if (sel !== i) { sel = i; mark(); } });
      listEl.append(el);
    });
    if (senseHits && senseHits.partial) listEl.append(h("div", { class: "finder-sense-note", role: "status", text: "뜻 색인 중 — 뜻 줄은 일부만 보여요" }));
    if (!cur.length) listEl.append(h("div", { class: "empty", text: input.value.trim() ? "찾은 페이지가 없어요." : "최근에 본 페이지가 없어요. 이름을 쳐서 찾아요." }));
    mark();
  };
  // 뜻 줄은 늦게 온다 — 글자 줄을 먼저 그리고, 한글 조합이 끝난 뒤 한 번 물어 답이 오면 고른 줄을 그대로 두고 다시 그린다(오래된 답·닫힌 뒤 답은 버린다)
  let senseTimer = 0, senseSeq = 0, alive = true;
  const askSense = () => {
    clearTimeout(senseTimer);
    const q = input.value.trim(), seq = ++senseSeq;
    if (!q || q.startsWith(">")) { senseHits = null; senseQ = ""; return; }
    senseTimer = setTimeout(async () => {
      const hits = await senseNotes(q);
      if (!alive || seq !== senseSeq || input.value.trim() !== q) return;
      senseHits = hits; senseQ = q;
      if (!hits) return;
      const keep = cur[sel];
      draw();
      const at = keep ? cur.findIndex((x) => x.path === keep.path && x.kind === keep.kind && !!x.sense === !!keep.sense) : -1;
      if (at >= 0 && at !== sel) { sel = at; mark(); }
    }, 220);
  };
  let composing = false; // 한글 조합 중에는 뜻을 묻지 않는다(조합이 끝날 때 한 번)
  input.addEventListener("input", () => { sel = 0; senseHits = null; senseQ = ""; draw(); if (!composing) askSense(); });
  input.addEventListener("compositionstart", () => { composing = true; });
  input.addEventListener("compositionend", () => { composing = false; askSense(); });
  input.addEventListener("keydown", (e) => {
    if (e.key === "ArrowDown") { e.preventDefault(); sel = Math.min(cur.length - 1, sel + 1); mark(); }
    else if (e.key === "ArrowUp") { e.preventDefault(); sel = Math.max(0, sel - 1); mark(); }
    else if (e.key === "Enter" && !isImeKeyEvent(e)) { e.preventDefault(); e.stopPropagation(); pick(sel); }
  });
  const body = h("div", { class: "finder-body" }, input, h("div", { class: "finder-cols" }, listEl, preview));
  dialog({ body, buttons: [], className: "palette finder", onOpen: (box, finish) => { finishFn = finish; box.querySelector(".dialog-foot").remove(); input.focus(); draw(); } }).then(() => { alive = false; clearTimeout(senseTimer); });
}
