import { isImeKeyEvent } from "../ime.js";
import { parseDBSpec, validateDBSpec } from './dbspec.js';
import { queryNotes, getProperty, displayValue, groupNotes } from './query.js';
import { parseDateValue } from './props.js';
import { equalValue, isEditableValue } from './frontmatter.js';
import { parseScalar } from './yaml.js';
import { selectNotes, filterNotes, sortNotes } from './query.js';
import { typedCell } from './cells.js';
import { applyOrder } from './rows.js';
import { newViewId, leadHead, leadCell, attachBodyKeys, attachGroupDrop, attachCardDrop, attachRowMenu } from './rowui.js'; // 행 메뉴·끌어 옮기기(2026-10-24)
import { errText } from "../errtext.js";

const labels = { table: '표', board: '보드', calendar: '달력', gallery: '갤러리', list: '목록' };
export const TABLE_PAGE = 100;
function element(doc, tag, text, cls) {
  const node = doc.createElement(tag);
  if (text !== undefined) node.textContent = String(text);
  if (cls) node.className = cls;
  return node;
}
function button(doc, text, action, label) {
  const b = element(doc, 'button', text, 'odb-button');
  b.type = 'button';
  if (label) b.setAttribute('aria-label', label);
  b.addEventListener('click', action);
  return b;
}
function formatEditor(value) {
  if (Array.isArray(value)) return JSON.stringify(value);
  return value === undefined || value === null ? '' : String(value);
}
/** Existing types are retained; new properties start as strings. Empty number = null. */
export function parseCellInput(text, previous) {
  if (Array.isArray(previous)) {
    const value = parseScalar(text);
    if (!Array.isArray(value) || !isEditableValue(value)) throw new Error('목록은 ["값1", "값2"] 형식으로 써 주세요.');
    return value;
  }
  if (typeof previous === 'number') {
    if (!text.trim()) return null;
    const value = parseScalar(text.trim());
    if (typeof value !== 'number' || !isEditableValue(value)) throw new Error('안전한 숫자를 입력해 주세요.');
    return value;
  }
  if (typeof previous === 'boolean') {
    if (!['true', 'false'].includes(text.trim())) throw new Error('참/거짓은 true 또는 false로 써 주세요.');
    return text.trim() === 'true';
  }
  return text;
}

function title(note, ctx) {
  const name = displayValue(getProperty(note, '@name'));
  if (ctx.onOpen) return button(ctx.doc, name, () => ctx.onOpen(note.path), `${name} 노트 열기`);
  return element(ctx.doc, 'strong', name, 'odb-name');
}

