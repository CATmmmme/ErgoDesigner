// 메모판의 노트 카드(사용자 2026-12-30 "노트를 메모에 카드로 불러오거나") — 카드는 노트 파일을 **가리키기만** 한다. 본문은 메모 파일에 베끼지 않고 껍데기(`ergo_note_cards`)가 읽어 준 앞부분을 화면에만 둔다.
//   · 메모 파일에는 칸 `note {path, vault, print}` 와 링크 한 줄(`[제목](ergo://note/…)`)만 — 노트 카드를 모르는 옛 판에서도 눌러 갈 수 있는 메모로 보인다.
//   · 노트를 고치면 REFRESH_MS 안에 카드가 따라 바뀐다. 노트 탭에서 옮긴 노트는 껍데기가 메모 파일의 경로를 고쳐 주고, 밖에서 옮긴 것은 글 지문(print)으로 찾는다.
//   · 디자이너의 허브 탭 밖(새 창·단독 시험)에서는 노트를 읽을 수 없어 이름만 보인다.
import { h, isImeKeyEvent } from "../../dom.js";
import { shellInvoke } from "../../host.js";
import { rpc } from "./rpc.js";

const REFRESH_MS = 3000;
/** 노트를 고치는 동안 메모 파일을 자꾸 쓰지 않게, 글이 이만큼 조용해진 뒤에 지문을 고쳐 둔다 */
const PRINT_MS = 10000;
const LIST_MS = 120;

/** 카드 본문 링크 줄에서 주소만 — 주소의 괄호는 늘 퍼센트로 적혀 있다 */
export const uriOf = (n) => (/\((ergo:\/\/note\/[^)\s]+)\)\s*$/i.exec(n?.body || "") || [])[1] ?? null;
const nameOf = (path) => String(path || "").split("/").pop().replace(/\.md$/i, "");

/** items() = 지금 판의 메모들, changed(ids) = 카드 모습이 바뀜 */
export function createNoteCards({ items, area, changed }) {
  const seen = new Map();    // 메모 id → 껍데기가 준 모습 + blocks
  const prints = new Map();  // 메모 id → 지문 고치기 타이머
  let busy = false, again = false, first = true, off = false;
  const cards = () => items().filter((n) => n.note?.path);
  const noteOf = (n, c) => ({ path: c.path, vault: c.vault, print: c.print });

  function keepPrint(n, c) {
    clearTimeout(prints.get(n.id)); prints.delete(n.id);
    if (c.print && c.print !== n.note.print) prints.set(n.id, setTimeout(() => { prints.delete(n.id); if (cards().some((x) => x.id === n.id && x.note.path === c.path)) fix(n, c); }, PRINT_MS));
  }
  const fix = (n, c, from = c.path) => rpc("memo_note_fix", { id: n.id, note: noteOf(n, c), body: c.body, from }).catch(() => null); // from = 화면이 알던 경로: 그새 노트 탭이 옮겼으면 덮지 않는다

  /** 껍데기에 지금 모습을 묻는다. 없어진 노트를 볼트에서 찾아 보는 일(seek)은 판을 처음 그릴 때와 새로 없어졌을 때 한 번씩만 */
  async function refresh() {
    if (busy) { again = true; return; }
    const list = cards();
    if (!list.length) return;
    busy = true;
    try {
      const ask = (ns, seek) => shellInvoke("ergo_note_cards", { cards: ns.map((n) => { const c = seen.get(n.id); return { id: n.id, path: n.note.path, vault: n.note.vault || "", print: n.note.print || "", stamp: c?.path === n.note.path ? c.stamp || "" : "" }; }), seek });
      let got = (await ask(list, first)).cards;
      if (!first) {
        const lost = got.filter((c) => c.state === "missing" && seen.get(c.id)?.state !== "missing").map((c) => c.id);
        if (lost.length) { const more = (await ask(list.filter((n) => lost.includes(n.id)), true)).cards; got = got.map((c) => more.find((m) => m.id === c.id) || c); }
      }
      first = false; off = false;
      const texts = Object.fromEntries(got.filter((c) => c.text).map((c) => [c.id, c.text]));
      const blocks = Object.keys(texts).length ? await rpc("memo_blocks", { texts }) : {};
      const diff = [];
      for (const c of got) {
        const n = list.find((x) => x.id === c.id);
        if (c.state === "same") continue;
        const old = seen.get(c.id);
        seen.set(c.id, { ...c, blocks: blocks[c.id] || [] });
        if (c.state === "moved") { const from = n.note.path; n.note = noteOf(n, c); n.body = c.body; await fix(n, c, from); }
        else if (c.state === "ok") keepPrint(n, c);
        if (!old || old.state !== c.state || old.stamp !== c.stamp || old.path !== c.path) diff.push(c.id);
      }
      if (diff.length) changed(diff);
    } catch { if (!off) { off = true; changed(list.map((n) => n.id)); } }   // 노트를 읽을 수 없는 창·볼트 없음 — 이름만 보인다
    finally { busy = false; if (again) { again = false; refresh(); } }
  }
  const timer = setInterval(() => { if (!document.hidden && area.getClientRects().length) refresh(); }, REFRESH_MS);

  return {
    refresh,
    /** 카드 내용 요소들(제목·앞부분·아랫줄). blocksEl = 메모와 같은 줄 그리기 */
    parts(n, blocksEl, folded) {
      const c = off ? null : seen.get(n.id), lost = c?.state === "missing" || c?.state === "other";
      const folder = c?.folder ?? n.note.path.split("/").slice(0, -1).join("/");
      const why = c?.state === "missing" ? "노트를 찾지 못했습니다. 지웠거나 다른 이름으로 바뀌었습니다. 우클릭 메뉴에서 [다른 노트로 잇기]를 할 수 있습니다." : c?.state === "other" ? "지금 볼트에 없는 노트입니다." : off ? "노트 내용은 디자이너의 허브 탭에서 보입니다." : "";
      return [
        h("div", { class: "td-nc-title", text: c?.title || nameOf(n.note.path), title: n.note.path }),
        folded ? null : h("div", { class: "td-nb-body" + (why ? " faint" : "") }, ...(why ? [why] : c ? blocksEl(c) : [])),
        folded ? null : h("div", { class: "td-nc-foot", text: `노트${folder ? " · " + folder : ""}`, title: lost ? "" : "누르면 노트가 열립니다" }),
      ];
    },
    lost: (n) => ["missing", "other"].includes(seen.get(n.id)?.state),
    /** 찾기 — 카드에 보이는 이름·앞부분에 낱말이 모두 있나(메모 파일에는 링크 줄뿐이라 규칙 쪽 찾기가 못 본다) */
    text: (n) => `${nameOf(n.note.path)}\n${seen.get(n.id)?.text || ""}`,
    /** 다른 노트로 이은 뒤 옛 모습을 버린다 */
    forget(id) { seen.delete(id); },
    dispose() { clearInterval(timer); for (const t of prints.values()) clearTimeout(t); },
  };
}

