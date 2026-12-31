// 폴더 DB 전체 페이지(3차 C, 결정 13·14·15·16·19).
// 폴더의 바로 아래 노트 = 행, 머리말 = 속성 값. 설정(보기 탭·속성 정의·열 폭·순서·기본 틀)은 '<폴더>/_db.json'.
// 행을 누르면 오른쪽 옆 창(위 속성 표, 아래 본문 편집기) — 가운데 창·전체 페이지로 바꾸는 단추가 있다.
// 노트 글은 모두 textContent 로만 넣는다. 앱 고리는 mount.js 의 setDbHost 로 받는다.
import { isImeKeyEvent } from "../ime.js";
import { renderView } from './views.js';
import { normalizeNotes } from './query.js';
import { readFrontmatter, renameFrontmatterKey } from './frontmatter.js';
import { CONFIG_NAME, configPath, parseConfig, stringifyConfig, inferConfig, viewSpec, schemaOf, starterConfig, newViewId, VIEW_LABEL } from './dbconfig.js';
import { PROP_TYPES, TYPE_LABEL, COLORS, COLOR_LABEL, STATUS_GROUPS, ROLLUP_FNS, COMPUTED, computeRows, autoColor, DEFAULT_STATUS, normalizeProperty } from './props.js';
import { compileFormula, renameFormulaProp } from './formula.js';
import { renderToolbar } from './toolbar.js';
import { VIEW_TYPES } from './dbspec.js';
import { assertKey } from './yaml.js';
import { rowActions } from './rowui.js';
import { frontmatterText, orderKey } from './rows.js';
import { el, btn } from './dom.js';
import { ymd, hm } from '../datefmt.js';
import { singleFlight } from '../singleflight.js';

import { errText } from "../errtext.js";
export { CONFIG_NAME };
const dirOf = (p) => { const i = p.lastIndexOf('/'); return i < 0 ? '' : p.slice(0, i); };
const baseOf = (p) => p.split('/').at(-1);
const noteNameOf = (p) => baseOf(p).replace(/\.md$/iu, '');

function select(doc, options, value, label) {
  const s = el(doc, 'select', undefined, 'odb-input');
  for (const [v, t] of options) { const o = el(doc, 'option', t); o.value = v; s.append(o); }
  s.value = value ?? '';
  if (label) s.setAttribute('aria-label', label);
  return s;
}

/** 폴더 바로 아래 노트만(하위 폴더 = 하위 페이지는 행이 아님). 원본 객체를 그대로 담아 머리말 캐시가 산다. */
export function folderRows(notes, folder) {
  const out = new Map();
  for (const [p, n] of notes) if (dirOf(p) === folder && /\.md$/iu.test(p)) out.set(p, n);
  return out;
}

/**
 * 표 머리 칸에 끌어 순서 바꾸기·폭 바꾸기·메뉴를 붙인다(전체 페이지·인라인 같이 씀).
 * h: { onMenu(th, prop), onMove(from, to), onWidth(prop, px) }
 */
