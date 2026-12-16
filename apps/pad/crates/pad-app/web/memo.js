// P2-X5: C1 View의 tags·memo 표시와 문서 안 링크. 계산·파일 쓰기는 하지 않는다.
// 통합: create({getRegions, reveal, getDocumentId, flush, say, host, document}).sync()를 View 반영 뒤 부른다.
// 현재 C1에는 메타데이터 편집 op가 없다. saveMetadata가 없으면 읽기 전용이며 가짜 op·우회 저장을 보내지 않는다.
import { isErgoLink, linkTargets, parseLink } from './textmodel.js';

let connected = null;
// [AI 제안] 태그 편집은 한 줄 한 태그, 바깥 공백·빈 줄·중복 제거. 기존 View를 표시할 때는 바꾸지 않는다.
export const readTags = (value) => [...new Set(value.split('\n').map(s => s.trim()).filter(Boolean))];
const metadata = (r) => ({ tags: r.tags || [], memo: r.memo || '' });
const same = (a, b) => JSON.stringify(a) === JSON.stringify(b);
const style = (el, values) => Object.assign(el.style, values);
const make = (document, tag, text) => {
  const el = document.createElement(tag);
  if (text !== undefined) el.textContent = text;
  return el;
};

// 네이티브 dialog의 초점 가두기를 쓰고 Esc·닫기로 원래 영역으로 돌아간다.
// 색·치수는 기존 테마·섹션 토큰만 쓴다. style 속성은 기존 CSP가 허용한다.
function dialog(document, title) {
  const previous = document.activeElement;
  const el = make(document, 'dialog');
  el.setAttribute('aria-label', title);
  el.setAttribute('data-motion', 'pop'); // 들어옴(R0721, motion.css)
  style(el, { color: 'var(--text)', background: 'var(--menu)', border: 'var(--section-line) solid var(--border-strong)',
    padding: 'var(--section-space)', inlineSize: 'min(var(--section-panel), 100%)', maxBlockSize: '100%', overflow: 'auto' });
  el.append(make(document, 'h2', title));
  const close = (restore = true) => {
    el.close(); el.remove();
    if (restore && previous?.isConnected) previous.focus();
  };
  el.addEventListener('cancel', (ev) => { ev.preventDefault(); api.close(); });
  document.body.append(el);
  const button = (label, action) => {
    const b = make(document, 'button', label); b.type = 'button';
    style(b, { minBlockSize: 'var(--section-tap)', minInlineSize: 'var(--section-tap)', padding: 'var(--section-space)' });
    b.onclick = action; el.append(b); return b;
  };
  const api = { el, close, button, show: () => el.showModal() };
  return api;
}

export function followLink(href, options = connected || {}) {
  const say = options.say || (() => {});
  if (isErgoLink(href)) { // 앱 사이 링크(R0726): 건너가기는 ErgoDesigner 껍데기가 한다(길 검사·탭 전환) — 탭 밖에서는 글자일 뿐
    const ergo = globalThis.window?.__ergo;
    if (typeof ergo?.invoke !== 'function') { say('ErgoDesigner 안에서만 건너갈 수 있습니다'); return false; }
    Promise.resolve(ergo.invoke('ergo_open', { uri: href })).catch((e) => say(String(e)));
    return true;
  }
  const target = parseLink(href);
  if (!target) { say('문서 안 링크가 올바르지 않습니다'); return false; }
  const row = (options.reveal || globalThis.window?.padRevealRegion)?.(target.region, { scroll: false });
  if (!row) { say('링크 대상 영역이 없습니다'); return false; }
  let el = row.el;
  if (target.path !== null) {
    el = row.text;
    for (const index of target.path) el = el?.children[index];
    if (!el || !/^H[1-6]$/.test(el.tagName)) { say('링크 대상 제목이 없습니다'); return false; }
  }
  if (el.getAttribute?.('tabindex') !== '-1') el.tabIndex = -1; // 같은 값을 다시 쓰면 ProseMirror 가 속성 변경으로 읽어 제목을 다시 그린다(초점을 잃음)
  el.scrollIntoView?.({ block: 'nearest' }); el.focus();
  return true;
}

export function requestLink(href, done) {
  return connected?.pickLink(href, done) ?? false;
}

