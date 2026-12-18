// 노트 맨 위 속성 칸(사용자 2026-10-24 "노트 속성도 간편하게 추가할 수 있게 해줘").
// 화면: 제목 아래 '속성' 칸 — 줄마다 ⋮⋮(끌어 순서) · 종류 글자 · 이름 · 값(제자리 편집) · ⋯(메뉴). 속성이 없으면 옅은 '+ 속성 추가' 한 줄.
// 추가: '+ 속성 추가'·Ctrl+;·/ 메뉴 '속성'·명령 팔레트 '속성 추가' → 이름(볼트 이름 자동 완성) → 종류(이미 쓰는 이름이면 그 종류).
// 줄: 우클릭·⋯ = 이름 바꾸기·종류 바꾸기·위/아래로·지우기, 끌어 순서, 눌러 고르고(Ctrl·Shift) Delete, Ctrl+Z 되돌리기.
// 파일은 그대로 md: 바꾼 키 줄만 고친다(propyaml.js). 편집기가 있으면 편집기 거래로 넣어 편집기 Ctrl+Z 도 된다.
// 노트를 여는 것만으로는 아무것도 쓰지 않는다. 원문 보기(Ctrl+E)에서는 이 칸이 없고 YAML 을 직접 고친다.
import { isImeKeyEvent } from "../ime.js";
import { listProps, setProp, removeProp, moveProp, renameProp } from "./propyaml.js";
import { PROP_TYPES, PAGE_KEYS, typeOf, typeLabel, typeGlyph, emptyValue } from "./proptypes.js";
import { propsHost, loadTypes, typesNow, saveType, knownType, vaultNames, vaultTags, onTypesChange } from "./host.js";
import { valueEditor, attachSuggest } from "./editors.js";
import { assertKey } from "../db/yaml.js";
import { equalValue } from "../db/frontmatter.js";
import { contextMenu } from "../ui.js";
import { setPropsCommand } from "./command.js";
import { el } from "../dom.js";

import { errText } from "../errtext.js";
const DRAG_TYPE = "application/x-odyssey-prop";
let panelOpen = true; // 접기(이 창에서만 기억)
let current = null; // 지금 보이는 노트의 속성 칸

/** 머리말 부분(닫는 줄까지) — 본문만 바뀌면 칸을 다시 그리지 않는다 */
function fmPart(text) {
  const m = /^﻿?---[ \t]*\r?\n(?:[\s\S]*?\r?\n)?(?:---|\.\.\.)[ \t]*(?:\r?\n|$)/u.exec(text);
  return m ? m[0] : "";
}

/** 편집기에 바뀐 곳만 넣는다(앞뒤 같은 글은 빼고) — 편집기 되돌리기 기록에 남는다 */
function dispatchDiff(view, next) {
  const cur = view.state.doc.toString();
  if (cur === next) return;
  let a = 0;
  const max = Math.min(cur.length, next.length);
  while (a < max && cur.charCodeAt(a) === next.charCodeAt(a)) a++;
  let b = 0;
  while (b < max - a && cur.charCodeAt(cur.length - 1 - b) === next.charCodeAt(next.length - 1 - b)) b++;
  view.dispatch({ changes: { from: a, to: cur.length - b, insert: next.slice(a, next.length - b) }, userEvent: "input.props" });
}

/**
 * 노트 속성 칸을 page 에 붙인다. o: {path, text, latest() → 지금 글, editor() → EditorView|null, apply(next)(편집기 없을 때 글 바꾸기)}
 * 돌려줌 {el, update(text), openAdd(), destroy()}
 */