function cell(note, prop, ctx) {
  const def = ctx.schema?.get(prop); // 3차 C: 속성 종류가 정해진 칸
  if (def) { const typed = typedCell(note, prop, def, ctx); if (typed) return typed; }
  if (!def && ctx.cellEditor) { // 인라인 표: 종류별 편집기(props/odbcols.js)
    const c = ctx.cellEditor(note, prop);
    if (c) {
      // 초점이 있는 동안 새로 그리기를 미뤄 입력 중 초안을 지키고, 초점이 칸 밖으로 나가면 미룬 그리기
      c.focusOnly = true; ctx.editors.add(c);
      c.addEventListener('focusout', e => { if (!c.contains(e.relatedTarget)) setTimeout(ctx.flush, 0); });
      return c;
    }
  }
  let value = getProperty(note, prop);
  const host = element(ctx.doc, 'span', undefined, 'odb-cell');
  const unsupported = note.error || note.unsupported?.[prop];
  if (!ctx.onEdit || prop.startsWith('@') || unsupported || !isEditableValue(value)) {
    host.append(element(ctx.doc, 'span', unsupported ? '원문 확인 필요' : displayValue(value) || '—', 'odb-value'));
    if (unsupported) host.title = String(unsupported);
    return host;
  }
  const b = button(ctx.doc, displayValue(value) || '값 없음', edit, `${getProperty(note, '@name')} · ${prop} 수정`);
  host.append(b);
  function edit() {
    ctx.editors.add(host);
    const viewRoot = host.closest?.('.odb-view');
    const input = element(ctx.doc, 'input', undefined, 'odb-input');
    input.type = 'text';
    input.value = formatEditor(value);
    input.setAttribute('aria-label', `${prop} 새 값`);
    const save = button(ctx.doc, '저장', () => commit());
    const cancel = button(ctx.doc, '취소', close);
    const error = element(ctx.doc, 'span', '', 'odb-error');
    error.setAttribute('role', 'alert');
    let saving = false;
    function close() {
      if (saving) return;
      host.replaceChildren(b);
      b.focus();
      ctx.editors.delete(host);
      ctx.flush();
    }
    // 사용자 2026-10-24: Tab·Shift+Tab 옆 칸, Enter 아래 칸으로 이어 고치기(글 칸끼리)
    function neighbor(dir) {
      const row = host.closest?.('tr, .odb-card, .odb-list-item, dl');
      if (!row) return null;
      if (dir === 'down') {
        const nr = row.nextElementSibling;
        const c = nr && [...nr.querySelectorAll('button[data-path][data-prop]')].find(n => n.dataset.prop === prop);
        return c ? { path: c.dataset.path, prop: c.dataset.prop } : null;
      }
      const list = [...row.querySelectorAll('button[data-path][data-prop], input.odb-input')];
      const c = list[list.indexOf(input) + (dir === 'next' ? 1 : -1)];
      return c && c.tagName === 'BUTTON' ? { path: c.dataset.path, prop: c.dataset.prop } : null;
    }
    function openNext(nav) {
      if (!nav) return;
      const root = viewRoot ?? ctx.doc;
      setTimeout(() => {
        const c = [...root.querySelectorAll('button[data-path][data-prop]')].find(n => n.dataset.path === nav.path && n.dataset.prop === nav.prop);
        c?.click();
      }, 0);
    }
    async function commit(nav) {
      if (saving || composing) return;
      let next;
      try { next = parseCellInput(input.value, value); }
      catch (e) { error.textContent = e.message; return; }
      if (equalValue(value, next)) { close(); openNext(nav); return; }
      saving = true; input.disabled = save.disabled = cancel.disabled = true;
      host.setAttribute('aria-busy', 'true');
      try {
        await ctx.save(note, prop, next, value);
        if (!ctx.alive()) return;
        ctx.editors.delete(host);
        value = next;
        // Leave a usable control while another cell still has an unsaved draft.
        b.textContent = displayValue(next) || '값 없음';
        host.replaceChildren(b);
        ctx.redraw({ path: note.path, prop });
        openNext(nav);
      } catch (e) {
        if (!ctx.alive()) return;
        error.textContent = `저장하지 못했어요: ${errText(e)}`;
        saving = false; input.disabled = save.disabled = cancel.disabled = false;
        input.focus();
      } finally { host.removeAttribute('aria-busy'); }
    }
    // input 요소에는 isComposing 속성이 없다(KeyboardEvent·InputEvent 에만) — 조합 중 저장을 막으려면 조합 사건으로 켜고 끈다.
    let composing = false;
    input.addEventListener('compositionstart', () => { composing = true; });
    input.addEventListener('compositionend', () => { composing = false; });
    input.addEventListener('keydown', e => {
      if (isImeKeyEvent(e)) return;
      if (e.key === 'Escape') { e.preventDefault(); close(); }
      if (e.key === 'Enter') { e.preventDefault(); commit(neighbor('down')); }
      if (e.key === 'Tab') { e.preventDefault(); commit(neighbor(e.shiftKey ? 'prev' : 'next')); }
    });
    host.replaceChildren(input, save, cancel, error);
    input.focus(); input.select();
  }
  b.dataset.path = note.path; b.dataset.prop = prop;
  return host;
}

function properties(note, ctx) {
  const list = element(ctx.doc, 'dl', undefined, 'odb-properties');
  for (const prop of ctx.spec.columns.filter(p => p !== '@name')) {
    list.append(element(ctx.doc, 'dt', prop));
    const value = element(ctx.doc, 'dd'); value.append(cell(note, prop, ctx)); list.append(value);
  }
  return list;
}

