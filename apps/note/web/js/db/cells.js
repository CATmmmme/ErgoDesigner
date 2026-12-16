// 속성 종류별 칸(3차 C, 결정 14): 보이기·고치기. 노트 글은 모두 textContent 로만 넣는다(HTML 파싱 없음).
// ctx(views.js 가 만듦): doc, save(note, prop, next, previous), redraw(focus), alive(), announce(msg, err), editors(Set), flush(),
//   schema(Map), openNote(path), resolveLink(target, fromPath), candidates(def) → [{path, name}], addOption(prop, name)
import { isImeKeyEvent } from "../ime.js";
import { getProperty, displayValue, isEmpty } from './query.js';
import { parseLinkList, parseDateValue, formatDateValue, coerceValue, safeUrl, computedError, COLORS, autoColor, STATUS_GROUPS, COMPUTED } from './props.js';
import { equalValue } from './frontmatter.js';
import { el, btn } from './dom.js';

import { errText } from "../errtext.js";
const colorOf = (def, name) => {
  const o = def?.options?.find((x) => x.name === name);
  const c = o?.color ?? autoColor(name);
  return COLORS.includes(c) ? c : 'default';
};
/** 색 꼬리표 하나 */
export function tag(doc, text, color) {
  const t = el(doc, 'span', text, `odb-tag odb-c-${COLORS.includes(color) ? color : 'default'}`);
  return t;
}