export function attachHeader(th, prop, h) {
  const doc = th.ownerDocument;
  const label = th.textContent;
  th.replaceChildren();
  const name = btn(doc, label, () => h.onMenu?.(th, prop), `${label} 속성 메뉴`, 'odb-th-name');
  th.append(name);
  if (h.onMove) {
    th.draggable = true;
    th.addEventListener('dragstart', (e) => { e.dataTransfer?.setData('application/x-odb-col', prop); if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move'; th.classList?.add('odb-dragging'); });
    th.addEventListener('dragend', () => th.classList?.remove('odb-dragging'));
    th.addEventListener('dragover', (e) => { if ([...(e.dataTransfer?.types ?? [])].includes('application/x-odb-col')) { e.preventDefault(); th.classList?.add('odb-drop'); } });
    th.addEventListener('dragleave', () => th.classList?.remove('odb-drop'));
    th.addEventListener('drop', (e) => {
      th.classList?.remove('odb-drop');
      const from = e.dataTransfer?.getData('application/x-odb-col');
      if (from && from !== prop) { e.preventDefault(); h.onMove(from, prop); }
    });
  }
  if (h.onWidth) {
    const grip = el(doc, 'span', undefined, 'odb-resize');
    grip.setAttribute('aria-hidden', 'true');
    grip.title = '끌어서 열 폭 바꾸기';
    grip.draggable = false;
    grip.addEventListener('pointerdown', (e) => {
      e.preventDefault(); e.stopPropagation();
      const start = e.clientX, w0 = th.getBoundingClientRect().width;
      th.draggable = false;
      grip.setPointerCapture?.(e.pointerId);
      const move = (ev) => { th.style.width = `${Math.max(60, Math.round(w0 + ev.clientX - start))}px`; };
      const up = (ev) => {
        grip.removeEventListener('pointermove', move); grip.removeEventListener('pointerup', up);
        th.draggable = !!h.onMove;
        h.onWidth(prop, Math.max(60, Math.round(w0 + ev.clientX - start)));
      };
      grip.addEventListener('pointermove', move); grip.addEventListener('pointerup', up);
    });
    th.append(grip);
  }
}
export function moveColumn(columns, from, to) {
  const cols = columns.filter((c) => c !== from);
  const i = cols.indexOf(to);
  if (i < 0 || !columns.includes(from)) return columns;
  cols.splice(columns.indexOf(from) < columns.indexOf(to) ? i + 1 : i, 0, from);
  return cols;
}

/** 틀(묶음 A 의 pages/templates.js). 앱이 아직 페이지 고리를 안 이었으면 기본 틀 셋만. */
async function templateApi(host) {
  if (host.templates) return host.templates;
  const mod = await import('../pages/templates.js');
  return {
    async list() {
      try { return await mod.listTemplates(); } catch { return mod.BUILTIN_TEMPLATES.map((t) => ({ ...t })); }
    },
    apply: (path, tpl) => mod.applyTemplate(path, tpl),
  };
}

const configChains = new WeakMap(); // 볼트 → Map(설정 경로 → 마지막 쓰기) — 같은 DB 를 여러 칸에서 열어도 쓰기는 차례로
function inConfigLock(owner, path, job) {
  let m = configChains.get(owner);
  if (!m) configChains.set(owner, (m = new Map()));
  const run = (m.get(path) || Promise.resolve()).catch(() => {}).then(job);
  m.set(path, run);
  return run;
}
/** 3방향 합치기(최상위 항목 단위): base 에서 mine 이 바꾼 항목만 theirs 위에 얹는다.
 *  shortcut: 두 보기가 같은 항목(예: properties)을 함께 고치면 나중 저장이 이김, 그런 겹침이 잦으면 항목 안까지 합치기 */
function mergeConfig(base, mine, theirs) {
  const out = { ...theirs };
  for (const k of Object.keys(mine)) if (JSON.stringify(mine[k]) !== JSON.stringify(base[k])) out[k] = mine[k];
  return out;
}

/**
 * 폴더 DB 페이지를 el 안에 그린다. host: mount.js 의 앱 고리.
 * 돌려줌: { refresh(), destroy(), openRow(path), config() }
 */
export function mountFolderPage(el0, folder, host) {
  const doc = el0.ownerDocument;
  const root = el(doc, 'section', undefined, 'odb-page');
  root.setAttribute('aria-label', `${noteNameOf(folder) || '볼트'} 데이터베이스`);
  el0.replaceChildren(root);
  let config = null, alive = true, view = null, search = '', saveTimer = null, peek = null, tools = null, headMenu = null;
  const status = el(doc, 'p', '', 'odb-status'); status.setAttribute('role', 'status'); status.setAttribute('aria-live', 'polite');
  const say = (m, err = false) => { status.textContent = m; status.className = err ? 'odb-status odb-error' : 'odb-status'; };
  const head = el(doc, 'header', undefined, 'odb-page-head');
  const tabs = el(doc, 'div', undefined, 'odb-tabs'); tabs.setAttribute('role', 'tablist'); tabs.setAttribute('aria-label', '보기 탭');
  const toolHost = el(doc, 'div', undefined, 'odb-tool-host');
  const body = el(doc, 'div', undefined, 'odb-page-body');
  const viewHost = el(doc, 'div', undefined, 'odb-page-view');
  const peekHost = el(doc, 'aside', undefined, 'odb-peek'); peekHost.hidden = true; peekHost.setAttribute('aria-label', '행 열기');
  body.append(viewHost, peekHost);
  const line = el(doc, 'div', undefined, 'odb-line'); // 보기 탭과 도구를 한 줄에(사용자 2026-12-30)
  line.append(tabs, toolHost);
  root.append(head, line, status, body);

  const cpath = configPath(folder);
  const rowsMap = () => folderRows(host.getNotes(), folder);
  const lookup = (p) => { const n = host.getNotes().get(p); return n ? normalizeNotes(new Map([[p, n]]))[0] : null; };
  const activeView = () => config.views.find((v) => v.id === config.active) ?? config.views[0];
  const schema = () => schemaOf(config);
  const prepare = (rows) => computeRows(rows, { schema: schema(), resolve: (t, from) => host.resolve?.(t, from) ?? null, lookup, fileMeta: (p) => host.fileMeta?.(p), now: () => new Date() });

  const vault = host.vault?.(); // 이 보기를 연 볼트 — 닫히기 전에 볼트를 바꿔도 남은 저장은 이 볼트에 쓴다
  let base = null; // 디스크에서 읽었거나 마지막으로 쓴 설정(합치기 기준)
  // 쓰기는 한 번에 하나 — 쓰는 중에 또 저장하면 끝난 뒤 그때의 최신 설정으로 한 번 더 쓴다(늦게 끝난 앞 쓰기가 새 설정을 덮지 않게).
  // 같은 설정 파일을 연 다른 보기와도 한 줄로 서서, 디스크 최신판에 이 보기가 바꾼 항목만 얹는다
  const writeConfig = singleFlight(() => inConfigLock(vault ?? host, cpath, async () => {
    try {
      const mine = parseConfig(stringifyConfig(config));
      let disk = null;
      // 없을 때만 이 보기 설정 그대로 — 그 밖의 읽기·JSON 오류면 쓰지 않는다(옛 설정으로 다른 보기·바깥 변경을 덮지 않게, '없음' 판단은 load() 와 같음)
      if (base) try { disk = parseConfig(await host.readText(cpath, vault)); } catch (e) { if (vault !== host.vault?.() || host.hasFile?.(cpath) !== false) throw e; }
      const next = disk ? mergeConfig(base, mine, disk) : mine;
      await host.writeText(cpath, stringifyConfig(next), vault);
      // 다른 보기가 쓴 항목은 받고(쓰는 사이 여기서 더 고친 항목은 지킴), 설정 객체는 그대로 — 화면이 쥔 보기 객체가 떨어져 나가지 않게
      const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
      for (const k of Object.keys(next)) if (!same(next[k], mine[k]) && same(config[k], mine[k])) config[k] = next[k];
      base = next;
    } catch (e) { say(`설정을 저장하지 못했어요: ${errText(e)}`, true); }
  }));
  function saveConfig(now = false) {
    clearTimeout(saveTimer);
    const run = () => { saveTimer = null; return writeConfig(); };
    if (now) return run();
    saveTimer = setTimeout(run, 250);
    return null;
  }
  function changed({ rerender = true, keepTools = false } = {}) { config = parseConfig(stringifyConfig(config)); saveConfig(); if (rerender) draw(keepTools); }

  async function load() {
    let text = null;
    try { text = await host.readText(cpath); }
    catch (e) {
      // 볼트마다 '없음' 오류 모양이 달라, 앱 색인이 없다고 할 때만 새로 만든다 — 그 밖의 읽기 오류로 기존 설정을 덮지 않게
      if (host.hasFile?.(cpath) !== false) { if (alive) root.replaceChildren(el(doc, 'p', `설정을 읽지 못했어요: ${e?.message ?? e}`, 'odb-error')); return; }
    }
    if (!alive) return;
    if (text === null) {
      const rows = normalizeNotes(rowsMap());
      config = rows.length ? inferConfig(rows) : starterConfig(noteNameOf(folder));
      config.title = config.title || noteNameOf(folder);
      await saveConfig(true); // 폴더를 DB 로 연 순간 설정 파일이 생긴다(나무가 DB 로 알아봄)
    } else {
      try { config = parseConfig(text); base = parseConfig(text); }
      catch (e) { root.replaceChildren(el(doc, 'p', e.message, 'odb-error')); return; }
    }
    draw();
  }

  // ---- 머리(제목) ----
  function drawHead() {
    head.replaceChildren();
    const title = el(doc, 'h1', config.title || noteNameOf(folder) || '볼트', 'odb-page-title');
    title.tabIndex = 0;
    title.title = '눌러서 DB 이름 바꾸기(설정에만, 폴더 이름은 그대로)';
    title.addEventListener('click', () => {
      const input = el(doc, 'input', undefined, 'odb-input odb-title-input');
      input.value = config.title || noteNameOf(folder); input.setAttribute('aria-label', 'DB 이름');
      const done = (ok) => { if (ok) { config.title = Array.from(input.value.trim()).slice(0, 200).join(""); changed({ rerender: false }); } drawHead(); };
      input.addEventListener('keydown', (e) => { if (isImeKeyEvent(e)) return; if (e.key === 'Enter') done(true); if (e.key === 'Escape') done(false); });
      input.addEventListener('blur', () => done(true));
      head.replaceChildren(input); input.focus();
    });
    head.append(title, el(doc, 'span', `${folder || '/'} · ${rowsMap().size}개 페이지`, 'odb-page-path'));
  }

  // ---- 보기 탭 ----
  function drawTabs() {
    tabs.replaceChildren();
    for (const v of config.views) {
      const t = btn(doc, v.name, () => { if (config.active !== v.id) { config.active = v.id; changed(); } }, undefined, 'odb-tab');
      t.setAttribute('role', 'tab');
      t.setAttribute('aria-selected', String(v.id === config.active));
      t.dataset.view = v.id;
      t.dataset.type = v.type;
      t.title = `${VIEW_LABEL[v.type]} 보기 · 두 번 누르거나 우클릭하면 이름·종류·지우기`;
      const menu = (e) => { e?.preventDefault?.(); tabMenu(v, t); };
      t.addEventListener('dblclick', menu);
      t.addEventListener('contextmenu', menu);
      tabs.append(t);
    }
    const add = btn(doc, '+ 보기', () => addViewMenu(add), '보기 더하기', 'odb-tab odb-tab-add');
    tabs.append(add);
  }
  function popAt(anchor, build, cls = '') {
    closeHeadMenu();
    const pop = el(doc, 'div', undefined, `odb-pop odb-float ${cls}`.trim());
    pop.setAttribute('role', 'dialog');
    const r = anchor.getBoundingClientRect?.(), rr = root.getBoundingClientRect?.();
    if (r && rr && pop.style) { pop.style.left = `${Math.max(0, r.left - rr.left)}px`; pop.style.top = `${r.bottom - rr.top + 4}px`; }
    pop.addEventListener('keydown', (e) => { if (isImeKeyEvent(e)) return; if (e.key === 'Escape') { e.preventDefault(); closeHeadMenu(); anchor.focus?.(); } });
    build(pop);
    root.append(pop);
    headMenu = pop;
    pop.querySelector?.('input, select, button')?.focus?.();
    return pop;
  }
  function closeHeadMenu() { headMenu?.remove(); headMenu = null; }
  function addViewMenu(anchor) {
    popAt(anchor, (p) => {
      p.append(el(doc, 'div', '새 보기 종류', 'odb-pop-head'));
      for (const type of VIEW_TYPES) {
        p.append(btn(doc, VIEW_LABEL[type], () => {
          const cur = activeView();
          const v = { id: newViewId(), name: VIEW_LABEL[type], type, columns: [...cur.columns], widths: {}, filter: [], sort: [] };
          config.views.push(v); config.active = v.id; closeHeadMenu(); changed();
        }, `${VIEW_LABEL[type]} 보기 더하기`, 'odb-pop-item'));
      }
    });
  }
  function tabMenu(v, anchor) {
    popAt(anchor, (p) => {
      const name = el(doc, 'input', undefined, 'odb-input'); name.value = v.name; name.setAttribute('aria-label', '보기 이름');
      const type = select(doc, VIEW_TYPES.map((t) => [t, VIEW_LABEL[t]]), v.type, '보기 종류');
      const save = () => { v.name = Array.from(name.value.trim()).slice(0, 120).join("") || VIEW_LABEL[type.value]; v.type = type.value; closeHeadMenu(); changed(); };
      name.addEventListener('keydown', (e) => { if (!isImeKeyEvent(e) && e.key === 'Enter') save(); });
      const foot = el(doc, 'div', undefined, 'odb-pop-foot');
      foot.append(btn(doc, '바꾸기', save), btn(doc, '복제', () => {
        const c = { ...v, id: newViewId(), name: `${v.name} 사본`, columns: [...v.columns], filter: [...v.filter], sort: [...v.sort], widths: { ...v.widths } };
        config.views.splice(config.views.indexOf(v) + 1, 0, c); config.active = c.id; closeHeadMenu(); changed();
      }, '이 보기 복제'));
      if (config.views.length > 1) foot.append(btn(doc, '지우기', () => {
        config.views = config.views.filter((x) => x !== v);
        if (config.active === v.id) config.active = config.views[0].id;
        closeHeadMenu(); changed();
      }, '이 보기 지우기', 'odb-button odb-danger'));
      foot.append(btn(doc, '닫기', closeHeadMenu));
      p.append(el(doc, 'div', '보기 설정', 'odb-pop-head'), name, type, foot);
    });
  }

  // ---- 도구 줄 ----
  function drawTools() {
    const v = activeView();
    let spec;
    try { spec = viewSpec(config, v, folder); } catch { spec = { view: v.type, columns: v.columns, filter: v.filter, sort: v.sort, group: v.group }; }
    tools = renderToolbar(doc, {
      spec, props: [...config.properties.map((p) => p.name)], schema: schema(), search,
      onSpec: (next) => {
        const cur = activeView(); // 설정은 바꿀 때마다 새 객체 — 지금 것을 고친다
        cur.filter = next.filter; cur.sort = next.sort;
        if (next.group) cur.group = next.group; else delete cur.group;
        changed({ keepTools: true }); // 열린 거르기 창을 닫지 않고 보기만 다시 그린다
      },
      onSearch: (q) => { search = q; view?.setSearch?.(q); },
      onNew: (tplId) => newRow(tplId),
      templates: async () => (await (await templateApi(host)).list()).map((t) => ({ id: t.id, name: t.name, tpl: t })),
      defaultTemplate: config.template,
      onDefault: (id) => { config.template = id; changed({ rerender: false }); drawTools(); },
    });
    toolHost.replaceChildren(tools);
  }

  // ---- 보기 ----
  function draw(keepTools = false) {
    if (!alive || !config) return;
    closeHeadMenu();
    drawHead(); drawTabs();
    if (!keepTools || !tools) drawTools();
    view?.destroy?.();
    const v = activeView();
    let spec;
    try { spec = viewSpec(config, v, folder); }
    catch (e) { view = null; viewHost.replaceChildren(el(doc, 'p', `보기 설정을 확인해 주세요: ${errText(e)}`, 'odb-error')); return; }
    view = renderView(viewHost, spec, rowsMap(), {
      getNotes: rowsMap, onEdit: host.onEdit, onOpen: (p) => openRow(p), openNote: (p) => openRow(p), resolveCover: host.resolveCover,
      schema: schema(), prepare, search, groupRows: true,
      resolveLink: (t, from) => host.resolve?.(t, from) ?? null,
      candidates: (def) => def.folder !== undefined ? [...folderRows(host.getNotes(), def.folder).keys()].map((p) => ({ path: p, name: noteNameOf(p) })).sort((a, b) => a.name.localeCompare(b.name, 'ko')) : [],
      addOption: (prop, name) => { const d = config.properties.find((p) => p.name === prop); if (d?.options && !d.options.some((o) => o.name === name)) { d.options.push({ name, color: autoColor(name), ...(d.type === 'status' ? { group: 'todo' } : {}) }); saveConfig(); } },
      headerCell: (th, prop) => {
        const def = schema().get(prop);
        if (def) th.dataset.type = def.type;
        attachHeader(th, prop, {
          onMenu: (cell) => propMenu(cell, prop),
          onMove: (from, to) => { const cur = activeView(); cur.columns = moveColumn(cur.columns, from, to); changed(); },
          onWidth: (p, w) => { const cur = activeView(); cur.widths = { ...cur.widths, [p]: w }; changed({ rerender: false }); },
        });
      },
      addColumn: (th) => { th.append(btn(doc, '+', () => addPropMenu(th), '속성 더하기', 'odb-th-name odb-th-add')); },
      rowActions: rows, // 행 우클릭 메뉴·끌어 옮기기(2026-10-24)
    });
    if (peek) peek.refresh();
  }

  // ---- 속성 머리 메뉴 ----
  function propMenu(anchor, prop) {
    const v = activeView();
    const def = config.properties.find((p) => p.name === prop);
    popAt(anchor, (p) => {
      p.append(el(doc, 'div', prop === '@name' ? '이름(파일 이름)' : `${prop} · ${TYPE_LABEL.get(def?.type ?? 'text')}`, 'odb-pop-head'));
      if (prop !== '@name') {
        const name = el(doc, 'input', undefined, 'odb-input'); name.value = prop; name.setAttribute('aria-label', '속성 이름');
        const type = select(doc, PROP_TYPES, def?.type ?? 'text', '속성 종류');
        const row1 = el(doc, 'div', undefined, 'odb-rule'); row1.append(name, type);
        p.append(row1);
        const extra = el(doc, 'div', undefined, 'odb-prop-extra');
        p.append(extra);
        const draft = normalizeProperty({ ...(def ?? { name: prop, type: 'text' }) }) ?? { name: prop, type: 'text' };
        const drawExtra = () => { extra.replaceChildren(); buildExtra(extra, draft); };
        type.addEventListener('change', () => {
          draft.type = type.value;
          Object.assign(draft, normalizeProperty({ ...draft, options: draft.options?.length ? draft.options : guessOptions(prop, type.value) }));
          drawExtra();
        });
        drawExtra();
        const foot = el(doc, 'div', undefined, 'odb-pop-foot');
        const err = el(doc, 'span', '', 'odb-error'); err.setAttribute('role', 'alert');
        foot.append(btn(doc, '저장', async () => {
          const nextName = name.value.trim();
          try { assertKey(nextName); if (nextName.startsWith('@')) throw new Error('@ 로 시작하는 이름은 쓸 수 없어요.'); } catch (e) { err.textContent = e.message; return; }
          if (nextName !== prop && config.properties.some((x) => x.name === nextName)) { err.textContent = `이미 '${nextName}' 속성이 있어요.`; return; }
          if (draft.type === 'formula') { const c = compileFormula(draft.formula || ''); if (c.error) { err.textContent = `수식: ${c.error}`; return; } }
          const nd = normalizeProperty({ ...draft, name: nextName });
          if (nextName !== prop) {
            const ok = await renameEverywhere(prop, nextName, !COMPUTED.has(nd.type));
            if (!ok) return;
          }
          const i = config.properties.findIndex((x) => x.name === prop);
          if (i >= 0) config.properties[i] = nd; else config.properties.push(nd);
          closeHeadMenu(); changed();
        }), btn(doc, '닫기', closeHeadMenu), err);
        p.append(foot);
      }
      const acts = el(doc, 'div', undefined, 'odb-pop-list');
      acts.append(
        btn(doc, '↑ 오름차순 정렬', () => { v.sort = [{ prop, dir: 'asc' }]; closeHeadMenu(); changed(); }, undefined, 'odb-pop-item'),
        btn(doc, '↓ 내림차순 정렬', () => { v.sort = [{ prop, dir: 'desc' }]; closeHeadMenu(); changed(); }, undefined, 'odb-pop-item'),
        btn(doc, '이 속성으로 거르기', () => { v.filter = [...v.filter, { prop, op: 'not-empty' }]; closeHeadMenu(); changed(); }, undefined, 'odb-pop-item'),
      );
      if (prop !== '@name') {
        acts.append(btn(doc, '이 보기에서 숨기기', () => { v.columns = v.columns.filter((c) => c !== prop); closeHeadMenu(); changed(); }, undefined, 'odb-pop-item'));
        acts.append(btn(doc, '속성 지우기(설정에서만, 노트 값은 둠)', () => {
          config.properties = config.properties.filter((x) => x.name !== prop);
          for (const vv of config.views) { vv.columns = vv.columns.filter((c) => c !== prop); delete vv.widths[prop]; }
          closeHeadMenu(); changed();
        }, undefined, 'odb-pop-item odb-danger'));
      }
      p.append(acts);
    }, 'odb-prop-menu');
  }
  function guessOptions(prop, type) {
    if (!['select', 'multi', 'status'].includes(type)) return [];
    const seen = new Set();
    for (const n of normalizeNotes(rowsMap())) { const v = n.frontmatter[prop]; for (const x of Array.isArray(v) ? v : [v]) if (typeof x === 'string' && x.trim()) seen.add(x.trim()); if (seen.size > 50) break; }
    if (type === 'status' && !seen.size) return DEFAULT_STATUS.map((o) => ({ ...o }));
    return [...seen].map((name) => ({ name, color: autoColor(name), ...(type === 'status' ? { group: /완료|끝|done/iu.test(name) ? 'done' : /진행|doing/iu.test(name) ? 'doing' : 'todo' } : {}) }));
  }
  function buildExtra(box, d) {
    if (['select', 'multi', 'status'].includes(d.type)) {
      box.append(el(doc, 'div', '옵션', 'odb-pop-sub'));
      const list = el(doc, 'div', undefined, 'odb-pop-list');
      const drawOpts = () => {
        list.replaceChildren();
        d.options.forEach((o, i) => {
          const row = el(doc, 'div', undefined, 'odb-rule');
          const n = el(doc, 'input', undefined, 'odb-input'); n.value = o.name; n.setAttribute('aria-label', `옵션 ${i + 1} 이름`);
          n.addEventListener('change', () => { o.name = n.value.trim() || o.name; });
          const c = select(doc, COLORS.map((x) => [x, COLOR_LABEL.get(x)]), o.color, `옵션 ${i + 1} 색`);
          c.className += ` odb-c-${o.color}`;
          c.addEventListener('change', () => { o.color = c.value; c.className = `odb-input odb-c-${c.value}`; });
          row.append(n, c);
          if (d.type === 'status') { const g = select(doc, STATUS_GROUPS, o.group, `옵션 ${i + 1} 묶음`); g.addEventListener('change', () => { o.group = g.value; }); row.append(g); }
          row.append(btn(doc, '✕', () => { d.options.splice(i, 1); drawOpts(); }, `옵션 ${i + 1} 지우기`, 'odb-button odb-x'));
          list.append(row);
        });
      };
      drawOpts();
      box.append(list, btn(doc, '+ 옵션', () => { const name = `옵션 ${d.options.length + 1}`; d.options.push({ name, color: autoColor(name), ...(d.type === 'status' ? { group: 'todo' } : {}) }); drawOpts(); }));
    } else if (d.type === 'relation') {
      const folders = (host.folders?.() ?? []).filter((f) => f !== undefined);
      const s = select(doc, [['', '(볼트 맨 위)'], ...folders.map((f) => [f, f])], d.folder ?? '', '관계 대상 폴더(DB)');
      s.addEventListener('change', () => { d.folder = s.value; });
      box.append(el(doc, 'div', '연결할 DB(폴더) — 값은 머리말에 [[링크]] 목록으로 저장', 'odb-pop-sub'), s);
    } else if (d.type === 'rollup') {
      const rels = config.properties.filter((p) => p.type === 'relation').map((p) => [p.name, p.name]);
      const r = select(doc, [['', '관계 고르기'], ...rels], d.rollup?.relation, '롤업할 관계');
      const t = el(doc, 'input', undefined, 'odb-input'); t.value = d.rollup?.target ?? ''; t.placeholder = '대상 노트의 속성 이름'; t.setAttribute('aria-label', '대상 속성');
      const f = select(doc, ROLLUP_FNS, d.rollup?.fn ?? 'count', '계산');
      const upd = () => { d.rollup = { relation: r.value, target: t.value.trim(), fn: f.value }; };
      r.addEventListener('change', upd); t.addEventListener('change', upd); f.addEventListener('change', upd);
      upd();
      box.append(el(doc, 'div', '롤업 — 관계로 이은 노트의 값을 모아 계산', 'odb-pop-sub'), r, t, f);
    } else if (d.type === 'formula') {
      const ta = el(doc, 'textarea', undefined, 'odb-input odb-formula'); ta.value = d.formula ?? ''; ta.setAttribute('aria-label', '수식');
      ta.placeholder = 'if(prop("상태") == "완료", "✓", "") · dateBetween(prop("마감"), today(), "days")';
      const msg = el(doc, 'p', '', 'odb-formula-msg'); msg.setAttribute('role', 'status');
      const check = () => { d.formula = ta.value; const c = compileFormula(ta.value); msg.textContent = !ta.value.trim() ? '식을 써 주세요.' : c.error ? `✕ ${c.error}` : '✓ 읽을 수 있는 식이에요.'; msg.className = c.error ? 'odb-formula-msg odb-error' : 'odb-formula-msg'; };
      ta.addEventListener('input', check);
      check();
      box.append(el(doc, 'div', '수식 — prop("이름")·+ - * /·if·concat·dateBetween 등', 'odb-pop-sub'), ta, msg);
    } else if (d.type === 'date') {
      box.append(el(doc, 'div', '값: 2026-10-24 또는 범위 2026-10-24/2026-10-30', 'odb-pop-sub'));
    }
  }
  function addPropMenu(anchor) {
    const v = activeView();
    popAt(anchor, (p) => {
      const name = el(doc, 'input', undefined, 'odb-input'); name.placeholder = '새 속성 이름'; name.setAttribute('aria-label', '새 속성 이름');
      const type = select(doc, PROP_TYPES, 'text', '새 속성 종류');
      const err = el(doc, 'span', '', 'odb-error'); err.setAttribute('role', 'alert');
      const add = () => {
        const n = name.value.trim();
        try { assertKey(n); if (n.startsWith('@')) throw new Error('@ 로 시작하는 이름은 쓸 수 없어요.'); } catch (e) { err.textContent = e.message; return; }
        if (config.properties.some((x) => x.name === n)) { if (!v.columns.includes(n)) v.columns.push(n); closeHeadMenu(); changed(); return; }
        const d = normalizeProperty({ name: n, type: type.value, options: guessOptions(n, type.value), formula: type.value === 'formula' ? '""' : undefined });
        config.properties.push(d); v.columns.push(n); closeHeadMenu(); changed();
      };
      name.addEventListener('keydown', (e) => { if (!isImeKeyEvent(e) && e.key === 'Enter') add(); });
      const foot = el(doc, 'div', undefined, 'odb-pop-foot'); foot.append(btn(doc, '더하기', add), btn(doc, '닫기', closeHeadMenu), err);
      p.append(el(doc, 'div', '속성 더하기', 'odb-pop-head'), name, type, foot);
      const hidden = config.properties.filter((x) => !v.columns.includes(x.name));
      if (hidden.length) {
        const list = el(doc, 'div', undefined, 'odb-pop-list');
        list.append(el(doc, 'div', '숨긴 속성 다시 보이기', 'odb-pop-sub'));
        for (const x of hidden) list.append(btn(doc, `${x.name} (${TYPE_LABEL.get(x.type)})`, () => { v.columns.push(x.name); closeHeadMenu(); changed(); }, undefined, 'odb-pop-item'));
        p.append(list);
      }
    });
  }
  /** 속성 이름 바꾸기: 설정 + 모든 행 머리말의 키 이름 */
  async function renameEverywhere(from, to, inNotes) {
    if (inNotes) {
      const paths = [...rowsMap().keys()];
      let done = 0;
      for (const p of paths) {
        try {
          const text = await host.readText(p);
          const next = renameFrontmatterKey(text, from, to);
          if (next !== text) { await host.writeNote(p, next); done++; }
        } catch (e) { say(`'${noteNameOf(p)}' 에서 이름을 바꾸지 못했어요: ${errText(e)}`, true); return false; }
      }
      say(`${done}개 노트의 속성 이름을 바꿨어요.`);
    }
    for (const v of config.views) {
      v.columns = v.columns.map((c) => c === from ? to : c);
      if (v.widths[from]) { v.widths[to] = v.widths[from]; delete v.widths[from]; }
      v.filter = v.filter.map((f) => f.prop === from ? { ...f, prop: to } : f);
      v.sort = v.sort.map((s) => s.prop === from ? { ...s, prop: to } : s);
      for (const k of ['group', 'date', 'cover']) if (v[k] === from) v[k] = to;
    }
    for (const p of config.properties) if (p.type === 'rollup' && p.rollup.relation === from) p.rollup.relation = to;
    for (const p of config.properties) if (p.type === 'formula' && p.formula) p.formula = renameFormulaProp(p.formula, from, to);
    return true;
  }

  // ---- 새 행 ----
  async function newRow(tplId) {
    try {
      const fm = ['---', `created: ${JSON.stringify(stamp())}`];
      const v = activeView();
      // 지금 보기가 '같음' 으로 거르고 있으면 그 값을 미리 넣는다(새 행이 바로 보이게)
      for (const f of v.filter) if (f.op === '=' && f.prop && !f.prop.startsWith('@') && !COMPUTED.has(schema().get(f.prop)?.type) && f.value !== null && f.value !== '') fm.push(`${JSON.stringify(f.prop)}: ${JSON.stringify(f.value)}`);
      fm.push('---', '');
      const path = await host.createNote(folder, '제목 없음', fm.join('\n'));
      const id = tplId ?? config.template;
      if (id) {
        const api = await templateApi(host);
        const tpl = (await api.list()).find((t) => t.id === id);
        if (tpl) await api.apply(path, tpl);
      }
      say(`'${noteNameOf(path)}' 행을 만들었어요.`);
      openRow(path);
      return path;
    } catch (e) { say(`새 행을 만들지 못했어요: ${errText(e)}`, true); return null; }
  }
  const stamp = () => { const d = new Date(); return `${ymd(d)}T${hm(d)}`; };

  // ---- 행 메뉴·직접 순서(사용자 2026-10-24) — 순서는 지금 보기의 order(_db.json) ----
  const rows = rowActions(host, {
    folder,
    state: { selected: new Set(), focus: null }, // 다시 그려도 고른 행·초점이 남게 페이지가 가진다
    open: (p) => openRow(p),
    async writeOrder(keys, { clearSort = false } = {}) {
      const cur = activeView();
      const have = new Set([...rowsMap().keys()].map((p) => orderKey(p, folder))); // 지운·옮긴 노트 열쇠는 남기지 않는다
      cur.order = keys.filter((k) => have.has(k));
      if (clearSort) cur.sort = [];
      changed();
    },
    async create(values) { // 메뉴 '위/아래에 새 행': 옆 창은 열지 않고 기본 틀만 입힌다
      const path = await host.createNote(folder, '제목 없음', frontmatterText(values, stamp()));
      if (config.template) {
        const api = await templateApi(host);
        const tpl = (await api.list()).find((t) => t.id === config.template);
        if (tpl) await api.apply(path, tpl);
      }
      return path;
    },
  });

  // ---- 옆 창(행 열기) ----
  function openRow(path) {
    if (config.peek === 'full') { host.openFull?.(path); return; }
    peek?.destroy();
    peek = openPeek(path);
  }
  function openPeek(path) {
    peekHost.hidden = false;
    peekHost.className = `odb-peek odb-peek-${config.peek === 'center' ? 'center' : 'side'}`;
    root.classList?.toggle('odb-has-peek', config.peek !== 'center');
    const bar = el(doc, 'div', undefined, 'odb-peek-bar');
    const setMode = (m) => { config.peek = m; changed({ rerender: false }); if (m === 'full') { close(); host.openFull?.(path); } else { peek?.destroy(); peek = openPeek(path); } };
    const modeBtn = (m, label) => { const b = btn(doc, label, () => setMode(m), `${label}로 열기`, 'odb-button odb-small'); b.setAttribute('aria-pressed', String(config.peek === m)); return b; };
    bar.append(modeBtn('side', '옆 창'), modeBtn('center', '가운데'), btn(doc, '전체 페이지', () => { close(); host.openFull?.(path); }, '전체 페이지로 열기', 'odb-button odb-small'),
      btn(doc, '닫기', () => close(), '옆 창 닫기', 'odb-button odb-small odb-peek-close'));
    const title = el(doc, 'h2', noteNameOf(path), 'odb-peek-title');
    const recordHost = el(doc, 'div', undefined, 'odb-peek-props');
    const bodyHost = el(doc, 'div', undefined, 'odb-peek-body');
    peekHost.replaceChildren(bar, title, recordHost, bodyHost);
    let record = null, editor = null, saveT = null, destroyed = false, pendingBody = null;
    // 본문은 이 보기를 연 볼트에 쓴다 — 닫을 때 남은 저장도 바로 써서, 볼트를 바꾼 뒤 새 볼트 같은 경로에 쓰지 않게
    const writeBody = async () => {
      clearTimeout(saveT); saveT = null;
      const bodyText = pendingBody; pendingBody = null;
      if (bodyText === null) return;
      try {
        const cur = await host.readText(path, vault);
        let end = 0; try { end = readFrontmatter(cur).end; } catch { end = 0; }
        const next = cur.slice(0, end) + bodyText;
        if (next !== cur) await host.writeNote(path, next, vault);
      } catch (e) { say(`본문을 저장하지 못했어요: ${errText(e)}`, true); }
    };
    const one = () => { const n = host.getNotes().get(path); return n ? new Map([[path, n]]) : new Map(); };
    const drawRecord = () => {
      record?.destroy();
      record = renderView(recordHost, { source: {}, view: 'list', columns: ['@name', ...config.properties.map((p) => p.name)] }, one(), {
        getNotes: one, onEdit: host.onEdit, schema: schema(), prepare, record: true,
        resolveLink: (t, from) => host.resolve?.(t, from) ?? null, openNote: (p) => openRow(p),
        candidates: (def) => [...folderRows(host.getNotes(), def.folder ?? '').keys()].map((p) => ({ path: p, name: noteNameOf(p) })),
        addOption: (prop, name) => { const d = config.properties.find((p) => p.name === prop); if (d?.options && !d.options.some((o) => o.name === name)) { d.options.push({ name, color: autoColor(name) }); saveConfig(); } },
      });
    };
    drawRecord();
    (async () => {
      let text = '';
      try { text = await host.readText(path, vault); } catch (e) { bodyHost.textContent = `노트를 읽지 못했어요: ${errText(e)}`; return; }
      if (destroyed) return;
      let fmEnd = 0;
      try { fmEnd = readFrontmatter(text).end; } catch { fmEnd = 0; }
      const save = (bodyText) => { pendingBody = bodyText; clearTimeout(saveT); saveT = setTimeout(writeBody, 500); };
      if (host.createBodyEditor) editor = host.createBodyEditor(bodyHost, { text: text.slice(fmEnd), path, onChange: save });
      else {
        const ta = el(doc, 'textarea', undefined, 'odb-input odb-peek-text'); ta.value = text.slice(fmEnd); ta.setAttribute('aria-label', '본문');
        ta.addEventListener('input', () => save(ta.value));
        bodyHost.replaceChildren(ta);
        editor = { destroy() {} };
      }
    })();
    function close() { destroy(); peek = null; peekHost.hidden = true; peekHost.replaceChildren(); root.classList?.remove('odb-has-peek'); }
    function destroy() { destroyed = true; void writeBody(); record?.destroy(); editor?.destroy?.(); }
    return { path, refresh: () => { if (host.getNotes().has(path)) record?.refresh(one()); else close(); }, destroy, close };
  }

  load();
  return {
    refresh() { if (!alive || !config) return; drawHead(); view?.refresh(rowsMap()); peek?.refresh(); },
    destroy() { alive = false; if (saveTimer) { clearTimeout(saveTimer); saveTimer = null; void saveConfig(true); } peek?.destroy(); view?.destroy?.(); root.remove(); }, // 닫을 때 남은 설정 저장은 버리지 않고 바로 쓴다
    openRow: (p) => openRow(p),
    newRow: (t) => newRow(t),
    config: () => config,
    reload: () => load(),
    get element() { return root; },
  };
}

/** 새 DB: parent 아래 폴더를 만들고 첫 설정(상태·날짜·태그, 표·보드)을 쓴다. 돌려줌: 폴더 경로 */
export async function createFolderDb(host, parent, name) {
  const clean = String(name ?? '').trim();
  if (!clean || /[\\/:*?"<>|#^[\]]/u.test(clean) || clean === '.' || clean === '..') throw new Error('폴더 이름에 \\ / : * ? " < > | # ^ [ ] 는 쓸 수 없어요.');
  const folder = (parent ? `${parent}/` : '') + clean;
  if (host.hasFile?.(configPath(folder))) return folder;
  await host.mkdir?.(folder);
  await host.writeText(configPath(folder), stringifyConfig(starterConfig(clean)));
  return folder;
}
