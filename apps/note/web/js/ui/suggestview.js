// 자동 연결·자동 분류 창(사용자 2026-12-30 시안) — 제안을 목록으로 먼저 보이고, 고른 것만 한 번에 적용하고, 그 자리에서 되돌린다. 제안은 suggest.js, 노트 고치기는 app.js 가 한다.
import { h, dialog } from "../ui.js";
import { noteName } from "../links.js";

const ROWS_MAX = 300; // 한 번에 그리는 줄 — 나머지는 적용한 뒤 다시 열면 나온다
const low = () => h("span", { class: "badge warn", text: "확인 필요" });
const box = (checked, label, onChange) => h("input", { type: "checkbox", checked: checked || undefined, "aria-label": label, on: { change: onChange } });

/**
 * 한 창의 뼈대: 찾는 중 → 목록 → [고른 것 적용] → 끝난 말과 [되돌리기].
 *   find() → {rows:[요소], note, empty, count() → 단추 글(고른 것이 없으면 null), apply() → {text, undo()} 또는 null(못 함)}
 */
function suggestDialog({ title, className, find }) {
  const body = h("div", { class: "suggest", "aria-live": "polite" }, h("p", { class: "muted", text: "비슷한 노트를 찾는 중이에요…" }));
  const go = h("button", { type: "button", class: "btn primary", hidden: true });
  const shown = dialog({ title, body, className: "suggest-dialog " + className, buttons: [{ label: "닫기", value: null }], onOpen: (el) => el.querySelector(".dialog-foot").append(go) });
  (async () => {
    let found;
    try { found = await find(); } catch (e) { body.replaceChildren(h("p", { text: "찾지 못했어요: " + ((e && e.message) || e) })); return; }
    if (!found.rows.length) { body.replaceChildren(h("p", { text: found.empty })); return; }
    const paint = () => { const label = found.count(); go.textContent = label || "고른 것 없음"; go.disabled = !label; };
    body.replaceChildren(...(found.note ? [h("p", { class: "muted small", text: found.note })] : []), h("div", { class: "suggest-list" }, ...found.rows));
    body.addEventListener("change", paint);
    go.hidden = false; paint();
    go.onclick = async () => {
      go.disabled = true;
      const done = await found.apply();
      if (!done) { paint(); return; }
      body.replaceChildren(h("p", { text: done.text }));
      go.textContent = "되돌리기"; go.disabled = false; go.classList.remove("primary");
      go.onclick = async () => { go.disabled = true; const said = await done.undo(); go.hidden = true; body.replaceChildren(h("p", { text: said })); };
    };
  })();
  return shown;
}

/** 자동 분류. find() → {items: sortOne 의 것들, note, empty}, apply([{path, folder|null, tags:[]}]) → {text, undo} */
export function sortDialog({ find, apply }) {
  return suggestDialog({ title: "자동 분류", className: "sort", find: async () => {
    const { items, note, empty } = await find(), picks = [];
    const rows = items.slice(0, ROWS_MAX).map((it) => {
      const name = noteName(it.path), pick = { path: it.path, folder: null, tags: new Set(it.tags.filter((t) => t.sure).map((t) => t.tag)) };
      picks.push(pick);
      const parts = [];
      if (it.folders.length) {
        const to = h("select", { class: "input", "aria-label": name + " 옮길 폴더" }, ...it.folders.map((f) => h("option", { value: f.folder, text: f.folder })));
        const on = box(it.folderSure, name + " 폴더 옮기기", () => set());
        const set = () => { pick.folder = on.checked ? to.value : null; };
        to.addEventListener("change", () => { on.checked = true; set(); }); // 다른 폴더를 골랐으면 옮기겠다는 뜻
        set();
        parts.push(h("div", { class: "sg-part" }, h("label", {}, on, h("span", { class: "sg-kind", text: "폴더" })), h("span", { class: "muted sg-from", title: it.here || "맨 위", text: (it.here || "맨 위") + " →" }), to, it.folderSure ? null : low()));
      }
      if (it.tags.length) parts.push(h("div", { class: "sg-part" }, h("span", { class: "sg-kind", text: "태그" }), ...it.tags.map((t) => h("label", { class: "sg-tag" },
        box(t.sure, `${name} 태그 ${t.tag}`, (e) => { if (e.target.checked) pick.tags.add(t.tag); else pick.tags.delete(t.tag); }), "#" + t.tag, t.sure ? null : low()))));
      return h("div", { class: "sg-row", "data-path": it.path }, h("div", { class: "sg-name", title: it.path, text: name }), ...parts, h("div", { class: "muted small", text: "비슷한 노트: " + it.like.map(noteName).join(", ") }));
    });
    const chosen = () => picks.filter((p) => p.folder !== null || p.tags.size);
    return { rows, empty, note: items.length > ROWS_MAX ? `${note} 앞의 ${ROWS_MAX}개만 보여요.` : note,
      count() { const f = picks.filter((p) => p.folder !== null).length, t = picks.reduce((a, p) => a + p.tags.size, 0); return f || t ? [f && `폴더 ${f}개`, t && `태그 ${t}개`].filter(Boolean).join(" · ") + " 적용" : null; },
      apply: () => apply(chosen().map((p) => ({ path: p.path, folder: p.folder, tags: [...p.tags] }))) };
  } });
}

/** 자동 연결. find() → {named: namedIn 의 것들, related: [경로], note, empty, lineOf(자리)}, apply(named, related) → {text, undo} */
export function linkDialog(name, { find, apply }) {
  return suggestDialog({ title: `자동 연결 — ${name}`, className: "link", find: async () => {
    const { named, related, note, empty, lineOf } = await find(), on = new Set(named.filter((m) => m.sure));
    const row = (key, path, how, sure, line) => h("label", { class: "sg-row sg-link", "data-path": path }, box(sure, noteName(path), (e) => { if (e.target.checked) on.add(key); else on.delete(key); }),
      h("span", { class: "sg-main" }, h("span", { class: "sg-name", title: path, text: noteName(path) }), h("span", { class: "muted small", text: how }), line ? h("span", { class: "small sg-line", text: line }) : null), sure ? null : low());
    return { note, empty,
      rows: [...named.map((m) => row(m, m.path, `글에 이름이 그대로 나옴${m.count > 1 ? `(${m.count}곳 중 첫 자리)` : ""} · 그 자리를 링크로`, m.sure, lineOf(m.start))),
        ...related.map((p) => row(p, p, "이름은 없지만 비슷한 글 · 노트 끝 '관련 노트'에", false))],
      count: () => (on.size ? `고른 ${on.size}개 연결` : null),
      apply: () => apply(named.filter((m) => on.has(m)), related.filter((p) => on.has(p))) };
  } });
}
