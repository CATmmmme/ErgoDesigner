// 속성 값 제자리 편집기(종류마다) — 노트 속성 칸(panel.js)과 인라인 DB 칸(odbcols.js)이 같이 쓴다.
// 텍스트·링크·숫자는 글 칸(Enter·칸 떠나면 저장, Esc 되돌림), 체크는 상자, 날짜·날짜시각은 날짜 고르기,
// 목록·태그는 칩(Enter 로 더하기, × 로 빼기, 빈 칸 Backspace 로 끝 칩 빼기, 태그 자동 완성), [[ 치면 노트 자동 완성.
// 노트 글은 textContent·value 로만 넣는다.
import { isImeKeyEvent } from "../ime.js";
import { coerce, toInputValue, parseNumber, cleanTag, mismatch } from "./proptypes.js";
import { el } from "../dom.js";


// ---------- 자동 완성 목록(입력 칸 아래 뜨는 작은 목록) ----------
let openList = null;
function closeSuggest() { if (openList) { openList.remove(); openList = null; } }
if (typeof document !== "undefined") document.addEventListener("mousedown", (e) => { if (openList && !openList.contains(e.target)) closeSuggest(); }, true);

/**
 * input 에 자동 완성을 붙인다. source(input) → null(안 띄움) 또는 {items: [{label, detail?, glyph?}], pick(item)}
 * 방향키로 고르고 Enter·Tab 으로 넣는다(목록이 떠 있고 고른 줄이 있을 때만 Enter 를 가로챔).
 */
export function attachSuggest(input, source) {
  let cur = null, active = -1;
  const draw = () => {
    closeSuggest();
    if (document.activeElement !== input) return;
    cur = source(input);
    if (!cur || !cur.items.length) { cur = null; return; }
    active = cur.autoFirst === false ? -1 : 0;
    const box = el("div", "props-suggest");
    box.setAttribute("role", "listbox");
    cur.items.slice(0, 12).forEach((it, i) => {
      const row = el("div", "props-suggest-item" + (i === active ? " is-active" : ""));
      row.setAttribute("role", "option");
      if (it.glyph) row.append(el("span", "props-glyph", it.glyph));
      row.append(el("span", "props-suggest-label", it.label));
      if (it.detail) row.append(el("span", "props-suggest-detail", it.detail));
      row.addEventListener("mousedown", (e) => { e.preventDefault(); const c = cur; closeSuggest(); c.pick(it); });
      box.append(row);
    });
    const r = input.getBoundingClientRect();
    box.style.left = `${Math.round(r.left)}px`;
    box.style.top = `${Math.round(r.bottom + 2)}px`;
    box.style.minWidth = `${Math.round(Math.max(r.width, 160))}px`;
    document.body.append(box);
    openList = box;
  };
  const mark = () => { if (!openList) return; [...openList.children].forEach((c, i) => c.classList.toggle("is-active", i === active)); openList.children[active]?.scrollIntoView?.({ block: "nearest" }); };
  input.addEventListener("input", draw);
  input.addEventListener("focus", () => { if (input.dataset.suggestOnFocus) draw(); });
  input.addEventListener("blur", () => setTimeout(() => { if (document.activeElement !== input) closeSuggest(); }, 0));
  input.addEventListener("keydown", (e) => {
    if (isImeKeyEvent(e) || !openList || !cur) return;
    const n = Math.min(cur.items.length, 12);
    if (e.key === "ArrowDown") { e.preventDefault(); active = (active + 1) % n; mark(); }
    else if (e.key === "ArrowUp") { e.preventDefault(); active = (active - 1 + n) % n; mark(); }
    else if ((e.key === "Enter" || e.key === "Tab") && active >= 0) { e.preventDefault(); e.stopImmediatePropagation(); const c = cur, it = c.items[active]; closeSuggest(); c.pick(it); }
    else if (e.key === "Escape") { e.preventDefault(); e.stopImmediatePropagation(); closeSuggest(); }
  });
  return { refresh: draw, close: closeSuggest };
}

