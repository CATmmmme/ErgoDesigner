// DB 도구 줄(3차 C, 결정 16·19): 거르기·정렬·묶기·찾기·'새로'(▾ 틀 고르기). YAML 을 손으로 쓰지 않아도 된다.
// 폴더 DB 전체 페이지와 인라인 ```odb 가 같이 쓴다. 글은 모두 textContent.
import { foldLine } from "../ui/foldline.js";
import { isImeKeyEvent } from "../ime.js";
import { FILTER_OPS, VIEW_TYPES } from './dbspec.js';
import { TYPE_LABEL } from './props.js';
import { el, btn } from './dom.js';

export const OP_LABEL = { '=': '같음', '!=': '같지 않음', '>': '보다 큼', '<': '보다 작음', contains: '포함', empty: '비어 있음', 'not-empty': '비어 있지 않음' };
export const VIEW_LABEL = { table: '표', board: '보드', calendar: '달력', gallery: '갤러리', list: '목록' };

function select(doc, options, value, label) {
  const s = el(doc, 'select', undefined, 'odb-input');
  for (const [v, t] of options) { const o = el(doc, 'option', t); o.value = v; s.append(o); }
  s.value = value;
  if (label) s.setAttribute('aria-label', label);
  return s;
}
const propLabel = (p) => p === '@name' ? '이름' : p === '@path' ? '경로' : p;

/** 거르기 값: 문자열 입력을 속성 종류에 맞게 */
export function filterValue(type, text) {
  const t = String(text ?? '').trim();
  if (type === 'number' && t !== '' && Number.isFinite(Number(t))) return Number(t);
  if (type === 'checkbox') return t === 'true';
  return t;
}

/**
 * opts: { spec, props: [이름], schema: Map, search, onSpec(nextSpec), onSearch(q), onNew(templateId|null),
 *         templates: () => Promise<[{id, name}]>, defaultTemplate, onDefault(id|null), viewTypes: bool, applyOnClose: bool }
 * 돌려줌: 도구 줄 요소. 바깥에서 spec 이 바뀌면 다시 만든다.
 */
