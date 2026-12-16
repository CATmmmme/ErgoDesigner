// P2-X5: 표시와 저장 연결을 분리한다. 존재하지 않는 편집 op를 만들지 않는다.
const test = require('node:test');
const assert = require('node:assert/strict');
const { pathToFileURL } = require('node:url');
const path = require('node:path');
let m;
test.before(async () => { m = await import(pathToFileURL(path.join(__dirname, '../web/memo.js')).href); });
test('태그 입력은 줄별로 정리하며 쉼표가 있는 태그도 보존한다', () => {
  assert.deepEqual(m.readTags(' 강도\n검토,승인\n강도\n\n'), ['강도', '검토,승인']);
});
test('제목 링크는 실체화한 영역 안의 정확한 제목만 초점·스크롤한다', () => {
  const focus = [];
  const heading = { focus: () => focus.push('heading'), scrollIntoView: () => focus.push('scroll') };
  const row = { text: { children: [heading] } };
  heading.tagName = 'H2';
  assert.equal(m.followLink('#r2?heading=0', { reveal: () => row, say: assert.fail }), true);
  assert.deepEqual(focus, ['scroll', 'heading']);
});
test('없어진 영역·제목과 잘못된 링크는 안내하고 다른 곳으로 이동하지 않는다', () => {
  const messages = [];
  const options = { reveal: () => null, say: s => messages.push(s) };
  assert.equal(m.followLink('#gone', options), false);
  options.reveal = () => ({ text: { children: [] } });
  assert.equal(m.followLink('#r2?heading=0', options), false);
  assert.equal(m.followLink('javascript:alert(1)', options), false);
  assert.equal(messages.length, 3);
});
test('영역 링크는 실체화된 영역에 키보드 초점을 둔다', () => {
  let focused = 0;
  const el = { focus: () => focused++, scrollIntoView() {} };
  assert.equal(m.followLink('#r2', { reveal: id => id === 'r2' ? { el } : null }), true);
  assert.equal(focused, 1);
  assert.equal(el.tabIndex, -1);
});

// 모달·저장 경계만 흉내 낸 DOM. 실제 초점 가두기·입력·CSP는 browser_smoke의 X5 시나리오에서 확인한다.
function fixture(extra = {}) {
  let documentId = 'd1';
  const document = { activeElement: null, addEventListener() {}, removeEventListener() {} };
  class El {
    constructor(tag) { this.tagName = tag.toUpperCase(); this.children = []; this.style = {}; this.dataset = {}; this.attrs = {}; this.events = {}; this.isConnected = true; }
    append(...els) { for (const el of els) { el.parentElement = this; this.children.push(el); } }
    replaceChildren(...els) { this.children = []; this.append(...els); }
    remove() { if (this.parentElement) this.parentElement.children = this.parentElement.children.filter(x => x !== this); this.isConnected = false; }
    setAttribute(k, v) { this.attrs[k] = v; }
    addEventListener(k, v) { this.events[k] = v; }
    removeEventListener() {}
    focus() { document.activeElement = this; }
    showModal() { this.open = true; }
    close() { this.open = false; }
    querySelectorAll(selector) { return all(this).filter(el => selector === '.region' && el.className === 'region'); }
  }
  require("./common/readonly_guard.cjs").guardReadonly(El);
  document.createElement = tag => new El(tag); document.body = new El('body');
  const host = new El('div'), region = new El('div');
  region.className = 'region'; region.dataset.regionId = 'r1'; region.append(new El('div')); host.append(region);
  document.body.append(host);
  const regions = [{ id: 'r1', name: '검토', tags: [' A ', ' A '], memo: '<img onerror=alert(1)>' }];
  const calls = [];
  const controller = m.create({ document, host, getRegions: () => regions, getDocumentId: () => documentId,
    saveMetadata: async (id, value) => { calls.push({ id, value }); Object.assign(regions[0], value); return true; }, ...extra });
  return { controller, document, region, regions, calls, switchDoc: () => { documentId = 'd2'; },
    dialog: () => document.body.children.find(el => el.tagName === 'DIALOG') };
}
const all = el => [el, ...el.children.flatMap(all)];
const controls = f => all(f.dialog()).filter(el => el.tagName === 'TEXTAREA');
const button = (f, label) => all(f.dialog()).find(el => el.tagName === 'BUTTON' && el.textContent === label);