/** 커서 앞 '[[검색어' (닫히지 않은 것) → {from, q} */
function openLinkQuery(input) {
  const at = input.selectionStart ?? input.value.length;
  const before = input.value.slice(0, at);
  const i = before.lastIndexOf("[[");
  if (i < 0 || before.slice(i).includes("]]")) return null;
  return { from: i, q: before.slice(i + 2) };
}
/** [[ 자동 완성 원천(글 칸에 붙임) */
function linkSource(opts, after) {
  return (input) => {
    const m = openLinkQuery(input);
    if (!m || !opts.links) return null;
    const items = opts.links(m.q).slice(0, 12).map((s) => ({ label: s.label, detail: s.detail, glyph: "↗", link: s.link }));
    return { items, pick: (it) => {
      const at = input.selectionStart ?? input.value.length;
      const rest = input.value.slice(at).replace(/^\]\]/u, "");
      input.value = input.value.slice(0, m.from) + `[[${it.link}]]` + rest;
      const pos = m.from + it.link.length + 4;
      input.setSelectionRange?.(pos, pos);
      after?.(input);
    } };
  };
}

export { mismatch };

/**
 * 종류별 값 편집기. opts: {label, onCommit(next) → Promise, tags() → [글], links(q) → [{label, detail, link}],
 *   openLink(target), compact(표 칸이면 true), autofocus}
 * 돌려줌: 요소(.pv) — el.focusEditor() 로 첫 입력 칸에 초점.
 */
