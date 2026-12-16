// DB 행 우클릭 메뉴·끌어 옮기기·Alt+↑/↓·여러 행 고르기(사용자 2026-10-24 "DB 표에도 행 우클릭 메뉴랑 끌어 옮기기").
// 모양·손버릇은 마크다운 표(blocks/tablewidget.js)와 같게: 왼쪽 ⋮⋮ 손잡이로 끌기, 우클릭 메뉴는 앱 메뉴(ui.contextMenu).
// 노트 글은 textContent 로만 넣는다. 순서 계산은 rows.js(순수 함수), 여기서는 화면과 고리만 잇는다.
import { isImeKeyEvent } from "../ime.js";
import { getProperty, displayValue } from './query.js';
import { ymd, hm } from '../datefmt.js';
import { orderKey, moveKeys, baseKeys, planDrop, planStep, insertKey, newRowValues, frontmatterText, copyName, writableGroupValue } from './rows.js';

import { errText } from "../errtext.js";
const ROW_TYPE = 'application/x-odb-row';
/** 끌기 중인 행: { id(보기), paths } — 다른 보기·바깥 끌기는 받지 않는다 */
let dragging = null;
let viewSeq = 0;
export const newViewId = () => `odbv${++viewSeq}`;

const dirOf = (p) => { const i = p.lastIndexOf('/'); return i < 0 ? '' : p.slice(0, i); };
const nameOf = (p) => p.split('/').at(-1).replace(/\.md$/iu, '');
const stamp = () => { const d = new Date(); return `${ymd(d)}T${hm(d)}`; };
const QUICK_TYPES = new Set(['select', 'status']);

/**
 * 행 동작 묶음 — mount.js(인라인)·folderpage.js(전체 페이지)가 같이 쓴다.
 * host: 앱 고리(mount.js setDbHost). o: { folder, writeOrder(keys, {clearSort}) → Promise, open(path), create(values) → path, state }
 */
export function rowActions(host, o) {
  return {
    folder: o.folder ?? '',
    state: o.state ?? { selected: new Set(), focus: null },
    writeOrder: o.writeOrder,
    open: o.open ?? ((p) => host.onOpen?.(p)),
    openBeside: host.openBeside ? (paths) => host.openBeside(paths) : null,
    openTab: host.openTab ? (paths) => { for (const p of paths) host.openTab(p); } : null,
    create: o.create ?? (host.createNote ? (values) => host.createNote(o.folder ?? '', '제목 없음', frontmatterText(values, stamp())) : null),
    duplicate: host.createNote && host.readText ? async (paths) => {
      const out = [];
      for (const p of paths) out.push([p, await host.createNote(dirOf(p), copyName(nameOf(p)), await host.readText(p))]);
      return out;
    } : null,
    trash: host.trashNotes ? (paths) => host.trashNotes(paths) : null,
    confirm: host.confirm ?? null,
    menu: host.contextMenu ?? null,
  };
}

const ra = (ctx) => ctx.rowActions;
const folderOf = (ctx) => ra(ctx)?.folder ?? ctx.spec.source?.folder ?? '';
// 보이는 행(찾기까지 거른 것). 고르기·지우기는 이 안에서만 — 순서 계산은 ctx.rows(전체)
const shownRows = (ctx) => ctx.shown ?? ctx.rows ?? [];
/** 고른 행(보이는 순서) */
export function selectedPaths(ctx) {
  const sel = ra(ctx).state.selected;
  return shownRows(ctx).filter((n) => sel.has(n.path)).map((n) => n.path);
}
/** 메뉴·끌기 대상: 이 행이 고른 행 안이면 고른 행 모두, 아니면 이 행 하나 */
function targetsFor(ctx, path) {
  const sel = ra(ctx).state.selected;
  return sel.has(path) ? selectedPaths(ctx) : [path];
}
const noteOf = (ctx, path) => (ctx.rows ?? []).find((n) => n.path === path);

