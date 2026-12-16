// 구성 반응 D·숫자 끌기 B-1: docs/design-plan.md §8.7. 계산·저장·새 문서 키는 없다.
// View.defines/reads만 색인한다. 원문 토큰은 조작 위치를 찾는 데만 쓰며 식을 평가하지 않는다.
(function (root) {
  'use strict';
  // [AI 제안] 가로 8 CSS 픽셀 = 가수 마지막 소수 자리 1단계(정수는 1).
  // 화살표 네 방향은 ±1단계, 누르는 동안 미리 보기, keyup 확정. Esc·포인터 취소는 버림.
  const PIXELS_PER_STEP = 8;
  const NAME = '[\\p{ID_Start}](?:_\\{[^}]*\\}|[\\p{ID_Continue}′])*';
  function tokens(source) {
    const out = [];
    // 문법 출처: crates/pad-parse/grammar.md §11 lexer(number·exp·ident), §1 리터럴 첨자.
    const re = new RegExp('"(?:\\\\.|[^"\\\\])*"|0[xX][\\da-fA-F]+|0[bB][01]+|0[oO][0-7]+|' + NAME + '|(?:\\d+(?:\\.\\d+)?|(?<!\\.)\\.\\d+)(?:[eE][+-]?\\d+)?', 'gu');
    for (const m of source.matchAll(re)) {
      let start = m.index, text = m[0], kind = /^[\d.]/u.test(text) ? 'number' : /^"/u.test(text) ? 'plain' : 'name';
      if (/^0[xbo]/i.test(text)) kind = 'plain';
      // 단항 부호만 숫자에 붙인다. 이항 a-2의 '-'는 바꾸지 않는다.
      if (kind === 'number' && source[start - 1] === '-' && /(?:^|[:=≡(+*/^,\[<>-])\s*$/u.test(source.slice(0, start - 1))) {
        start--; text = '-' + text;
      }
      out.push({ start, end: m.index + m[0].length, text, kind });
    }
    return out;
  }
  function shiftNumber(text, steps) {
    if (!Number.isSafeInteger(steps) || steps === 0) return text;
    const m = /^(-?)(\d*)(?:\.(\d+))?([eE][+-]?\d+)?$/.exec(text);
    if (!m || (!m[2] && !m[3])) return text;
    // 편집 자릿수 연산: 가수를 정수 문자열로 옮겨 BigInt로 증감한다. 이진 부동소수 반올림은 안 한다.
    // 출처: 위 B-1 원문 글자 치환 계약. 단계는 위 [AI 제안], 공학 계산식이 아니다.
    const places = (m[3] || '').length;
    const n = BigInt((m[1] || '') + (m[2] || '0') + (m[3] || '')) + BigInt(steps);
    let digits = (n < 0n ? -n : n).toString().padStart(places + 1, '0');
    if (places) digits = digits.slice(0, -places) + '.' + digits.slice(-places);
    if (!m[2] && digits.startsWith('0.')) digits = digits.slice(1);
    const result = (n < 0n ? '-' : '') + digits + (m[4] || '');
    return Number.isFinite(Number(result)) ? result : text;
  }
  function relationIndex(views) {
    const index = new Map();
    for (const view of views) for (const key of ['defines', 'reads']) for (const name of view[key] || []) {
      if (!index.has(name)) index.set(name, new Map());
      const ids = index.get(name), prev = ids.get(view.id);
      ids.set(view.id, prev && prev !== key ? 'both' : key);
    }
    return index;
  }
  const label = { defines:'◆ 정의', reads:'↗ 사용', both:'◆ 정의 · ↗ 사용' };
  function create({ document, host, getDoc, canAdjust, apply, say }) {
    let index = new Map(), selected = null, marked = new Set(), active = null;
    const panels = new WeakMap();
    const element = (tag, cls, text) => {
      const e = document.createElement(tag); e.className = cls;
      if (text !== undefined) e.textContent = text;
      return e;
    };
    function unmark() {
      for (const row of marked) { delete row.el.dataset.relation; delete row.el.dataset.relationLabel; }
      marked = new Set();
      delete host.dataset.reacting;
    }
    function highlight(name) {
      if (selected === name) return;
      unmark(); selected = name;
      const related = index.get(name);
      if (!related?.size) return;
      host.dataset.reacting = 'true';
      for (const [id, role] of related) {
        const row = getDoc()?.rows.get(id);
        if (!row) continue;
        row.el.dataset.relation = role;
        row.el.dataset.relationLabel = `${name}: ${label[role]}`;
        marked.add(row);
      }
    }
    function clear() { selected = null; unmark(); cancel(); }
    function valid(a) {
      const doc = getDoc();
      return doc === a.doc && doc?.id === a.docId && doc.rows.get(a.row.view.id) === a.row && a.row.view.source === a.source && a.row.view.editable !== false;
    }
    function cancel() {
      const a = active; active = null;
      if (!a) return;
      a.token.textContent = a.part.text;
      a.token.setAttribute('aria-valuetext', a.part.text);
      a.token.setAttribute('aria-valuenow', Number(a.part.text));
      delete a.token.dataset.preview;
      panels.get(a.row).status.textContent = '';
      if (a.pointerId !== undefined && a.token.hasPointerCapture?.(a.pointerId)) a.token.releasePointerCapture(a.pointerId);
    }
    function start(row, token, part, mode, event) {
      if (active) cancel();
      if (row.view.editable === false || panels.get(row)?.busy || !canAdjust(row)) return false;
      const doc = getDoc();
      if (!doc || doc.rows.get(row.view.id) !== row) return false;
      active = { row, token, part, mode, doc, docId:doc.id, source:row.view.source, steps:0, x:event.clientX, pointerId:mode === 'pointer' ? event.pointerId : undefined };
      return true;
    }
    function preview(steps) {
      const a = active;
      if (!a || !valid(a)) return cancel();
      a.steps = steps;
      const value = shiftNumber(a.part.text, steps);
      a.token.textContent = value;
      a.token.setAttribute('aria-valuetext', value);
      a.token.setAttribute('aria-valuenow', Number(value));
      a.token.dataset.preview = 'true';
      panels.get(a.row).status.textContent = `미리 보기 ${value} · ${a.mode === 'pointer' ? '놓으면' : '키를 떼면'} 확정 · Esc 취소`;
    }
    async function finish() {
      const a = active;
      if (!a) return;
      const value = a.token.textContent;
      const ok = valid(a);
      cancel();
      if (!ok || value === a.part.text) return;
      const source = a.source.slice(0, a.part.start) + value + a.source.slice(a.part.end);
      // 기존 직렬 편집 경로로 딱 한 번. 실패 시 View·원문을 그대로 두고 이유를 알린다.
      const panel = panels.get(a.row);
      panel.busy = true;
      try {
        const done = await apply({ op:'set_source', region:a.row.view.id, source });
        panel.status.textContent = done ? '숫자 변경 확정' : '숫자 변경 실패 · 다시 조절할 수 있습니다';
      } catch (e) { say(String(e), true); }
      finally { panel.busy = false; }
    }
    function attach(row) {
      if (row.materialized === false || !row.body) return;
      if (active?.row === row && !valid(active)) cancel();
      let panel = panels.get(row);
      if (!panel || panel.body !== row.body) {
        const box = element('div', 'reaction-line'), expression = element('div', 'reaction-expression'), status = element('span', 'reaction-status');
        status.setAttribute('role', 'status'); status.setAttribute('aria-live', 'polite');
        box.setAttribute('aria-label', '이름 관계·숫자 조절');
        box.append(expression, status); row.body.append(box);
        panel = { box, expression, status, body:row.body, signature:null, busy:false };
        panels.set(row, panel);
      } else if (row.body.contains && !row.body.contains(panel.box)) row.body.append(panel.box);
      const view = row.view, names = new Set([...(view.defines || []), ...(view.reads || [])]);
      const source = view.kind === 'math' ? view.source : [...names].join('  ');
      const signature = JSON.stringify([source, [...names], view.editable]);
      if (panel.signature === signature) return;
      panel.signature = signature;
      const parts = tokens(source || ''), children = [], prior = panel.expression.children;
      let offset = 0;
      const push = (text, part) => {
        // 토큰 개수·종류가 같으면 요소를 재사용한다. 숫자 확정·undo 뒤 초점도 그대로다.
        const e = prior[children.length] || element('span', '');
        e.textContent = text;
        delete e.dataset.hoverName; delete e.dataset.hoverNumber;
        for (const attr of ['role','aria-label','aria-valuetext','aria-valuenow','aria-readonly']) e.removeAttribute?.(attr);
        // §3 정본: 마지막 리터럴 첨자 하나는 중괄호 없이 쓴다(x_{1} ↔ x_1).
        const canonical = names.has(text) ? text : text.replace(/^([^{}]+)_\{([^{}]*)\}$/u, '$1_$2');
        if (part?.kind === 'name' && names.has(canonical)) {
          e.className = 'reaction-name'; e.dataset.hoverName = canonical; e.tabIndex = 0;
          e.setAttribute('role', 'button'); e.setAttribute('aria-label', `${canonical} 정의·사용 밝히기`);
        } else if (part?.kind === 'number' && view.kind === 'math') {
          e.className = 'reaction-number'; e.dataset.hoverNumber = String(part.start); e.tabIndex = 0;
          e.setAttribute('role', 'spinbutton'); e.setAttribute('aria-label', `숫자 ${text} · 가로 끌기 또는 화살표로 마지막 자리 조절 · Esc 취소`);
          e.setAttribute('aria-valuetext', text); e.setAttribute('aria-valuenow', Number(text));
          e.setAttribute('aria-readonly', String(view.editable === false));
        } else { e.className = ''; e.tabIndex = -1; }
        // 재사용 요소의 처리기는 현재 part를 보도록 참조만 갱신한다.
        e.reactionPart = part;
        if (!e.reactionBound) {
          e.reactionBound = true;
          const name = () => e.dataset.hoverName || null;
          e.addEventListener('pointerenter', () => { if (name()) highlight(name()); });
          e.addEventListener('pointerleave', () => { if (document.activeElement !== e && name()) highlight(null); });
          e.addEventListener('focus', () => { if (name()) highlight(name()); });
          e.addEventListener('blur', () => { if (name()) highlight(null); if (active?.token === e && active.mode === 'key') cancel(); });
          e.addEventListener('pointerdown', event => {
            if (e.reactionPart?.kind !== 'number' || view.kind !== 'math' || event.button !== 0) return;
            if (!start(row, e, e.reactionPart, 'pointer', event)) return;
            event.preventDefault(); e.focus(); e.setPointerCapture?.(event.pointerId);
          });
          e.addEventListener('lostpointercapture', () => { if (active?.token === e) cancel(); });
          e.addEventListener('keydown', event => {
            if (name() && ['Enter',' '].includes(event.key)) { event.preventDefault(); highlight(name()); return; }
            if (e.reactionPart?.kind !== 'number' || !/^Arrow(Left|Right|Up|Down)$/.test(event.key) || event.ctrlKey || event.metaKey || event.altKey || isImeKeyEvent(event)) return;
            event.preventDefault(); event.stopPropagation();
            if (!active && !start(row, e, e.reactionPart, 'key', event)) return;
            if (active.token === e && active.mode === 'key') preview(active.steps + (['ArrowUp','ArrowRight'].includes(event.key) ? 1 : -1));
          });
          e.addEventListener('keyup', event => { if (active?.token === e && active.mode === 'key' && event.key.startsWith('Arrow')) { event.preventDefault(); finish(); } });
        }
        children.push(e);
      };
      for (const part of parts) {
        if (part.start > offset) push(source.slice(offset, part.start));
        push(part.text, part); offset = part.end;
      }
      if (offset < source.length) push(source.slice(offset));
      // 같은 요소를 replaceChildren로 떼지 않는다: 낭독기·초점·포인터 캡처를 지킨다.
      if (children.length !== prior.length || children.some((e, i) => e !== prior[i])) panel.expression.replaceChildren(...children);
      panel.box.hidden = !children.length;
    }
    function sync() {
      const doc = getDoc();
      if (active && !valid(active)) cancel();
      index = relationIndex(doc ? [...doc.rows.values()].map(r => r.view) : []);
      const name = selected; selected = null; unmark(); highlight(name);
    }
    document.addEventListener('pointermove', event => {
      if (active?.mode === 'pointer' && event.pointerId === active.pointerId) { event.preventDefault(); preview(Math.trunc((event.clientX - active.x) / PIXELS_PER_STEP)); }
    }, true);
    document.addEventListener('pointerup', event => { if (active?.mode === 'pointer' && event.pointerId === active.pointerId) finish(); }, true);
    document.addEventListener('pointercancel', event => { if (event.pointerId === active?.pointerId) cancel(); }, true);
    document.addEventListener('keydown', event => { if (event.key === 'Escape' && !isImeKeyEvent(event) && (active || selected)) { clear(); event.preventDefault(); event.stopPropagation(); } }, true);
    root.addEventListener?.('blur', clear);
    return { attach, sync, clear, cancel, highlight, protectedRow:row => active?.row === row || !!panels.get(row)?.busy };
  }
  const api = { tokens, shiftNumber, relationIndex, create, PIXELS_PER_STEP };
  if (typeof module === 'object' && module.exports) module.exports = api;
  else root.padHover = api;
})(typeof window !== 'undefined' ? window : globalThis);