export function valueEditor(type, value, opts = {}) {
  const box = buildEditor(type, value, opts);
  if (mismatch(type, value)) {
    // 종류를 바꿔도 값은 그대로 둔다 — 맞지 않으면 경고 표시만(값을 고치면 그때 새 종류 모양으로 저장)
    box.classList.add("is-mismatch");
    const warn = el("span", "pv-warn", "!");
    warn.title = "값 모양이 종류와 달라요 — 값은 그대로 두었어요. 고치면 이 종류로 저장해요";
    warn.setAttribute("role", "img");
    warn.setAttribute("aria-label", "값 모양이 종류와 달라요");
    box.append(warn);
  }
  return box;
}
function buildEditor(type, value, opts) {
  const box = el("div", `pv pv-t-${type}`);
  const label = opts.label || "속성 값";
  // 저장 중 들어온 변경은 마지막 것만 모아 두었다가 이어서 저장(화면값과 저장값이 어긋나지 않게)
  let running = null, pending = null;
  const commit = (next) => {
    pending = { next };
    running ??= (async () => {
      while (pending) {
        const { next: v } = pending; pending = null;
        try { await opts.onCommit?.(v); } catch (e) { opts.onError?.(e); }
      }
      running = null;
    })();
    return running;
  };
  const v = coerce(value, type);
  if (type === "checkbox") {
    const c = el("input", "pv-check");
    c.type = "checkbox";
    c.checked = v === true;
    c.setAttribute("aria-label", label);
    c.addEventListener("change", () => commit(c.checked));
    box.append(c);
    box.focusEditor = () => c.focus();
    return box;
  }
  if (type === "date" || type === "datetime") {
    const d = el("input", "pv-input pv-date");
    d.type = type === "date" ? "date" : "datetime-local";
    d.value = toInputValue(type, value);
    d.setAttribute("aria-label", label);
    d.addEventListener("change", () => { if (d.value || !d.validity?.badInput) commit(d.value ? d.value : null); });
    d.addEventListener("keydown", (e) => { if (e.key === "Enter" && !isImeKeyEvent(e)) { e.preventDefault(); d.blur(); } });
    box.append(d);
    box.focusEditor = () => d.focus();
    return box;
  }
  if (type === "multitext" || type === "tags") {
    const tags = type === "tags";
    let items = Array.isArray(v) ? v.slice() : [];
    const chips = el("div", "pv-chips");
    const input = el("input", "pv-chip-input");
    input.placeholder = items.length ? "" : tags ? "태그 넣기" : "값 넣기";
    input.setAttribute("aria-label", `${label} 더하기`);
    input.spellcheck = false;
    const drawChips = () => {
      for (const c of [...chips.querySelectorAll(".pv-chip")]) c.remove();
      items.forEach((x, i) => {
        const chip = el("span", "pv-chip" + (tags ? " pv-tag" : ""));
        const text = String(x ?? "");
        const link = /^\[\[[^\]]+\]\]$/u.test(text);
        const t = el(link ? "button" : "span", "pv-chip-text" + (link ? " pv-link" : ""), tags ? `#${text}` : text);
        if (link) { t.type = "button"; t.addEventListener("click", () => opts.openLink?.(text.slice(2, -2).split("|")[0])); }
        const x2 = el("button", "pv-chip-x", "×");
        x2.type = "button";
        x2.setAttribute("aria-label", `${text} 빼기`);
        x2.addEventListener("mousedown", (e) => e.preventDefault());
        x2.addEventListener("click", () => { items = items.filter((_, k) => k !== i); drawChips(); commit(items.slice()); });
        chip.append(t, x2);
        chips.insertBefore(chip, input);
      });
      input.placeholder = items.length ? "" : tags ? "태그 넣기" : "값 넣기";
    };
    const add = (raw) => {
      const s = tags ? cleanTag(raw) : String(raw).trim();
      input.value = "";
      if (!s || items.includes(s)) return false;
      items = [...items, s];
      drawChips();
      commit(items.slice());
      return true;
    };
    attachSuggest(input, (inp) => {
      if (!tags) return linkSource(opts, (i) => { add(i.value); })(inp);
      const q = cleanTag(inp.value).toLowerCase();
      if (!q || !opts.tags) return null;
      const list = opts.tags().filter((t) => t.toLowerCase().includes(q) && !items.includes(t)).sort((a, b) => (a.toLowerCase().startsWith(q) ? 0 : 1) - (b.toLowerCase().startsWith(q) ? 0 : 1) || a.localeCompare(b, "ko"));
      return { items: list.map((t) => ({ label: `#${t}`, value: t })), autoFirst: false, pick: (it) => { add(it.value); input.focus(); } };
    });
    input.addEventListener("keydown", (e) => {
      if (isImeKeyEvent(e)) return;
      if (e.key === "Enter") { e.preventDefault(); add(input.value); }
      else if (e.key === "Backspace" && !input.value && items.length) { e.preventDefault(); items = items.slice(0, -1); drawChips(); commit(items.slice()); }
      else if (e.key === "Escape") { input.value = ""; input.blur(); }
    });
    input.addEventListener("blur", () => { if (input.value.trim()) add(input.value); });
    chips.addEventListener("mousedown", (e) => { if (e.target === chips) { e.preventDefault(); input.focus(); } });
    chips.append(input);
    drawChips();
    box.append(chips);
    box.focusEditor = () => input.focus();
    return box;
  }
  // 텍스트·링크·숫자: 한 줄 글 칸
  const input = el("input", "pv-input");
  input.type = "text";
  input.spellcheck = false;
  input.setAttribute("aria-label", label);
  const shown = type === "number" ? (typeof v === "number" ? String(v) : "") : v === null || v === undefined ? "" : String(v);
  input.value = shown;
  input.placeholder = type === "link" ? "[[노트]]" : type === "number" ? "숫자" : "비어 있음";
  if (type === "number") input.inputMode = "decimal";
  let last = input.value; // 입력칸이 정리한 값(한 줄 칸은 줄바꿈을 지움) 기준 — 고치지 않고 떠나면 쓰지 않게
  const save = () => {
    if (input.value === last) return;
    let next;
    try {
      if (type === "number") next = parseNumber(input.value);
      else if (type === "link") next = input.value.trim() ? coerce(input.value.trim(), "link") : null;
      else next = input.value === "" ? null : input.value;
    } catch (e) { opts.onError?.(e); input.value = last; return; }
    last = input.value;
    commit(next);
  };
  if (type !== "number") attachSuggest(input, linkSource(opts));
  input.addEventListener("keydown", (e) => {
    if (isImeKeyEvent(e)) return;
    if (e.key === "Enter") { e.preventDefault(); save(); input.blur(); }
    else if (e.key === "Escape") { e.preventDefault(); input.value = last; input.blur(); }
  });
  input.addEventListener("blur", save);
  box.append(input);
  if (type === "link" && /^\[\[[^\]]+\]\]$/u.test(shown)) {
    const go = el("button", "pv-open", "↗");
    go.type = "button";
    go.title = "노트 열기";
    go.setAttribute("aria-label", "링크한 노트 열기");
    go.addEventListener("click", () => opts.openLink?.(shown.slice(2, -2).split("|")[0]));
    box.append(go);
  }
  box.focusEditor = () => { input.focus(); input.select?.(); };
  return box;
}