/** 정렬이 걸려 있으면 '정렬 풀고 직접 순서로' 를 묻는다. 돌려줌: {clearSort} | null(그만) */
async function manualMode(ctx) {
  if (!ctx.spec.sort?.length) return { clearSort: false };
  const ask = ra(ctx).confirm;
  const ok = ask ? await ask('직접 순서로 바꾸기', '이 보기는 정렬이 걸려 있어요. 정렬을 풀고 직접 순서로 바꿀까요?', '정렬 풀기') : true;
  return ok ? { clearSort: true } : null;
}
async function saveOrder(ctx, keys, mode, focusPath) {
  if (focusPath) ra(ctx).state.focus = { path: focusPath, at: Date.now() };
  try { await ra(ctx).writeOrder(keys, mode); }
  catch (e) { if (ctx.alive()) ctx.announce(`순서를 저장하지 못했어요: ${errText(e)}`, true); }
}

/** 끌어 놓기: 다른 묶음이면 그 속성 값을 바꾸고, 순서를 저장 */
export async function dropRows(ctx, paths, target, after, group) {
  if (!ra(ctx)?.writeOrder) return false;
  const mode = await manualMode(ctx);
  if (!mode) return false;
  const plan = planDrop({ rows: ctx.rows ?? [], order: ctx.spec.order ?? [], folder: folderOf(ctx), moving: paths, target, after,
    group: group && ctx.spec.group ? { prop: ctx.spec.group, value: group.value } : null });
  for (const c of plan.changes) {
    try { await ctx.save(noteOf(ctx, c.path), c.prop, c.value, c.previous); }
    catch (e) { if (ctx.alive()) ctx.announce(`옮기지 못했어요: ${errText(e)}`, true); return false; }
  }
  if (plan.blocked.length && ctx.alive()) ctx.announce(`${plan.blocked.length}개 행은 묶음 값을 바꿀 수 없어 그 자리에 두었어요.`, true);
  await saveOrder(ctx, plan.order, mode, paths[0]);
  return true;
}

/** Alt+↑/↓ */
export async function stepRows(ctx, path, dir) {
  if (!ra(ctx)?.writeOrder) return false;
  const paths = targetsFor(ctx, path);
  const keys = planStep({ rows: ctx.rows ?? [], order: ctx.spec.order ?? [], folder: folderOf(ctx), moving: paths, dir, groupProp: ctx.group ? ctx.spec.group : null });
  if (!keys) { ctx.announce(dir === 'up' ? '맨 위예요.' : '맨 아래예요.'); return false; }
  const mode = await manualMode(ctx);
  if (!mode) return false;
  await saveOrder(ctx, keys, mode, path);
  return true;
}

async function insertRow(ctx, anchor, after) {
  const a = ra(ctx);
  const extra = {};
  if (ctx.group && ctx.spec.group) { const v = getProperty(noteOf(ctx, anchor) ?? { path: anchor, frontmatter: {} }, ctx.spec.group); if (v !== undefined && writableGroupValue(v)) extra[ctx.spec.group] = v; }
  let path;
  try { path = await a.create(newRowValues(ctx.spec, ctx.schema, extra)); }
  catch (e) { if (ctx.alive()) ctx.announce(`새 행을 만들지 못했어요: ${errText(e)}`, true); return null; }
  if (!path) return null;
  if (ctx.spec.sort?.length) { ctx.announce('정렬이 걸려 있어 새 행은 정렬 자리에 보여요.'); a.state.focus = { path, at: Date.now() }; ctx.redraw?.(); return path; }
  await saveOrder(ctx, insertKey(ctx.rows ?? [], ctx.spec.order ?? [], folderOf(ctx), path, anchor, after), { clearSort: false }, path);
  return path;
}
async function duplicateRows(ctx, paths) {
  const a = ra(ctx);
  let made;
  try { made = await a.duplicate(paths); }
  catch (e) { if (ctx.alive()) ctx.announce(`복제하지 못했어요: ${errText(e)}`, true); return; }
  if (!made?.length) return;
  if (ctx.spec.sort?.length) { ctx.announce(`${made.length}개를 복제했어요(정렬 자리에 보여요).`); return; }
  const f = folderOf(ctx);
  let keys = baseKeys(ctx.rows ?? [], ctx.spec.order ?? [], f);
  for (const [from, to] of made) keys = moveKeys(keys, [orderKey(to, f)], orderKey(from, f), true);
  await saveOrder(ctx, keys, { clearSort: false }, made[0][1]);
}
async function setValues(ctx, paths, prop, value) {
  for (const p of paths) {
    const note = noteOf(ctx, p);
    if (!note || note.error || note.unsupported?.[prop]) continue;
    const prev = getProperty(note, prop);
    if (prev === value || (prev === undefined && value === null)) continue;
    try { await ctx.save(note, prop, value, prev); }
    catch (e) { if (ctx.alive()) ctx.announce(`값을 바꾸지 못했어요: ${errText(e)}`, true); return; }
  }
  if (ctx.alive()) ctx.redraw({});
}

