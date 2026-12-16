// 노트 속성 표(인라인 ```odb 블록)에서 원문 고치기 없이 속성 열·값 다루기
// (사용자 2026-10-24 "얘도 원문 고치기로 들어가면 쓰기가 어려우니까. 편하게 추가할 수 있게 해줘").
// - 머리 줄 끝 '+' : 볼트 속성 이름 자동 완성 또는 새 이름+종류 → 열(펜스 columns 에 저장). 노트 머리말은 값을 넣을 때만 바뀐다.
//   같은 창에 '보이는 속성' 체크 목록 — 한 번에 켜고 끄기.
// - 열 머리 메뉴(db/mount.js 메뉴에 덧붙임): 이름 바꾸기(이 표 노트들) · 종류(볼트 공용) · 속성 지우기(확인 창) · 보이는 속성.
// - 칸: 종류별 편집기(editors.js) → 그 노트 머리말에 왕복 보존 저장(propyaml.js).
// - 새 행(새 노트): 보이는 열 키를 빈 값으로 넣는다.
import { isImeKeyEvent } from "../ime.js";
import { setProp, removeProp, renameProp } from "./propyaml.js";
import { PROP_TYPES, typeOf, typeLabel, typeGlyph, emptyValue } from "./proptypes.js";
import { loadTypes, typesNow, saveType, renameType, knownType, vaultNames, vaultTags, propsHost } from "./host.js";
import { valueEditor, attachSuggest } from "./editors.js";
import { readFrontmatter, equalValue } from "../db/frontmatter.js";
import { assertKey } from "../db/yaml.js";
import { selectNotes } from "../db/query.js";
import { mk } from "../dom.js";

import { errText } from "../errtext.js";
let refocus = null; // {path, prop} — 칩·체크를 고친 뒤 다시 그려져도 같은 칸으로

/**
 * 인라인 DB 하나의 속성 고리. o: {doc, wrap, host(DB 고리), spec() → 지금 설정, write(next설정), props() → 열 후보, redraw()}
 * 돌려줌 {addColumn(th), cellEditor(note, prop) → 요소|null, headMenu(pop, prop, item), newRowText(base)}
 */