export const linkMenu = (document, actions) => choiceMenu(document, '문서 안 링크', actions);

// 단추 목록 대화상자(키보드만으로 고른다). actions = [[라벨, 동작], …].
export function choiceMenu(document, title, actions) {
  const box = dialog(document, title);
  for (const [label, action] of actions) box.button(label, () => { box.close(); action(); });
  box.button('닫기', () => box.close()); box.show();
}

export function create({ document, host, getRegions, reveal, getDocumentId, flush = async () => true, say = () => {}, saveMetadata }) {
  let opened = null;
  const bands = new Map();
  const find = (id) => getRegions().find(r => r.id === id);
  const writable = (r) => typeof saveMetadata === 'function' && r.editable !== false;
  const show = (title) => {
    opened?.close(false);
    const box = dialog(document, title), nativeClose = box.close;
    box.close = (restore = true) => { if (opened === box) opened = null; nativeClose(restore); };
    opened = box;
    return box;
  };
  function open(id) {
    const r = find(id);
    if (!r) return false;
    const snapshot = metadata(r), docId = getDocumentId(), allowed = writable(r);
    const box = show(`${r.name || id} 메모·태그`);
    const control = (title, value) => {
      const label = make(document, 'label', title), input = make(document, 'textarea');
      input.value = value; input.readOnly = !allowed; input.setAttribute('aria-label', title);
      style(input, { display: 'block', inlineSize: '100%', minBlockSize: 'var(--section-tap)', marginBlock: 'var(--section-space)' });
      label.append(input); box.el.append(label); return input;
    };
    const memo = control('메모', snapshot.memo), tags = control('태그 (한 줄에 하나)', snapshot.tags.join('\n'));
    // [AI 제안] Ctrl+Enter로 메모·태그 적용, Esc는 초안을 버리고 닫기.
    const status = make(document, 'p', allowed ? 'Ctrl+Enter로 적용, Esc로 취소' : '메모·태그 저장은 아직 지원하지 않습니다 (읽기 전용)');
    status.setAttribute('role', 'status'); box.el.append(status);
    let saving = false;
    async function save(clear = false) {
      if (saving || !allowed) return;
      const next = clear ? { tags: [], memo: '' } : { tags: tags.value === snapshot.tags.join('\n') ? snapshot.tags : readTags(tags.value), memo: memo.value };
      if (same(next, snapshot)) { box.close(); return; }
      saving = true; apply.disabled = remove.disabled = true;
      try {
        if (await flush() === false) throw new Error('글 편집을 먼저 확정해 주세요');
        const current = find(id);
        if (opened !== box) return;
        if (getDocumentId() !== docId || !current || !writable(current) || !same(metadata(current), snapshot))
          throw new Error('대상 문서·영역이 바뀌었습니다. 닫고 다시 열어 주세요');
        // 호스트가 제공하는 기존 편집 대기열만 호출한다. op 이름·저장 모양은 이 모듈이 정하지 않는다.
        if (await saveMetadata(id, next) !== true) throw new Error('메모·태그를 적용하지 못했습니다');
        if (opened === box) { box.close(); sync(); }
      } catch (e) { status.textContent = e.message || String(e); }
      finally { saving = false; apply.disabled = remove.disabled = !allowed; }
    }
    const apply = box.button('적용', () => save()), remove = box.button('메모·태그 모두 지우기', () => save(true));
    apply.disabled = remove.disabled = !allowed;
    box.button('닫기', () => box.close());
    box.el.addEventListener('keydown', (ev) => {
      if (!isImeKeyEvent(ev) && ev.ctrlKey && ev.key === 'Enter') { ev.preventDefault(); void save(); }
    });
    box.show(); memo.focus(); return true;
  }
  function pickLink(href, done) {
    const docId = getDocumentId(), box = show('문서 안 링크 넣기·고치기');
    const label = make(document, 'label', '대상 영역·제목'), select = make(document, 'select');
    select.setAttribute('aria-label', '대상 영역·제목');
    style(select, { inlineSize: '100%', minBlockSize: 'var(--section-tap)', marginBlock: 'var(--section-space)' });
    const targets = linkTargets(getRegions());
    for (const t of targets) {
      const option = make(document, 'option', t.label); option.value = t.href; select.append(option);
    }
    if (targets.some(t => t.href === href)) select.value = href;
    label.append(select); box.el.append(label);
    const error = make(document, 'p'); error.setAttribute('role', 'status'); box.el.append(error);
    const finish = (value) => {
      if (getDocumentId() !== docId) { error.textContent = '대상 문서가 바뀌었습니다'; return; }
      if (value !== null && !linkTargets(getRegions()).some(t => t.href === value)) { error.textContent = '대상이 없습니다'; return; }
      box.close(); done(value);
    };
    const apply = box.button('링크 적용', () => finish(select.value)); apply.disabled = !targets.length;
    const remove = box.button('링크 지우기', () => finish(null)); remove.disabled = !href;
    box.button('닫기', () => box.close());
    select.addEventListener('keydown', ev => { if (ev.key === 'Enter' && !isImeKeyEvent(ev)) { ev.preventDefault(); if (!apply.disabled) finish(select.value); } });
    box.show(); select.focus(); return true;
  }
  function sync() {
    const live = new Set();
    // 가상화된 영역은 실체화하지 않는다. 실제 따라가기만 reveal을 부른다.
    const rows = new Map([...host.querySelectorAll('.region')].filter(el => el.dataset.virtual !== 'placeholder' && el.children.length).map(el => [el.dataset.regionId, el]));
    for (const r of getRegions()) {
      const row = rows.get(r.id);
      if (!row) continue;
      live.add(r.id);
      let band = bands.get(r.id);
      if (!band || band.parentElement !== row) { band?.remove(); band = make(document, 'aside'); bands.set(r.id, band); row.append(band); }
      const sig = JSON.stringify([r.name, metadata(r)]);
      if (band.dataset.signature === sig) continue;
      band.dataset.signature = sig; band.className = 'memo-band';
      band.setAttribute('aria-label', `${r.name || r.id} 메모·태그`);
      style(band, { color: 'var(--text-muted)', background: 'var(--card)', padding: 'var(--section-space)', overflowWrap: 'anywhere' });
      band.replaceChildren();
      const button = make(document, 'button', '메모·태그'); button.type = 'button';
      button.setAttribute('aria-label', `${r.name || r.id} 메모·태그 열기`);
      button.setAttribute('aria-keyshortcuts', 'Control+Alt+M');
      style(button, { minBlockSize: 'var(--section-tap)', minInlineSize: 'var(--section-tap)' });
      button.onclick = () => open(r.id); band.append(button);
      if (r.tags?.length) band.append(make(document, 'div', `태그: ${r.tags.join(' · ')}`));
      if (r.memo) { const memo = make(document, 'div', r.memo); memo.style.whiteSpace = 'pre-wrap'; band.append(memo); }
    }
    for (const [id, band] of bands) if (!live.has(id)) { band.remove(); bands.delete(id); }
  }
  function context(ev) {
    const region = ev.target.closest?.('.region');
    if (!region || !find(region.dataset.regionId)) return;
    ev.preventDefault();
    const editor = ev.target.closest?.('.ProseMirror');
    const actions = [['메모·태그', () => open(region.dataset.regionId)]];
    if (editor?.editLink) actions.push(['문서 안 링크 넣기·고치기', () => editor.editLink()]);
    linkMenu(document, actions);
  }
  function key(ev) {
    if (isImeKeyEvent(ev) || ev.defaultPrevented || !host.contains(ev.target)) return;
    if (ev.key === 'ContextMenu' || (ev.shiftKey && ev.key === 'F10')) return context(ev);
    // [AI 제안] Ctrl+Alt+M: 메뉴를 숨긴 상태에서도 현재 영역의 메모·태그를 연다.
    if (ev.ctrlKey && ev.altKey && !ev.shiftKey && ev.key.toLowerCase() === 'm') {
      const id = ev.target.closest?.('.region')?.dataset.regionId;
      if (id && open(id)) ev.preventDefault();
    }
  }
  host.addEventListener('contextmenu', context); document.addEventListener('keydown', key);
  const api = { open, sync, pickLink, reveal, say, destroy() {
    opened?.close(false); host.removeEventListener('contextmenu', context); document.removeEventListener('keydown', key);
    for (const band of bands.values()) band.remove(); bands.clear();
    if (connected === api) connected = null;
  } };
  connected = api;
  return api;
}