/** 행 메뉴 항목(앱 contextMenu 형식: {label, icon, run, danger, header, checked}) */
export function rowMenuItems(ctx, path) {
  const a = ra(ctx);
  const paths = targetsFor(ctx, path);
  const n = paths.length, multi = n > 1, cnt = multi ? ` (${n}개)` : '';
  const items = [];
  if (multi) items.push({ header: `${n}개 고름` });
  if (!multi) items.push({ label: '열기', icon: 'file', run: () => a.open(path) });
  if (a.openBeside) items.push({ label: `옆 창에서 열기${cnt}`, icon: 'panel-right', run: () => a.openBeside(paths) });
  if (a.openTab) items.push({ label: `새 탭에서 열기${cnt}`, icon: 'plus', run: () => a.openTab(paths) });
  if (a.create || a.duplicate) items.push('-');
  if (a.create) {
    items.push({ label: '위에 새 행', icon: 'plus', run: () => insertRow(ctx, path, false) });
    items.push({ label: '아래에 새 행', icon: 'plus', run: () => insertRow(ctx, path, true) });
  }
  if (a.duplicate) items.push({ label: `복제${cnt}`, icon: 'copy', run: () => duplicateRows(ctx, paths) });
  // 선택·상태 속성 값 빠르게 바꾸기(보이는 열 먼저, 최대 셋)
  if (ctx.onEdit && ctx.schema) {
    const defs = [...ctx.schema.values()].filter((d) => QUICK_TYPES.has(d.type) && d.options?.length);
    defs.sort((x, y) => (ctx.spec.columns.includes(y.name) ? 1 : 0) - (ctx.spec.columns.includes(x.name) ? 1 : 0));
    for (const d of defs.slice(0, 3)) {
      items.push('-', { header: `${d.name} 바꾸기` });
      const cur = paths.map((p) => displayValue(getProperty(noteOf(ctx, p) ?? { path: p, frontmatter: {} }, d.name)));
      for (const o of d.options.slice(0, 12)) items.push({ label: o.name, checked: cur.every((v) => v === o.name), run: () => setValues(ctx, paths, d.name, o.name) });
      items.push({ label: '값 비우기', run: () => setValues(ctx, paths, d.name, null) });
    }
  }
  if (a.trash) items.push('-', { label: `휴지통으로${cnt}`, icon: 'trash', danger: true, run: () => a.trash(paths) });
  return items;
}

/** 보드·갤러리·목록 카드 우클릭 = 표 행 메뉴와 같은 항목(사용자 2026-10-25 노션처럼). 글 칸 위는 브라우저 메뉴. */
export function attachRowMenu(el, note, ctx) {
  if (!ctx.rowActions || note.error) return;
  el.addEventListener('contextmenu', (e) => {
    const t = e.target;
    if (t && (t.tagName === 'TEXTAREA' || t.tagName === 'SELECT' || (t.tagName === 'INPUT' && t.type !== 'checkbox'))) return;
    e.preventDefault(); e.stopPropagation?.();
    openRowMenu(ctx, note.path, e.clientX ?? 0, e.clientY ?? 0);
  });
}