/** 3차 C: 표·목록에 '묶기'가 있으면 묶음마다 제목과 따로 그린다(보드는 열로 묶음) */
function grouped(render) {
  return (notes, ctx) => {
    if (!ctx.spec.group) return render(notes, ctx);
    const box = element(ctx.doc, 'div', undefined, 'odb-groups');
    for (const g of orderedGroups(notes, ctx, false)) {
      const sec = element(ctx.doc, 'section', undefined, 'odb-group');
      sec.setAttribute('aria-label', g.label);
      const sub = Object.create(ctx, { group: { value: g } }); // 이 묶음 — 다른 묶음에 놓으면 값이 바뀐다
      sec.append(element(ctx.doc, 'h3', `${g.label} · ${g.notes.length}`, 'odb-group-head'), render(g.notes, sub));
      if (ctx.rowActions) attachGroupDrop(sec, sub, g);
      box.append(sec);
    }
    return box;
  };
}
/** 묶음 순서: 선택·상태 속성은 옵션 순서(빈 옵션 열도 보임), 나머지는 값 순서 */
function orderedGroups(notes, ctx, includeEmpty) {
  const groups = groupNotes(notes, ctx.spec.group, { includeEmpty });
  const options = ctx.schema?.get(ctx.spec.group)?.options;
  if (!options?.length) return groups;
  const byKey = new Map(groups.map((g) => [g.key, g]));
  const out = [];
  for (const o of options) {
    const key = JSON.stringify(o.name);
    out.push(byKey.get(key) ?? { key, value: o.name, label: o.name, notes: [] });
    byKey.delete(key);
  }
  const rest = [...byKey.values()];
  return [...out, ...rest.filter((g) => g.value !== null), ...rest.filter((g) => g.value === null && g.notes.length)]; // 옵션이 있으면 빈 '없음' 열은 숨김
}

export function renderTable(notes, ctx) {
  const wrap = element(ctx.doc, 'div', undefined, 'odb-scroll'), table = element(ctx.doc, 'table', undefined, 'odb-table');
  table.append(element(ctx.doc, 'caption', '노트 속성 표'));
  const head = element(ctx.doc, 'thead'), row = element(ctx.doc, 'tr'), body = element(ctx.doc, 'tbody');
  const widths = ctx.spec.widths ?? {};
  if (Object.keys(widths).length) table.className += ' odb-fixed';
  if (ctx.rowActions) row.append(leadHead(ctx));
  for (const prop of ctx.spec.columns) {
    const th = element(ctx.doc, 'th', prop === '@name' ? '노트' : prop); th.scope = 'col'; row.append(th);
    th.dataset.prop = prop;
    if (widths[prop] && th.style) th.style.width = `${widths[prop]}px`;
    ctx.headerCell?.(th, prop); // 머리 메뉴·끌어 순서·폭(전체 페이지·인라인 도구 줄)
  }
  if (ctx.addColumn) { const th = element(ctx.doc, 'th', undefined, 'odb-add-col'); th.scope = 'col'; ctx.addColumn(th); row.append(th); }
  head.append(row); table.append(head, body);
  if (ctx.rowActions) attachBodyKeys(body, ctx);
  wrap.append(table);
  // [사용자 2026-10-24] 행이 많으면 100행씩 그리고 '더 보기'로 이어 그린다(R0405).
  let shown = 0, more = null;
  const page = () => {
    for (const note of notes.slice(shown, shown + TABLE_PAGE)) {
      const tr = element(ctx.doc, 'tr');
      if (ctx.rowActions) leadCell(tr, note, ctx);
      for (const prop of ctx.spec.columns) {
        const td = element(ctx.doc, 'td'); td.append(prop === '@name' ? title(note, ctx) : cell(note, prop, ctx)); tr.append(td);
      }
      body.append(tr);
    }
    shown = Math.min(notes.length, shown + TABLE_PAGE);
    ctx.tableShown = Math.max(ctx.tableShown ?? 0, shown); // 펼친 행 수는 보기 상태 — 저장 뒤 다시 그려도 편집하던 행까지 남게
    more?.remove(); more = null;
    if (shown < notes.length) {
      more = button(ctx.doc, `더 보기 (${shown}/${notes.length})`, page, `행 ${Math.min(TABLE_PAGE, notes.length - shown)}개 더 보기`);
      more.className += ' odb-more'; wrap.append(more);
    }
  };
  const keep = ctx.tableShown ?? 0;
  do page(); while (shown < Math.min(keep, notes.length));
  return wrap;
}