export function renderToolbar(doc, opts) {
  const bar = el(doc, 'div', undefined, 'odb-tools');
  bar.setAttribute('role', 'toolbar');
  bar.setAttribute('aria-label', 'DB 도구');
  let spec = { ...opts.spec, filter: [...opts.spec.filter], sort: [...opts.spec.sort] };
  const props = ['@name', ...opts.props.filter((p) => p !== '@name')];
  const typeOf = (p) => opts.schema?.get(p)?.type ?? 'text';
  let pop = null, dirty = false;
  const apply = () => { dirty = true; if (!opts.applyOnClose) { dirty = false; opts.onSpec({ ...spec }); } refreshCounts(); };
  const closePop = () => {
    if (!pop) return;
    pop.remove(); pop = null;
    if (dirty) { dirty = false; opts.onSpec({ ...spec }); }
  };
  function openPop(name, build, anchor) {
    const same = pop?.dataset.name === name;
    closePop();
    if (same) return;
    pop = el(doc, 'div', undefined, 'odb-pop odb-tools-pop');
    pop.dataset.name = name;
    pop.setAttribute('role', 'dialog');
    pop.setAttribute('aria-label', anchor.textContent);
    pop.addEventListener('keydown', (e) => { if (isImeKeyEvent(e)) return; if (e.key === 'Escape') { e.preventDefault(); closePop(); anchor.focus?.(); } });
    build(pop);
    bar.append(pop);
    pop.querySelector?.('select, input, button')?.focus?.();
  }

  if (opts.viewTypes) {
    const vt = select(doc, VIEW_TYPES.map((t) => [t, VIEW_LABEL[t]]), spec.view, '보기 종류');
    vt.addEventListener('change', () => {
      spec.view = vt.value;
      if (spec.view === 'board' && !spec.group) spec.group = props.find((p) => ['status', 'select'].includes(typeOf(p))) ?? props.find((p) => p !== '@name' && !p.startsWith('@'));
      if (spec.view === 'calendar' && !spec.date) spec.date = props.find((p) => typeOf(p) === 'date') ?? props.find((p) => /날짜|date|due/iu.test(p));
      dirty = true; closePop(); if (dirty) { dirty = false; opts.onSpec({ ...spec }); }
    });
    bar.append(vt);
  }

  const fBtn = btn(doc, '거르기', () => openPop('filter', buildFilter, fBtn), '거르기 조건', 'odb-button odb-tool');
  const sBtn = btn(doc, '정렬', () => openPop('sort', buildSort, sBtn), '정렬', 'odb-button odb-tool');
  const gBtn = btn(doc, '묶기', () => openPop('group', buildGroup, gBtn), '묶기', 'odb-button odb-tool');
  const find = el(doc, 'input', undefined, 'odb-input odb-find');
  find.type = 'search'; find.placeholder = '찾기'; find.value = opts.search ?? ''; find.setAttribute('aria-label', '이 DB 에서 찾기');
  let t = null;
  find.addEventListener('input', () => { clearTimeout(t); t = setTimeout(() => opts.onSearch?.(find.value), 150); });
  bar.append(fBtn, sBtn, gBtn, find);
  if (opts.onNew) {
    const group = el(doc, 'span', undefined, 'odb-new');
    const nBtn = btn(doc, '새로', () => opts.onNew(opts.defaultTemplate ?? null), '새 행(노트) 만들기', 'odb-button odb-primary');
    const more = btn(doc, '▾', () => openPop('new', buildNew, more), '틀 골라 새로 만들기', 'odb-button odb-primary odb-more-tpl');
    group.append(nBtn, more);
    bar.append(group);
  }
  foldLine(bar, [gBtn, sBtn, fBtn, find], 'DB 도구 더 보기');
  function refreshCounts() {
    fBtn.textContent = spec.filter.length ? `거르기 ${spec.filter.length}` : '거르기';
    sBtn.textContent = spec.sort.length ? `정렬 ${spec.sort.length}` : '정렬';
    gBtn.textContent = spec.group && (spec.view !== 'board') ? `묶기: ${propLabel(spec.group)}` : spec.view === 'board' && spec.group ? `묶기: ${propLabel(spec.group)}` : '묶기';
    fBtn.setAttribute('aria-pressed', String(spec.filter.length > 0));
    sBtn.setAttribute('aria-pressed', String(spec.sort.length > 0));
    gBtn.setAttribute('aria-pressed', String(!!spec.group));
  }
  refreshCounts();

  function buildFilter(p) {
    const rows = el(doc, 'div', undefined, 'odb-pop-list');
    const pending = new Map(); // 300ms 입력 타이머: 값 입력칸 → 그 행 update
    const flush = () => { for (const [vi, u] of pending) { clearTimeout(vi._t); u(); } pending.clear(); };
    const draw = () => {
      rows.replaceChildren();
      spec.filter.forEach((f, i) => {
        const row = el(doc, 'div', undefined, 'odb-rule');
        const ps = select(doc, props.map((x) => [x, propLabel(x)]), f.prop, `조건 ${i + 1} 속성`);
        const os = select(doc, FILTER_OPS.map((o) => [o, OP_LABEL[o]]), f.op, `조건 ${i + 1} 방식`);
        const type = typeOf(f.prop);
        const def = opts.schema?.get(f.prop);
        let vi;
        if (def?.options?.length && f.op !== 'empty' && f.op !== 'not-empty') {
          vi = select(doc, [['', '고르기'], ...def.options.map((o) => [o.name, o.name])], f.value ?? '', `조건 ${i + 1} 값`);
        } else if (type === 'checkbox') vi = select(doc, [['true', '체크됨'], ['false', '체크 안 됨']], String(f.value === true), `조건 ${i + 1} 값`);
        else { vi = el(doc, 'input', undefined, 'odb-input'); vi.type = type === 'date' ? 'date' : 'text'; vi.value = f.value ?? ''; vi.setAttribute('aria-label', `조건 ${i + 1} 값`); }
        vi.disabled = f.op === 'empty' || f.op === 'not-empty';
        const update = () => {
          const op = os.value;
          const next = { prop: ps.value, op };
          if (op !== 'empty' && op !== 'not-empty') {
            // 숫자 속성은 유한한 숫자만(NaN·Infinity·글이면 표시하고 기존 조건 유지)
            if (typeOf(ps.value) === 'number') {
              if (vi.value.trim() !== '' && !Number.isFinite(Number(vi.value.trim()))) { vi.setAttribute('aria-invalid', 'true'); vi.title = '숫자를 써 주세요.'; return; }
              vi.removeAttribute('aria-invalid'); vi.title = '';
            }
            next.value = filterValue(typeOf(ps.value), vi.value);
          }
          spec.filter[i] = next;
          apply();
        };
        ps.addEventListener('change', () => { update(); draw(); });
        os.addEventListener('change', () => { update(); draw(); });
        vi.addEventListener('change', update);
        if (vi.tagName === 'INPUT') vi.addEventListener('input', () => { clearTimeout(vi._t); pending.set(vi, update); vi._t = setTimeout(() => { pending.delete(vi); update(); }, 300); });
        // 지우기 전에 남은 입력을 반영 — 지운 뒤 옛 인덱스 타이머가 다른 조건을 덮지 않게
        row.append(ps, os, vi, btn(doc, '✕', () => { flush(); spec.filter.splice(i, 1); apply(); draw(); }, `조건 ${i + 1} 지우기`, 'odb-button odb-x'));
        rows.append(row);
      });
      if (!spec.filter.length) rows.append(el(doc, 'p', '조건이 없어요. 아래에서 더해 보세요.', 'odb-empty'));
    };
    draw();
    const foot = el(doc, 'div', undefined, 'odb-pop-foot');
    p.append(el(doc, 'div', '거르기 — 모든 조건을 만족하는 행만', 'odb-pop-head'), rows, foot);
    foot.append(btn(doc, '+ 조건 더하기', () => { spec.filter.push({ prop: props[1] ?? '@name', op: 'contains', value: '' }); apply(); draw(); }),
      btn(doc, '닫기', closePop));
  }
  function buildSort(p) {
    const rows = el(doc, 'div', undefined, 'odb-pop-list');
    const draw = () => {
      rows.replaceChildren();
      spec.sort.forEach((r, i) => {
        const row = el(doc, 'div', undefined, 'odb-rule');
        const ps = select(doc, props.map((x) => [x, propLabel(x)]), r.prop, `정렬 ${i + 1} 속성`);
        const ds = select(doc, [['asc', '오름차순'], ['desc', '내림차순']], r.dir, `정렬 ${i + 1} 방향`);
        const update = () => { spec.sort[i] = { prop: ps.value, dir: ds.value }; apply(); };
        ps.addEventListener('change', update); ds.addEventListener('change', update);
        row.append(ps, ds, btn(doc, '✕', () => { spec.sort.splice(i, 1); apply(); draw(); }, `정렬 ${i + 1} 지우기`, 'odb-button odb-x'));
        rows.append(row);
      });
      if (!spec.sort.length) rows.append(el(doc, 'p', '정렬이 없어요(파일 순서).', 'odb-empty'));
    };
    draw();
    const foot = el(doc, 'div', undefined, 'odb-pop-foot');
    foot.append(btn(doc, '+ 정렬 더하기', () => { spec.sort.push({ prop: '@name', dir: 'asc' }); apply(); draw(); }), btn(doc, '닫기', closePop));
    p.append(el(doc, 'div', '정렬', 'odb-pop-head'), rows, foot);
  }
  function buildGroup(p) {
    const choices = props.filter((x) => !x.startsWith('@'));
    const options = spec.view === 'board' ? choices.map((x) => [x, `${x} (${TYPE_LABEL.get(typeOf(x)) ?? '글'})`]) : [['', '묶지 않음'], ...choices.map((x) => [x, `${x} (${TYPE_LABEL.get(typeOf(x)) ?? '글'})`])];
    const gs = select(doc, options, spec.group ?? '', '묶을 속성');
    gs.addEventListener('change', () => { if (gs.value) spec.group = gs.value; else delete spec.group; apply(); });
    const foot = el(doc, 'div', undefined, 'odb-pop-foot');
    foot.append(btn(doc, '닫기', closePop));
    p.append(el(doc, 'div', spec.view === 'board' ? '보드 열로 나눌 속성' : '묶음으로 나눌 속성', 'odb-pop-head'), gs, foot);
  }
  async function buildNew(p) {
    const list = el(doc, 'div', undefined, 'odb-pop-list');
    p.append(el(doc, 'div', '틀 골라 새로 만들기', 'odb-pop-head'), list);
    list.append(btn(doc, '빈 노트', () => { closePop(); opts.onNew(null); }, '빈 노트로 새로', 'odb-pop-item'));
    let tpls = [];
    try { tpls = (await opts.templates?.()) ?? []; } catch { tpls = []; }
    for (const tpl of tpls) {
      const row = el(doc, 'div', undefined, 'odb-rule');
      const isDefault = opts.defaultTemplate === tpl.id;
      row.append(btn(doc, `${tpl.name}${isDefault ? ' (기본)' : ''}`, () => { closePop(); opts.onNew(tpl.id); }, `${tpl.name} 틀로 새로`, 'odb-pop-item'));
      if (opts.onDefault) row.append(btn(doc, isDefault ? '기본 풀기' : '기본으로', () => { opts.onDefault(isDefault ? null : tpl.id); closePop(); }, `${tpl.name} 을(를) 이 DB 기본 틀로`, 'odb-button odb-small'));
      list.append(row);
    }
    if (!tpls.length) list.append(el(doc, 'p', '쓸 수 있는 틀이 없어요.', 'odb-empty'));
    const foot = el(doc, 'div', undefined, 'odb-pop-foot');
    foot.append(btn(doc, '닫기', closePop));
    p.append(foot);
  }
  bar.closePop = closePop;
  return bar;
}