/** 메뉴 띄우기: 앱 메뉴가 있으면 그것, 없으면(단위 시험 등) 보기 안 작은 목록 */
export function openRowMenu(ctx, path, x, y) {
  const items = rowMenuItems(ctx, path);
  const a = ra(ctx);
  if (a.menu) { a.menu(x, y, items); return items; }
  ctx.root?.querySelector?.('.odb-row-menu')?.remove?.();
  const pop = ctx.doc.createElement('div');
  pop.className = 'odb-pop odb-float odb-row-menu';
  pop.setAttribute('role', 'menu');
  for (const it of items) {
    if (it === '-' || it.header) { const h = ctx.doc.createElement('div'); h.className = 'odb-pop-sub'; h.textContent = it.header ?? ''; pop.append(h); continue; }
    const b = ctx.doc.createElement('button');
    b.type = 'button'; b.className = it.danger ? 'odb-pop-item odb-danger' : 'odb-pop-item'; b.textContent = it.label;
    b.setAttribute('role', 'menuitem');
    b.addEventListener('click', () => { pop.remove(); return it.run(); });
    pop.append(b);
  }
  ctx.root?.append(pop);
  return items;
}

function markSelected(tr, on) { tr.classList?.toggle('odb-row-selected', on); }
function syncHead(ctx) {
  const all = ctx.root?.querySelectorAll?.('input.odb-row-all') ?? [];
  const n = selectedPaths(ctx).length;
  for (const c of all) { c.checked = n > 0 && n >= shownRows(ctx).length; c.indeterminate = n > 0 && !c.checked; }
  ctx.root?.classList?.toggle('odb-has-sel', n > 0);
}

/** 표 머리 왼쪽 칸: 모두 고르기 */
export function leadHead(ctx) {
  const th = ctx.doc.createElement('th');
  th.className = 'odb-row-lead'; th.scope = 'col';
  const all = ctx.doc.createElement('input');
  all.type = 'checkbox'; all.className = 'odb-row-check odb-row-all';
  all.setAttribute('aria-label', '모든 행 고르기');
  const sel = ra(ctx).state.selected;
  const k = selectedPaths(ctx).length;
  all.checked = k > 0 && k >= shownRows(ctx).length;
  all.addEventListener('change', () => {
    if (all.checked) for (const n of shownRows(ctx)) sel.add(n.path); else sel.clear();
    for (const c of ctx.root?.querySelectorAll?.('input.odb-row-one') ?? []) { c.checked = sel.has(c.dataset.row); markSelected(c.closest?.('tr') ?? c, c.checked); }
    syncHead(ctx);
  });
  all.addEventListener('keydown', (e) => {
    if (e.key !== 'Delete' || e.ctrlKey || e.metaKey || e.altKey || e.shiftKey || !selectedPaths(ctx).length) return;
    e.preventDefault(); e.stopPropagation?.();
    trashRows(ctx, selectedPaths(ctx));
  });
  th.append(all);
  return th;
}