test('저장 연결이 없으면 읽기 전용·적용/지우기 불가, 표시는 원문을 글자로 넣는다', async () => {
  const f = fixture({ saveMetadata: undefined });
  f.controller.sync();
  assert.ok(all(f.region).some(el => el.textContent === '<img onerror=alert(1)>'));
  f.controller.open('r1');
  assert.ok(controls(f).every(el => el.readOnly));
  assert.equal(button(f, '적용').disabled, true);
  await button(f, '메모·태그 모두 지우기').onclick();
  assert.equal(f.calls.length, 0);
  f.controller.destroy();
});
test('열기·무변경 적용은 원래 공백·중복 태그를 유지하고 저장하지 않는다', async () => {
  const f = fixture(); f.controller.open('r1');
  await button(f, '적용').onclick();
  assert.equal(f.calls.length, 0);
  assert.deepEqual(f.regions[0].tags, [' A ', ' A ']);
  f.controller.destroy();
});
test('적용·모두 지우기는 각각 호스트 편집 호출 하나이며 UI가 op 이름을 정하지 않는다', async () => {
  const f = fixture(); f.controller.open('r1');
  controls(f)[0].value = '수정한 메모'; controls(f)[1].value = '검토\n승인';
  await button(f, '적용').onclick();
  assert.deepEqual(f.calls, [{ id: 'r1', value: { tags: ['검토', '승인'], memo: '수정한 메모' } }]);
  f.controller.open('r1'); await button(f, '메모·태그 모두 지우기').onclick();
  assert.deepEqual(f.calls[1], { id: 'r1', value: { tags: [], memo: '' } });
  f.controller.destroy();
});
test('flush 중 문서 전환·Esc 취소가 오면 지연된 적용은 저장하지 않는다', async () => {
  for (const cancel of [false, true]) {
    let release;
    const f = fixture({ flush: () => new Promise(r => { release = r; }) });
    f.controller.open('r1'); controls(f)[0].value = '오래된 초안';
    const saving = button(f, '적용').onclick();
    if (cancel) f.dialog().events.cancel({ preventDefault() {} }); else f.switchDoc();
    release(true); await saving;
    assert.equal(f.calls.length, 0);
    f.controller.destroy();
  }
});
test('저장 실패는 입력을 남기며 보호 영역에서는 호출하지 않는다', async () => {
  const f = fixture({ saveMetadata: async () => { throw new Error('편집 거절'); } });
  f.controller.open('r1'); controls(f)[0].value = '남아야 하는 초안';
  await button(f, '적용').onclick();
  assert.equal(controls(f)[0].value, '남아야 하는 초안');
  assert.ok(all(f.dialog()).some(el => el.textContent === '편집 거절'));
  f.controller.destroy();
  const locked = fixture(); locked.regions[0].editable = false; locked.controller.open('r1');
  assert.ok(controls(locked).every(el => el.readOnly));
  await button(locked, '적용').onclick(); assert.equal(locked.calls.length, 0);
  locked.controller.destroy();
});
test('가상화 자리에는 머리띠를 넣지 않고 실체화된 영역만 표시한다', () => {
  const f = fixture(); f.region.dataset.virtual = 'placeholder';
  f.controller.sync();
  assert.equal(all(f.region).filter(el => el.className === 'memo-band').length, 0);
  f.region.dataset.virtual = 'live'; f.controller.sync();
  assert.equal(all(f.region).filter(el => el.className === 'memo-band').length, 1);
  f.controller.sync();
  assert.equal(all(f.region).filter(el => el.className === 'memo-band').length, 1);
  f.controller.destroy();
});