/** 노트 고르기 창 — at = 화면 좌표 {x, y}. 고르면 그 노트({path, title, folder, vault, body}), 닫으면 null */
export function pickNote(at, { query = "", title = "노트 불러오기" } = {}) {
  return new Promise((resolve) => {
    const input = h("input", { class: "input", type: "text", placeholder: "노트 이름으로 찾기", "aria-label": "노트 이름으로 찾기", spellcheck: "false" });
    const list = h("div", { class: "td-np-list", role: "listbox", "aria-label": "노트" });
    const el = h("div", { class: "menu td-notepick", role: "dialog", "aria-label": title }, h("div", { class: "mh", text: title }), input, list);
    let rows = [], cur = 0, seq = 0, timer = null;
    const close = (v) => { clearTimeout(timer); seq = -1; removeEventListener("pointerdown", outside, true); removeEventListener("blur", away); el.remove(); resolve(v); };
    const outside = (e) => { if (!el.contains(e.target)) close(null); };
    const away = () => close(null);
    const mark = () => [...list.children].forEach((b, i) => { b.classList.toggle("cur", i === cur); if (i === cur) b.scrollIntoView({ block: "nearest" }); });
    async function load() {
      const q = ++seq;
      let r = null, err = "";
      try { r = await shellInvoke("ergo_note_list", { q: input.value, limit: 40 }); } catch (e) { err = String((e && e.message) || e); }
      if (q !== seq) return;
      rows = r?.items || []; cur = 0;
      list.replaceChildren(...rows.map((n) => h("button", { type: "button", class: "mi", role: "option", title: n.path, onclick: () => close(n) }, h("span", { class: "td-np-name", text: n.title }), h("small", { text: n.folder || "맨 위" }))),
        rows.length ? "" : h("div", { class: "mh", text: err || "맞는 노트가 없습니다" }));
      mark();
    }
    input.value = query;
    input.addEventListener("input", () => { clearTimeout(timer); timer = setTimeout(load, LIST_MS); });
    el.addEventListener("keydown", (e) => {
      if (isImeKeyEvent(e)) return;
      if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); close(null); }
      else if (e.key === "ArrowDown" || e.key === "ArrowUp") { e.preventDefault(); if (rows.length) { cur = (cur + (e.key === "ArrowDown" ? 1 : -1) + rows.length) % rows.length; mark(); } }
      else if (e.key === "Enter" && e.target === input) { e.preventDefault(); if (rows[cur]) close(rows[cur]); }
    });
    document.body.append(el);
    const r = el.getBoundingClientRect();
    el.style.left = Math.max(8, Math.min(at.x, innerWidth - r.width - 8)) + "px";
    el.style.top = Math.max(8, Math.min(at.y, innerHeight - r.height - 8)) + "px";
    addEventListener("pointerdown", outside, true); addEventListener("blur", away);
    input.focus(); input.select();
    load();
  });
}