/** 표 한 행: 왼쪽 칸(⋮⋮ 손잡이·고르기) + 우클릭·끌어 놓기 */
export function leadCell(tr, note, ctx) {
  const doc = ctx.doc, a = ra(ctx);
  const name = displayValue(getProperty(note, '@name'));
  tr.dataset.path = note.path;
  const td = doc.createElement('td');
  td.className = 'odb-row-lead';
  const grip = doc.createElement('button');
  grip.type = 'button'; grip.className = 'odb-row-grip'; grip.textContent = '⋮⋮';
  grip.title = '끌어 행 순서 바꾸기 · 누르면 메뉴 · Alt+↑/↓ 옮기기';
  grip.setAttribute('aria-label', `${name} 행 손잡이`);
  grip.dataset.row = note.path;
  const box = doc.createElement('input');
  box.type = 'checkbox'; box.className = 'odb-row-check odb-row-one'; box.dataset.row = note.path;
  box.setAttribute('aria-label', `${name} 고르기`);
  box.checked = a.state.selected.has(note.path);
  markSelected(tr, box.checked);
  box.addEventListener('change', () => {
    if (box.checked) a.state.selected.add(note.path); else a.state.selected.delete(note.path);
    markSelected(tr, box.checked); syncHead(ctx);
  });
  grip.addEventListener('click', (e) => { const r = grip.getBoundingClientRect?.(); openRowMenu(ctx, note.path, r ? r.left : e.clientX ?? 0, r ? r.bottom : e.clientY ?? 0); });
  td.append(grip, box);
  tr.append(td);
  tr.addEventListener('contextmenu', (e) => {
    const t = e.target;
    if (t && (t.tagName === 'TEXTAREA' || (t.tagName === 'INPUT' && t.type !== 'checkbox'))) return; // 글 칸은 브라우저 메뉴(붙여넣기 등)
    e.preventDefault(); e.stopPropagation?.();
    openRowMenu(ctx, note.path, e.clientX ?? 0, e.clientY ?? 0);
  });
  if (a.writeOrder) {
    grip.draggable = true;
    grip.addEventListener('dragstart', (e) => {
      dragging = { id: ctx.viewId, paths: targetsFor(ctx, note.path) };
      if (e.dataTransfer) { e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData(ROW_TYPE, note.path); }
      tr.classList?.add('odb-row-dragging');
    });
    grip.addEventListener('dragend', () => { dragging = null; tr.classList?.remove('odb-row-dragging'); });
    const clear = () => tr.classList?.remove('odb-drop-before', 'odb-drop-after');
    const isAfter = (e) => { const r = tr.getBoundingClientRect?.(); return !!r && e.clientY > r.top + r.height / 2; };
    tr.addEventListener('dragover', (e) => {
      if (!dragging || dragging.id !== ctx.viewId) return;
      e.preventDefault(); e.stopPropagation?.();
      if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
      const after = isAfter(e);
      tr.classList?.toggle('odb-drop-after', after); tr.classList?.toggle('odb-drop-before', !after);
    });
    tr.addEventListener('dragleave', clear);
    tr.addEventListener('drop', (e) => {
      if (!dragging || dragging.id !== ctx.viewId) return;
      e.preventDefault(); e.stopPropagation?.();
      const d = dragging; dragging = null; clear();
      return dropRows(ctx, d.paths, note.path, isAfter(e), ctx.group ?? null);
    });
  }
  // 다시 그린 뒤 옮긴 행에 초점(Alt+↑/↓ 를 이어 누를 수 있게)
  const f = a.state.focus;
  if (f && f.path === note.path && Date.now() - f.at < 4000) setTimeout(() => { if (grip.isConnected && !ctx.root?.querySelector?.('.odb-input:focus')) grip.focus(); }, 0);
  return td;
}