/** 칸 하나. 종류가 글이거나 정의가 없으면 null(기존 글 칸을 쓴다). */
export function typedCell(note, prop, def, ctx) {
  if (!def || def.type === 'text') return null;
  const doc = ctx.doc;
  const host = el(doc, 'span', undefined, `odb-cell odb-t-${def.type}`);
  const value = getProperty(note, prop);
  const unsupported = note.error || note.unsupported?.[prop];
  if (unsupported && !COMPUTED.has(def.type)) {
    host.append(el(doc, 'span', '원문 확인 필요', 'odb-value'));
    host.title = String(unsupported);
    return host;
  }
  const writable = !!ctx.onEdit && !COMPUTED.has(def.type);
  const save = async (next) => {
    if (equalValue(value, next) || isEmpty(value) && isEmpty(next)) return true;
    host.setAttribute('aria-busy', 'true');
    try {
      await ctx.save(note, prop, next, value);
      if (ctx.alive()) ctx.redraw({ path: note.path, prop });
      return true;
    } catch (e) { if (ctx.alive()) ctx.announce(`저장하지 못했어요: ${errText(e)}`, true); return false; }
    finally { host.removeAttribute('aria-busy'); }
  };
  const mark = (n) => { n.dataset.path = note.path; n.dataset.prop = prop; return n; };
  const name = displayValue(getProperty(note, '@name'));

  switch (def.type) {
    case 'checkbox': {
      const box = mark(el(doc, 'input', undefined, 'odb-check'));
      box.type = 'checkbox';
      box.checked = value === true;
      box.disabled = !writable;
      box.setAttribute('aria-label', `${name} · ${prop}`);
      box.addEventListener('change', async () => { box.disabled = true; const ok = await save(box.checked); if (!ok) box.checked = !box.checked; box.disabled = !writable; });
      host.append(box);
      return host;
    }
    case 'select': case 'status': case 'multi': {
      const list = def.type === 'multi' ? (Array.isArray(value) ? value : isEmpty(value) ? [] : [value]).map(String) : isEmpty(value) ? [] : [displayValue(value)];
      const shown = el(doc, 'span', undefined, 'odb-tags');
      for (const v of list) shown.append(tag(doc, v, colorOf(def, v)));
      if (!writable) { host.append(list.length ? shown : el(doc, 'span', '—', 'odb-value')); return host; }
      const open = mark(btn(doc, '', () => pick(), `${name} · ${prop} 고르기`, 'odb-button odb-pick'));
      if (list.length) open.append(shown); else open.textContent = '비어 있음';
      host.append(open);
      function pick() {
        if (host.querySelector?.('.odb-pop')) return;
        ctx.editors.add(host);
        const pop = el(doc, 'div', undefined, 'odb-pop');
        pop.setAttribute('role', 'dialog');
        pop.setAttribute('aria-label', `${prop} 고르기`);
        const chosen = new Set(list);
        const input = el(doc, 'input', undefined, 'odb-input');
        input.type = 'text';
        input.placeholder = '찾기 또는 새 옵션';
        input.setAttribute('aria-label', '옵션 찾기·새로 만들기');
        const items = el(doc, 'div', undefined, 'odb-pop-list');
        const close = () => { pop.remove(); ctx.editors.delete(host); ctx.flush(); open.focus?.(); };
        const commit = async (next) => {
          const ok = await save(def.type === 'multi' ? [...next] : next[0] ?? null);
          if (ok) close();
        };
        const choose = (opt) => {
          if (def.type === 'multi') { if (chosen.has(opt)) chosen.delete(opt); else chosen.add(opt); draw(); }
          else commit(chosen.has(opt) ? [] : [opt]);
        };
        const draw = () => {
          items.replaceChildren();
          const q = input.value.trim().toLocaleLowerCase('ko');
          const options = [...(def.options ?? []).map((o) => o.name), ...list.filter((v) => !(def.options ?? []).some((o) => o.name === v))];
          const groups = def.type === 'status' ? STATUS_GROUPS : [[null, null]];
          for (const [g, label] of groups) {
            const inGroup = options.filter((o) => g === null || ((def.options ?? []).find((x) => x.name === o)?.group ?? 'todo') === g);
            if (label) items.append(el(doc, 'div', label, 'odb-pop-head'));
            for (const o of inGroup.filter((o) => !q || o.toLocaleLowerCase('ko').includes(q))) {
              const row = btn(doc, '', () => choose(o), `${o}${chosen.has(o) ? ' (골라 둠)' : ''}`, 'odb-pop-item');
              row.setAttribute('aria-pressed', String(chosen.has(o)));
              row.append(tag(doc, o, colorOf(def, o)));
              items.append(row);
            }
          }
          const raw = input.value.trim();
          if (raw && !options.includes(raw) && !/[\r\n]/u.test(raw)) {
            items.append(btn(doc, `+ 새 옵션 '${raw}'`, async () => { await ctx.addOption?.(prop, raw); choose(raw); input.value = ''; draw(); }, undefined, 'odb-pop-item odb-pop-new'));
          }
        };
        input.addEventListener('input', draw);
        input.addEventListener('keydown', (e) => {
          if (isImeKeyEvent(e)) return;
          if (e.key === 'Escape') { e.preventDefault(); close(); }
          if (e.key === 'Enter') { e.preventDefault(); const first = items.querySelector?.('.odb-pop-item'); first?.click(); }
        });
        const foot = el(doc, 'div', undefined, 'odb-pop-foot');
        if (def.type === 'multi') foot.append(btn(doc, '적용', () => commit([...chosen])));
        if (list.length) foot.append(btn(doc, '비우기', () => commit([])));
        foot.append(btn(doc, '닫기', close));
        pop.append(input, items, foot);
        host.append(pop);
        draw();
        input.focus();
      }
      return host;
    }
    case 'date': {
      const d = parseDateValue(value);
      const label = d ? d.end ? `${d.start} → ${d.end}` : d.start : isEmpty(value) ? '' : displayValue(value);
      if (!writable) { host.append(el(doc, 'span', label || '—', 'odb-value')); return host; }
      const open = mark(btn(doc, label || '비어 있음', () => edit(), `${name} · ${prop} 날짜 고르기`));
      host.append(open);
      function edit() {
        ctx.editors.add(host);
        const a = el(doc, 'input', undefined, 'odb-input'); a.type = 'date'; a.value = d?.start ?? ''; a.setAttribute('aria-label', '시작 날짜');
        const hasEnd = el(doc, 'input'); hasEnd.type = 'checkbox'; hasEnd.checked = !!d?.end; hasEnd.setAttribute('aria-label', '끝 날짜 쓰기');
        const endLabel = el(doc, 'label', '끝 날짜', 'odb-inline'); endLabel.prepend?.(hasEnd);
        const b = el(doc, 'input', undefined, 'odb-input'); b.type = 'date'; b.value = d?.end ?? ''; b.disabled = !hasEnd.checked; b.setAttribute('aria-label', '끝 날짜');
        hasEnd.addEventListener('change', () => { b.disabled = !hasEnd.checked; });
        const error = el(doc, 'span', '', 'odb-error'); error.setAttribute('role', 'alert');
        const close = () => { host.replaceChildren(open); ctx.editors.delete(host); ctx.flush(); };
        const ok = btn(doc, '저장', async () => {
          let next;
          try { next = formatDateValue(a.value, hasEnd.checked ? b.value : null, value); } catch (e) { error.textContent = e.message; return; }
          if (await save(next)) close();
        });
        const clear = btn(doc, '비우기', async () => { if (await save(null)) close(); });
        const pop = el(doc, 'div', undefined, 'odb-pop');
        pop.append(a, endLabel, b, ok, clear, btn(doc, '취소', close), error);
        a.addEventListener('keydown', (e) => { if (isImeKeyEvent(e)) return; if (e.key === 'Escape') close(); if (e.key === 'Enter') ok.click(); });
        host.replaceChildren(pop);
        a.focus();
      }
      return host;
    }
    case 'url': {
      const s = isEmpty(value) ? '' : displayValue(value);
      const safe = safeUrl(s);
      if (safe) {
        const a = el(doc, 'a', s, 'odb-url');
        a.href = safe; a.target = '_blank'; a.rel = 'noopener noreferrer';
        host.append(a);
      } else if (s) host.append(el(doc, 'span', s, 'odb-value'));
      if (writable) host.append(lineEditor(s ? '고치기' : '비어 있음', s, (t) => coerceValue('url', t.trim())));
      return host;
    }
    case 'number': {
      const s = typeof value === 'number' ? value.toLocaleString('ko-KR', { maximumFractionDigits: 10 }) : isEmpty(value) ? '' : displayValue(value);
      if (!writable) { host.append(el(doc, 'span', s || '—', 'odb-value odb-num')); return host; }
      host.append(lineEditor(s || '비어 있음', typeof value === 'number' ? String(value) : s, (t) => coerceValue('number', t)));
      return host;
    }
    case 'relation': case 'file': {
      const targets = parseLinkList(value);
      const chips = el(doc, 'span', undefined, 'odb-tags');
      for (const t of targets) {
        const path = ctx.resolveLink?.(t, note.path) ?? null;
        const chip = btn(doc, t, () => { if (path) ctx.openNote?.(path); }, path ? `${t} 열기` : `${t}(없는 노트)`, `odb-link${path ? '' : ' odb-missing'}`);
        chips.append(chip);
      }
      host.append(targets.length ? chips : el(doc, 'span', writable ? '' : '—', 'odb-value'));
      if (!writable) return host;
      if (def.type === 'file') {
        // 쉼표가 든 이름은 [[…]] 로 감싸 보이고, 나눌 때도 [[…]] 안의 쉼표는 이름으로 둔다(저장 형식은 그대로)
        const shown = targets.map((x) => (x.includes(',') ? `[[${x}]]` : x)).join(', ');
        const split = (t) => (t.match(/\s*\[\[[^\]]*\]\]|[^,]+/g) ?? []).map((x) => x.trim().replace(/^\[\[([^\]]*)\]\]$/, '$1').trim()).filter(Boolean);
        host.append(lineEditor(targets.length ? '고치기' : '비어 있음', shown, (t) => coerceValue('file', split(t))));
        return host;
      }
      const add = mark(btn(doc, targets.length ? '+' : '+ 연결', () => pickRelation(), `${name} · ${prop} 관계 고르기`, 'odb-button odb-pick'));
      host.append(add);
      function pickRelation() {
        if (host.querySelector?.('.odb-pop')) return;
        ctx.editors.add(host);
        const chosen = new Set(targets);
        const pop = el(doc, 'div', undefined, 'odb-pop');
        pop.setAttribute('role', 'dialog');
        pop.setAttribute('aria-label', `${prop} 연결 고르기`);
        const input = el(doc, 'input', undefined, 'odb-input');
        input.type = 'text'; input.placeholder = '노트 찾기'; input.setAttribute('aria-label', '연결할 노트 찾기');
        const items = el(doc, 'div', undefined, 'odb-pop-list');
        const all = ctx.candidates?.(def) ?? [];
        const close = () => { pop.remove(); ctx.editors.delete(host); ctx.flush(); };
        const draw = () => {
          items.replaceChildren();
          const q = input.value.trim().toLocaleLowerCase('ko');
          const hits = all.filter((c) => !q || c.name.toLocaleLowerCase('ko').includes(q)).slice(0, 50);
          for (const c of hits) {
            const row = btn(doc, '', () => { if (chosen.has(c.name)) chosen.delete(c.name); else chosen.add(c.name); draw(); }, c.name, 'odb-pop-item');
            row.setAttribute('aria-pressed', String(chosen.has(c.name)));
            row.append(el(doc, 'span', chosen.has(c.name) ? '✓ ' : '', 'odb-mark'), el(doc, 'span', c.name));
            items.append(row);
          }
          if (!hits.length) items.append(el(doc, 'p', all.length ? '맞는 노트가 없어요.' : '관계 속성의 대상 폴더를 머리 메뉴에서 골라 주세요.', 'odb-empty'));
        };
        input.addEventListener('input', draw);
        input.addEventListener('keydown', (e) => { if (isImeKeyEvent(e)) return; if (e.key === 'Escape') { e.preventDefault(); close(); } });
        const foot = el(doc, 'div', undefined, 'odb-pop-foot');
        const error = el(doc, 'span', '', 'odb-error');
        foot.append(btn(doc, '적용', async () => {
          let next;
          try { next = coerceValue('relation', [...chosen]); } catch (e) { error.textContent = e.message; return; }
          if (await save(next)) close();
        }), btn(doc, '닫기', close), error);
        pop.append(input, items, foot);
        host.append(pop);
        draw();
        input.focus();
      }
      return host;
    }
    case 'formula': case 'rollup': case 'created': case 'edited': {
      const err = computedError(note, prop);
      const s = isEmpty(value) ? '' : typeof value === 'boolean' ? (value ? '✓' : '✗') : typeof value === 'number' ? value.toLocaleString('ko-KR', { maximumFractionDigits: 10 }) : displayValue(value);
      const v = el(doc, 'span', s || '—', `odb-value odb-computed${err ? ' odb-error' : ''}`);
      if (err) v.title = err;
      host.append(v);
      return host;
    }
  }
  return null;

  // 한 줄 입력(숫자·URL·파일)
  function lineEditor(label, initial, parse) {
    const b = mark(btn(doc, label, () => edit(), `${name} · ${prop} 고치기`));
    function edit() {
      ctx.editors.add(host);
      const input = el(doc, 'input', undefined, 'odb-input');
      input.type = 'text'; input.value = initial; input.setAttribute('aria-label', `${prop} 새 값`);
      const error = el(doc, 'span', '', 'odb-error'); error.setAttribute('role', 'alert');
      const before = [...host.children];
      const close = () => { host.replaceChildren(...before); ctx.editors.delete(host); ctx.flush(); };
      const ok = btn(doc, '저장', async () => {
        let next;
        try { next = parse(input.value); } catch (e) { error.textContent = e.message; return; }
        if (await save(next)) { ctx.editors.delete(host); ctx.flush(); }
      });
      input.addEventListener('keydown', (e) => {
        if (isImeKeyEvent(e)) return;
        if (e.key === 'Escape') { e.preventDefault(); close(); }
        if (e.key === 'Enter') { e.preventDefault(); ok.click(); }
      });
      host.replaceChildren(input, ok, btn(doc, '취소', close), error);
      input.focus(); input.select?.();
    }
    return b;
  }
}