export function renderList(notes, ctx) {
  const list = element(ctx.doc, 'ul', undefined, 'odb-list');
  for (const note of notes) {
    const item = element(ctx.doc, 'li', undefined, 'odb-list-item');
    item.append(title(note, ctx), properties(note, ctx)); attachRowMenu(item, note, ctx); list.append(item);
  }
  return list;
}

export function renderBoard(notes, ctx) {
  const board = element(ctx.doc, 'div', undefined, 'odb-board');
  const groups = orderedGroups(notes, ctx, true);
  let dragged = null;
  for (const group of groups) {
    const column = element(ctx.doc, 'section', undefined, 'odb-column');
    column.setAttribute('aria-label', group.label);
    column.append(element(ctx.doc, 'h3', `${group.label} · ${group.notes.length}`));
    const writable = group.value === null || ['string', 'number', 'boolean'].includes(typeof group.value);
    if (ctx.onEdit && writable) {
      column.addEventListener('dragover', e => { if (dragged) { e.preventDefault(); e.dataTransfer.dropEffect = 'move'; } });
      column.addEventListener('drop', async e => {
        e.preventDefault();
        const note = dragged; dragged = null;
        if (!note) return; // Never accept arbitrary external text/path payloads.
        await move(note, group.value);
      });
    }
    for (const note of group.notes) {
      const card = element(ctx.doc, 'article', undefined, 'odb-card');
      card.append(title(note, ctx), properties(note, ctx));
      attachRowMenu(card, note, ctx); // 우클릭 = 행 메뉴(2026-10-25)
      const canMove = ctx.onEdit && !note.error && !note.unsupported?.[ctx.spec.group] &&
        !Array.isArray(getProperty(note, ctx.spec.group)) && isEditableValue(getProperty(note, ctx.spec.group));
      if (canMove) {
        card.draggable = true;
        card.addEventListener('dragstart', e => { dragged = note; e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', note.path); });
        card.addEventListener('dragend', () => { dragged = null; });
        attachCardDrop(card, note, ctx, group, (take) => { const d = dragged; if (take) dragged = null; return d; }); // 카드 위에 놓으면 그 자리 순서(2026-10-24)
        const label = element(ctx.doc, 'label', '열 이동', 'odb-move');
        const select = element(ctx.doc, 'select', undefined, 'odb-input');
        select.setAttribute('aria-label', `${getProperty(note, '@name')} 열 이동`);
        select.dataset.path = note.path; select.dataset.prop = ctx.spec.group;
        for (const g of groups.filter(g => g.value === null || ['string', 'number', 'boolean'].includes(typeof g.value))) {
          const option = element(ctx.doc, 'option', g.label); option.value = g.key; select.append(option);
        }
        select.value = group.key;
        select.addEventListener('change', async () => {
          const destination = groups.find(g => g.key === select.value);
          if (!destination) return;
          select.disabled = true;
          const ok = await move(note, destination.value);
          if (!ok) { select.disabled = false; select.value = group.key; }
        });
        label.append(select); card.append(label);
      }
      column.append(card);
    }
    board.append(column);
  }
  async function move(note, next) {
    if (note.error || note.unsupported?.[ctx.spec.group]) return false;
    const previous = getProperty(note, ctx.spec.group);
    if (equalValue(previous, next)) return true;
    try {
      await ctx.save(note, ctx.spec.group, next, previous);
      if (ctx.alive()) ctx.redraw({ path: note.path, prop: ctx.spec.group });
      return true;
    } catch (e) { if (ctx.alive()) ctx.announce(`이동하지 못했어요: ${errText(e)}`, true); return false; }
  }
  return board;
}

export function renderGallery(notes, ctx) {
  const gallery = element(ctx.doc, 'ul', undefined, 'odb-gallery');
  for (const note of notes) {
    const card = element(ctx.doc, 'li', undefined, 'odb-card');
    const cover = ctx.spec.cover ? getProperty(note, ctx.spec.cover) : null;
    const picture = element(ctx.doc, 'div', undefined, 'odb-cover');
    // Only an explicit host callback may produce an image; only local blob URLs.
    let resolved = null;
    if (typeof cover === 'string' && ctx.resolveCover) {
      try { resolved = ctx.resolveCover(cover, note.path); } catch { /* text fallback */ }
    }
    if (typeof resolved === 'string' && /^blob:/u.test(resolved)) {
      const img = element(ctx.doc, 'img'); img.src = resolved; img.alt = cover; img.loading = 'lazy'; picture.append(img);
    } else picture.textContent = cover ? displayValue(cover) : '표지 없음';
    card.append(picture, title(note, ctx), properties(note, ctx)); attachRowMenu(card, note, ctx); gallery.append(card);
  }
  return gallery;
}

export function renderCalendar(notes, ctx) {
  const calendar = element(ctx.doc, 'section', undefined, 'odb-calendar');
  const buckets = new Map(), undated = [];
  for (const note of notes) {
    const raw = getProperty(note, ctx.spec.date);
    // 3차 C: 날짜 범위(시작/끝)는 시작 날에. 날짜 칸·속성 편집기와 같은 파서 — 시간대 없는 날짜시각도 쓰인 날짜에
    const key = parseDateValue(raw)?.start;
    if (!key) { undated.push(note); continue; }
    if (!buckets.has(key)) buckets.set(key, []);
    buckets.get(key).push(note);
  }
  const keys = [...buckets.keys()].sort();
  const month = ctx.month ?? keys[0]?.slice(0, 7) ?? new Date().toISOString().slice(0, 7);
  const [year, monthNumber] = month.split('-').map(Number);
  const navigation = element(ctx.doc, 'div', undefined, 'odb-toolbar');
  function shift(delta) {
    const d = new Date(`${month}-15T00:00:00Z`); d.setUTCMonth(d.getUTCMonth() + delta);
    const next = d.toISOString().slice(0, 7);
    if (/^\d{4}-\d{2}$/u.test(next)) ctx.setMonth(next);
  }
  navigation.append(button(ctx.doc, '이전 달', () => shift(-1)), element(ctx.doc, 'h3', month), button(ctx.doc, '다음 달', () => shift(1)));
  calendar.append(navigation);
  const table = element(ctx.doc, 'table', undefined, 'odb-month');
  table.append(element(ctx.doc, 'caption', `${month} 노트 달력`));
  const header = element(ctx.doc, 'thead'), heading = element(ctx.doc, 'tr'), body = element(ctx.doc, 'tbody');
  for (const day of ['월', '화', '수', '목', '금', '토', '일']) { const th = element(ctx.doc, 'th', day); th.scope = 'col'; heading.append(th); }
  header.append(heading); table.append(header, body);
  const first = new Date(`${month}-01T00:00:00Z`);
  const offset = (first.getUTCDay() + 6) % 7;
  const end = new Date(first); end.setUTCMonth(end.getUTCMonth() + 1); end.setUTCDate(0);
  let row;
  const count = Math.ceil((offset + end.getUTCDate()) / 7) * 7;
  for (let i = 0; i < count; i++) {
    if (i % 7 === 0) { row = element(ctx.doc, 'tr'); body.append(row); }
    const cell = element(ctx.doc, 'td'); row.append(cell);
    const d = i - offset + 1;
    if (d < 1 || d > end.getUTCDate()) continue;
    const key = `${String(year).padStart(4, '0')}-${String(monthNumber).padStart(2, '0')}-${String(d).padStart(2, '0')}`;
    const date = element(ctx.doc, 'time', d); date.dateTime = key; cell.append(date);
    for (const note of buckets.get(key) ?? []) {
      const event = element(ctx.doc, 'div', undefined, 'odb-event');
      event.append(title(note, ctx), properties(note, ctx));
      attachRowMenu(event, note, ctx);
      if (!ctx.spec.columns.includes(ctx.spec.date)) event.append(cellForDate(note));
      cell.append(event);
    }
  }
  function cellForDate(note) { return cell(note, ctx.spec.date, ctx); }
  const scroll = element(ctx.doc, 'div', undefined, 'odb-scroll'); scroll.append(table); calendar.append(scroll);
  if (undated.length) {
    calendar.append(element(ctx.doc, 'h3', `날짜 없음·잘못된 날짜 · ${undated.length}`), renderList(undated, ctx));
  }
  return calendar;
}

/** 3차 C: 옆 창 위쪽 — 노트 하나의 모든 속성(이름·값) 표 */
function renderRecord(notes, ctx) {
  const list = element(ctx.doc, 'dl', undefined, 'odb-record');
  const note = notes[0];
  if (!note) { list.append(element(ctx.doc, 'dd', '이 노트를 찾지 못했어요.', 'odb-empty')); return list; }
  for (const prop of ctx.spec.columns.filter(p => p !== '@name')) {
    const dt = element(ctx.doc, 'dt', prop);
    const def = ctx.schema?.get(prop);
    if (def) dt.dataset.type = def.type;
    const dd = element(ctx.doc, 'dd'); dd.append(cell(note, prop, ctx));
    list.append(dt, dd);
  }
  return list;
}

const renderers = { table: renderTable, board: renderBoard, calendar: renderCalendar, gallery: renderGallery, list: renderList };

/**
 * Public renderer. onEdit(path, prop, next, previous) MUST resolve after persistence.
 * getNotes() should return fresh notes after onEdit. No note objects are mutated.
 */
export function renderView(container, definition, notes, options = {}) {
  const spec = typeof definition === 'string' ? parseDBSpec(definition) : validateDBSpec(definition);
  const doc = container.ownerDocument;
  if (!doc) throw new TypeError('DOM 컨테이너가 필요해요.');
  const root = element(doc, 'section', undefined, 'odb-view'); root.setAttribute('aria-label', `${labels[spec.view]} 데이터베이스 보기`);
  const summary = element(doc, 'p', '', 'odb-summary');
  const status = element(doc, 'p', '', 'odb-status'); status.setAttribute('role', 'status'); status.setAttribute('aria-live', 'polite');
  const content = element(doc, 'div', undefined, 'odb-content');
  root.append(summary, status, content); container.replaceChildren(root);
  let alive = true, month = null, snapshot = notes, generation = 0, deferred = false, deferredFocus;
  const pending = new Set();
  let search = typeof options.search === 'string' ? options.search : '';
  const ctx = { doc, spec, onEdit: options.onEdit, onOpen: options.onOpen, resolveCover: options.resolveCover,
    // 3차 C: 속성 종류(schema Map)·머리 칸 고리·관계 고르기·새 옵션 — 없으면 2차 그대로
    schema: options.schema, headerCell: options.headerCell, addColumn: options.addColumn, cellEditor: options.cellEditor, resolveLink: options.resolveLink,
    openNote: options.openNote ?? options.onOpen, candidates: options.candidates, addOption: options.addOption,
    alive: () => alive && container.contains(root), editors: new Set(),
    rowActions: options.rowActions, viewId: newViewId(), root, rows: [],
    announce: (message, error = false) => { status.textContent = message; status.className = error ? 'odb-status odb-error' : 'odb-status'; },
    setMonth: next => { month = next; draw(); },
    async save(note, prop, next, previous) {
      if (!ctx.alive()) return;
      if (pending.has(note.path)) throw new Error('이 노트를 저장하고 있어요. 잠시 뒤 다시 시도해 주세요.');
      pending.add(note.path);
      const currentGeneration = generation;
      try {
        const updatedText = await options.onEdit(note.path, prop, next, previous);
        // A remount/refresh during save owns its own snapshot; don't apply stale data.
        if (!ctx.alive() || currentGeneration !== generation) return;
        if (options.getNotes) snapshot = options.getNotes();
        else {
          const rows = queryNotes(snapshot, { ...spec, source: {}, filter: [], sort: [] });
          snapshot = rows.map(n => n.path !== note.path ? n : typeof updatedText === 'string'
            ? { ...n, text: updatedText }
            : { ...n, text: undefined, frontmatter: { ...n.frontmatter, [prop]: next } });
        }
        ctx.announce('저장했어요.');
      } finally { pending.delete(note.path); }
    },
    redraw: focus => {
      if (editing()) { deferred = true; deferredFocus = focus; return; }
      deferred = false; draw(focus);
    },
    flush: () => { if (deferred && !editing()) { deferred = false; draw(deferredFocus); } }, month: null };
  // 편집 중: 열린 편집기, 또는 초점이 든 종류별 칸 편집기(focusOnly — 늘 붙어 있는 입력칸이라 초점으로 가린다)
  const editing = () => [...ctx.editors].some(e => !e.focusOnly || e.contains(e.ownerDocument.activeElement));
  function draw(focus) {
    if (!ctx.alive()) return;
    for (const e of ctx.editors) if (e.focusOnly) ctx.editors.delete(e); // 옛 그리기의 칸 편집기는 이번 그리기에서 새로 등록
    let all = selectNotes(snapshot, spec.source);
    if (options.prepare) all = options.prepare(all); // 수식·롤업 계산(거르기·정렬 전에)
    let rows = sortNotes(filterNotes(all, spec.filter), spec.sort);
    if (!spec.sort.length && spec.order?.length) rows = applyOrder(rows, spec.order, spec.source.folder); // 행 직접 순서
    ctx.rows = rows;
    const q = search.trim().normalize('NFC').toLocaleLowerCase('ko');
    if (q) rows = rows.filter(n => [getProperty(n, '@name'), ...spec.columns.map(p => getProperty(n, p))].some(v => displayValue(v).normalize('NFC').toLocaleLowerCase('ko').includes(q)));
    ctx.shown = rows; // 고르기·지우기 대상(찾기 뒤). ctx.rows 는 순서 계산용 전체
    summary.hidden = !!options.record; // 옆 창 속성 표에는 요약 줄을 안 보인다
    summary.textContent = `${rows.length}개 노트를 ${labels[spec.view]}로 보고 있어요.${q ? ` (찾기: ${search.trim()})` : ''}`;
    const broken = rows.filter(n => n.error || Object.keys(n.unsupported ?? {}).length);
    if (broken.length) ctx.announce(`! ${broken.length}개 노트에 원문 확인이 필요한 속성이 있어요.`);
    ctx.month = month;
    const render = options.record ? renderRecord : options.groupRows && ['table', 'list'].includes(spec.view) ? grouped(renderers[spec.view]) : renderers[spec.view];
    content.replaceChildren(render(rows, ctx));
    if (!rows.length && !options.record) content.append(element(doc, 'p', '조건에 맞는 노트가 없어요.', 'odb-empty'));
    if (focus) {
      const control = [...content.querySelectorAll('[data-path][data-prop]')].find(n => n.dataset.path === focus.path && n.dataset.prop === focus.prop);
      if (control && (!doc.activeElement || doc.activeElement === doc.body || !container.contains(doc.activeElement))) control.focus();
    }
  }
  draw();
  return {
    refresh(nextNotes = options.getNotes?.() ?? snapshot) { generation++; snapshot = nextNotes; ctx.redraw(); },
    setSearch(next) { search = String(next ?? ''); ctx.redraw(); },
    destroy() { alive = false; generation++; if (container.contains(root)) root.remove(); },
    element: root,
  };
}

/** Markdown renderer's odb-fence handler calls this after creating a DOM slot. */
export function mountOdb(container, yaml, options) {
  try { return renderView(container, parseDBSpec(yaml), options.getNotes(), options); }
  catch (error) {
    const message = element(container.ownerDocument, 'p', `보기 설정을 확인해 주세요: ${error.message}`, 'odb-error');
    message.setAttribute('role', 'alert'); container.replaceChildren(message);
    return { destroy: () => message.remove(), refresh: () => {} };
  }
}