/** 표 몸통 키: Alt+↑/↓ 옮기기, Shift+F10·메뉴 키 = 메뉴, Esc = 고르기 풀기 */
export function attachBodyKeys(tbody, ctx) {
  tbody.addEventListener('keydown', (e) => {
    const t = e.target;
    if (!t || isImeKeyEvent(e) || t.tagName === 'SELECT' || t.tagName === 'TEXTAREA' || (t.tagName === 'INPUT' && t.type !== 'checkbox')) return;
    const tr = t.closest?.('tr[data-path]');
    if (!tr) return;
    const path = tr.dataset.path;
    if (e.altKey && !e.ctrlKey && !e.metaKey && (e.key === 'ArrowUp' || e.key === 'ArrowDown')) {
      e.preventDefault(); e.stopPropagation?.();
      return stepRows(ctx, path, e.key === 'ArrowUp' ? 'up' : 'down');
    }
    if ((e.shiftKey && e.key === 'F10') || e.key === 'ContextMenu') {
      e.preventDefault(); e.stopPropagation?.();
      const r = tr.getBoundingClientRect?.();
      openRowMenu(ctx, path, r ? r.left + 24 : 0, r ? r.bottom : 0);
      return;
    }
    if (e.key === 'Delete' && !e.ctrlKey && !e.metaKey && !e.altKey && !e.shiftKey) {
      // 사용자 2026-10-24 'delete로 지우기': 체크한 행(없으면 손잡이·고르기 칸에 초점 있는 이 행) → 행 메뉴 '휴지통으로'와 같은 길(확인 창)
      if (t.isContentEditable) return;
      const own = t === tr || t.classList?.contains('odb-row-grip') || t.classList?.contains('odb-row-one');
      const picked = selectedPaths(ctx);
      if (!picked.length && !own) return;
      e.preventDefault(); e.stopPropagation?.();
      trashRows(ctx, picked.length ? picked : [path]);
      return;
    }
    if (e.key === 'Escape' && ra(ctx).state.selected.size) {
      ra(ctx).state.selected.clear();
      for (const c of ctx.root?.querySelectorAll?.('input.odb-row-one') ?? []) { c.checked = false; markSelected(c.closest?.('tr') ?? c, false); }
      syncHead(ctx);
    }
  });
  setTimeout(() => syncHead(ctx), 0);
}

/** 행 휴지통: 앱 trashNotes(확인 창·.trash·Ctrl+Z) — 행 메뉴와 같은 길. 옮긴 행은 고르기에서 뺀다 */
export async function trashRows(ctx, paths) {
  const a = ra(ctx);
  if (!a?.trash || !paths.length) return false;
  await a.trash(paths);
  for (const p of paths) a.state.selected.delete(p);
  if (ctx.alive?.() !== false) syncHead(ctx);
  return true;
}

/** 묶음 칸(빈 묶음·행 아래 빈 곳)에 놓으면 그 묶음 끝으로 */
export function attachGroupDrop(section, ctx, group) {
  if (!ra(ctx)?.writeOrder) return;
  section.addEventListener('dragover', (e) => { if (dragging && dragging.id === ctx.viewId) { e.preventDefault(); section.classList?.add('odb-drop-group'); } });
  section.addEventListener('dragleave', () => section.classList?.remove('odb-drop-group'));
  section.addEventListener('drop', (e) => {
    section.classList?.remove('odb-drop-group');
    if (!dragging || dragging.id !== ctx.viewId) return;
    e.preventDefault();
    const d = dragging; dragging = null;
    return dropRows(ctx, d.paths, null, true, group);
  });
}

/** 보드 카드 위에 놓기: 그 카드 앞/뒤로 순서 + 다른 열이면 값 바꾸기(열에 놓기는 views.js 의 옛 동작 그대로) */
export function attachCardDrop(card, note, ctx, group, take) {
  if (!ra(ctx)?.writeOrder) return;
  const isAfter = (e) => { const r = card.getBoundingClientRect?.(); return !!r && e.clientY > r.top + r.height / 2; };
  const clear = () => card.classList?.remove('odb-drop-before', 'odb-drop-after');
  card.addEventListener('dragover', (e) => {
    if (!take(false)) return;
    e.preventDefault(); e.stopPropagation?.();
    const after = isAfter(e);
    card.classList?.toggle('odb-drop-after', after); card.classList?.toggle('odb-drop-before', !after);
  });
  card.addEventListener('dragleave', clear);
  card.addEventListener('drop', (e) => {
    const moving = take(true);
    clear();
    if (!moving) return;
    e.preventDefault(); e.stopPropagation?.();
    if (moving.path === note.path) return;
    return dropRows(ctx, [moving.path], note.path, isAfter(e), group);
  });
}