export function mountNoteProps(page, o) {
  const H = propsHost();
  const root = el("section", "props");
  root.setAttribute("aria-label", "노트 속성");
  page.classList.add("has-props");
  page.append(root);
  let text = o.text ?? "";
  let adding = false;
  let addDraft = { name: "", type: null };
  const selected = new Set();
  let anchorKey = null;
  const undo = [], redo = [];
  let alive = true;

  const say = (m, kind = "warn") => H.toast?.(m, kind);
  const linkOpts = {
    tags: () => vaultTags(),
    links: (q) => (H.suggestNotes ? H.suggestNotes(q) : []),
    openLink: (target) => H.openLink?.(target, o.path),
    onError: (e) => say(e.message || String(e), "err"),
  };

  function applyText(next) {
    const view = o.editor?.();
    if (view) dispatchDiff(view, next);
    else o.apply?.(next);
    update(next, true);
  }
  /** 글 바꾸기 한 번(되돌리기 기록) — fn(text) → 새 글. 실패하면 알리고 false */
  /** 다른 칸에서 바뀐 본문(미리보기 칸은 바뀐 글을 못 받는다) 위에서 고치도록 최신 글로 */
  function refresh() {
    const cur = o.latest?.();
    if (typeof cur === "string" && cur !== text) update(cur);
  }
  function change(fn, focus) {
    refresh();
    let next;
    try { next = fn(text); }
    catch (e) { say(`속성을 고치지 못했어요: ${errText(e)}`, "err"); return false; }
    if (next === text) return true;
    undo.push({ before: text, after: next });
    if (undo.length > 100) undo.shift();
    redo.length = 0;
    if (focus) pendingFocus = focus;
    applyText(next);
    return true;
  }
  function undoOnce(stack = undo, other = redo) {
    const top = stack.at(-1);
    if (!top) return false;
    refresh();
    // 그 사이 다른 곳에서 글이 바뀌었으면(본문 편집 등) 머리말만 되돌릴 수 있을 때만
    const want = stack === undo ? top.before : top.after, from = stack === undo ? top.after : top.before;
    stack.pop();
    let next = want;
    if (text !== from) {
      if (fmPart(text) !== fmPart(from)) { say("그 사이 속성이 바뀌어 되돌릴 수 없어요.", "warn"); return false; }
      next = fmPart(want) + text.slice(fmPart(text).length);
    }
    other.push(top);
    applyText(next);
    return true;
  }

  let pendingFocus = null; // {key, part: 'value'|'name'}
  let drawnText = text; // 지금 화면에 그린 글(초안이 기댄 값 비교용)
  const valueOf = (t, key) => listProps(t).items.find((i) => i.key === key)?.value;
  function update(next, force = false) {
    const same = fmPart(next) === fmPart(text);
    text = next;
    if (same && !force) return;
    if (same && force && !pendingFocus) { draw(); return; }
    draw();
  }

  const shownItems = (l) => l.items.filter((i) => !PAGE_KEYS.has(i.key));
  // 종류: 볼트 기록 → (값이 비었으면) 볼트에서 그 이름이 쓰는 종류 → 값 모양
  const isEmpty = (v) => v === null || v === undefined || v === "" || (Array.isArray(v) && !v.length);
  const curType = (it) => (Object.hasOwn(typesNow(), it.key) || !isEmpty(it.value) ? typeOf(it.key, it.value, typesNow()) : knownType(it.key) ?? typeOf(it.key, it.value, {}));

  function draw() {
    if (!alive) return;
    // 지금 초점 자리 기억(다시 그린 뒤 같은 줄로)
    const act = document.activeElement;
    const actRow = act && root.contains(act) ? act.closest(".props-row") : null;
    const keep = pendingFocus ?? (actRow ? { key: actRow.dataset.key, part: act.classList.contains("props-row") ? "row" : act.closest(".pv") ? "value" : "row" } : null);
    pendingFocus = null;
    // 확정(Enter·blur) 안 된 값 입력 초안 — 그 속성 값이 그대로면 다시 그린 뒤 되살린다(바깥에서 바뀌었으면 바깥 값)
    const draftEl = actRow && act.closest(".pv") && /^(INPUT|TEXTAREA)$/u.test(act.tagName) && act.type !== "checkbox" ? act : null;
    const draft = draftEl && { key: actRow.dataset.key, i: [...actRow.querySelectorAll("input, textarea")].indexOf(draftEl), value: draftEl.value,
      a: draftEl.selectionStart, b: draftEl.selectionEnd, was: valueOf(drawnText, actRow.dataset.key) };
    drawnText = text;
    const l = listProps(text);
    const items = shownItems(l);
    root.replaceChildren();
    root.className = "props" + (panelOpen ? "" : " is-closed");
    for (const k of [...selected]) if (!items.some((i) => i.key === k)) selected.delete(k);
    if (l.error) {
      const err = el("div", "props-error");
      err.append(el("span", "", `머리말을 읽지 못했어요: ${l.error}`));
      const fix = el("button", "props-link", "원문 보기로 고치기");
      fix.type = "button";
      fix.addEventListener("click", () => H.rawMode?.());
      err.append(fix);
      root.append(err);
      return;
    }
    if (!items.length && !adding) {
      const add = el("button", "props-empty", "+ 속성 추가");
      add.type = "button";
      add.title = "속성 추가 (Ctrl+;)";
      add.addEventListener("click", () => openAdd());
      root.append(add);
      root.classList.add("is-empty");
      return;
    }
    const head = el("div", "props-head");
    const tog = el("button", "props-toggle", (panelOpen ? "▾ " : "▸ ") + "속성");
    tog.type = "button";
    tog.setAttribute("aria-expanded", String(panelOpen));
    tog.addEventListener("click", () => { panelOpen = !panelOpen; draw(); });
    head.append(tog, el("span", "props-count", items.length ? `${items.length}개` : ""));
    if (undo.length) {
      const u = el("button", "props-undo", "되돌리기");
      u.type = "button";
      u.title = "속성 바꾼 것 되돌리기 (속성 칸에서 Ctrl+Z)";
      u.addEventListener("click", () => undoOnce());
      head.append(u);
    }
    root.append(head);
    if (!panelOpen) return;
    const list = el("div", "props-list");
    list.setAttribute("role", "list");
    for (const it of items) list.append(rowFor(it, items));
    root.append(list);
    if (adding) root.append(addRow(items));
    else {
      const add = el("button", "props-add", "+ 속성 추가");
      add.type = "button";
      add.title = "속성 추가 (Ctrl+;)";
      add.addEventListener("click", () => openAdd());
      root.append(add);
    }
    if (keep) {
      const row = [...root.querySelectorAll(".props-row")].find((r) => r.dataset.key === keep.key);
      if (row) {
        if (keep.part === "value") { const pv = row.querySelector(".pv"); pv?.focusEditor ? pv.focusEditor() : row.focus(); }
        else if (keep.part === "name") row.querySelector(".props-name")?.click();
        else row.focus();
      }
    }
    if (draft && equalValue(valueOf(text, draft.key) ?? null, draft.was ?? null)) {
      const row = [...root.querySelectorAll(".props-row")].find((r) => r.dataset.key === draft.key);
      const input = row?.querySelectorAll("input, textarea")[draft.i];
      if (input) {
        input.value = draft.value;
        if (keep?.key === draft.key) { input.focus(); if (draft.a != null) input.setSelectionRange?.(draft.a, draft.b); }
      }
    }
  }

  function rowFor(it, items) {
    const type = curType(it);
    const row = el("div", "props-row" + (selected.has(it.key) ? " is-selected" : ""));
    row.dataset.key = it.key;
    row.dataset.type = type;
    row.tabIndex = 0;
    row.setAttribute("role", "listitem");
    row.setAttribute("aria-label", `${it.key} 속성`);
    const grip = el("span", "props-grip", "⋮⋮");
    grip.draggable = true;
    grip.title = "끌어서 순서 바꾸기";
    grip.setAttribute("aria-hidden", "true");
    const tbtn = el("button", "props-type", typeGlyph(type));
    tbtn.type = "button";
    tbtn.title = `종류: ${typeLabel(type)} — 눌러 바꾸기`;
    tbtn.setAttribute("aria-label", `${it.key} 종류 ${typeLabel(type)}`);
    tbtn.addEventListener("click", (e) => { const r = e.currentTarget.getBoundingClientRect(); typeMenu(it, r.left, r.bottom + 4); });
    const name = el("button", "props-name", it.key);
    name.type = "button";
    name.title = "눌러 이름 바꾸기";
    name.addEventListener("click", () => renameInline(row, name, it));
    const val = el("div", "props-val");
    if (it.unsupported) {
      const ro = el("span", "props-raw", "원문에서 고쳐 주세요");
      ro.title = it.unsupported;
      val.append(ro);
    } else {
      val.append(valueEditor(type, it.value, { ...linkOpts, label: `${it.key} 값`, onCommit: async (next) => { change((t) => setProp(t, it.key, next), { key: it.key, part: "value" }); } }));
    }
    const more = el("button", "props-more", "⋯");
    more.type = "button";
    more.title = "속성 메뉴";
    more.setAttribute("aria-label", `${it.key} 속성 메뉴`);
    more.addEventListener("click", (e) => { const r = e.currentTarget.getBoundingClientRect(); rowMenu(it, items, r.right - 220, r.bottom + 4); });
    row.append(grip, tbtn, name, val, more);
    // 고르기: 빈 곳·⋮⋮ 를 누르면(Ctrl 더하기·Shift 범위)
    row.addEventListener("mousedown", (e) => {
      if (e.button !== 0 || e.target.closest("input, button, .pv")) return;
      if (e.shiftKey && anchorKey) {
        const keys = items.map((i) => i.key);
        const [a, b] = [keys.indexOf(anchorKey), keys.indexOf(it.key)].sort((x, y) => x - y);
        selected.clear();
        keys.slice(a, b + 1).forEach((k) => selected.add(k));
      } else if (e.ctrlKey || e.metaKey) { if (selected.has(it.key)) selected.delete(it.key); else selected.add(it.key); anchorKey = it.key; }
      else { selected.clear(); selected.add(it.key); anchorKey = it.key; }
      markSel();
      setTimeout(() => row.focus(), 0);
    });
    row.addEventListener("contextmenu", (e) => {
      if (e.target.closest("input")) return;
      e.preventDefault();
      if (!selected.has(it.key)) { selected.clear(); selected.add(it.key); anchorKey = it.key; markSel(); }
      rowMenu(it, items, e.clientX, e.clientY);
    });
    row.addEventListener("keydown", (e) => {
      if (e.target !== row) return;
      if (e.key === "Delete" || e.key === "Backspace") { e.preventDefault(); removeKeys(selected.size && selected.has(it.key) ? [...selected] : [it.key]); }
      else if (e.key === "Enter") { e.preventDefault(); row.querySelector(".pv")?.focusEditor?.(); }
      else if (e.key === "F2") { e.preventDefault(); renameInline(row, name, it); }
      else if ((e.key === "ArrowUp" || e.key === "ArrowDown") && e.altKey) { e.preventDefault(); nudge(it.key, items, e.key === "ArrowUp" ? -1 : 1); }
      else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
        e.preventDefault();
        const sib = e.key === "ArrowUp" ? row.previousElementSibling : row.nextElementSibling;
        if (sib) { if (!e.shiftKey) selected.clear(); selected.add(sib.dataset.key); anchorKey = sib.dataset.key; markSel(); sib.focus(); }
      } else if (e.key === "Escape") { selected.clear(); markSel(); }
    });
    // 끌어 순서
    grip.addEventListener("dragstart", (e) => { e.dataTransfer.setData(DRAG_TYPE, it.key); e.dataTransfer.effectAllowed = "move"; row.classList.add("is-dragging"); });
    grip.addEventListener("dragend", () => row.classList.remove("is-dragging"));
    row.addEventListener("dragover", (e) => {
      if (![...(e.dataTransfer?.types ?? [])].includes(DRAG_TYPE)) return;
      e.preventDefault();
      const r = row.getBoundingClientRect();
      const after = e.clientY > r.top + r.height / 2;
      row.classList.toggle("drop-after", after);
      row.classList.toggle("drop-before", !after);
    });
    row.addEventListener("dragleave", () => row.classList.remove("drop-after", "drop-before"));
    row.addEventListener("drop", (e) => {
      const from = e.dataTransfer?.getData(DRAG_TYPE);
      const after = row.classList.contains("drop-after");
      row.classList.remove("drop-after", "drop-before");
      if (!from || from === it.key) return;
      e.preventDefault();
      change((t) => moveProp(t, from, it.key, after), { key: from, part: "row" });
    });
    return row;
  }
  function markSel() { for (const r of root.querySelectorAll(".props-row")) r.classList.toggle("is-selected", selected.has(r.dataset.key)); }

  function nudge(key, items, dir) {
    const keys = items.map((i) => i.key);
    const i = keys.indexOf(key), j = i + dir;
    if (i < 0 || j < 0 || j >= keys.length) return;
    change((t) => moveProp(t, key, keys[j], dir > 0), { key, part: "row" });
  }
  function removeKeys(keys) {
    if (!keys.length) return;
    change((t) => keys.reduce((acc, k) => removeProp(acc, k), t));
    selected.clear();
    say(keys.length > 1 ? `속성 ${keys.length}개를 지웠어요. 되돌리기: 속성 칸에서 Ctrl+Z` : `'${keys[0]}' 속성을 지웠어요. 되돌리기: 속성 칸에서 Ctrl+Z`, "info");
    setTimeout(() => (root.querySelector(".props-row") ?? root.querySelector(".props-empty, .props-add"))?.focus(), 0);
  }

  function rowMenu(it, items, x, y) {
    const keys = items.map((i) => i.key);
    const i = keys.indexOf(it.key);
    const many = selected.size > 1 && selected.has(it.key);
    const type = curType(it);
    contextMenu(x, y, [
      { label: "이름 바꾸기", icon: "rename", hint: "F2", run: () => { const row = [...root.querySelectorAll(".props-row")].find((r) => r.dataset.key === it.key); if (row) renameInline(row, row.querySelector(".props-name"), it); } },
      { header: "종류" },
      ...PROP_TYPES.map(([t, label]) => ({ label: `${typeGlyph(t)}  ${label}`, checked: t === type, run: () => setType(it, t) })),
      "-",
      { label: "위로", icon: "sort", hint: "Alt+↑", disabled: i <= 0, run: () => nudge(it.key, items, -1) },
      { label: "아래로", icon: "sort", hint: "Alt+↓", disabled: i < 0 || i >= keys.length - 1, run: () => nudge(it.key, items, 1) },
      { label: "원문 보기로 고치기", icon: "edit", hint: "Ctrl+E", run: () => H.rawMode?.() },
      "-",
      { label: many ? `고른 속성 ${selected.size}개 지우기` : "지우기", icon: "trash", hint: "Delete", danger: true, run: () => removeKeys(many ? [...selected] : [it.key]) },
    ]);
  }
  function typeMenu(it, x, y) {
    const type = curType(it);
    contextMenu(x, y, [{ header: `'${it.key}' 종류(볼트 공용)` }, ...PROP_TYPES.map(([t, label]) => ({ label: `${typeGlyph(t)}  ${label}`, checked: t === type, run: () => setType(it, t) }))]);
  }
  async function setType(it, t) {
    try { await saveType(it.key, t); } catch (e) { say(`종류를 기록하지 못했어요: ${errText(e)}`, "err"); return; }
    // 종류는 볼트 기록(.odyssey/types.json)만 바꾸고 노트 값은 그대로(사용자 2026-10-24) — 맞지 않으면 칸에 경고만
    draw();
  }
  function renameInline(row, nameBtn, it) {
    const input = el("input", "props-name-input");
    input.value = it.key;
    input.setAttribute("aria-label", `${it.key} 새 이름`);
    nameBtn.replaceWith(input);
    input.focus();
    input.select();
    let done = false;
    const finish = async (ok) => {
      if (done) return;
      done = true;
      const to = input.value.trim();
      if (!ok || !to || to === it.key) { draw(); return; }
      try { assertKey(to); if (to.startsWith("@")) throw new Error("@ 로 시작하는 이름은 쓸 수 없어요."); }
      catch (e) { say(e.message, "err"); draw(); return; }
      if (!knownType(to)) { try { await saveType(to, curType(it)); } catch { /* 종류 기록은 못 해도 이름은 바꾼다 */ } }
      if (!change((t) => renameProp(t, it.key, to), { key: to, part: "row" })) draw();
    };
    input.addEventListener("keydown", (e) => {
      if (isImeKeyEvent(e)) return;
      if (e.key === "Enter") { e.preventDefault(); finish(true); }
      else if (e.key === "Escape") { e.preventDefault(); finish(false); }
    });
    input.addEventListener("blur", () => finish(true));
  }

  // ---------- 추가 줄 ----------
  function addRow(items) {
    const box = el("div", "props-add-row");
    const name = el("input", "props-add-name");
    name.placeholder = "속성 이름";
    name.setAttribute("aria-label", "새 속성 이름");
    name.spellcheck = false;
    name.value = addDraft.name;
    name.dataset.suggestOnFocus = "1";
    const type = el("select", "props-add-type");
    type.setAttribute("aria-label", "새 속성 종류");
    for (const [t, label] of PROP_TYPES) { const op = el("option", "", `${typeGlyph(t)}  ${label}`); op.value = t; type.append(op); }
    const hint = el("span", "props-add-hint", "");
    const sync = () => {
      const k = knownType(name.value.trim());
      if (k) { type.value = k; hint.textContent = `볼트에서 쓰는 이름 — ${typeLabel(k)}`; box.dataset.known = "1"; }
      else { if (addDraft.type) type.value = addDraft.type; hint.textContent = name.value.trim() ? "새 이름 — 종류를 고르고 Enter" : ""; delete box.dataset.known; }
    };
    const okBtn = el("button", "props-add-ok", "추가");
    okBtn.type = "button";
    const cancel = el("button", "props-add-cancel", "취소");
    cancel.type = "button";
    const existing = new Set(listProps(text).items.map((i) => i.key));
    const submit = async () => {
      const k = name.value.trim();
      if (!k) { name.focus(); return; }
      try { assertKey(k); if (k.startsWith("@")) throw new Error("@ 로 시작하는 이름은 쓸 수 없어요."); }
      catch (e) { say(e.message, "err"); name.focus(); return; }
      if (existing.has(k)) { say(`이미 '${k}' 속성이 있어요.`, "warn"); adding = false; pendingFocus = { key: k, part: "value" }; draw(); return; }
      const t = type.value;
      const known = knownType(k);
      if (known !== t) { try { await saveType(k, t); } catch (e) { say(`종류를 기록하지 못했어요: ${errText(e)}`, "err"); } }
      adding = false;
      addDraft = { name: "", type: null };
      if (PAGE_KEYS.has(k)) say(`'${k}' 는 페이지 설정(아이콘·표지·글꼴…)이라 속성 칸에는 안 보여요.`, "info");
      if (!change((tx) => setProp(tx, k, emptyValue(t)), { key: k, part: "value" })) draw();
    };
    attachSuggest(name, () => {
      const q = name.value.trim().toLowerCase();
      const list = vaultNames().filter((n) => !existing.has(n.name) && (!q || n.name.toLowerCase().includes(q)));
      list.sort((a, b) => (q ? (a.name.toLowerCase().startsWith(q) ? 0 : 1) - (b.name.toLowerCase().startsWith(q) ? 0 : 1) : 0) || b.count - a.count);
      return { items: list.map((n) => ({ label: n.name, detail: `${typeLabel(n.type)}${n.count ? ` · ${n.count}` : ""}`, glyph: typeGlyph(n.type), n })), autoFirst: !!q, pick: (it) => { name.value = it.n.name; sync(); submit(); } };
    });
    name.addEventListener("input", () => { addDraft.name = name.value; sync(); });
    name.addEventListener("keydown", (e) => {
      if (isImeKeyEvent(e)) return;
      if (e.key === "Enter") { e.preventDefault(); if (box.dataset.known || e.ctrlKey) submit(); else if (name.value.trim()) type.focus(); }
      else if (e.key === "Escape") { e.preventDefault(); closeAdd(); }
    });
    type.addEventListener("change", () => { addDraft.type = type.value; });
    type.addEventListener("keydown", (e) => {
      if (isImeKeyEvent(e)) return;
      if (e.key === "Enter") { e.preventDefault(); submit(); }
      else if (e.key === "Escape") { e.preventDefault(); closeAdd(); }
    });
    okBtn.addEventListener("click", submit);
    cancel.addEventListener("click", closeAdd);
    box.append(el("span", "props-glyph", "+"), name, type, okBtn, cancel, hint);
    sync();
    setTimeout(() => { if (alive && name.isConnected) name.focus(); }, 0);
    return box;
  }
  function closeAdd() { adding = false; addDraft = { name: "", type: null }; draw(); }
  async function openAdd() {
    if (!alive) return;
    await loadTypes().catch(() => null);
    adding = true;
    panelOpen = true;
    draw();
    root.scrollIntoView?.({ block: "nearest" });
  }

  // 속성 칸 안 Ctrl+Z·Ctrl+Shift+Z(글 칸에서 글을 고치는 중이면 그 칸의 되돌리기)
  root.addEventListener("keydown", (e) => {
    const mod = e.ctrlKey || e.metaKey;
    if (!mod || e.altKey) return;
    const k = e.key.toLowerCase();
    if (k !== "z" && k !== "y") return;
    const t = e.target;
    if (t && t.matches?.("input[type=text], input:not([type]), .pv-chip-input, .props-name-input, .props-add-name") && t.value) return;
    const isRedo = k === "y" || e.shiftKey;
    if (undoOnce(isRedo ? redo : undo, isRedo ? undo : redo)) { e.preventDefault(); e.stopPropagation(); }
  });

  const offTypes = onTypesChange(() => { if (!root.isConnected) { offTypes(); return; } draw(); });
  loadTypes().then(() => alive && draw(), () => {});
  draw();
  const api = {
    el: root,
    path: o.path,
    update: (t) => update(t),
    openAdd,
    destroy: () => { alive = false; offTypes(); if (current === api) current = null; },
    get text() { return text; },
  };
  current = api;
  return api;
}

/** 지금 노트 속성 칸에 '속성 추가'(Ctrl+;·/ 메뉴·명령 팔레트) — 칸이 없으면 false */
export function propsCommand() {
  if (!current || !current.el.isConnected) {
    propsHost().toast?.("속성은 노트에서 추가해요(원문 보기에서는 YAML 을 직접 고쳐요).", "info");
    return false;
  }
  current.openAdd();
  return true;
}

/** Ctrl+; 단축키(편집기보다 먼저 받는다) */
if (typeof document !== "undefined") document.addEventListener("keydown", (e) => {
  if (!(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey || (e.key !== ";" && e.code !== "Semicolon")) return;
  if (propsHost().busy?.()) return;
  if (!current || !current.el.isConnected) return;
  e.preventDefault();
  e.stopPropagation();
  current.openAdd();
}, true);

setPropsCommand(propsCommand);