export function propColumns(o) {
  const { doc, wrap, host } = o;
  const say = (m, kind = "warn") => host.toast?.(m, kind);
  loadTypes().then(() => o.redraw?.(), () => {});
  const tableNotes = () => selectNotes(host.getNotes(), o.spec().source);
  const typeFor = (prop, value) => (Object.hasOwn(typesNow(), prop) ? typeOf(prop, value, typesNow()) : knownType(prop) ?? typeOf(prop, value, {}));
  const checkName = (k) => { assertKey(k); if (k.startsWith("@")) throw new Error("@ 로 시작하는 이름은 쓸 수 없어요."); return k; };

  function popAt(anchor, cls) {
    wrap.querySelector?.(".odb-prop-menu, .props-colpop")?.remove();
    const pop = mk(doc, "div", `odb-pop odb-float ${cls}`);
    const r = anchor.getBoundingClientRect?.(), rr = wrap.getBoundingClientRect?.();
    if (r && rr) { pop.style.left = `${Math.max(0, Math.min(r.left - rr.left, rr.width - 320))}px`; pop.style.top = `${r.bottom - rr.top + 4}px`; }
    pop.addEventListener("keydown", (e) => { if (e.key === "Escape" && !isImeKeyEvent(e) && !e.defaultPrevented) { e.preventDefault(); pop.remove(); anchor.querySelector?.("button")?.focus?.(); } });
    const outside = (e) => { if (!pop.isConnected) { doc.removeEventListener("mousedown", outside, true); return; } if (!pop.contains(e.target) && !e.target.closest?.(".props-suggest")) { pop.remove(); doc.removeEventListener("mousedown", outside, true); } };
    setTimeout(() => doc.addEventListener("mousedown", outside, true), 0);
    wrap.append(pop);
    return pop;
  }

  /** '+' 열 창: 새 속성(이름 자동 완성·종류) + 보이는 속성 체크 목록 */
  function columnPop(anchor, focusList = false) {
    const spec = o.spec();
    const pop = popAt(anchor, "props-colpop");
    pop.setAttribute("role", "dialog");
    pop.setAttribute("aria-label", "속성 열");
    // 새 속성
    pop.append(mk(doc, "div", "props-colpop-title", "속성 열 더하기"));
    const line = mk(doc, "div", "props-colpop-add");
    const name = mk(doc, "input", "props-add-name");
    name.placeholder = "속성 이름";
    name.spellcheck = false;
    name.setAttribute("aria-label", "열로 볼 속성 이름");
    const type = mk(doc, "select", "props-add-type");
    type.setAttribute("aria-label", "속성 종류");
    for (const [t, label] of PROP_TYPES) { const op = mk(doc, "option", "", `${typeGlyph(t)}  ${label}`); op.value = t; type.append(op); }
    const ok = mk(doc, "button", "props-add-ok", "더하기");
    ok.type = "button";
    const hint = mk(doc, "div", "props-add-hint", "");
    let known = null;
    const sync = () => {
      known = knownType(name.value.trim());
      if (known) { type.value = known; hint.textContent = `볼트에서 쓰는 이름 — ${typeLabel(known)}`; }
      else hint.textContent = name.value.trim() ? "새 이름 — 종류를 고르고 Enter" : "";
    };
    const add = async (k = name.value.trim()) => {
      if (!k) { name.focus(); return; }
      try { checkName(k); } catch (e) { say(e.message, "err"); return; }
      if (spec.columns.includes(k)) { say(`'${k}' 열은 이미 보여요.`, "info"); pop.remove(); return; }
      if (knownType(k) !== type.value) { try { await saveType(k, type.value); } catch (e) { say(`종류를 기록하지 못했어요: ${errText(e)}`, "err"); } }
      pop.remove();
      o.write({ ...spec, columns: [...spec.columns, k] });
    };
    attachSuggest(name, () => {
      const q = name.value.trim().toLowerCase();
      const seen = new Map(vaultNames().map((n) => [n.name, n]));
      for (const p of o.props()) if (!p.startsWith("@") && !seen.has(p)) seen.set(p, { name: p, count: 0, type: typeFor(p, null) });
      const list = [...seen.values()].filter((n) => !spec.columns.includes(n.name) && (!q || n.name.toLowerCase().includes(q)));
      list.sort((a, b) => (q ? (a.name.toLowerCase().startsWith(q) ? 0 : 1) - (b.name.toLowerCase().startsWith(q) ? 0 : 1) : 0) || b.count - a.count || a.name.localeCompare(b.name, "ko"));
      return { items: list.map((n) => ({ label: n.name, detail: `${typeLabel(n.type)}${n.count ? ` · ${n.count}` : ""}`, glyph: typeGlyph(n.type), n })), autoFirst: !!q, pick: (it) => { name.value = it.n.name; sync(); add(it.n.name); } };
    });
    name.addEventListener("input", sync);
    name.addEventListener("keydown", (e) => {
      if (isImeKeyEvent(e)) return;
      if (e.key === "Enter") { e.preventDefault(); if (known || e.ctrlKey) add(); else if (name.value.trim()) type.focus(); }
    });
    type.addEventListener("keydown", (e) => { if (e.key === "Enter") { e.preventDefault(); add(); } });
    ok.addEventListener("click", () => add());
    line.append(name, type, ok);
    pop.append(line, hint);
    // 보이는 속성
    pop.append(mk(doc, "div", "props-colpop-title", "보이는 속성"));
    const list = mk(doc, "div", "props-vis");
    list.setAttribute("role", "group");
    list.setAttribute("aria-label", "보이는 속성");
    const all = [...new Set([...spec.columns.filter((c) => c !== "@name"), ...o.props().filter((p) => !p.startsWith("@"))])];
    const checks = new Map();
    for (const p of all) {
      const lab = mk(doc, "label", "props-vis-item");
      const c = mk(doc, "input");
      c.type = "checkbox";
      c.checked = spec.columns.includes(p);
      checks.set(p, c);
      lab.append(c, mk(doc, "span", "props-glyph", typeGlyph(typeFor(p, null))), mk(doc, "span", "", p));
      list.append(lab);
    }
    if (!all.length) list.append(mk(doc, "div", "props-add-hint", "아직 이 표 노트들에 속성이 없어요. 위에서 이름을 넣어 더해요."));
    const apply = mk(doc, "button", "props-add-ok", "적용");
    apply.type = "button";
    apply.addEventListener("click", () => {
      const on = (p) => checks.get(p)?.checked;
      const cols = spec.columns.filter((c) => c.startsWith("@") || on(c));
      for (const p of all) if (on(p) && !cols.includes(p)) cols.push(p);
      pop.remove();
      if (cols.join("\u0000") !== spec.columns.join("\u0000")) o.write({ ...spec, columns: cols });
    });
    const foot = mk(doc, "div", "props-colpop-foot");
    const close = mk(doc, "button", "props-add-cancel", "닫기");
    close.type = "button";
    close.addEventListener("click", () => pop.remove());
    foot.append(apply, close);
    pop.append(list, foot);
    sync();
    setTimeout(() => (focusList ? list.querySelector("input") ?? apply : name).focus(), 0);
    return pop;
  }

  function addColumn(th) {
    const b = mk(doc, "button", "odb-add-col-btn props-addcol", "+");
    b.type = "button";
    b.title = "속성 열 더하기·보이는 속성";
    b.setAttribute("aria-label", "속성 열 더하기");
    b.addEventListener("click", () => loadTypes().catch(() => null).then(() => columnPop(th)));
    th.append(b);
  }

  /** 이 표 노트들 각각 고치기(fn(text) → 새 글) — 바뀐 수 */
  async function eachNote(prop, fn) {
    let n = 0;
    for (const note of tableNotes()) {
      if (!Object.hasOwn(note.frontmatter ?? {}, prop)) continue;
      const text = await host.readText(note.path);
      const out = fn(text);
      if (out !== text) { await host.writeNote(note.path, out); n++; }
    }
    return n;
  }
  const countWith = (prop) => tableNotes().filter((n) => Object.hasOwn(n.frontmatter ?? {}, prop)).length;

  function renamePop(th, prop) {
    const pop = popAt(th, "props-colpop");
    pop.append(mk(doc, "div", "props-colpop-title", `'${prop}' 이름 바꾸기`));
    const input = mk(doc, "input", "props-add-name");
    input.value = prop;
    input.setAttribute("aria-label", `${prop} 새 이름`);
    const n = countWith(prop);
    const note = mk(doc, "div", "props-add-hint", n ? `이 표 노트 ${n}개의 머리말 키도 바뀌어요.` : "이 표 열 이름만 바뀌어요(값 있는 노트 없음).");
    const ok = mk(doc, "button", "props-add-ok", "바꾸기");
    ok.type = "button";
    const go = async () => {
      const to = input.value.trim();
      if (!to || to === prop) { pop.remove(); return; }
      try { checkName(to); } catch (e) { say(e.message, "err"); return; }
      pop.remove();
      try {
        const done = await eachNote(prop, (t) => renameProp(t, prop, to));
        if (Object.hasOwn(typesNow(), prop) && !Object.hasOwn(typesNow(), to)) await renameType(prop, to).catch(() => {});
        const spec = o.spec();
        const widths = { ...spec.widths };
        if (Object.hasOwn(widths, prop)) { widths[to] = widths[prop]; delete widths[prop]; }
        const ren = (s) => (s.prop === prop ? { ...s, prop: to } : s);
        const one = (k) => (spec[k] === prop ? { [k]: to } : {}); // group·date·cover 도 같은 속성이면 따라 바꾼다
        o.write({ ...spec, columns: spec.columns.map((c) => (c === prop ? to : c)), widths, sort: spec.sort.map(ren), filter: (spec.filter ?? []).map(ren), ...one("group"), ...one("date"), ...one("cover") });
        say(done ? `노트 ${done}개에서 '${prop}' → '${to}'` : `열 이름을 '${to}' 로 바꿨어요.`, "info");
      } catch (e) { say(`이름을 바꾸지 못했어요: ${errText(e)}`, "err"); }
    };
    input.addEventListener("keydown", (e) => { if (isImeKeyEvent(e)) return; if (e.key === "Enter") { e.preventDefault(); go(); } });
    ok.addEventListener("click", go);
    const line = mk(doc, "div", "props-colpop-add");
    line.append(input, ok);
    pop.append(line, note);
    setTimeout(() => { input.focus(); input.select(); }, 0);
  }

  /** db/mount.js 열 머리 메뉴에 덧붙임 — item(label, fn) 은 메뉴 단추 만들기 */
  function headMenu(pop, prop, item, th) {
    if (prop.startsWith("@")) { pop.append(item("⊞ 보이는 속성…", () => columnPop(th, true))); return; }
    const cur = typeFor(prop, tableNotes().find((n) => Object.hasOwn(n.frontmatter ?? {}, prop))?.frontmatter[prop]);
    pop.append(item("✎ 이름 바꾸기…", () => renamePop(th, prop)));
    const sub = mk(doc, "div", "props-menu-types");
    sub.append(mk(doc, "div", "props-colpop-title", "종류(볼트 공용)"));
    for (const [t, label] of PROP_TYPES) {
      const b = item(`${t === cur ? "✓" : "  "} ${typeGlyph(t)} ${label}`, async () => {
        try { await saveType(prop, t); o.redraw?.(); } catch (e) { say(`종류를 기록하지 못했어요: ${errText(e)}`, "err"); }
      });
      if (t === cur) b.setAttribute("aria-current", "true");
      sub.append(b);
    }
    pop.append(sub, item("⊞ 보이는 속성…", () => columnPop(th, true)));
    const n = countWith(prop);
    const del = item(n ? `✕ 속성 지우기(노트 ${n}개)…` : "✕ 속성 지우기…", async () => {
      const ok = await host.confirm?.("속성 지우기", n ? `이 표 노트 ${n}개의 머리말에서 '${prop}' 키와 값을 지우고 열을 뺍니다.` : `'${prop}' 열을 뺍니다(값 있는 노트 없음).`, "지우기");
      if (!ok) return;
      try {
        const done = await eachNote(prop, (t) => removeProp(t, prop));
        const spec = o.spec();
        o.write({ ...spec, columns: spec.columns.filter((c) => c !== prop) });
        say(done ? `노트 ${done}개에서 '${prop}' 를 지웠어요.` : `'${prop}' 열을 뺐어요.`, "info");
      } catch (e) { say(`지우지 못했어요: ${errText(e)}`, "err"); }
    });
    del.classList.add("is-danger");
    pop.append(del);
  }

  /** 칸 편집기(폴더 DB 종류가 정해진 칸·@ 칸·원문 확인 칸은 null → 기존 칸) */
  function cellEditor(note, prop) {
    if (prop.startsWith("@") || note.error || note.unsupported?.[prop]) return null;
    const value = note.frontmatter?.[prop];
    const type = typeFor(prop, value);
    // 글·숫자 칸은 표의 기존 칸(눌러 고치기, Tab·Enter 로 옆·아래 칸 이어 고치기)을 그대로 쓴다
    // (값이 없는 칸은 기존 칸이 고치지 못하므로 여기 편집기로)
    if ((type === "text" || type === "number") && value !== undefined && value !== null) return null;
    const box = mk(doc, "span", "odb-cell props-cell");
    box.dataset.path = note.path;
    box.dataset.prop = prop;
    const name = String(note.path).replace(/^.*\//u, "").replace(/\.md$/iu, "");
    const ed = valueEditor(type, value, {
      label: `${name} · ${prop}`,
      tags: () => vaultTags(),
      links: (q) => propsHost().suggestNotes?.(q) ?? [],
      openLink: (t) => propsHost().openLink?.(t, note.path),
      onError: (e) => say(e.message || String(e), "err"),
      onCommit: async (next) => {
        const text = await host.readText(note.path);
        let cur;
        try { const fm = readFrontmatter(text); cur = Object.hasOwn(fm.data, prop) ? fm.data[prop] : undefined; }
        catch (e) { say(`'${name}' 머리말을 읽지 못했어요: ${errText(e)}`, "err"); return; }
        if (!equalValue(cur ?? null, value ?? null)) { say(`'${name}' 의 '${prop}' 가 그 사이 바뀌었어요. 새로 보여 드려요.`, "warn"); o.redraw?.(); return; }
        if ((next === null || (Array.isArray(next) && !next.length)) && cur === undefined) return; // 빈 값은 키를 만들지 않음
        const out = setProp(text, prop, next);
        if (out === text) return;
        if (box.contains(doc.activeElement) && type !== "text" && type !== "number" && type !== "link") refocus = { path: note.path, prop };
        await host.writeNote(note.path, out);
      },
    });
    box.append(ed);
    if (refocus && refocus.path === note.path && refocus.prop === prop) {
      refocus = null;
      // 다시 그리기로 초점을 잃었을 때만 — 그리기가 미뤄져(views.js 편집 중) 사용자가 다른 칸으로 옮긴 뒤 그려지면 초점을 빼앗지 않는다
      const lost = () => { const a = doc.activeElement; return !a || a === doc.body || !a.isConnected; };
      setTimeout(() => { if (box.isConnected && lost()) ed.focusEditor?.(); }, 0);
    }
    return box;
  }

  /** 새 행(새 노트) 글: 보이는 열 키를 빈 값으로 */
  function newRowText(base) {
    let text = base;
    for (const c of o.spec().columns) {
      if (c.startsWith("@")) continue;
      try { if (!Object.hasOwn(readFrontmatter(text).data, c)) text = setProp(text, c, emptyValue(typeFor(c, null))); } catch { /* 이름이 YAML 키로 못 쓰면 건너뜀 */ }
    }
    return text;
  }

  return { addColumn, cellEditor, headMenu, newRowText };
}
